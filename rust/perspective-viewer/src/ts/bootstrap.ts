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

import type * as wasm_module_type from "../../dist/wasm/perspective-viewer.js";
import {
    init as registry_init,
    on_viewer_runtime,
    provide_viewer_runtime,
    shared_validator,
} from "@perspective-dev/client/registry";
import type {
    ClientRuntime,
    InitOptions,
    MigrateKind,
    MigrateResult,
    Validator,
    WasmRegistration,
} from "@perspective-dev/client/registry";

import { defineCustomElements as define_regular_layout } from "regular-layout/components";

// @ts-ignore
import * as worker_url from "./perspective-viewer.worker.ts";
import { create_plugin_utils } from "./plugin_utils/index.ts";

export type {
    InitOptions,
    WasmBinary,
    WasmRegistration,
    WasmSource,
} from "@perspective-dev/client/registry";

/**
 * Register Perspective's WebAssembly binaries for this page; the same function
 * as `@perspective-dev/client`'s `init()`.
 */
export async function init(
    wasm: WasmRegistration,
    options?: InitOptions,
): Promise<void> {
    await registry_init(wasm, options);
}

/**
 * A WebAssembly binary in any form `init_client` accepts; thunks are only
 * invoked when the binary is needed.
 */
export type ViewerWasmSource =
    | Promise<Response | ArrayBuffer | Uint8Array>
    | Response
    | ArrayBuffer
    | Uint8Array
    | (() => Promise<Response | ArrayBuffer | Uint8Array>);

/**
 * The `<perspective-viewer>` binary, and the `perspective-migrate` binary
 * behind `migrate()`.
 */
export interface ViewerWasmRegistration {
    viewer?: ViewerWasmSource;
    migrate?: ViewerWasmSource;
}

let GLUE_OVERRIDE: typeof wasm_module_type | undefined;

function create_private_registry(): CustomElementRegistry {
    try {
        return new CustomElementRegistry();
    } catch {
        return customElements;
    }
}

const INTERNAL_REGISTRY = create_private_registry();

define_regular_layout(INTERNAL_REGISTRY);

provide_viewer_runtime(async (wasm) => {
    // @ts-ignore
    const url = await worker_url.getWorkerURL();
    const [glue, module] = await Promise.all([
        GLUE_OVERRIDE === undefined
            ? import(/* webpackIgnore: true */ /* @vite-ignore */ url)
            : GLUE_OVERRIDE,
        wasm instanceof WebAssembly.Module ? wasm : WebAssembly.compile(wasm),
    ]);

    await glue.default({ module_or_path: module });
    await glue.init(module, url, create_plugin_utils(glue), INTERNAL_REGISTRY);
    return { glue: glue as ClientRuntime["glue"], module };
});

/**
 * Register `<perspective-viewer>` and its companion elements with `registry`,
 * as soon as the WebAssembly binary has loaded.
 *
 * @param registry The registry to define the elements in, the global
 * `customElements` by default.
 */
export function defineCustomElements(
    registry: CustomElementRegistry = customElements,
): void {
    on_viewer_runtime(({ glue }) => {
        const viewer = glue as unknown as typeof wasm_module_type;
        viewer.define_custom_elements(registry);
    });
}

function is_registration(
    wasm: ViewerWasmSource | ViewerWasmRegistration,
): wasm is ViewerWasmRegistration {
    return (
        typeof wasm === "object" &&
        !(wasm instanceof Promise) &&
        !(wasm instanceof Response) &&
        !(wasm instanceof ArrayBuffer) &&
        !ArrayBuffer.isView(wasm)
    );
}

/**
 * Initialize `<perspective-viewer>` from its WebAssembly binary, and register
 * the `perspective-migrate` binary which `migrate()` downloads on first use;
 * a wrapper over `init()`'s `viewer` and `migrate` roles.
 *
 * # Examples
 *
 * ```javascript
 * await init_client({
 *     viewer: () => fetch("perspective-viewer.wasm"),
 *     migrate: () => fetch("perspective-migrate.wasm"),
 * });
 * ```
 */
export async function init_client(
    wasm: ViewerWasmSource | ViewerWasmRegistration,
    wasm_module?: typeof wasm_module_type,
) {
    const registration = is_registration(wasm) ? wasm : { viewer: wasm };
    const { viewer, migrate } = registration;
    if (viewer === undefined && migrate === undefined) {
        throw new Error(
            "init_client requires a wasm source or a {viewer, migrate} registration",
        );
    }

    if (wasm_module !== undefined) {
        GLUE_OVERRIDE = wasm_module;
    }

    await init({ viewer, migrate });
}

/**
 * Load the `migrate` binary registered with `init()` and return synchronous
 * `migrate()` and `validate()` over it; the page shares one instance.
 *
 * # Examples
 *
 * ```javascript
 * const validator = await perspective_viewer.create_validator();
 * for (const token of tokens) {
 *     validator.validate("viewer", token, { strict: true });
 * }
 * ```
 */
export async function create_validator(): Promise<Validator> {
    return await shared_validator();
}

/**
 * Upgrade a persisted config written by any Perspective release since 2.0.0
 * to the current schema, using the `migrate` binary registered with `init()`.
 *
 * # Arguments
 *
 * - `kind` - `"view"` for a `ViewConfig`, `"viewer"` for a `save()` token,
 *   `"panel"` for one workspace panel, or `"workspace"` for a
 *   `saveWorkspace()` token.
 * - `config` - The config to upgrade.
 * - `from_version` - The release which wrote `config`, used only when it has
 *   no `version` field.
 */
export async function migrate<T = Record<string, unknown>>(
    kind: MigrateKind,
    config: unknown,
    from_version?: string,
): Promise<MigrateResult<T>> {
    return (await shared_validator()).migrate<T>(kind, config, from_version);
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
    (await shared_validator()).validate(kind, config, options);
}
