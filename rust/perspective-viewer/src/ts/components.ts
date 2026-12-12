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
export type * from "../../dist/ts-rs/ViewerConfigUpdate.d.ts";
export type * from "../../dist/ts-rs/ViewerConfig.d.ts";
export type * from "../../dist/ts-rs/WorkspaceConfigUpdate.d.ts";
export type * from "../../dist/ts-rs/WorkspaceConfig.d.ts";
export type * from "../../dist/ts-rs/Filter.d.ts";
export type * from "../../dist/ts-rs/FilterTerm.d.ts";
export type * from "../../dist/ts-rs/FilterReducer.d.ts";
export type * from "../../dist/ts-rs/PluginStaticConfig.d.ts";
export type * from "../../dist/ts-rs/ExportMethod.d.ts";
export type * from "../../dist/ts-rs/PanelOptions.d.ts";
export type * from "../../dist/ts-rs/SaveWorkspaceOptions.d.ts";
export type * from "../../dist/ts-rs/ClientOptions.d.ts";
export type * from "../../dist/ts-rs/ExportOptions.d.ts";
export type * from "../../dist/ts-rs/GetTableOptions.d.ts";
export type * from "../../dist/ts-rs/GetClientOptions.d.ts";
export type * from "../../dist/ts-rs/GetViewOptions.d.ts";
export type * from "../../dist/ts-rs/GetViewMode.d.ts";
export type * from "../../dist/ts-rs/CommandSchema.d.ts";
export type * from "../../dist/ts-rs/CommandSpec.d.ts";
export type * from "../../dist/ts-rs/CommandLocation.d.ts";
export type * from "../../dist/ts-rs/CommandSchemaOptions.d.ts";
export type * from "../../dist/ts-rs/PerspectiveHit.d.ts";
export type * from "../../dist/ts-rs/PerspectiveHitRef.d.ts";
export type * from "../../dist/ts-rs/ViewerConfigInitial.d.ts";
export type * from "../../dist/ts-rs/TableRef.d.ts";
export type * from "../../dist/ts-rs/DerivedTableConfig.d.ts";
export type * from "../../dist/ts-rs/RestoreOptions.d.ts";
export type * from "../../dist/ts-rs/RestoreWorkspaceOptions.d.ts";
export type * from "../../dist/ts-rs/AddPanelOptions.d.ts";
export type * from "../../dist/ts-rs/CustomNumberFormatConfig.d.ts";
export type * from "../../dist/ts-rs/NumberFormatStyle.d.ts";
export type * from "../../dist/ts-rs/Notation.d.ts";
export type * from "../../dist/ts-rs/DatetimeFormat.d.ts";
export type * from "../../dist/ts-rs/ConfigDefaultsOptions.d.ts";
export type * from "../../dist/ts-rs/ColumnConfigDefaultsOptions.d.ts";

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
