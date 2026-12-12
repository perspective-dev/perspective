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
import { bind_viewer_class } from "./plugin_utils.ts";
import { HTMLPerspectiveViewerSummaryPluginElement } from "./summary.ts";

async function register_plugin(registry: CustomElementRegistry): Promise<void> {
    await registry.whenDefined("perspective-viewer");
    const viewer = registry.get(
        "perspective-viewer",
    ) as unknown as PerspectiveViewerElementExt;

    bind_viewer_class(viewer);
    await viewer.registerPlugin("perspective-viewer-summary", registry);
}

/**
 * Register the Summary plugin's element with `registry`, and the plugin with
 * the `<perspective-viewer>` defined there.
 *
 * @param registry The registry to define the element in, the global
 * `customElements` by default.
 */
export function defineCustomElements(
    registry: CustomElementRegistry = customElements,
): void {
    const existing = registry.get("perspective-viewer-summary");
    if (existing !== undefined) {
        if (existing !== HTMLPerspectiveViewerSummaryPluginElement) {
            console.warn(
                'Custom element "perspective-viewer-summary" is already registered; skipping duplicate registration (Perspective was loaded more than once on this page).',
            );
        }

        return;
    }

    registry.define(
        "perspective-viewer-summary",
        HTMLPerspectiveViewerSummaryPluginElement,
    );

    register_plugin(registry);
}

export { HTMLPerspectiveViewerSummaryPluginElement };
export type {
    ColumnConfig,
    LabelPosition,
    LayoutMode,
    SummaryPluginConfig,
    ValueFit,
} from "./types.ts";
