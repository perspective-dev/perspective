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

import { resolveThemeFromVars, type ThemeSnapshot } from "../theme/theme.ts";
import type { FontFaceDescriptor } from "../transport/protocol.ts";

/**
 * Worker-scope font registration cache, keyed by `family|src|weight|
 * style`. Multiple sessions in one shared worker often ship identical
 * font snapshots (the host's `snapshotFontFaces()` walks
 * `document.styleSheets`, which is page-global). Without this cache,
 * each session would `face.load()` + `fonts.add(face)` afresh —
 * harmless but wasteful, since `fonts.add` dedupes by family but each
 * `face.load()` still pays the await.
 *
 * The first session to ask for a given font owns the load promise;
 * every subsequent session awaits it.
 */
const FONT_LOADS = new Map<string, Promise<void>>();

const EMBEDDED_FONT = /url\(\s*["']?data:[^,"')]*;base64,([^"')\s]+)/;

/**
 * The decoded bytes of the first base64 `data:` URL in a CSS `src` value,
 * or `null` when it embeds none. Edge 159 crashes the renderer process
 * (`STATUS_BREAKPOINT`) parsing a `data:` URL font source in a `Worker`,
 * so embedded fonts reach `FontFace` as bytes instead.
 */
function embeddedFontBytes(src: string): Uint8Array<ArrayBuffer> | null {
    const match = EMBEDDED_FONT.exec(src);
    if (!match) {
        return null;
    }

    const binary = atob(match[1]);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
        bytes[i] = binary.charCodeAt(i);
    }

    return bytes;
}

export async function loadFontDeduped(d: FontFaceDescriptor): Promise<void> {
    const key = [
        d.family,
        d.src,
        d.weight ?? "",
        d.style ?? "",
        // d.stretch ?? "",
        // d.unicodeRange ?? "",
        // d.variant ?? "",
        // d.featureSettings ?? "",
        // d.display ?? "",
    ].join("|");

    let p = FONT_LOADS.get(key);
    if (p) {
        await p;
        return;
    }

    p = (async () => {
        try {
            const descriptors: FontFaceDescriptors = {};
            if (d.style) {
                descriptors.style = d.style;
            }

            if (d.weight) {
                descriptors.weight = d.weight;
            }

            if (d.stretch) {
                descriptors.stretch = d.stretch;
            }

            // if (d.unicodeRange) {
            //     descriptors.unicodeRange = d.unicodeRange;
            // }

            // if (d.variant) {
            //     (descriptors as any).variant = d.variant;
            // }

            // if (d.featureSettings) {
            //     descriptors.featureSettings = d.featureSettings;
            // }

            // if (d.display) {
            //     (descriptors as any).display = d.display;
            // }

            const source = embeddedFontBytes(d.src) ?? d.src;
            const face = new FontFace(d.family, source, descriptors);
            await face.load();
            (self as any).fonts.add(face);
        } catch (err) {
            console.warn(`Failed to load font ${d.family}:`, err);
        }
    })();

    FONT_LOADS.set(key, p);
    await p;
}

/**
 * Load every font in `faces`, resolving once those the theme `vars` names have
 * settled, as a page's unrelated fonts may never load in a `Worker`.
 */
export async function loadThemeFonts(
    faces: FontFaceDescriptor[],
    vars: ThemeSnapshot,
): Promise<void> {
    const { fontFamily, labelFontFamily } = resolveThemeFromVars(vars);
    const families = new Set(
        `${fontFamily},${labelFontFamily}`.split(",").map(familyKey),
    );

    const loads = faces.map((face) => ({
        used: families.has(familyKey(face.family)),
        done: loadFontDeduped(face),
    }));

    await Promise.all(loads.filter((x) => x.used).map((x) => x.done));
}

function familyKey(family: string): string {
    return family
        .trim()
        .replace(/^(["'])(.*)\1$/, "$2")
        .toLowerCase();
}
