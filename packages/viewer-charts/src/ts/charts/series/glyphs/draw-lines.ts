// ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
// ┃ ██████ ██████ ██████       █      █      █      █      █ █▄  ▀███ █       ┃
// ┃ ▄▄▄▄▄█ █▄▄▄▄▄ ▄▄▄▄▄█  ▀▀▀▀▀█▀▀▀▀▀ █ ▀▀▀▀▀█ ████████▌▐███ ███▄  ▀█ █ ▀▀▀▀▀ ┃
// ┃ █▀▀▀▀▀ █▀▀▀▀▀ █▀██▀▀ ▄▄▄▄▄ █ ▄▄▄▄▄█ ▄▄▄▄▄█ ████████▌▐███ █████▄   █ ▄▄▄▄▄ ┃
// ┃ █      ██████ █  ▀█▄       █ ██████      █      ███▌▐███ ███████▄ █       ┃
// ┣━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┫
// ┃ Copyright (c) 2017, the Perspective Authors.                              ┃
// ┃ ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ ┃
// ┃ This file is part of the Perspective library, distributed under the terms ┃
// ┃ of the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). ┃
// ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛

import type { WebGLContextManager } from "../../../webgl/context-manager.ts";
import type { SeriesChart } from "../series.ts";
import {
    createLineCornerBuffer,
    getInstancing,
} from "../../../webgl/instanced-attrs.ts";
import { compileProgram } from "../../../webgl/program-cache.ts";
import lineVert from "../../../shaders/line-uniform.vert.glsl";
import lineFrag from "../../../shaders/line-uniform.frag.glsl";
import type { InterpolateMode } from "../series-type.ts";
import type { PluginConfig } from "../../chart.ts";
import type { SeriesInfo } from "../series-build.ts";
import { ScatterGlyph } from "./draw-scatter.ts";

type GL = WebGL2RenderingContext | WebGLRenderingContext;

interface LineProgramCache {
    program: WebGLProgram;
    cornerBuffer: WebGLBuffer;
    u_projection: WebGLUniformLocation | null;
    u_color: WebGLUniformLocation | null;
    u_resolution: WebGLUniformLocation | null;
    u_line_width: WebGLUniformLocation | null;
    u_interp_alpha: WebGLUniformLocation | null;
    u_cap: WebGLUniformLocation | null;
    a_start: number;
    a_end: number;
    a_corner: number;
    a_real_start: number;
    a_real_end: number;
}

interface LineSeriesEntry {
    seriesId: number;
    axis: 0 | 1;
    color: [number, number, number];

    /**
     * GPU buffer holding `[x0,y0,x1,y1,...]` for cats `[start, end]`.
     */
    gpuBuffer: WebGLBuffer;

    /**
     * GPU buffer of per-vertex real-flag bytes (1 = real, 0 = synthesized).
     * Bound twice as `a_real_start` / `a_real_end` with overlapping
     * byte offsets so the segment shader sees both endpoints' flags.
     */
    gpuRealBuffer: WebGLBuffer;

    /**
     * Number of points = `end - start + 1`. Series draws `count - 1`
     * segments. The renderer always emits a single contiguous run;
     * gap rendering for skip mode happens in the shader via
     * `u_interp_alpha`.
     */
    count: number;

    /**
     * Interpolation mode for this series. Drives `u_interp_alpha` at
     * draw time. Same value the build pipeline resolved via
     * `resolveInterpolate`.
     */
    interpolateMode: InterpolateMode;
}

/**
 * Persistent line glyph state. Built in `rebuildBuffers` (called from
 * `uploadAndRender`) and reused across pan/zoom frames. Legacy code
 * rebuilt the JS-side polylines + GPU buffers on every frame, which
 * dominated the per-frame budget at high N.
 */
interface LineBuffers {
    /**
     * One entry per line series (hidden series included; draw skips them).
     */
    series: LineSeriesEntry[];

    /**
     * The same entries indexed by `seriesId`.
     */
    bySeries: (LineSeriesEntry | undefined)[];

    /**
     * Whether the buffers hold step corners, which draw with square caps.
     */
    stepped: boolean;
}

/**
 * Reusable Float32 scratch for assembling polyline points before GPU
 * upload. Sized lazily and grown on demand. Replaces the legacy
 * `scratch: number[]` (boxed) → `Float32Array.from(scratch)` (copy)
 * pattern.
 */
let _lineScratch: Float32Array = new Float32Array(0);
let _realScratch: Uint8Array = new Uint8Array(0);

function ensureLineScratch(n: number): Float32Array {
    if (_lineScratch.length >= n) {
        return _lineScratch;
    }

    _lineScratch = new Float32Array(Math.max(n, _lineScratch.length * 2));
    return _lineScratch;
}

function ensureRealScratch(n: number): Uint8Array {
    if (_realScratch.length >= n) {
        return _realScratch;
    }

    _realScratch = new Uint8Array(Math.max(n, _realScratch.length * 2));
    return _realScratch;
}

/**
 * Append the corner point(s) a step `shape` puts between the last written point and `(x1, y1)`, returning the new write index.
 */
function writeStepCorners(
    pos: Float32Array,
    real: Uint8Array,
    write: number,
    shape: PluginConfig["line_shape"],
    x1: number,
    y1: number,
    real1: number,
): number {
    const x0 = pos[(write - 1) * 2];
    const y0 = pos[(write - 1) * 2 + 1];
    const flag = real[write - 1] & real1;
    const push = (x: number, y: number) => {
        pos[write * 2] = x;
        pos[write * 2 + 1] = y;
        real[write] = flag;
        write++;
    };

    if (shape === "step-after") {
        push(x1, y0);
    } else if (shape === "step-before") {
        push(x0, y1);
    } else if (shape === "step-middle") {
        const xm = (x0 + x1) / 2;
        push(xm, y0);
        push(xm, y1);
    }

    return write;
}

/**
 * Whether real cell `c` of line series `s` draws no visible segment: its series has one cell, or (in `"skip"` mode) neither neighbour is real.
 */
function isIsolated(chart: SeriesChart, s: SeriesInfo, c: number): boolean {
    const info = chart._series[s.seriesId];
    if (c < info.start || c > info.end) {
        return false;
    }

    if (info.start === info.end) {
        return true;
    }

    if (info.interpolateMode !== "skip") {
        return false;
    }

    return (
        !isRealAt(chart, info, s.seriesId, c - 1) &&
        !isRealAt(chart, info, s.seriesId, c + 1)
    );
}

function isRealAt(
    chart: SeriesChart,
    info: SeriesInfo,
    seriesId: number,
    c: number,
): boolean {
    if (c < info.start || c > info.end) {
        return false;
    }

    const idx = c * chart._series.length + seriesId;
    return ((chart._sampleValid[idx >> 3] >> (idx & 7)) & 1) === 1;
}

function alphaForMode(mode: InterpolateMode): number {
    if (mode === "solid") {
        return 1.0;
    }

    if (mode === "transparent") {
        return 0.5;
    }

    return 0.0;
}

/**
 * Line glyph for {@link SeriesChart}. Owns its program + per-series
 * GPU buffers privately; chart routes lifecycle through
 * `_glyphs.lines`.
 */
export class LineGlyph {
    private _program: LineProgramCache | null = null;
    private _buffers: LineBuffers | null = null;

    /** Points for real values that no visible segment touches, drawn as scatter points. */
    private _isolated = new ScatterGlyph(
        (chart) => chart._pluginConfig.line_width_px * 2,
    );

    private ensureProgram(glManager: WebGLContextManager): LineProgramCache {
        if (this._program) {
            return this._program;
        }

        const cornerBuffer = createLineCornerBuffer(glManager.gl);
        const partial = compileProgram<Omit<LineProgramCache, "cornerBuffer">>(
            glManager,
            "bar-line",
            lineVert,
            lineFrag,
            [
                "u_projection",
                "u_color",
                "u_resolution",
                "u_line_width",
                "u_interp_alpha",
                "u_cap",
            ],
            ["a_start", "a_end", "a_corner", "a_real_start", "a_real_end"],
        );
        this._program = { ...partial, cornerBuffer };
        return this._program;
    }

    /**
     * Drop persistent line buffers. Subsequent draws will no-op until
     * the next `rebuildBuffers` call.
     */
    invalidateBuffers(chart: SeriesChart): void {
        this._isolated.invalidateBuffers(chart);
        const buf = this._buffers;
        if (!buf || !chart._glManager) {
            this._buffers = null;
            return;
        }

        const gl = chart._glManager.gl;
        for (const s of buf.series) {
            gl.deleteBuffer(s.gpuBuffer);
            gl.deleteBuffer(s.gpuRealBuffer);
        }

        this._buffers = null;
    }

    /**
     * Rebuild the per-series GPU buffers for line glyphs. Called once
     * per data load (and once after `restyle()` because palette colors
     * are captured on the {@link LineSeriesEntry}). The buffer contents
     * encode `[x,y]` points for every cat in `[start, end]`; one
     * `bufferData` per series. After this, every `draw` call rebinds +
     * dispatches with no further uploads until the next data load.
     *
     * Gap behavior at synthesized cells is handled in the shader via
     * `u_interp_alpha` (set per draw based on the series'
     * `interpolateMode`): `skip` → 0 (invisible segments touching a
     * synthesized endpoint), `solid` → 1, `transparent` → 0.5.
     */
    rebuildBuffers(chart: SeriesChart, glManager: WebGLContextManager): void {
        const lineSeries = chart._lineSeries;
        if (lineSeries.length === 0) {
            this._buffers = null;
            this._isolated.invalidateBuffers(chart);
            return;
        }

        const N = chart._numCategories;
        if (N === 0) {
            this._buffers = null;
            this._isolated.invalidateBuffers(chart);
            return;
        }

        this._isolated.rebuildBuffers(chart, glManager, lineSeries, (s, c) =>
            isIsolated(chart, s, c),
        );

        this.ensureProgram(glManager);
        const gl = glManager.gl;
        const samples = chart._samples;
        const valid = chart._sampleValid;
        const xOrigin = chart._categoryOrigin;
        const positions = chart._categoryPositions;
        const S = chart._series.length;

        const shape = chart._pluginConfig.line_shape ?? "linear";
        const corners =
            shape === "step-middle" ? 2 : shape === "linear" ? 0 : 1;
        const entries: LineSeriesEntry[] = [];
        const bySeries: (LineSeriesEntry | undefined)[] = new Array(S);
        for (const s of lineSeries) {
            const seriesInfo = chart._series[s.seriesId];
            const start = seriesInfo.start;
            const end = seriesInfo.end;
            if (start < 0 || end < start) {
                continue;
            }

            const count = end - start + 1;
            if (count < 2) {
                continue;
            }

            const points = count + (count - 1) * corners;
            const posScratch = ensureLineScratch(points * 2);
            const realScratch = ensureRealScratch(points);
            let write = 0;
            for (let c = start; c <= end; c++) {
                const x = positions ? positions[c] - xOrigin : c;
                const idx = c * S + s.seriesId;
                const y = samples[idx];
                const real = (valid[idx >> 3] >> (idx & 7)) & 1;
                if (corners > 0 && write > 0) {
                    write = writeStepCorners(
                        posScratch,
                        realScratch,
                        write,
                        shape,
                        x,
                        y,
                        real,
                    );
                }

                posScratch[write * 2] = x;
                posScratch[write * 2 + 1] = y;
                realScratch[write] = real;
                write++;
            }

            const posBuf = gl.createBuffer()!;
            gl.bindBuffer(gl.ARRAY_BUFFER, posBuf);
            gl.bufferData(
                gl.ARRAY_BUFFER,
                posScratch.subarray(0, write * 2),
                gl.STATIC_DRAW,
            );

            const realBuf = gl.createBuffer()!;
            gl.bindBuffer(gl.ARRAY_BUFFER, realBuf);
            gl.bufferData(
                gl.ARRAY_BUFFER,
                realScratch.subarray(0, write),
                gl.STATIC_DRAW,
            );

            const entry: LineSeriesEntry = {
                seriesId: s.seriesId,
                axis: s.axis,
                color: [s.color[0], s.color[1], s.color[2]],
                gpuBuffer: posBuf,
                gpuRealBuffer: realBuf,
                count: write,
                interpolateMode: seriesInfo.interpolateMode,
            };

            entries.push(entry);
            bySeries[s.seriesId] = entry;
        }

        this._buffers = { series: entries, bySeries, stepped: corners > 0 };
    }

    /**
     * Bind the persistent vertex buffers and dispatch one instanced draw
     * per series. Skips hidden series via `_hiddenSeries`. Gap /
     * transparency rendering is governed by `u_interp_alpha`, set per
     * series. `splitFilter` (faceted frames) draws only the series
     * whose `splitIdx` matches — one call per facet. `aggRange` (mixed
     * glyph-run frames) draws only the series whose `aggIdx` lies in
     * the inclusive run span. Real values that no visible segment touches
     * then draw as scatter points `line_width_px * 2` across.
     */
    draw(
        chart: SeriesChart,
        gl: GL,
        glManager: WebGLContextManager,
        projLeft: Float32Array,
        projRight: Float32Array,
        splitFilter?: number,
        aggRange?: { start: number; end: number },
    ): void {
        this.drawSegments(
            chart,
            gl,
            glManager,
            projLeft,
            projRight,
            splitFilter,
            aggRange,
        );
        this._isolated.draw(
            chart,
            gl,
            glManager,
            projLeft,
            projRight,
            splitFilter,
            aggRange,
        );
    }

    private drawSegments(
        chart: SeriesChart,
        gl: GL,
        glManager: WebGLContextManager,
        projLeft: Float32Array,
        projRight: Float32Array,
        splitFilter?: number,
        aggRange?: { start: number; end: number },
    ): void {
        const buf = this._buffers;
        const cache = this._program;
        if (!buf || !cache || buf.series.length === 0) {
            return;
        }

        const dpr = glManager.dpr;
        gl.useProgram(cache.program);
        gl.uniform2f(cache.u_resolution, gl.canvas.width, gl.canvas.height);
        gl.uniform1f(
            cache.u_line_width,
            chart._pluginConfig.line_width_px * dpr,
        );

        gl.uniform1f(cache.u_cap, buf.stepped ? 1.0 : 0.0);
        const instancing = getInstancing(glManager);
        const { setDivisor } = instancing;

        gl.bindBuffer(gl.ARRAY_BUFFER, cache.cornerBuffer);
        gl.enableVertexAttribArray(cache.a_corner);
        gl.vertexAttribPointer(cache.a_corner, 1, gl.FLOAT, false, 0, 0);
        setDivisor(cache.a_corner, 0);

        const hidden = chart._hiddenSeries;
        if (splitFilter !== undefined) {
            const P = Math.max(1, chart._splitPrefixes.length);
            const kEnd = aggRange?.end ?? chart._aggregates.length - 1;
            for (let k = aggRange?.start ?? 0; k <= kEnd; k++) {
                const s = buf.bySeries[k * P + splitFilter];
                if (s && !hidden.has(s.seriesId)) {
                    this.drawEntry(
                        chart,
                        gl,
                        instancing,
                        cache,
                        s,
                        projLeft,
                        projRight,
                    );
                }
            }
        } else {
            for (const s of buf.series) {
                if (hidden.has(s.seriesId)) {
                    continue;
                }

                const aggIdx = chart._series[s.seriesId].aggIdx;
                if (
                    aggRange !== undefined &&
                    (aggIdx < aggRange.start || aggIdx > aggRange.end)
                ) {
                    continue;
                }

                this.drawEntry(
                    chart,
                    gl,
                    instancing,
                    cache,
                    s,
                    projLeft,
                    projRight,
                );
            }
        }

        setDivisor(cache.a_start, 0);
        setDivisor(cache.a_end, 0);
        setDivisor(cache.a_real_start, 0);
        setDivisor(cache.a_real_end, 0);
    }

    private drawEntry(
        chart: SeriesChart,
        gl: GL,
        instancing: ReturnType<typeof getInstancing>,
        cache: LineProgramCache,
        s: LineSeriesEntry,
        projLeft: Float32Array,
        projRight: Float32Array,
    ): void {
        const { setDivisor, drawArraysInstanced } = instancing;
        const posStride = 2 * Float32Array.BYTES_PER_ELEMENT;
        const realStride = Uint8Array.BYTES_PER_ELEMENT;
        gl.uniformMatrix4fv(
            cache.u_projection,
            false,
            s.axis === 1 ? projRight : projLeft,
        );

        const color = chart._series[s.seriesId].color;
        gl.uniform4f(cache.u_color, color[0], color[1], color[2], 1.0);
        gl.uniform1f(cache.u_interp_alpha, alphaForMode(s.interpolateMode));

        gl.enableVertexAttribArray(cache.a_start);
        setDivisor(cache.a_start, 1);
        gl.enableVertexAttribArray(cache.a_end);
        setDivisor(cache.a_end, 1);
        gl.enableVertexAttribArray(cache.a_real_start);
        setDivisor(cache.a_real_start, 1);
        gl.enableVertexAttribArray(cache.a_real_end);
        setDivisor(cache.a_real_end, 1);

        gl.bindBuffer(gl.ARRAY_BUFFER, s.gpuBuffer);
        gl.vertexAttribPointer(cache.a_start, 2, gl.FLOAT, false, posStride, 0);
        gl.vertexAttribPointer(
            cache.a_end,
            2,
            gl.FLOAT,
            false,
            posStride,
            posStride,
        );

        // Bind the real-flag buffer twice with offsets 0 and 1 byte
        // — same overlap trick as the position buffer. `normalized
        // = false` makes the byte value cast directly to float
        // (0 → 0.0, 1 → 1.0) so the shader's `step(0.5, bothReal)`
        // cleanly discriminates real vs synthesized endpoints.
        gl.bindBuffer(gl.ARRAY_BUFFER, s.gpuRealBuffer);
        gl.vertexAttribPointer(
            cache.a_real_start,
            1,
            gl.UNSIGNED_BYTE,
            false,
            realStride,
            0,
        );
        gl.vertexAttribPointer(
            cache.a_real_end,
            1,
            gl.UNSIGNED_BYTE,
            false,
            realStride,
            realStride,
        );

        drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, s.count - 1);
    }

    /**
     * Draw one solid polyline through the `segments + 1` points of `buffer` that start at `firstByte` and lie `strideBytes` apart.
     */
    drawStrided(
        chart: SeriesChart,
        gl: GL,
        glManager: WebGLContextManager,
        buffer: WebGLBuffer,
        firstByte: number,
        strideBytes: number,
        segments: number,
        color: readonly [number, number, number],
        proj: Float32Array,
    ): void {
        if (segments < 1) {
            return;
        }

        const cache = this.ensureProgram(glManager);
        const { setDivisor, drawArraysInstanced } = getInstancing(glManager);
        gl.useProgram(cache.program);
        gl.uniform2f(cache.u_resolution, gl.canvas.width, gl.canvas.height);
        gl.uniform1f(
            cache.u_line_width,
            chart._pluginConfig.line_width_px * glManager.dpr,
        );
        gl.uniformMatrix4fv(cache.u_projection, false, proj);
        gl.uniform4f(cache.u_color, color[0], color[1], color[2], 1.0);
        gl.uniform1f(cache.u_interp_alpha, 1.0);
        gl.uniform1f(cache.u_cap, 0.0);

        gl.bindBuffer(gl.ARRAY_BUFFER, cache.cornerBuffer);
        gl.enableVertexAttribArray(cache.a_corner);
        gl.vertexAttribPointer(cache.a_corner, 1, gl.FLOAT, false, 0, 0);
        setDivisor(cache.a_corner, 0);

        gl.disableVertexAttribArray(cache.a_real_start);
        gl.disableVertexAttribArray(cache.a_real_end);
        gl.vertexAttrib1f(cache.a_real_start, 1.0);
        gl.vertexAttrib1f(cache.a_real_end, 1.0);

        gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
        gl.enableVertexAttribArray(cache.a_start);
        gl.enableVertexAttribArray(cache.a_end);
        setDivisor(cache.a_start, 1);
        setDivisor(cache.a_end, 1);
        gl.vertexAttribPointer(
            cache.a_start,
            2,
            gl.FLOAT,
            false,
            strideBytes,
            firstByte,
        );
        gl.vertexAttribPointer(
            cache.a_end,
            2,
            gl.FLOAT,
            false,
            strideBytes,
            firstByte + strideBytes,
        );

        drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, segments);
        setDivisor(cache.a_start, 0);
        setDivisor(cache.a_end, 0);
    }

    destroy(chart: SeriesChart): void {
        this._isolated.destroy(chart);
        const gl = chart._glManager?.gl;
        if (gl) {
            this.invalidateBuffers(chart);
            const cache = this._program;
            if (cache) {
                gl.deleteBuffer(cache.cornerBuffer);
            }
        }

        this._program = null;
        this._buffers = null;
    }
}
