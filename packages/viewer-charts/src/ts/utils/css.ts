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

export function parseCSSColorToVec3(
    colorStr: string,
): [number, number, number] {
    const s = colorStr.trim();
    if (s.startsWith("#")) {
        let hex = s.slice(1);
        if (hex.length === 3) {
            hex = hex[0] + hex[0] + hex[1] + hex[1] + hex[2] + hex[2];
        }

        return [
            parseInt(hex.slice(0, 2), 16) / 255,
            parseInt(hex.slice(2, 4), 16) / 255,
            parseInt(hex.slice(4, 6), 16) / 255,
        ];
    }

    const m = s.match(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/);
    if (m) {
        return [+m[1] / 255, +m[2] / 255, +m[3] / 255];
    }

    return [0.5, 0.5, 0.5];
}

/**
 * Format a `[0, 1]`-range RGB triple as a plain `#rrggbb` string.
 */
export function vec3ToHexColor(c: [number, number, number]): string {
    const channel = (x: number) =>
        Math.round(Math.max(0, Math.min(1, x)) * 255)
            .toString(16)
            .padStart(2, "0");

    return `#${channel(c[0])}${channel(c[1])}${channel(c[2])}`;
}

/**
 * The alpha channel of a CSS color string, `1` when the string carries none.
 */
export function parseCSSColorAlpha(colorStr: string): number {
    const s = colorStr.trim().toLowerCase();
    if (s === "transparent") {
        return 0;
    }

    if (s.startsWith("#")) {
        const hex = s.slice(1);
        if (hex.length === 4) {
            return parseInt(hex[3] + hex[3], 16) / 255;
        }

        return hex.length === 8 ? parseInt(hex.slice(6, 8), 16) / 255 : 1;
    }

    const m = s.match(/^[a-z-]+\((.*)\)$/);
    if (!m) {
        return 1;
    }

    const slash = m[1].lastIndexOf("/");
    const parts = slash >= 0 ? [m[1].slice(slash + 1)] : m[1].split(",");
    if (slash < 0 && parts.length < 4) {
        return 1;
    }

    const raw = parts[parts.length - 1].trim();
    const v = raw.endsWith("%") ? parseFloat(raw) / 100 : parseFloat(raw);
    return Number.isFinite(v) ? v : 1;
}
