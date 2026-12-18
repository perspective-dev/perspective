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

//! <div class="warning">
//! The examples in this module are in JavaScript. See <a href="https://docs.rs/crate/perspective/latest"><code>perspective</code></a> docs for the Rust API.
//! </div>

#![warn(
    clippy::all,
    clippy::panic_in_result_fn,
    clippy::await_holding_refcell_ref,
    rustdoc::broken_intra_doc_links,
    unstable_features
)]
#![allow(non_snake_case)]

extern crate alloc;

mod client;
mod generic_sql_model;
mod table;
mod table_data;
mod typed_array;
pub mod utils;
mod view;
mod virtual_server;

#[cfg(feature = "export-init")]
use wasm_bindgen::prelude::*;

pub use crate::client::Client;
pub use crate::generic_sql_model::*;
pub use crate::table::*;
pub use crate::table_data::*;
pub use crate::typed_array::*;
pub use crate::virtual_server::*;

#[cfg(feature = "export-init")]
#[wasm_bindgen(typescript_custom_section)]
const TS_APPEND_CONTENT: &'static str = r#"
import type {ColumnWindow} from "../types/ColumnWindow.d.ts";
import type {ColumnType} from "../types/ColumnType.d.ts";
import type {TableMetadata} from "../types/TableMetadata.d.ts";
import type {ClientMetadata} from "../types/ClientMetadata.d.ts";
import type {ServerMetadata} from "../types/ServerMetadata.d.ts";
import type {ServerInitOptions} from "../types/ServerInitOptions.d.ts";
import type {ViewWindow} from "../types/ViewWindow.d.ts";
import type {TypedArrayWindow} from "../types/TypedArrayWindow.d.ts";
import type {TableInitOptions} from "../types/TableInitOptions.d.ts";
import type {JoinOptions} from "../types/JoinOptions.d.ts";
import type {JoinType} from "../types/JoinType.d.ts";
import type {ViewConfigUpdate} from "../types/ViewConfigUpdate.d.ts";
import type * as on_update_args from "../types/ViewOnUpdateResp.d.ts";
import type {OnRemoveData} from "../types/OnRemoveData.d.ts";
import type {OnUpdateData} from "../types/OnUpdateData.d.ts";
import type {OnUpdateOptions} from "../types/OnUpdateOptions.d.ts";
import type {UpdateOptions} from "../types/UpdateOptions.d.ts";
import type {DeleteOptions} from "../types/DeleteOptions.d.ts";
import type {SystemInfo} from "../types/SystemInfo.d.ts";
import type {ViewConfig} from "../types/ViewConfig.d.ts";
import type {Scalar} from "../types/Scalar.d.ts";
import type {Features} from "../types/Features.d.ts";
"#;

#[cfg(feature = "export-init")]
#[wasm_bindgen]
pub fn init() {
    // console_error_panic_hook::set_once();
    utils::set_global_logging();
}
