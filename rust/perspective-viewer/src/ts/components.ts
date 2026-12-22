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
export type * from "../../dist/types/ViewerConfigUpdate.d.ts";
export type * from "../../dist/types/ViewerConfig.d.ts";
export type * from "../../dist/types/WorkspaceConfigUpdate.d.ts";
export type * from "../../dist/types/WorkspaceConfig.d.ts";
export type * from "../../dist/types/Filter.d.ts";
export type * from "../../dist/types/FilterTerm.d.ts";
export type * from "../../dist/types/FilterReducer.d.ts";
export type * from "../../dist/types/PluginStaticConfig.d.ts";
export type * from "../../dist/types/ExportMethod.d.ts";
export type * from "../../dist/types/PanelOptions.d.ts";
export type * from "../../dist/types/SaveWorkspaceOptions.d.ts";
export type * from "../../dist/types/ClientOptions.d.ts";
export type * from "../../dist/types/ExportOptions.d.ts";
export type * from "../../dist/types/GetTableOptions.d.ts";
export type * from "../../dist/types/GetClientOptions.d.ts";
export type * from "../../dist/types/GetViewOptions.d.ts";
export type * from "../../dist/types/GetViewMode.d.ts";
export type * from "../../dist/types/CommandSchema.d.ts";
export type * from "../../dist/types/CommandSpec.d.ts";
export type * from "../../dist/types/CommandLocation.d.ts";
export type * from "../../dist/types/CommandSchemaOptions.d.ts";
export type * from "../../dist/types/PerspectiveHit.d.ts";
export type * from "../../dist/types/PerspectiveHitRef.d.ts";
export type * from "../../dist/types/AgentRequestTool.d.ts";
export type * from "../../dist/types/AgentRequest.d.ts";
export type * from "../../dist/types/AgentRequestMethod.d.ts";
export type * from "../../dist/types/AgentRequestCredentials.d.ts";
export type * from "../../dist/types/ViewerConfigInitial.d.ts";
export type * from "../../dist/types/TableRef.d.ts";
export type * from "../../dist/types/DerivedTableConfig.d.ts";
export type * from "../../dist/types/RestoreOptions.d.ts";
export type * from "../../dist/types/RestoreWorkspaceOptions.d.ts";
export type * from "../../dist/types/AddPanelOptions.d.ts";
export type * from "../../dist/types/CustomNumberFormatConfig.d.ts";
export type * from "../../dist/types/NumberFormatStyle.d.ts";
export type * from "../../dist/types/Notation.d.ts";
export type * from "../../dist/types/DatetimeFormat.d.ts";
export type * from "../../dist/types/ConfigDefaultsOptions.d.ts";
export type * from "../../dist/types/ColumnConfigDefaultsOptions.d.ts";
export type * from "../../dist/types/ResizeOptions.d.ts";
export type * from "../../dist/types/ResizeDimensions.d.ts";
export type * from "../../dist/types/RenderTimerStats.d.ts";
export type * from "../../dist/types/PluginConfigDefaultsSlot.d.ts";
export type * from "../../dist/types/ColumnConfigDefaultsSlot.d.ts";
export type * from "../../dist/types/AgentConfigFields.d.ts";
export type * from "../../dist/types/AgentEntitlement.d.ts";
export type * from "../../dist/types/AgentSystemRole.d.ts";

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
