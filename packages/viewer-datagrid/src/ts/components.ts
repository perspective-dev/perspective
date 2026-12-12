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
import { HTMLPerspectiveViewerDatagridPluginElement } from "./custom_elements/datagrid.ts";
import { HTMLPerspectiveViewerDatagridToolbarElement } from "./custom_elements/toolbar.ts";
import { bind_viewer_class } from "./plugin_utils.ts";

async function register_plugin(registry: CustomElementRegistry): Promise<void> {
    await registry.whenDefined("perspective-viewer");
    const viewer = registry.get(
        "perspective-viewer",
    ) as unknown as PerspectiveViewerElementExt;

    bind_viewer_class(viewer);
    await viewer.registerPlugin("perspective-viewer-datagrid", registry);
}

/**
 * Register the Datagrid plugin's elements with `registry`, and the plugin
 * with the `<perspective-viewer>` defined there.
 *
 * @param registry The registry to define the elements in, the global
 * `customElements` by default.
 */
export function defineCustomElements(
    registry: CustomElementRegistry = customElements,
): void {
    const existing: unknown = registry.get("perspective-viewer-datagrid");
    if (existing !== undefined) {
        if (existing !== HTMLPerspectiveViewerDatagridPluginElement) {
            console.warn(
                'Custom element "perspective-viewer-datagrid" is already registered; skipping duplicate registration (Perspective was loaded more than once on this page).',
            );
        }

        return;
    }

    registry.define(
        "perspective-viewer-datagrid-toolbar",
        HTMLPerspectiveViewerDatagridToolbarElement,
    );

    registry.define(
        "perspective-viewer-datagrid",
        HTMLPerspectiveViewerDatagridPluginElement,
    );

    register_plugin(registry);
}

export { PRIVATE_PLUGIN_SYMBOL } from "./types.ts";
export { HTMLPerspectiveViewerDatagridPluginElement };
export { HTMLPerspectiveViewerDatagridToolbarElement };
