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
 * The public types of the `perspective-js` wasm-bindgen module, without its
 * loader internals.
 *
 * @module
 */

/// <reference lib="esnext.disposable" preserve="true" />

export type {
    Client,
    ExpressionError,
    GenericSQLVirtualServerModel,
    ProxySession,
    Table,
    TableDescription,
    View,
    VirtualDataSlice,
    VirtualHostedTable,
    VirtualServer,
    VirtualServerHandler,
} from "../../dist/wasm/perspective-js.d.ts";

export type * from "../../dist/types/AggSpec.d.ts";
export type * from "../../dist/types/ClientInitOptions.d.ts";
export type * from "../../dist/types/ClientMetadata.d.ts";
export type * from "../../dist/types/ColumnMetadata.d.ts";
export type * from "../../dist/types/ColumnType.d.ts";
export type * from "../../dist/types/ColumnWindow.d.ts";
export type * from "../../dist/types/DeleteOptions.d.ts";
export type * from "../../dist/types/Features.d.ts";
export type * from "../../dist/types/Filter.d.ts";
export type * from "../../dist/types/JoinOptions.d.ts";
export type * from "../../dist/types/JoinType.d.ts";
export type * from "../../dist/types/OnRemoveData.d.ts";
export type * from "../../dist/types/OnUpdateData.d.ts";
export type * from "../../dist/types/OnUpdateOptions.d.ts";
export type * from "../../dist/types/RemoveCause.d.ts";
export type * from "../../dist/types/Scalar.d.ts";
export type * from "../../dist/types/ServerInitOptions.d.ts";
export type * from "../../dist/types/ServerMetadata.d.ts";
export type * from "../../dist/types/SortDir.d.ts";
export type * from "../../dist/types/SystemInfo.d.ts";
export type * from "../../dist/types/TableInitOptions.d.ts";
export type * from "../../dist/types/TableMetadata.d.ts";
export type * from "../../dist/types/TypedArrayWindow.d.ts";
export type * from "../../dist/types/UpdateOptions.d.ts";
export type * from "../../dist/types/ViewConfig.d.ts";
export type * from "../../dist/types/ViewConfigUpdate.d.ts";
export type * from "../../dist/types/ViewOnUpdateResp.d.ts";
export type * from "../../dist/types/ViewWindow.d.ts";
export type * from "../../dist/types/WindowAggSpec.d.ts";
