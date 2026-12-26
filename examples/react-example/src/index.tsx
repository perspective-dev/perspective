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

// # [Perspective bootstrapping](https://perspective-dev.github.io/guide/how_to/javascript/importing.html)

// Here we're initializing the WASM interpreter that powers the perspective API
// and viewer, as covered in the [user guide section on bundling](https://perspective-dev.github.io/guide/how_to/javascript/importing.html).
// This example is written assuming that the bundler is configured
// to treat these files as a "file" and returns a path as the default export.
// Use ./build.js as an example. The type stubs are in ./globals.d.ts

import perspective from "@perspective-dev/client";
import perspective_viewer from "@perspective-dev/viewer";
import "@perspective-dev/viewer-datagrid";
import "@perspective-dev/viewer-charts";

import * as React from "react";
import { createRoot } from "react-dom/client";
import { PerspectiveViewer } from "@perspective-dev/react";

import "@perspective-dev/viewer/dist/css/themes.css";
import "./index.css";

import type * as pspViewer from "@perspective-dev/viewer";

import SUPERSTORE_ARROW from "superstore-arrow/superstore.lz4.arrow";

import SERVER_WASM from "@perspective-dev/server/dist/wasm/perspective-server.wasm";
import CLIENT_WASM from "@perspective-dev/viewer/dist/wasm/perspective-viewer.wasm";

await perspective_viewer.init({
    server: fetch(SERVER_WASM),
    viewer: fetch(CLIENT_WASM),
});

// # Data Source

// Data source creates a static Web Worker instance of Perspective engine, and
// downloads data into a table which each viewer's config refers to by name.

const WORKER = await perspective.worker();

const RESPONSE = await fetch(SUPERSTORE_ARROW);
await WORKER.table(await RESPONSE.arrayBuffer(), { name: "superstore" });

const CONFIG: pspViewer.WorkspaceConfigUpdate = {
    panels: { one: { table: "superstore" } },
};

const GROUPED_CONFIG: pspViewer.WorkspaceConfigUpdate = {
    panels: { one: { table: "superstore", group_by: ["State"] } },
};

/// A config with several panels and a `regular-layout` tree, the same format
/// the element's `saveWorkspace()` returns.
const WORKSPACE_CONFIG: pspViewer.WorkspaceConfigUpdate = {
    layout: {
        type: "split-layout",
        orientation: "horizontal",
        sizes: [0.5, 0.5],
        children: [
            { type: "tab-layout", tabs: ["one"], selected: 0 },
            { type: "tab-layout", tabs: ["two"], selected: 0 },
        ],
    },
    panels: {
        one: { table: "superstore", title: "Superstore", group_by: ["State"] },
        two: {
            table: "superstore",
            title: "By Category",
            group_by: ["Category"],
            plugin: "Y Bar",
        },
    },
};

// # React application

// The React application itself

const App: React.FC = () => {
    const [mounted, setMounted] = React.useState(true);

    const onPanelUpdate = (config: pspViewer.ViewerConfigUpdate) => {
        console.log("Panel Update Event", config);
    };

    const onWorkspaceUpdate = async (
        viewer: pspViewer.HTMLPerspectiveViewerElement,
    ) => {
        console.log("Workspace Update Event", await viewer.saveWorkspace());
    };

    const onClick = (detail: pspViewer.PerspectiveClickEventDetail) => {
        console.log("Click Event,", detail);
    };

    const onSelect = (detail: pspViewer.PerspectiveSelectEventDetail) => {
        console.log("Select Event", detail);
    };

    return (
        <div className="container">
            <div className="toolbar">
                <button onClick={() => setMounted(!mounted)}>
                    Toggle Mount
                </button>
            </div>
            {mounted && (
                <>
                    <PerspectiveViewer client={WORKER} config={CONFIG} />
                    <PerspectiveViewer
                        className="my-perspective-viewer"
                        client={WORKER}
                        config={GROUPED_CONFIG}
                        onClick={onClick}
                        onPanelUpdate={onPanelUpdate}
                        onSelect={onSelect}
                    />
                    <PerspectiveViewer
                        className="my-perspective-workspace"
                        client={WORKER}
                        config={WORKSPACE_CONFIG}
                        onWorkspaceUpdate={onWorkspaceUpdate}
                    />
                </>
            )}
        </div>
    );
};

createRoot(document.getElementById("root")!).render(<App />);
