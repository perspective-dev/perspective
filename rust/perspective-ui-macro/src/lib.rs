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

//! Procedural macros for the [`perspective-ui`](https://docs.rs/perspective-ui)
//! framework, which re-exports them and documents them there.

mod component;
mod html;
mod store;

use proc_macro::TokenStream;
use syn::{DeriveInput, ItemFn, parse_macro_input};

use self::html::Grouping;

#[proc_macro_derive(Store)]
pub fn derive_store(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    store::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro]
pub fn html(input: TokenStream) -> TokenStream {
    let grouping = if cfg!(feature = "group-per-binding") {
        Grouping::PerBinding
    } else {
        Grouping::Selective
    };

    html::expand(input.into(), grouping).into()
}

/// Builds a `View` from a template, with one observer for each dynamic
/// position.
#[proc_macro]
pub fn html_per_binding(input: TokenStream) -> TokenStream {
    html::expand(input.into(), Grouping::PerBinding).into()
}

/// Builds a `View` from a template, with one observer for the whole template
/// which computes again only the positions whose fields changed.
#[proc_macro]
pub fn html_selective(input: TokenStream) -> TokenStream {
    html::expand(input.into(), Grouping::Selective).into()
}

#[proc_macro_attribute]
pub fn component(args: TokenStream, input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as ItemFn);
    component::expand(args.into(), input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
