# `@perspective-dev/react`

[![npm](https://img.shields.io/npm/v/@perspective-dev/react.svg?style=for-the-badge)](https://www.npmjs.com/package/@perspective-dev/react)

React bindings for [Perspective](https://perspective-dev.github.io/), an
interactive analytics and data visualization component for large, real-time
and streaming datasets. This package wraps the
[`<perspective-viewer>`](https://perspective-dev.github.io/viewer/modules/perspective-viewer.html)
Custom Element in an idiomatic, declarative React component,
`<PerspectiveViewer>`, which manages the element's imperative
`load()`/`restore()`/`delete()` lifecycle for you.

## Installation

```bash
npm install @perspective-dev/react
```

`@perspective-dev/client` and `@perspective-dev/viewer` are installed as
dependencies, but you'll also want at least one plugin package for the
visualizations themselves:

```bash
npm install @perspective-dev/viewer-datagrid @perspective-dev/viewer-charts
```

## Setup

Perspective's engine and UI are WebAssembly binaries which must be initialized
once, before the first `<PerspectiveViewer>` renders. Plugins register
themselves via import side effects. See the
[User Guide's bundling section](https://perspective-dev.github.io/guide/how_to/javascript/importing.html)
for bundler configuration details.

```tsx
import perspective from "@perspective-dev/client";
import perspective_viewer from "@perspective-dev/viewer";
import "@perspective-dev/viewer-datagrid";
import "@perspective-dev/viewer-charts";
import "@perspective-dev/viewer/dist/css/themes.css";

import SERVER_WASM from "@perspective-dev/server/dist/wasm/perspective-server.wasm";
import CLIENT_WASM from "@perspective-dev/viewer/dist/wasm/perspective-viewer.wasm";

await perspective_viewer.init({
    server: fetch(SERVER_WASM),
    viewer: fetch(CLIENT_WASM),
});
```

## Usage

Create a `Table` in a `Client` (here a Web Worker), then pass the `Client` — or
a `Promise` of it — to `<PerspectiveViewer>` with a `config` which names the
`Table`:

```tsx
import * as React from "react";
import { PerspectiveViewer } from "@perspective-dev/react";

const WORKER = await perspective.worker();

const RESPONSE = await fetch("superstore.lz4.arrow");
await WORKER.table(await RESPONSE.arrayBuffer(), { name: "superstore" });

const App: React.FC = () => (
    <PerspectiveViewer
        client={WORKER}
        config={{
            panels: {
                sales: {
                    table: "superstore",
                    group_by: ["State"],
                    plugin: "Y Bar",
                },
            },
        }}
    />
);
```

## Props

| Prop                | Type                                                          | Description                                                     |
| :------------------ | :------------------------------------------------------------ | :-------------------------------------------------------------- |
| `client`            | `Client \| Promise<Client>`                                   | Data source. When `undefined`, the viewer `eject()`s.           |
| `config`            | `WorkspaceConfigUpdate`                                       | Panels and layout, applied via `restoreWorkspace()`.            |
| `onPanelUpdate`     | `(config: ViewerConfigUpdate) => void`                        | Called with a panel's config whenever it changes.               |
| `onConfigUpdate`    | `(config: ViewerConfigUpdate) => void`                        | Deprecated alias of `onPanelUpdate`.                            |
| `onWorkspaceUpdate` | `(viewer: HTMLPerspectiveViewerElement) => void`              | Called after any change `saveWorkspace()` reflects.             |
| `onClick`           | `(detail: PerspectiveClickEventDetail) => void`               | Called when the user clicks a datapoint.                        |
| `onSelect`          | `(detail: PerspectiveSelectEventDetail) => void`              | Called when the user selects (or deselects) a datapoint or row. |
| `commandSchema`     | `PerspectiveCommandSchema`                                    | Declares custom commands, applied via `setCommandSchema()`.     |
| `commandScopes`     | `CommandLocation[]`                                           | Where `commandSchema` is evaluated; `["context-menu"]` default. |
| `onCommand`         | `(detail: PerspectiveCommandEventDetail) => void`             | Called when the user picks a custom command.                    |

A subset of standard HTML attributes — `className`, `id`, `style`, `hidden`,
`slot`, `tabIndex` and `title` — is forwarded to the underlying element.

### `client`

The `Client` (e.g. from `perspective.worker()` or a WebSocket connection to a
remote server) whose tables the viewer can display, forwarded to
[`viewer.load()`](https://perspective-dev.github.io/viewer/modules/perspective-viewer.html)
whenever its identity changes. `undefined` ejects the viewer, returning it to an
unloaded state without unmounting it.

### `config`

The viewer's panels, layout and global filters, forwarded to
`viewer.restoreWorkspace()` whenever it (or `client`) changes. Each panel names
its `table`. Configs are compared structurally, so passing a fresh-but-equal
object literal on each render does not re-apply.

### `onWorkspaceUpdate`

Called with the `<perspective-viewer>` element after any change
`viewer.saveWorkspace()` reflects, such as an edit to a panel's config, or a
panel being added, moved or removed. Use it to persist the user's changes:

```tsx
import type { HTMLPerspectiveViewerElement } from "@perspective-dev/viewer";

const saveWorkspace = async (viewer: HTMLPerspectiveViewerElement) => {
    const config = await viewer.saveWorkspace();
    localStorage.setItem("workspace", JSON.stringify(config));
};

const saved = localStorage.getItem("workspace");
const CONFIG = saved ? JSON.parse(saved) : DEFAULT_CONFIG;

const App: React.FC = () => (
    <PerspectiveViewer
        client={WORKER}
        config={CONFIG}
        onWorkspaceUpdate={saveWorkspace}
    />
);
```

## Lifecycle

On unmount, the component calls the element's `delete()` method, freeing the
viewer's WebAssembly resources. Tables and clients are created outside the
component and are yours to manage.

## See also

-   [`react-example`](https://github.com/perspective-dev/perspective/tree/master/examples/react-example)
    — a complete bundler-configured project using this package, including a
    multi-panel workspace config.
-   [Perspective User Guide](https://perspective-dev.github.io/guide/)
-   [`<perspective-viewer>` API documentation](https://perspective-dev.github.io/viewer/modules/perspective-viewer.html)
-   [`@perspective-dev/client` API documentation](https://perspective-dev.github.io/browser/modules/src_ts_perspective.browser.ts.html)
