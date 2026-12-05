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

import type { MainModule } from "@perspective-dev/server/dist/wasm/perspective-server.js";
import type { EmscriptenServer, PspPtr } from "./emscripten_api.ts";

export type ApiResponse = {
    client_id: number;
    data: Uint8Array;
};

declare const __PSP_VERSION__: string;

export interface PerspectiveServerOptions {
    on_poll_request?: (x: PerspectiveServer) => Promise<void>;

    /** This server's display name, reported to every connecting `Client`. */
    name?: string;

    /** This server's markdown `description`, reported likewise. */
    metadata?: { description?: string };
}

/**
 * The handshake fields of a `GetFeaturesResp` (`version` = 16,
 * `server_name` = 17, `server_metadata` = 18), protobuf-encoded.
 */
function encode_identity(options?: PerspectiveServerOptions): Uint8Array {
    const utf8 = new TextEncoder();
    const field = (tag: number, data: Uint8Array): number[] => {
        const out: number[] = [];
        const varint = (n: number) => {
            while (n > 0x7f) {
                out.push((n & 0x7f) | 0x80);
                n >>>= 7;
            }

            out.push(n);
        };

        varint((tag << 3) | 2);
        varint(data.length);
        out.push(...data);
        return out;
    };

    const bytes = field(16, utf8.encode(__PSP_VERSION__));
    if (options?.name) {
        bytes.push(...field(17, utf8.encode(options.name)));
    }

    if (options?.metadata?.description) {
        const description = field(1, utf8.encode(options.metadata.description));
        bytes.push(...field(18, new Uint8Array(description)));
    }

    return new Uint8Array(bytes);
}

/**
 * A server-wide FIFO async mutex.
 */
class AsyncLock {
    private tail: Promise<unknown> = Promise.resolve();
    run<T>(fn: () => Promise<T> | T): Promise<T> {
        const result = this.tail.then(fn, fn);
        this.tail = result.then(
            () => undefined,
            () => undefined,
        );

        return result;
    }
}

async function residency_safepoint(
    mod: MainModule,
    lock: AsyncLock,
    server: EmscriptenServer,
) {
    const safepoint = (mod as any).psp_residency_safepoint;
    if (safepoint) {
        await lock.run(() => safepoint(server));
    }
}

export class PerspectivePollThread {
    private poll_handle?: Promise<void>;
    private server: PerspectiveServer;
    constructor(server: PerspectiveServer) {
        this.server = server;
    }

    private set_poll_handle() {
        this.poll_handle = new Promise((resolve, reject) =>
            setTimeout(() =>
                this.server
                    .poll()
                    .then(resolve)
                    .catch(reject)
                    .finally(() => {
                        this.poll_handle = undefined;
                    }),
            ),
        );

        return this.poll_handle;
    }

    async on_poll_request() {
        if (!this.poll_handle) {
            await this.set_poll_handle();
        } else {
            await this.poll_handle.then(() => {
                if (!this.poll_handle) {
                    return this.set_poll_handle();
                }
            });
        }
    }
}

/** `"wasm64"` or `"wasm32"`, whichever build of the engine `module` is. */
export function wasm_arch(module: MainModule): string {
    return module._psp_is_memory64() ? "wasm64" : "wasm32";
}

export class PerspectiveServer {
    clients: Map<number, (buffer: Uint8Array) => Promise<void>>;
    server: EmscriptenServer;
    module: MainModule;
    on_poll_request?: (x: PerspectiveServer) => Promise<void>;
    lock: AsyncLock;

    constructor(module: MainModule, options?: PerspectiveServerOptions) {
        this.clients = new Map();
        this.module = module;
        this.on_poll_request = options?.on_poll_request;
        this.lock = new AsyncLock();
        const identity = encode_identity(options);
        const is_64 = module._psp_is_memory64();
        const len = is_64
            ? (BigInt(identity.byteLength) as any as number)
            : (identity.byteLength as any);

        const ptr = module._psp_alloc(len);
        module.HEAPU8.set(identity, is_64 ? Number(ptr) : Number(ptr) >>> 0);
        this.server = module._psp_new_server(
            !!options?.on_poll_request ? 1 : 0,
            ptr as any,
            len,
        ) as EmscriptenServer;

        module._psp_free(ptr);
    }

    /**
     * Helper function to create server emitter/receiver pairs
     */
    make_session(
        callback: (buffer: Uint8Array) => Promise<void>,
    ): PerspectiveSession {
        const client_id = this.module._psp_new_session(this.server as any);
        this.clients.set(client_id, callback);
        return new PerspectiveSession(
            this.module,
            this.server,
            client_id,
            this.clients,
            this.lock,
            this.on_poll_request && (() => this.on_poll_request!(this)),
        );
    }

    async poll() {
        const polled = await this.lock.run(() =>
            this.module._psp_poll(this.server as any),
        );

        await decode_api_responses(
            this.module,
            polled,
            async (msg: ApiResponse) => {
                if (msg.client_id === 0) {
                    for (const client of this.clients.values()) {
                        await client(msg.data);
                    }
                } else {
                    await this.clients.get(msg.client_id)!(msg.data);
                }
            },
        );

        await residency_safepoint(this.module, this.lock, this.server);
    }

    delete() {
        this.module._psp_delete_server(this.server as any);
    }
}

export class PerspectiveSession {
    constructor(
        private mod: MainModule,
        private server: EmscriptenServer,
        private client_id: number,
        private client_map: Map<number, (buffer: Uint8Array) => Promise<void>>,
        private lock: AsyncLock,
        private on_poll_request?: () => Promise<void>,
    ) {}

    async handle_request(view: Uint8Array) {
        const ptr = await convert_typed_array_to_pointer(
            this.mod,
            view,
            async (viewPtr) => {
                const len = this.mod._psp_is_memory64()
                    ? (BigInt(view.byteLength) as any as number)
                    : (view.byteLength as any);

                return this.lock.run(() =>
                    this.mod._psp_handle_request(
                        this.server as any,
                        this.client_id,
                        viewPtr as any,
                        len,
                    ),
                );
            },
        );

        await decode_api_responses(this.mod, ptr, async (msg: ApiResponse) => {
            await this.client_map.get(msg.client_id)!(msg.data);
        });

        if (this.on_poll_request) {
            await this.on_poll_request();
        } else {
            await this.poll();
        }

        await residency_safepoint(this.mod, this.lock, this.server);
    }

    private async poll() {
        const polled = await this.lock.run(() =>
            this.mod._psp_poll(this.server as any),
        );
        await decode_api_responses(
            this.mod,
            polled,
            async (msg: ApiResponse) => {
                if (msg.client_id === 0) {
                    await this.client_map.get(this.client_id)!(msg.data);
                } else {
                    await this.client_map.get(msg.client_id)!(msg.data);
                }
            },
        );
    }

    close() {
        this.mod._psp_close_session(this.server as any, this.client_id);
    }
}

async function convert_typed_array_to_pointer(
    core: MainModule,
    array: Uint8Array,
    callback: (_: PspPtr) => Promise<PspPtr>,
): Promise<PspPtr> {
    const is_64 = core._psp_is_memory64();
    const ptr = core._psp_alloc(
        is_64
            ? (BigInt(array.byteLength) as any as number)
            : (array.byteLength as any),
    );

    const addr = is_64 ? Number(ptr) : Number(ptr) >>> 0;
    core.HEAPU8.set(array, addr);
    const msg = await callback(ptr);
    core._psp_free(ptr);
    return msg;
}

/**
 * Convert a pointer to WASM memory into an `ApiResponse[]`, via a custom
 * encoding.
 *
 * @param core The emscripten API
 * @param ptr A pointer to a fixed-sized struct representing a set of
 * `proto::Resp` payloads, encoded as a length-prefixed array of
 * (char* data, u32_t len, u32_t client_id) tuples:
 *
 * ```text
 *   N   data    length   client_id   data    length   client_id
 * +-------------------------------------------------------------+
 * | 2 | 0xabc | 9      | 0         | 0xdef | 12     | 0         |
 * +-------------------------------------------------------------+
 *       |                           |
 *       |  +-------------+          |  +----------------+
 *       +--| "Test Data" |          +--| "Hello, World" |
 *          +-------------+             +----------------+
 * ```
 *
 * @param callback A callback to which is passed the responses. THe responses
 * must be fully processed or copied before the callback returns, as it
 * references memory on the wasm stack, which a `callback` that allocates may
 * also detach - hence the message descriptors are read before dispatching.
 */
async function decode_api_responses(
    core: MainModule,
    ptr: PspPtr,
    callback: (_: ApiResponse) => Promise<void>,
) {
    const is_64 = core._psp_is_memory64();
    const response_ptr = is_64 ? Number(ptr) : Number(ptr) >>> 0;
    const response = new DataView(
        core.HEAPU8.buffer,
        response_ptr,
        is_64 ? 12 : 8,
    );

    const num_msgs = response.getUint32(0, true);
    const msgs_ptr = Number(
        is_64 ? response.getBigInt64(4, true) : response.getUint32(4, true),
    );

    const messages = new DataView(
        core.HEAPU8.buffer,
        msgs_ptr,
        num_msgs * (is_64 ? 16 : 12),
    );

    const free = (x: number) => core._psp_free((is_64 ? BigInt(x) : x) as any);

    const descriptors: [number, number, number][] = [];
    for (let i = 0; i < num_msgs; i++) {
        descriptors.push(
            is_64
                ? [
                      Number(messages.getBigInt64(i * 16, true)),
                      messages.getInt32(i * 16 + 8, true),
                      messages.getInt32(i * 16 + 12, true),
                  ]
                : [
                      messages.getUint32(i * 12, true),
                      messages.getUint32(i * 12 + 4, true),
                      messages.getInt32(i * 12 + 8, true),
                  ],
        );
    }

    try {
        for (const [data_ptr, data_len, client_id] of descriptors) {
            const data = new Uint8Array(core.HEAPU8.buffer, data_ptr, data_len);
            await callback({ client_id, data });
        }
    } finally {
        for (const [data_ptr] of descriptors) {
            free(data_ptr);
        }

        free(msgs_ptr);
        free(response_ptr);
    }
}
