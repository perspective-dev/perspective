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

import perspective from "@perspective-dev/client";

import perspective_viewer from "@perspective-dev/viewer";
import "@perspective-dev/viewer-datagrid";
import "@perspective-dev/viewer-charts";

import "@perspective-dev/viewer/dist/css/themes.css";

import "./index.css";

import SERVER_WASM from "@perspective-dev/server/dist/wasm/perspective-server.wasm";
import CLIENT_WASM from "@perspective-dev/viewer/dist/wasm/perspective-viewer.wasm";
import SUPERSTORE_ARROW from "superstore-arrow/superstore.lz4.arrow";
import { superstore_metadata } from "../shared/metadata.mjs";

await perspective_viewer.init({
    server: fetch(SERVER_WASM),
    viewer: fetch(CLIENT_WASM),
});

const viewer = document.createElement("perspective-viewer");
document.body.append(viewer);

// How many WebSocket clients to open against the server, each of which can
// see the server's `securities` and `superstore_server_*` tables.
const WEBSOCKET_CLIENTS = 2;

// How many local WebWorker clients to create.
const WORKER_CLIENTS = 2;

// How many copies of superstore each WebWorker client hosts.
const WORKER_COPIES = 2;

const url = `${window.location.origin.replace("http", "ws")}/subscribe`;
const range = (n) => Array.from({ length: n }, (_, i) => i);
// Each `Client` is given a name (its heading in the workspace panel) and a
// description; the server's own name and description arrive with each
// WebSocket connection.
const websockets = await Promise.all(
    range(WEBSOCKET_CLIENTS).map((i) =>
        perspective.websocket(url, {
            name: `websocket-${i}`,
            metadata: {
                description: `WebSocket connection **${i}** to the Node.js server.`,
            },
        }),
    ),
);

const workers = await Promise.all(
    range(WORKER_CLIENTS).map((i) =>
        perspective.worker(undefined, {
            name: `worker-${i}`,
            metadata: {
                description: `A Perspective engine in Web Worker **${i}**, private to this page.`,
            },
        }),
    ),
);

// The Arrow buffer is transferred (and detached) by each `table()` call, so
// every copy gets its own clone.
const superstore = await fetch(SUPERSTORE_ARROW).then((x) => x.arrayBuffer());
for (const [w, worker] of workers.entries()) {
    for (const i of range(WORKER_COPIES)) {
        await worker.table(superstore.slice(0), {
            name: `superstore_worker${w}_${i}`,
            metadata: superstore_metadata(`worker-${w}`),
        });
    }
}

// Open a `Table` that is hosted on the server. All instructions
// will be proxied to the server `Table` - no calculations are
// done on the client.
const remote_table = await websockets[0].open_table("securities");

// Load the remote table first, then register every other client so its
// tables appear in the workspace panel.
await viewer.load(remote_table);
for (const client of [...websockets.slice(1), ...workers]) {
    await viewer.load(client);
}

// Exposed for console testing, e.g. `clients.workers[0].terminate()`.
window.clients = { websockets, workers };
