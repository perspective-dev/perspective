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

/**
 * The `<perspective-viewer>` custom element without auto-registration:
 * importing this module defines nothing until `defineCustomElements()` is
 * called.
 *
 * @module components
 */

/// <reference lib="esnext.disposable" preserve="true" />

export type { IPerspectiveViewerPlugin } from "./plugin.ts";
export { HTMLPerspectiveViewerPluginElement } from "./plugin.ts";
export { providers } from "./providers.ts";
export type { AgentProviderPreset } from "./providers.ts";

export type * from "./plugin_utils/index.ts";

export type * from "./extensions.ts";
export { PerspectiveSelectDetail } from "./select-detail.ts";
export type * from "../../dist/types/index.d.ts";

export {
    create_validator,
    defineCustomElements,
    init,
    init_client,
    migrate,
    validate,
} from "./bootstrap.ts";
export type {
    InitOptions,
    ViewerWasmRegistration,
    ViewerWasmSource,
    WasmBinary,
    WasmRegistration,
    WasmSource,
} from "./bootstrap.ts";
export type {
    MigrateKind,
    MigrateNotice,
    MigrateResult,
    Validator,
} from "@perspective-dev/client";
import {
    create_validator,
    init,
    init_client,
    migrate,
    validate,
} from "./bootstrap.ts";

export default { create_validator, init, init_client, migrate, validate };
