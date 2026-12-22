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
import "@perspective-dev/viewer";

import server_wasm from "@perspective-dev/server/dist/wasm/perspective-server.wasm";
import client_wasm from "@perspective-dev/viewer/dist/wasm/perspective-viewer.wasm";

import "@perspective-dev/viewer-datagrid";
import "@perspective-dev/viewer-charts";

const ready = perspective.init({ viewer: client_wasm, server: server_wasm });

export { ready };

export async function worker() {
    await ready;
    return await perspective.worker();
}

const EVENTS = [
    "perspective-click",
    "perspective-select",
    "perspective-global-filter",
];

/** The widgets on this page by id, shared by every copy of this module. */
const WIDGETS = (globalThis[Symbol.for("@perspective-dev/anywidget")] ??=
    new Map());

/**
 * The newest model of a widget and the views listening to it, as VS Code can
 * replace the model of a view which is already rendered.
 */
function shared_widget(model) {
    const id = model.get("widget_id");
    let widget = WIDGETS.get(id)?.deref();
    if (!widget) {
        widget = { model, listeners: new Set() };
        WIDGETS.set(id, new WeakRef(widget));
    }

    return widget;
}

function initialize({ model }) {
    const widget = shared_widget(model);
    widget.model = model;
    const forward =
        (name) =>
        (...args) =>
            widget.listeners.forEach((listener) => listener[name](...args));

    model.on("msg:custom", forward("on_message"));
    model.on("change:clients", forward("on_clients"));
    model.on("change:config_defaults", forward("on_defaults"));
}

function in_vscode() {
    return document.body.hasAttribute("data-vscode-theme-id");
}

const RECEIPT_TIMEOUT = 250;

/**
 * The messages this page has yet to send to a VS Code kernel, one batch at a
 * time, each once the kernel has received the last.
 *
 * This works around a bug in VS Code's Jupyter extension (seen in 2025.9.1),
 * whose `postToSocket` does not await `send()` on its ZeroMQ socket. A message
 * sent during another's write fails with "Socket is busy writing; only one send
 * operation may be in progress at any time", which the extension logs before
 * dropping the message. A `Client` request lost this way never settles, which
 * e.g. stops a datagrid from ever drawing again, as each scroll makes two
 * requests at once.
 *
 * The socket is shared by every widget of a notebook, so this is shared by
 * every copy of this module. A batch whose receipt is late, as when the kernel
 * is busy, stops blocking the next after `RECEIPT_TIMEOUT` milliseconds, by when
 * its write is long over.
 */
const OUTBOX = (globalThis[Symbol.for("@perspective-dev/anywidget/outbox")] ??=
    { queue: [], sending: undefined, timer: undefined });

/** Send every message queued by the view which has waited longest. */
function send_batch() {
    const [first] = OUTBOX.queue;
    if (!first || OUTBOX.sending !== undefined) {
        return;
    }

    const batch = OUTBOX.queue.filter((x) => x.view === first.view);
    OUTBOX.queue = OUTBOX.queue.filter((x) => x.view !== first.view);
    const id = crypto.randomUUID();
    OUTBOX.sending = id;
    OUTBOX.timer = setTimeout(() => receive_batch(id), RECEIPT_TIMEOUT);
    const messages = batch.map(({ message, buffers }) => ({
        ...message,
        buffers: buffers.length,
    }));

    try {
        first.model.send(
            { view: first.view, type: "batch", id, messages },
            undefined,
            batch.flatMap(({ buffers }) => buffers),
        );
    } catch (error) {
        console.error(error);
        receive_batch(id);
    }
}

/** Send the next batch, now that the kernel has received the batch `id`. */
function receive_batch(id) {
    if (OUTBOX.sending === id) {
        clearTimeout(OUTBOX.timer);
        OUTBOX.sending = undefined;
        send_batch();
    }
}

/**
 * The path from one view to the kernel: the widget's comm, or a
 * `BroadcastChannel` where the kernel runs in this browser.
 */
function open_channel(model, view) {
    const name = model.get("channel");
    const channel = name ? new BroadcastChannel(name) : undefined;
    let closed = false;
    return {
        post(message, buffers = []) {
            const content = { view, ...message };
            if (closed) {
                return;
            } else if (channel) {
                channel.postMessage({
                    content: JSON.stringify(content),
                    buffers,
                });
            } else if (in_vscode()) {
                OUTBOX.queue.push({ model, view, message, buffers });
                send_batch();
            } else {
                model.send(content, undefined, buffers);
            }
        },
        close() {
            closed = true;
            channel?.close();
        },
    };
}

/** Run async tasks one at a time, in the order they were added. */
function serial_queue() {
    let tail = Promise.resolve();
    return (task) => {
        tail = tail.then(task, task);
        return tail;
    };
}

/** An `ArrayBuffer` of a binary call result, or `undefined` for any other. */
async function as_buffer(value) {
    if (value instanceof Blob) {
        return await value.arrayBuffer();
    } else if (value instanceof ArrayBuffer) {
        return value;
    } else if (ArrayBuffer.isView(value)) {
        return new Uint8Array(value).buffer;
    }
}

function error_message(error) {
    return error instanceof Error ? error.message : String(error);
}

/**
 * The browser side of the `Client`s a `PerspectiveViewer` has loaded, each a
 * connection to one in the kernel or a worker replicating some of its `Table`s.
 */
class LoadedClients {
    constructor(viewer, channel) {
        this.viewer = viewer;
        this.channel = channel;
        this.clients = new Map();
    }

    handle_response(name, buffer) {
        this.clients.get(name)?.remote.handle_response(buffer);
    }

    async connect(name) {
        const remote = await perspective.make_client(
            async (request) => {
                const { buffer } = request.slice();
                this.channel.post({ type: "data", client: name }, [buffer]);
            },
            () => this.channel.post({ type: "hangup", client: name }),
            { name },
        );

        return { remote, replicas: new Set(), loaded: false };
    }

    async mirror(name, entry, tables) {
        entry.worker ??= await perspective.worker(undefined, { name });
        for (const table of tables) {
            if (!entry.replicas.has(table)) {
                const source = await entry.remote.open_table(table);
                const view = await source.view();
                await entry.worker.table(view, { name: table });
                entry.replicas.add(table);
            }
        }
    }

    /** Load a kernel `Client`, or add to its replicas when already loaded. */
    async load({ name, mirror }) {
        if (!this.clients.has(name)) {
            this.clients.set(name, await this.connect(name));
        }

        const entry = this.clients.get(name);
        if (mirror) {
            await this.mirror(name, entry, mirror);
        }

        if (!entry.loaded) {
            await this.viewer.load(entry.worker ?? entry.remote);
            entry.loaded = true;
        }
    }

    async load_table(name, table) {
        const { worker, remote } = this.clients.get(name);
        await this.viewer.load(await (worker ?? remote).open_table(table));
    }

    /** Eject a client, and load the others again as the viewer may drop them. */
    async eject(name) {
        const entry = this.clients.get(name);
        if (entry) {
            await this.viewer.eject({ client: name });
            this.clients.delete(name);
            disconnect(entry);
            for (const other of this.clients.values()) {
                await this.viewer.load(other.worker ?? other.remote);
            }
        }
    }

    close() {
        for (const entry of this.clients.values()) {
            disconnect(entry);
        }

        this.clients.clear();
    }
}

function disconnect({ worker, remote }) {
    worker?.terminate();
    remote.terminate();
}

/** The outcome of each config default applied to the page, by its id. */
const applied = new Map();

function apply_default({ id, method, args }) {
    if (!applied.has(id)) {
        try {
            customElements.get("perspective-viewer")[method](...args);
            applied.set(id, undefined);
        } catch (error) {
            applied.set(id, error);
        }
    }

    if (applied.get(id) !== undefined) {
        throw applied.get(id);
    }
}

function plugin_configs(viewer) {
    return viewer
        .getAllPlugins()
        .map((plugin) =>
            JSON.parse(JSON.stringify(plugin.get_static_config())),
        );
}

/** The JSON of a value, with the keys of every object in order. */
function canonical_json(value) {
    return JSON.stringify(value, (_, x) =>
        x !== null && typeof x === "object" && !Array.isArray(x)
            ? Object.fromEntries(
                  Object.entries(x).sort(([a], [b]) => (a < b ? -1 : 1)),
              )
            : x,
    );
}

function is_same(left, right) {
    return canonical_json(left) === canonical_json(right);
}

/** The fields of `after` which differ from `before`, `null` where removed. */
function changed_fields(before, after) {
    const keys = new Set([...Object.keys(before), ...Object.keys(after)]);
    const changed = [...keys].filter((x) => !is_same(before[x], after[x]));
    return Object.fromEntries(changed.map((x) => [x, after[x] ?? null]));
}

/** Update a viewer to a workspace, keeping its panels when it has the same. */
async function update_workspace(viewer, before, after) {
    const ids = Object.keys(before.panels ?? {});
    if (!is_same(ids.sort(), Object.keys(after.panels ?? {}).sort())) {
        return await viewer.restoreWorkspace(after);
    }

    for (const panel of ids) {
        const update = changed_fields(
            before.panels[panel],
            after.panels[panel],
        );
        if (Object.keys(update).length > 0) {
            await viewer.restore(update, { panel });
        }
    }

    const update = changed_fields(before, after);
    delete update.panels;
    delete update.version;
    if (Object.keys(update).length > 0) {
        await viewer.restoreWorkspace(update);
    }
}

/** Whether a wheel event scrolls an element of `viewer` rather than the page. */
function scrolls_viewer(event, viewer) {
    const path = event.composedPath();
    return path.slice(0, path.indexOf(viewer) + 1).some((x) => {
        if (!(x instanceof Element)) {
            return false;
        }

        const remaining =
            event.deltaY < 0
                ? x.scrollTop
                : x.scrollHeight - x.clientHeight - x.scrollTop;

        return (
            remaining >= 1 &&
            ["auto", "scroll"].includes(getComputedStyle(x).overflowY)
        );
    });
}

/**
 * Hide a wheel event which scrolls `viewer` from VS Code, which otherwise also
 * scrolls the notebook as it cannot see scrollable elements in a shadow root.
 */
function contain_wheel(viewer) {
    if (in_vscode()) {
        viewer.addEventListener(
            "wheel",
            (event) => {
                if (event.deltaY !== 0 && scrolls_viewer(event, viewer)) {
                    event.stopPropagation();
                }
            },
            { passive: true },
        );
    }
}

async function render({ model, el }) {
    const view = crypto.randomUUID();
    const channel = open_channel(model, view);
    const widget = shared_widget(model);
    const called = new Set();
    const enqueue = serial_queue();
    let viewer, clients;
    const snapshot = serial_queue();
    let closed = false;
    let environment = { themes: [], plugins: [] };
    let initial = widget.model.get("workspace");
    let current, unconfirmed;
    let applying = false;

    const apply_defaults = () => {
        for (const entry of widget.model.get("config_defaults")) {
            try {
                apply_default(entry);
            } catch (error) {
                console.error(error);
            }
        }
    };

    const post_environment = async () => {
        const themes = await viewer.getThemes();
        const plugins = plugin_configs(viewer);
        const next = {
            themes,
            plugins: plugins.length > 0 ? plugins : environment.plugins,
        };

        if (JSON.stringify(next) !== JSON.stringify(environment)) {
            environment = next;
            channel.post({ type: "environment", value: environment });
        }
    };

    const restore_initial = async () => {
        if (initial && clients.clients.size > 0) {
            const workspace = initial;
            initial = undefined;
            current = workspace;
            if (Object.keys(workspace).length > 0) {
                await viewer.restoreWorkspace(workspace, {
                    wait_for_table: true,
                });
            }
        }
    };

    const load_clients = async () => {
        for (const client of widget.model.get("clients")) {
            await clients.load(client);
        }
    };

    const send_workspace = (value) => {
        current = value;
        unconfirmed = crypto.randomUUID();
        channel.post({ type: "workspace", id: unconfirmed, value });
    };

    const post_workspace = () =>
        snapshot(async () => {
            try {
                if (Object.keys(initial ?? {}).length > 0) {
                    return await post_environment();
                }

                await viewer.flush();
                const value = await viewer.saveWorkspace();
                if (!is_same(value, current)) {
                    send_workspace(value);
                }

                await post_environment();
            } catch (error) {
                console.error(error);
            }
        });

    /** Apply the workspace of another view of this widget to this one. */
    const apply_workspace = async (value) => {
        if (closed || unconfirmed !== undefined) {
            return;
        } else if (!clients?.clients.size) {
            initial = value;
            return;
        }

        applying = true;
        try {
            const before = await viewer.saveWorkspace();
            if (!is_same(before, current)) {
                send_workspace(before);
            } else if (!is_same(before, value)) {
                await update_workspace(viewer, before, value);
                await viewer.flush();
                current = await viewer.saveWorkspace();
            }
        } catch (error) {
            console.error(error);
        } finally {
            applying = false;
        }
    };

    const dispatch = async ({ target, method, args }) => {
        if (target === "clients") {
            if (method === "eject") {
                return await clients.eject(...args);
            }

            const [client, table] = args;
            await clients.load(client);
            await restore_initial();
            if (table !== undefined) {
                await clients.load_table(client.name, table);
            }

            return;
        } else if (target === "defaults") {
            return apply_default(...args);
        } else if (target === "class") {
            return customElements.get("perspective-viewer")[method](...args);
        }

        if (method === "restoreWorkspace") {
            initial = undefined;
        }

        return viewer[method](...args);
    };

    const reply = async (id, result) => {
        const message = { type: "reply", id };
        const buffers = [];
        try {
            const value = await result;
            const buffer = await as_buffer(value);
            if (buffer) {
                message.binary = true;
                buffers.push(buffer);
            } else {
                message.value = value ?? null;
            }
        } catch (error) {
            message.error = error_message(error);
        }

        await viewer.flush().catch((error) => console.debug(error));
        await post_workspace();
        channel.post(message, buffers);
    };

    const call = async (message) => {
        const result = dispatch(message);
        const replied = reply(message.id, result);
        if (message.method !== "agentPrompt") {
            await replied;
        }
    };

    const on_message = (message, buffers) => {
        if (closed || (message.view && message.view !== view)) {
            return;
        } else if (message.type === "received") {
            receive_batch(message.id);
        } else if (message.type === "data") {
            const [{ buffer, byteOffset, byteLength }] = buffers;
            clients?.handle_response(
                message.client,
                new Uint8Array(buffer, byteOffset, byteLength),
            );
        } else if (message.type === "confirm") {
            unconfirmed = message.id === unconfirmed ? undefined : unconfirmed;
        } else if (message.type === "workspace") {
            enqueue(() => snapshot(() => apply_workspace(message.value)));
        } else if (message.type === "call" && !called.has(message.id)) {
            called.add(message.id);
            enqueue(() => (closed ? undefined : call(message)));
        }
    };

    const on_defaults = () => enqueue(apply_defaults);
    const on_clients = () =>
        enqueue(async () => {
            if (!closed && clients) {
                await load_clients();
                await restore_initial();
            }
        }).catch((error) => console.error(error));

    const listener = { on_message, on_clients, on_defaults };
    const close = () => {
        if (!closed) {
            closed = true;
            try {
                channel.post({ type: "closed" });
            } catch (error) {
                console.warn(error);
            }

            channel.close();
        }
    };

    widget.listeners.add(listener);
    window.addEventListener("pagehide", close);
    channel.post({ type: "connect" });

    const started = enqueue(async () => {
        await ready;
        if (closed) {
            return;
        }

        el.classList.add("PSPContainer");
        viewer = document.createElement("perspective-viewer");
        viewer.classList.add("PSPViewer");
        viewer.addEventListener("contextmenu", (event) =>
            event.stopPropagation(),
        );

        contain_wheel(viewer);
        el.appendChild(viewer);
        clients = new LoadedClients(viewer, channel);
        apply_defaults();
        await load_clients();
        if (!closed) {
            initial = widget.model.get("workspace");
            await restore_initial();
        }
    });

    started
        .catch((error) => console.error(error))
        .then(() => {
            if (closed || !viewer) {
                return;
            }

            for (const name of EVENTS) {
                viewer.addEventListener(name, ({ detail }) => {
                    channel.post({
                        type: "event",
                        event: name,
                        detail: JSON.parse(JSON.stringify(detail ?? null)),
                    });
                });
            }

            viewer.addEventListener("perspective-workspace-update", (event) => {
                const synced = applying;
                post_workspace().then(() => {
                    if (!synced) {
                        channel.post({
                            type: "event",
                            event: event.type,
                            detail: null,
                        });
                    }
                });
            });

            post_workspace();
        });

    return () => {
        window.removeEventListener("pagehide", close);
        widget.listeners.delete(listener);
        close();
        viewer?.delete().catch((error) => console.debug(error));
        clients?.close();
        viewer?.remove();
    };
}

export default { initialize, render };
