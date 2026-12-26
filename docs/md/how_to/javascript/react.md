# React Component

We provide a React wrapper to prevent common issues and mistakes associated with
using the perspective-viewer web component in the context of React.

Before trying this example, please take a look at
[how to bootstrap perspective](./importing.md).

## `PerspectiveViewer`

A simple example using the `PerspectiveViewer` component:

```tsx
import * as React from "react";
import { PerspectiveViewer } from "@perspective-dev/react";
import perspective from "@perspective-dev/client";

const worker = await perspective.worker();
const response = await fetch("data.arrow");
await worker.table(await response.arrayBuffer(), { name: "my_table" });

const App: React.FC = () => (
    <PerspectiveViewer
        client={worker}
        config={{
            panels: {
                sales: {
                    table: "my_table",
                    group_by: ["State"],
                    columns: ["Sales"],
                },
            },
        }}
    />
);
```

`client` is forwarded to the element's `load()` method and `config` to
`restoreWorkspace()`, each when it changes.

## Saving the user's changes

`onWorkspaceUpdate` is called with the element after any change its
`saveWorkspace()` method reflects:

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
        client={worker}
        config={CONFIG}
        onWorkspaceUpdate={saveWorkspace}
    />
);
```
