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

import { NodeModulesExternal } from "@perspective-dev/esbuild-plugin/external.js";
import { WorkerPlugin } from "@perspective-dev/esbuild-plugin/worker.js";
import { build } from "@perspective-dev/esbuild-plugin/build.js";
import { transform as transformCss } from "lightningcss";
import { execSync } from "node:child_process";
import * as fs from "node:fs/promises";

/**
 * Strip comments and insignificant whitespace from GLSL. Preprocessor
 * directives keep their own line, and whitespace around `+` and `-` is
 * kept so that e.g. `a - -b` does not become `a--b`.
 */
function minifyGlsl(src) {
    return src
        .replace(/\/\*[\s\S]*?\*\/|\/\/.*/g, " ")
        .split(/^[ \t]*(#(?:.*\\\r?\n)*.*)$/m)
        .map((x, i) =>
            i % 2 === 1
                ? `\n${x.trim()}\n`
                : x
                      .replace(/\s+/g, " ")
                      .replace(/ ?([{}()[\],;:?=*/<>&|!]) ?/g, "$1")
                      .trim(),
        )
        .join("")
        .replace(/\n+/g, "\n")
        .trimStart();
}

const GlslMinify = () => ({
    name: "glsl-minify",
    setup(build) {
        build.onLoad({ filter: /\.glsl$/ }, async (args) => {
            const src = await fs.readFile(args.path, "utf8");
            const contents = process.env.PSP_DEBUG ? src : minifyGlsl(src);
            return { contents, loader: "text" };
        });
    },
});

// CSS is imported via `import style from "...css"` + the `.css: text`
// loader, so the final bundle embeds the source verbatim as a JS
// string literal — esbuild's own minifier doesn't touch string
// contents. Route `.css` loads through lightningcss so the embedded
// CSS is minified (whitespace collapse, selector shortening, value
// normalisation).
//
// Skipped in `PSP_DEBUG` builds to keep source maps useful.
const LightningCssMinify = () => ({
    name: "lightningcss-minify",
    setup(build) {
        build.onLoad({ filter: /\.css$/ }, async (args) => {
            const src = await fs.readFile(args.path);
            if (process.env.PSP_DEBUG) {
                return { contents: src.toString("utf8"), loader: "text" };
            }
            const { code } = transformCss({
                filename: args.path,
                code: src,
                minify: true,
            });
            return { contents: code.toString("utf8"), loader: "text" };
        });
    },
});

const BUILD = [
    {
        entryPoints: [
            { in: "src/ts/index.ts", out: "perspective-viewer-charts" },
            { in: "src/ts/components.ts", out: "components" },
        ],
        splitting: true,
        chunkNames: "[name]-[hash]",
        define: {
            global: "window",
        },
        plugins: [
            NodeModulesExternal(),
            WorkerPlugin({
                inline: !process.env.PSP_DEBUG,
                plugins: [GlslMinify(), LightningCssMinify()],
                loader: {
                    ".css": "text",
                    ".glsl": "text",
                },
                additionalOptions: {
                    minifyWhitespace: !process.env.PSP_DEBUG,
                    minifyIdentifiers: !process.env.PSP_DEBUG,
                    mangleProps: process.env.PSP_DEBUG
                        ? undefined
                        : /^[_#]|^(plotRect|paddedX(?:Min|Max)|paddedY(?:Min|Max)|dataToPixel|tickColor|labelColor|axisLineColor|gridlineColor|legendText|legendBorder|tooltipBg|tooltipText|tooltipBorder|areaOpacity|heatmapGapPx|sunburstGapPx|gradientStops|seriesPalette|bufferPool)$/,
                    reserveProps:
                        /(handle_response|__unsafe_open_view|__ROW_PATH__)/,
                },
            }),
            GlslMinify(),
            LightningCssMinify(),
        ],
        // minifyWhitespace: !process.env.PSP_DEBUG,
        // minifyIdentifiers: !process.env.PSP_DEBUG,
        // mangleProps: process.env.PSP_DEBUG ? false : /^[_#]/,
        minify: false,
        minifySyntax: !process.env.PSP_DEBUG,
        minifyIdentifiers: !process.env.PSP_DEBUG,
        format: "esm",
        loader: {
            ".css": "text",
            ".glsl": "text",
        },
        outdir: "dist/esm",
    },
    {
        entryPoints: ["src/ts/index.ts"],
        define: {
            global: "window",
        },
        // minifyWhitespace: !process.env.PSP_DEBUG,
        // minifyIdentifiers: !process.env.PSP_DEBUG,
        // mangleProps: process.env.PSP_DEBUG ? false : /^[_#]/,
        plugins: [
            WorkerPlugin({
                // Inline (Blob URL) for prod, file mode for debug —
                // file mode preserves source maps + real paths in
                // DevTools so worker breakpoints work.
                inline: !process.env.PSP_DEBUG,
                plugins: [GlslMinify(), LightningCssMinify()],
                loader: {
                    ".css": "text",
                    ".glsl": "text",
                },
                additionalOptions: {
                    minifyWhitespace: !process.env.PSP_DEBUG,
                    minifyIdentifiers: !process.env.PSP_DEBUG,
                    mangleProps: process.env.PSP_DEBUG
                        ? undefined
                        : /^[_#]|^(plotRect|paddedX(?:Min|Max)|paddedY(?:Min|Max)|dataToPixel|tickColor|labelColor|axisLineColor|gridlineColor|legendText|legendBorder|tooltipBg|tooltipText|tooltipBorder|areaOpacity|heatmapGapPx|sunburstGapPx|gradientStops|seriesPalette|bufferPool)$/,
                    reserveProps: /(handle_response|__unsafe_open_view)/,
                },
            }),
            GlslMinify(),
            LightningCssMinify(),
        ],
        // minifyWhitespace: !process.env.PSP_DEBUG,
        // minifyIdentifiers: !process.env.PSP_DEBUG,
        // mangleProps: process.env.PSP_DEBUG ? false : /^[_#]/,
        format: "esm",
        loader: {
            ".css": "text",
            ".glsl": "text",
        },
        outfile: "dist/cdn/perspective-viewer-charts.js",
    },
];

async function build_all() {
    await Promise.all(BUILD.map(build)).catch(() => process.exit(1));
    try {
        execSync("tsc", { stdio: "inherit" });
    } catch (error) {
        console.error(error);
        process.exit(1);
    }
}

build_all();
