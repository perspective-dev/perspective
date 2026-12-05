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
import type { CandlestickChart } from "../candlestick.ts";
import type { Theme } from "../../../theme/theme.ts";
import {
    createLineCornerBuffer,
    createQuadCornerBuffer,
    getInstancing,
} from "../../../webgl/instanced-attrs.ts";
import { compileProgram } from "../../../webgl/program-cache.ts";
import { splitRun, splitRunOffsets } from "../candlestick-build.ts";
import { resolvePalette } from "../../../theme/palette.ts";
import { parseCSSColorToVec3 } from "../../../utils/css.ts";
import bodyVert from "../../../shaders/candlestick-body.vert.glsl";
import bodyFrag from "../../../shaders/candlestick-body.frag.glsl";
import lineVert from "../../../shaders/line-uniform.vert.glsl";
import lineFrag from "../../../shaders/line-uniform.frag.glsl";

type GL = WebGL2RenderingContext | WebGLRenderingContext;
type Vec3 = [number, number, number];

const BODY_WIDTH_FRAC = 0.7;
const CAP_WIDTH_FRAC = 0.5;
const BODY_STRIDE = 7;
const SEGMENT_STRIDE = 4;

interface BodyCache {
    program: WebGLProgram;
    quadBuffer: WebGLBuffer;
    instanceBuffer: WebGLBuffer;
    u_projection: WebGLUniformLocation | null;
    a_corner: number;
    a_x_center: number;
    a_half_width: number;
    a_y0: number;
    a_y1: number;
    a_color: number;
}

interface LineCache {
    program: WebGLProgram;
    cornerBuffer: WebGLBuffer;
    u_projection: WebGLUniformLocation | null;
    u_color: WebGLUniformLocation | null;
    u_resolution: WebGLUniformLocation | null;
    u_line_width: WebGLUniformLocation | null;
    u_interp_alpha: WebGLUniformLocation | null;
    a_corner: number;
    a_start: number;
    a_end: number;
    a_real_start: number;
    a_real_end: number;
}

interface SegmentGroup {
    buffer: WebGLBuffer;
    count: number;
    color: Vec3;
}

interface BoxBuffers {
    theme: Theme;
    bodyOffsets: Uint32Array;
    series: SegmentGroup[];
    medians: SegmentGroup;
    medianOffsets: Uint32Array;
}

/**
 * One color per series of a box plot, from the theme's series palette; a faceted chart uses the first for every series.
 */
export function boxSeriesPalette(chart: CandlestickChart): Vec3[] {
    const theme = chart._resolveTheme();
    const numSeries = Math.max(1, chart._series.length);
    const palette = resolvePalette(
        theme.seriesPalette,
        theme.gradientStops,
        chart._facetActive ? 1 : numSeries,
    );

    return chart._facetActive
        ? new Array<Vec3>(numSeries).fill(palette[0])
        : palette;
}

/**
 * Box plot glyph: a `Q1..Q3` body, a `Low..High` stem with caps, and a median line.
 */
export class BoxGlyph {
    private _program: { body: BodyCache; line: LineCache } | null = null;
    private _buffers: BoxBuffers | null = null;

    private ensureProgram(glManager: WebGLContextManager) {
        if (this._program) {
            return this._program;
        }

        const gl = glManager.gl;
        const body: BodyCache = {
            ...compileProgram<Omit<BodyCache, "quadBuffer" | "instanceBuffer">>(
                glManager,
                "candlestick-body",
                bodyVert,
                bodyFrag,
                ["u_projection"],
                [
                    "a_corner",
                    "a_x_center",
                    "a_half_width",
                    "a_y0",
                    "a_y1",
                    "a_color",
                ],
            ),
            quadBuffer: createQuadCornerBuffer(gl),
            instanceBuffer: gl.createBuffer()!,
        };

        const line: LineCache = {
            ...compileProgram<Omit<LineCache, "cornerBuffer">>(
                glManager,
                "line-uniform",
                lineVert,
                lineFrag,
                [
                    "u_projection",
                    "u_color",
                    "u_resolution",
                    "u_line_width",
                    "u_interp_alpha",
                ],
                ["a_corner", "a_start", "a_end", "a_real_start", "a_real_end"],
            ),
            cornerBuffer: createLineCornerBuffer(gl),
        };

        this._program = { body, line };
        return this._program;
    }

    invalidateBuffers(chart: CandlestickChart): void {
        const buf = this._buffers;
        const gl = chart._glManager?.gl;
        if (buf && gl) {
            gl.deleteBuffer(buf.medians.buffer);
            for (const group of buf.series) {
                gl.deleteBuffer(group.buffer);
            }
        }

        this._buffers = null;
    }

    rebuildBuffers(
        chart: CandlestickChart,
        glManager: WebGLContextManager,
    ): void {
        this.invalidateBuffers(chart);
        const gl = glManager.gl;
        const cache = this.ensureProgram(glManager);
        const theme = chart._resolveTheme();
        const palette = boxSeriesPalette(chart);
        const candles = chart._candles;
        const numSeries = Math.max(1, chart._series.length);
        const xOrigin = chart._categoryOrigin;

        const seriesCounts = new Uint32Array(numSeries);
        let bodyCount = 0;
        let medianCount = 0;
        for (let i = 0; i < candles.count; i++) {
            const shape = boxShape(candles, i);
            seriesCounts[candles.seriesId[i]] +=
                shape.stem + shape.lowCap + shape.highCap + shape.ownMedian;
            bodyCount += shape.body;
            medianCount += 1 - shape.ownMedian;
        }

        const bodies = new Float32Array(bodyCount * BODY_STRIDE);
        const medians = new Float32Array(medianCount * SEGMENT_STRIDE);
        const segments: Float32Array[] = [];
        for (let p = 0; p < numSeries; p++) {
            segments.push(new Float32Array(seriesCounts[p] * SEGMENT_STRIDE));
        }

        const seriesWrites = new Uint32Array(numSeries);
        let bodyWrite = 0;
        let medianWrite = 0;
        for (let i = 0; i < candles.count; i++) {
            const p = candles.seriesId[i];
            const shape = boxShape(candles, i);
            const x = candles.xCenter[i] - xOrigin;
            const bodyHalf = candles.halfWidth[i] * BODY_WIDTH_FRAC;
            const capHalf = bodyHalf * CAP_WIDTH_FRAC;
            const low = candles.low[i];
            const high = candles.high[i];
            const mid = candles.mid[i];
            const out = segments[p];
            let w = seriesWrites[p];
            if (shape.stem) {
                w = writeSegment(out, w, x, low, x, high);
            }

            if (shape.lowCap) {
                w = writeSegment(out, w, x - capHalf, low, x + capHalf, low);
            }

            if (shape.highCap) {
                w = writeSegment(out, w, x - capHalf, high, x + capHalf, high);
            }

            if (shape.ownMedian) {
                w = writeSegment(out, w, x - bodyHalf, mid, x + bodyHalf, mid);
            } else {
                medianWrite = writeSegment(
                    medians,
                    medianWrite,
                    x - bodyHalf,
                    mid,
                    x + bodyHalf,
                    mid,
                );
            }

            seriesWrites[p] = w;
            if (shape.body) {
                const color = palette[p % palette.length];
                bodies[bodyWrite++] = x;
                bodies[bodyWrite++] = bodyHalf;
                bodies[bodyWrite++] = shape.bodyLow;
                bodies[bodyWrite++] = shape.bodyHigh;
                bodies[bodyWrite++] = color[0];
                bodies[bodyWrite++] = color[1];
                bodies[bodyWrite++] = color[2];
            }
        }

        gl.bindBuffer(gl.ARRAY_BUFFER, cache.body.instanceBuffer);
        gl.bufferData(gl.ARRAY_BUFFER, bodies, gl.STATIC_DRAW);

        const upload = (data: Float32Array, color: Vec3): SegmentGroup => {
            const buffer = gl.createBuffer()!;
            gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
            gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
            return { buffer, count: data.length / SEGMENT_STRIDE, color };
        };

        this._buffers = {
            theme,
            bodyOffsets: splitRunOffsets(
                candles,
                numSeries,
                (i) => boxShape(candles, i).body === 1,
            ),
            series: segments.map((data, p) =>
                upload(data, palette[p % palette.length]),
            ),
            medians: upload(
                medians,
                parseCSSColorToVec3(theme.backgroundColor),
            ),
            medianOffsets: splitRunOffsets(
                candles,
                numSeries,
                (i) => boxShape(candles, i).ownMedian === 0,
            ),
        };
    }

    draw(
        chart: CandlestickChart,
        gl: GL,
        glManager: WebGLContextManager,
        projection: Float32Array,
        split?: number,
    ): void {
        if (this._buffers && this._buffers.theme !== chart._resolveTheme()) {
            this.rebuildBuffers(chart, glManager);
        }

        const buf = this._buffers;
        if (!buf) {
            return;
        }

        const cache = this.ensureProgram(glManager);
        const bodies = splitRun(buf.bodyOffsets, split);
        const series = split === undefined ? buf.series : [buf.series[split]];
        const runs: SegmentRun[] = series.map((group) => ({
            group,
            first: 0,
            count: group.count,
        }));

        runs.push({
            group: buf.medians,
            ...splitRun(buf.medianOffsets, split),
        });

        drawBodies(gl, glManager, cache.body, bodies, projection);
        drawSegments(chart, gl, glManager, cache.line, runs, projection);
    }

    destroy(chart: CandlestickChart): void {
        const gl = chart._glManager?.gl;
        if (gl) {
            this.invalidateBuffers(chart);
            const cache = this._program;
            if (cache) {
                gl.deleteBuffer(cache.body.quadBuffer);
                gl.deleteBuffer(cache.body.instanceBuffer);
                gl.deleteBuffer(cache.line.cornerBuffer);
            }
        }

        this._program = null;
        this._buffers = null;
    }
}

interface SegmentRun {
    group: SegmentGroup;
    first: number;
    count: number;
}

interface BoxShape {
    bodyLow: number;
    bodyHigh: number;
    body: 0 | 1;
    stem: 0 | 1;
    lowCap: 0 | 1;
    highCap: 0 | 1;
    ownMedian: 0 | 1;
}

const SHAPE: BoxShape = {
    bodyLow: 0,
    bodyHigh: 0,
    body: 0,
    stem: 0,
    lowCap: 0,
    highCap: 0,
    ownMedian: 0,
};

function boxShape(candles: CandlestickChart["_candles"], i: number): BoxShape {
    const q1 = candles.open[i];
    const q3 = candles.close[i];
    const low = candles.low[i];
    const high = candles.high[i];
    const mid = candles.mid[i];
    const bodyLow = q1 < q3 ? q1 : q3;
    const bodyHigh = q1 < q3 ? q3 : q1;
    SHAPE.bodyLow = bodyLow;
    SHAPE.bodyHigh = bodyHigh;
    SHAPE.body = bodyHigh > bodyLow ? 1 : 0;
    SHAPE.stem = high > low ? 1 : 0;
    SHAPE.lowCap = low < bodyLow ? 1 : 0;
    SHAPE.highCap = high > bodyHigh ? 1 : 0;
    SHAPE.ownMedian = mid > bodyLow && mid < bodyHigh ? 0 : 1;
    return SHAPE;
}

function writeSegment(
    out: Float32Array,
    w: number,
    x0: number,
    y0: number,
    x1: number,
    y1: number,
): number {
    out[w] = x0;
    out[w + 1] = y0;
    out[w + 2] = x1;
    out[w + 3] = y1;
    return w + SEGMENT_STRIDE;
}

function drawBodies(
    gl: GL,
    glManager: WebGLContextManager,
    cache: BodyCache,
    run: { first: number; count: number },
    projection: Float32Array,
): void {
    if (run.count === 0) {
        return;
    }

    const f = Float32Array.BYTES_PER_ELEMENT;
    const stride = BODY_STRIDE * f;
    const instancing = getInstancing(glManager);
    const { setDivisor } = instancing;

    gl.useProgram(cache.program);
    gl.uniformMatrix4fv(cache.u_projection, false, projection);

    gl.bindBuffer(gl.ARRAY_BUFFER, cache.quadBuffer);
    gl.enableVertexAttribArray(cache.a_corner);
    gl.vertexAttribPointer(cache.a_corner, 2, gl.FLOAT, false, 0, 0);
    setDivisor(cache.a_corner, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, cache.instanceBuffer);
    const attrs: [number, number, number][] = [
        [cache.a_x_center, 1, 0],
        [cache.a_half_width, 1, 1 * f],
        [cache.a_y0, 1, 2 * f],
        [cache.a_y1, 1, 3 * f],
        [cache.a_color, 3, 4 * f],
    ];

    for (const [loc, size, offset] of attrs) {
        gl.enableVertexAttribArray(loc);
        gl.vertexAttribPointer(
            loc,
            size,
            gl.FLOAT,
            false,
            stride,
            run.first * stride + offset,
        );
        setDivisor(loc, 1);
    }

    instancing.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, run.count);

    for (const [loc] of attrs) {
        setDivisor(loc, 0);
    }
}

function drawSegments(
    chart: CandlestickChart,
    gl: GL,
    glManager: WebGLContextManager,
    cache: LineCache,
    runs: SegmentRun[],
    projection: Float32Array,
): void {
    const f = Float32Array.BYTES_PER_ELEMENT;
    const stride = SEGMENT_STRIDE * f;
    const instancing = getInstancing(glManager);
    const { setDivisor } = instancing;

    gl.useProgram(cache.program);
    gl.uniformMatrix4fv(cache.u_projection, false, projection);
    gl.uniform2f(cache.u_resolution, gl.canvas.width, gl.canvas.height);
    gl.uniform1f(
        cache.u_line_width,
        chart._pluginConfig.wick_width_px * glManager.dpr,
    );

    gl.disableVertexAttribArray(cache.a_real_start);
    gl.disableVertexAttribArray(cache.a_real_end);
    gl.vertexAttrib1f(cache.a_real_start, 1.0);
    gl.vertexAttrib1f(cache.a_real_end, 1.0);
    gl.uniform1f(cache.u_interp_alpha, 1.0);

    gl.bindBuffer(gl.ARRAY_BUFFER, cache.cornerBuffer);
    gl.enableVertexAttribArray(cache.a_corner);
    gl.vertexAttribPointer(cache.a_corner, 1, gl.FLOAT, false, 0, 0);
    setDivisor(cache.a_corner, 0);

    for (const { group, first, count } of runs) {
        if (count === 0) {
            continue;
        }

        const base = first * stride;
        const [r, g, b] = group.color;
        gl.uniform4f(cache.u_color, r, g, b, 1.0);
        gl.bindBuffer(gl.ARRAY_BUFFER, group.buffer);
        gl.enableVertexAttribArray(cache.a_start);
        gl.vertexAttribPointer(cache.a_start, 2, gl.FLOAT, false, stride, base);
        setDivisor(cache.a_start, 1);
        gl.enableVertexAttribArray(cache.a_end);
        gl.vertexAttribPointer(
            cache.a_end,
            2,
            gl.FLOAT,
            false,
            stride,
            base + 2 * f,
        );
        setDivisor(cache.a_end, 1);
        instancing.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
    }

    setDivisor(cache.a_start, 0);
    setDivisor(cache.a_end, 0);
}
