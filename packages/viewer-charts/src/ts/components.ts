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

import type { PerspectiveViewerElementExt } from "@perspective-dev/viewer";
import CHARTS from "./plugin/charts.ts";
import { HTMLPerspectiveViewerWebGLPluginElement } from "./plugin/plugin.ts";
import { bind_viewer_class } from "./plugin_utils.ts";

export type { PerspectiveClickDetail } from "./event-detail.ts";
export { PerspectiveSelectDetail } from "./event-detail.ts";
export { registerTileSource } from "./plugin/plugin.ts";
export { tileSources, type TileSourceSpec } from "./map/tile-source.ts";

async function register_plugin(
    registry: CustomElementRegistry,
    tag_name: string,
): Promise<void> {
    await registry.whenDefined("perspective-viewer");
    const viewer = registry.get(
        "perspective-viewer",
    ) as unknown as PerspectiveViewerElementExt;

    bind_viewer_class(viewer);
    await viewer.registerPlugin(tag_name, registry);
}

/**
 * Register the chart plugins' elements with `registry`, and the plugins with
 * the `<perspective-viewer>` defined there.
 *
 * @param registry The registry to define the elements in, the global
 * `customElements` by default.
 * @param plugin_names The chart plugins to register, every one by default.
 */
export function defineCustomElements(
    registry: CustomElementRegistry = customElements,
    plugin_names: string[] = [],
): void {
    const plugins = new Set(
        plugin_names.length > 0
            ? plugin_names
            : CHARTS.map((chart) => chart.name),
    );

    const already_registered: string[] = [];

    CHARTS.forEach((chart) => {
        if (plugins.has(chart.name)) {
            const tagName = `perspective-viewer-charts-${chart.tag}`;

            if (registry.get(tagName)) {
                already_registered.push(tagName);
                return;
            }

            registry.define(
                tagName,
                class extends HTMLPerspectiveViewerWebGLPluginElement {
                    _chartType = chart;
                    static _chartType = chart;
                },
            );

            register_plugin(registry, tagName);
        }
    });

    if (already_registered.length > 0) {
        console.warn(
            `viewer-charts plugins already registered (${already_registered.length}); skipping duplicate registration (Perspective was loaded more than once on this page).`,
        );
    }
}

export function register(...plugin_names: string[]) {
    defineCustomElements(customElements, plugin_names);
}
