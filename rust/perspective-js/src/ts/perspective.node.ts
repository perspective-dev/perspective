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

export type * from "./public_types.ts";
export type * from "./virtual_server.ts";

import WebSocket, { WebSocketServer as HttpWebSocketServer } from "ws";
import stoppable from "stoppable";
import { promises as fs } from "node:fs";
import {
    openSync,
    readSync,
    writeSync,
    closeSync,
    mkdirSync,
    unlinkSync,
    rmSync,
} from "node:fs";
import os from "node:os";
import http from "node:http";
import path from "node:path";
import { webcrypto } from "node:crypto";
import type * as net from "node:net";
import * as url from "node:url";
import { createRequire } from "node:module";

import * as perspective_client from "../../dist/wasm/perspective-js.js";
import type { ClientInitOptions } from "../../dist/ts-rs/ClientInitOptions.d.ts";
import type { JoinOptions } from "../../dist/ts-rs/JoinOptions.d.ts";
import type { ServerInitOptions } from "../../dist/ts-rs/ServerInitOptions.d.ts";
import type { TableInitOptions } from "../../dist/ts-rs/TableInitOptions.d.ts";
import { load_wasm_stage_0 } from "./wasm/decompress.ts";
import { host_supports_memory64 } from "./wasm/features.ts";
import * as engine from "./wasm/engine.ts";
import { load_validator } from "./wasm/migrate.ts";
import type { MigrateKind, MigrateResult, Validator } from "./wasm/migrate.ts";

export { host_supports_memory64 } from "./wasm/features.ts";
export type {
    InitOptions,
    WasmBinary,
    WasmRegistration,
    WasmSource,
} from "./wasm/registry.ts";
export type {
    MigrateKind,
    MigrateNotice,
    MigrateResult,
    Validator,
} from "./wasm/migrate.ts";
import { compile_perspective } from "./wasm/emscripten_api.ts";
import * as psp_websocket from "./websocket.ts";
import * as api from "./wasm/browser.ts";
import * as virtual_server from "./virtual_server.ts";

export {
    GenericSQLVirtualServerModel,
    VirtualDataSlice,
    VirtualServer,
} from "../../dist/wasm/perspective-js.js";

import {
    GenericSQLVirtualServerModel,
    VirtualDataSlice,
    VirtualServer,
} from "../../dist/wasm/perspective-js.js";

const __dirname = path.dirname(url.fileURLToPath(import.meta.url));

const { resolve } = createRequire(import.meta.url);

if (!globalThis.crypto) {
    globalThis.crypto = webcrypto as Crypto;
}

const uncompressed_client_wasm = await fs
    .readFile(path.join(__dirname, "../../dist/wasm/perspective-js.wasm"))
    .then((buffer) => load_wasm_stage_0(buffer.buffer as ArrayBuffer));

await perspective_client.default({ module_or_path: uncompressed_client_wasm });

let VALIDATOR: Promise<Validator> | undefined;

/**
 * Load the `perspective-migrate` binary and return synchronous `migrate()`
 * and `validate()` over it; the process shares one instance.
 *
 * # Examples
 *
 * ```javascript
 * const validator = await perspective.create_validator();
 * for (const token of tokens) {
 *     validator.validate("viewer", token, { strict: true });
 * }
 * ```
 */
export async function create_validator(): Promise<Validator> {
    VALIDATOR ??= fs
        .readFile(
            path.join(__dirname, "../../dist/wasm/perspective-migrate.wasm"),
        )
        .then((buffer) => load_wasm_stage_0(buffer.buffer as ArrayBuffer))
        .then(load_validator);

    return await VALIDATOR;
}

/**
 * Upgrade a persisted config written by any Perspective release since 2.0.0
 * to the current schema.
 *
 * # Arguments
 *
 * - `kind` - `"view"` for a `ViewConfig`, `"viewer"` for a
 *   `<perspective-viewer>` `save()` token, `"panel"` for one workspace
 *   panel, or `"workspace"` for a `saveWorkspace()` token.
 * - `config` - The config to upgrade.
 * - `from_version` - The release which wrote `config`, used only when it has
 *   no `version` field.
 */
export async function migrate<T = Record<string, unknown>>(
    kind: MigrateKind,
    config: unknown,
    from_version?: string,
): Promise<MigrateResult<T>> {
    return (await create_validator()).migrate<T>(kind, config, from_version);
}

/**
 * Check that a config is valid for this release without migrating it,
 * rejecting with the offending JSON pointer and reason otherwise.
 *
 * # Arguments
 *
 * - `kind` - `"view"`, `"viewer"`, `"panel"` or `"workspace"`.
 * - `config` - The config to check.
 * - `options.strict` - Require the complete `save()` form rather than the
 *   field-wise `restore()` update form.
 */
export async function validate(
    kind: MigrateKind,
    config: unknown,
    options?: { strict?: boolean },
): Promise<void> {
    (await create_validator()).validate(kind, config, options);
}

function make_node_disk_bridge({
    heap,
    toAddr,
    readCString,
}: {
    heap: () => Uint8Array;
    toAddr: (p: number | bigint) => number;
    readCString: (p: number | bigint) => string;
}) {
    const root = path.join(os.tmpdir(), `perspective-${process.pid}`);
    const resolve_path = (name: string) => {
        const p = path.join(root, name);
        if (!p.startsWith(root)) {
            throw new Error(`refusing disk path outside root: ${name}`);
        }
        return p;
    };

    let cleaned = false;
    const cleanup = () => {
        if (cleaned) return;
        cleaned = true;
        try {
            rmSync(root, { recursive: true, force: true });
        } catch (e) {
            /* best effort */
        }
    };
    process.on("exit", cleanup);
    process.on("SIGINT", () => {
        cleanup();
        process.exit(130);
    });

    return {
        // node:fs is synchronous — nothing to pre-open between safepoint phases.
        async ensureOpen(_name: string) {},
        store(
            namePtr: number | bigint,
            dataPtr: number | bigint,
            len: number,
        ): number {
            try {
                const p = resolve_path(readCString(namePtr));
                mkdirSync(path.dirname(p), { recursive: true });
                const fd = openSync(p, "w");
                try {
                    if (len > 0) {
                        const addr = toAddr(dataPtr);
                        const view = heap().subarray(addr, addr + len);
                        let off = 0;
                        while (off < len) {
                            off += writeSync(fd, view, off, len - off, off);
                        }
                    }
                } finally {
                    closeSync(fd);
                }
                return len;
            } catch (e) {
                console.error("node disk store failed", e);
                return -1;
            }
        },
        load(
            namePtr: number | bigint,
            dataPtr: number | bigint,
            len: number,
        ): number {
            try {
                if (len <= 0) return 0;
                let fd: number;
                try {
                    fd = openSync(resolve_path(readCString(namePtr)), "r");
                } catch (e) {
                    return 0; // never-flushed file reads as zeros
                }
                try {
                    const addr = toAddr(dataPtr);
                    const view = heap().subarray(addr, addr + len);
                    let off = 0;
                    let n: number;
                    while (
                        off < len &&
                        (n = readSync(fd, view, off, len - off, off)) > 0
                    ) {
                        off += n;
                    }
                    return off;
                } finally {
                    closeSync(fd);
                }
            } catch (e) {
                return 0;
            }
        },
        remove(namePtr: number | bigint) {
            try {
                unlinkSync(resolve_path(readCString(namePtr)));
            } catch (e) {
                /* already gone */
            }
        },
    };
}

async function compile_server_module(wasm_path: string) {
    const buffer = await fs.readFile(wasm_path);
    const bytes = await load_wasm_stage_0(buffer.buffer as ArrayBuffer);
    return await compile_perspective(bytes.buffer as ArrayBuffer, {
        make_disk_bridge: make_node_disk_bridge,
        env: process.env,
    });
}

async function load_server_module() {
    if (host_supports_memory64()) {
        let wasm_path;
        try {
            wasm_path = resolve(
                "@perspective-dev/server/dist/wasm/perspective-server.memory64.wasm",
            );
        } catch (e) {
            wasm_path = undefined;
        }

        if (wasm_path !== undefined) {
            try {
                return await compile_server_module(wasm_path);
            } catch (e) {
                console.warn(
                    "Memory64 perspective server wasm failed to load, falling back to wasm32",
                    e,
                );
            }
        }
    }

    return await compile_server_module(
        resolve("@perspective-dev/server/dist/wasm/perspective-server.wasm"),
    );
}

const SYNC_MODULE = await load_server_module();

let SYNC_CLIENT: perspective_client.Client;

const DEFAULT_SERVER_NAME = `Perspective Node.js (${engine.wasm_arch(SYNC_MODULE)})`;

const SYNC_SERVER = new engine.PerspectiveServer(SYNC_MODULE, {
    name: DEFAULT_SERVER_NAME,
});

// const SYNC_SERVER = new engine.PerspectiveServer(SYNC_MODULE, {
//     on_poll_request: () => SYNC_POLL_HANDLE.on_poll_request(),
// });

// const SYNC_POLL_HANDLE: engine.PerspectivePollThread =
//     new engine.PerspectivePollThread(SYNC_SERVER);

const SYNC_SESSION = SYNC_SERVER.make_session(
    async (resp) => await SYNC_CLIENT.handle_response(resp),
);

SYNC_CLIENT = new perspective_client.Client(async (req: Uint8Array) => {
    await SYNC_SESSION.handle_request(req);
});

export class PerspectiveServer extends engine.PerspectiveServer {
    constructor(options?: engine.PerspectiveServerOptions) {
        super(SYNC_MODULE, { name: DEFAULT_SERVER_NAME, ...options });
    }
}

export const make_session = async (
    send_response: (buffer: Uint8Array) => Promise<void>,
) => SYNC_SERVER.make_session(send_response);

/**
 * Create a `Client` which sends requests through `send_request`; feed its
 * responses to `client.handle_response()`.
 *
 * `buffer` is a view into wasm memory that is only valid until `send_request`
 * returns, not until its `Promise` resolves, so copy it (e.g. `buffer.slice()`)
 * before the first `await`.
 */
export function make_client(
    send_request: (buffer: Uint8Array) => Promise<void>,
    close?: Function,
    options?: ClientInitOptions,
) {
    return new perspective_client.Client(send_request, close, options);
}

const CONTENT_TYPES: Record<string, string> = {
    ".js": "text/javascript",
    ".mjs": "text/javascript",
    ".css": "text/css; charset=utf-8",
    ".json": "application/json",
    ".arrow": "arraybuffer",
    ".feather": "arraybuffer",
    ".wasm": "application/wasm",
    ".svg": "image/svg+xml",
};

/**
 * Host a Perspective server that hosts data, code files, etc.
 * Strip version numbers from the URL so we can handle CDN-like requests
 * of the form @[^~]major.minor.patch when testing local versions of
 * Perspective against Voila.
 */
export async function cwd_static_file_handler(
    request: http.IncomingMessage,
    response: http.ServerResponse<http.IncomingMessage>,
    assets = ["./"],
    { debug = false } = {},
) {
    let url =
        request.url
            ?.split(/[\?\#]/)[0]
            .replace(/@[\^~]?\d+.[\d\*]*.[\d\*]*/, "") || "/";

    if (url === "/") {
        url = "/index.html";
    }

    let extname = path.extname(url);
    let contentType = CONTENT_TYPES[extname] || "text/html";
    try {
        for (const root of assets) {
            let filePath = root + url;
            try {
                let content = await fs.readFile(filePath);
                if (typeof content !== "undefined") {
                    if (debug) {
                        console.log(`200 ${url}`);
                    }

                    response.writeHead(200, {
                        "Content-Type": contentType,
                        "Access-Control-Allow-Origin": "*",
                    });

                    if (extname === ".arrow" || extname === ".feather") {
                        response.end(content, "utf8");
                    } else {
                        response.end(content, "utf8");
                    }

                    return;
                }
            } catch (e) {}
        }

        if (debug) {
            console.error(`404 ${url}`);
        }

        response.writeHead(404);
        response.end("", "utf-8");
    } catch (error) {
        if (debug) {
            console.error(`500 ${url} ${error}`);
        }

        response.writeHead(500);
        response.end("", "utf-8");
    }
}

function buffer_to_arraybuffer(
    buffer: string | Buffer | ArrayBuffer | Buffer[] | Uint8Array,
): Uint8Array {
    if (typeof buffer === "string") {
        throw new Error("Unknown websocket message: " + buffer);
    } else if (buffer instanceof ArrayBuffer) {
        return new Uint8Array(buffer);
    } else if (buffer instanceof Array) {
        throw new Error("Unknown websocket message: " + buffer);
    } else {
        return new Uint8Array(
            buffer.buffer.slice(
                buffer.byteOffset,
                buffer.byteOffset + buffer.length,
            ),
        );
    }
}

/**
 * A simple Node `http`-based WebSocket adapter that exposes a
 * `PerspectiveServer` over the wire.
 *
 * @remarks
 *
 * **Security.** `WebSocketServer` is a reference integration with no
 * authentication, authorization, origin enforcement, or rate limiting, and
 * is not safe to expose to untrusted networks — see
 * [`SECURITY.md`](https://github.com/perspective-dev/perspective/blob/master/SECURITY.md)
 * for the full threat model.
 */
export class WebSocketServer {
    _server: http.Server | any; // stoppable has no type ...
    private _wss: HttpWebSocketServer;
    constructor({ port = 8080, assets = ["./"], server = undefined } = {}) {
        const perspective_server =
            typeof server === "undefined" ? SYNC_SERVER : server;

        port = typeof port === "undefined" ? 8080 : port;
        this._server = stoppable(
            http.createServer((x, y) => cwd_static_file_handler(x, y, assets)),
        );

        this._wss = new HttpWebSocketServer({
            noServer: true,
            perMessageDeflate: true,
        });

        this._wss.on("connection", (ws) => {
            console.log("... Connecting websocket");
            const session = perspective_server.make_session(
                async (proto: Uint8Array) => {
                    ws.send(buffer_to_arraybuffer(proto));
                },
            );

            ws.on("message", (proto) => {
                session.handle_request(buffer_to_arraybuffer(proto));
            });

            ws.on("close", () => {
                session.close();
            });
        });

        this._server.on(
            "upgrade",
            (
                request: http.IncomingMessage,
                socket: net.Socket,
                head: Buffer,
            ) => {
                console.log("200 Websocket upgrade");
                this._wss.handleUpgrade(
                    request,
                    socket as net.Socket,
                    head,
                    (sock) => this._wss.emit("connection", sock, request),
                );
            },
        );

        this._server.listen(port, () => {
            console.log(`Listening on ${this._server.address().port}`);
        });
    }

    async close() {
        await new Promise((x) => this._server.stop(x));
    }
}

export function get_hosted_table_names() {
    return SYNC_CLIENT.get_hosted_table_names();
}

export function get_hosted_table_metadata() {
    return SYNC_CLIENT.get_hosted_table_metadata();
}

export function on_hosted_tables_update(
    cb: () => void,
    options?: { metadata?: boolean },
) {
    return SYNC_CLIENT.on_hosted_tables_update(cb, options);
}

export function remove_hosted_tables_update(id: number) {
    return SYNC_CLIENT.remove_hosted_tables_update(id);
}

export function system_info() {
    return SYNC_CLIENT.system_info();
}

export function on_error(callback: Function) {
    return SYNC_CLIENT.on_error(callback);
}

/**
 * Create a read-only table from a JOIN of two source tables.
 * @param left - The left source table (a Table instance or a table name string).
 * @param right - The right source table (a Table instance or a table name string).
 * @param on
 * @param options - Optional join configuration: { join_type?: "inner"|"left"|"outer", name?: string }
 * @returns
 */
export function join(
    left: perspective_client.Table | string,
    right: perspective_client.Table | string,
    on: string,
    options?: JoinOptions,
) {
    return SYNC_CLIENT.join(left as any, right as any, on, options);
}

/**
 * Create a table from the global Perspective instance.
 * @param init_data
 * @param options
 * @returns
 */
export function table(
    init_data:
        string | ArrayBuffer | Record<string, any> | Record<string, unknown>[],
    options?: TableInitOptions,
) {
    return SYNC_CLIENT.table(init_data, options);
}

/**
 * Create a new client connected via WebSocket to a server implemnting the
 * Perspective Protocol.
 * @param module
 * @param url
 * @returns
 */
export async function websocket(
    url: string,
    options?: ClientInitOptions,
): Promise<perspective_client.Client> {
    return await psp_websocket.websocket(
        WebSocket as unknown as typeof window.WebSocket,
        perspective_client.Client,
        url,
        undefined,
        options,
    );
}

export async function worker(
    worker: Promise<MessagePort>,
    options?: ClientInitOptions,
) {
    const port = await worker;
    const client = new perspective_client.Client(
        async (proto: Uint8Array) => {
            const f = proto.slice().buffer;
            port.postMessage(f, { transfer: [f] });
        },
        async () => {
            console.debug("Closing WebWorker");
            port.close();
            await client.handle_error("Worker terminated");
        },
        options,
    );

    const { promise, resolve, reject } = Promise.withResolvers();
    port.onmessage = function listener(resp) {
        port.onmessage = null;
        resolve(null);
    };

    port.onmessageerror = function (...args) {
        port.onmessage = null;
        console.error(...args);
        reject(args);
    };

    port.postMessage({ cmd: "init", args: [] });
    await promise;
    port.addEventListener("message", (json: MessageEvent<Uint8Array>) => {
        client.handle_response(json.data);
    });

    console.log(client);
    return client;
}

export function createMessageHandler(
    handler: virtual_server.VirtualServerHandler,
    options?: ServerInitOptions,
) {
    return virtual_server.createMessageHandler(
        perspective_client,
        handler,
        options,
    );
}

/**
 * The initialized WASM module. Use this when you need to pass the module
 * to components that require it, such as `DuckDBHandler`.
 */
export { perspective_client as wasmModule };

export default {
    table,
    join,
    websocket,
    worker,
    create_validator,
    migrate,
    validate,
    host_supports_memory64,
    get_hosted_table_names,
    get_hosted_table_metadata,
    on_hosted_tables_update,
    remove_hosted_tables_update,
    on_error,
    system_info,
    WebSocketServer,
    GenericSQLVirtualServerModel,
    VirtualDataSlice,
    VirtualServer,
};
