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

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, Result, Type};

const MAX_FIELDS: usize = 64;

const RESERVED: &[&str] = &["get", "peek", "swap", "update", "read"];

/// Whether `ty` is written as an `Rc<_>`, which is compared by pointer.
fn is_rc(ty: &Type) -> bool {
    match ty {
        Type::Path(path) => path
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "Rc"),
        Type::Paren(inner) => is_rc(&inner.elem),
        Type::Group(inner) => is_rc(&inner.elem),
        _ => false,
    }
}

pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let name = &input.ident;
    let vis = &input.vis;
    if !input.generics.params.is_empty() {
        return Err(Error::new(
            input.generics.span(),
            "`#[derive(Store)]` does not support generic structs",
        ));
    }

    let Data::Struct(data) = &input.data else {
        return Err(Error::new(
            name.span(),
            "`#[derive(Store)]` requires a struct with named fields",
        ));
    };

    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new(
            name.span(),
            "`#[derive(Store)]` requires a struct with named fields",
        ));
    };

    if fields.named.len() > MAX_FIELDS {
        return Err(Error::new(
            name.span(),
            format!("`#[derive(Store)]` supports at most {MAX_FIELDS} fields"),
        ));
    }

    let trait_name = format_ident!("{}Store", name);
    let mut comparisons = Vec::new();
    let mut signatures = Vec::new();
    let mut accessors = Vec::new();
    for (index, field) in fields.named.iter().enumerate() {
        let ident = field.ident.as_ref().unwrap();
        if RESERVED.contains(&ident.to_string().as_str()) {
            return Err(Error::new(
                ident.span(),
                format!("`{ident}` is the name of a `Store` method"),
            ));
        }

        let ty = &field.ty;
        let setter = format_ident!("set_{}", ident);
        let docs = field.attrs.iter().filter(|x| x.path().is_ident("doc"));
        let bit = quote! { (1u64 << #index) };
        let same = if is_rc(ty) {
            quote! { ::std::rc::Rc::ptr_eq(&self.#ident, &next.#ident) }
        } else {
            quote! { self.#ident == next.#ident }
        };

        comparisons.push(quote! {
            if !(#same) {
                mask |= #bit;
            }
        });

        signatures.push(quote! {
            #(#docs)*
            fn #ident(&self) -> #ty;

            fn #setter(&self, value: #ty);
        });

        accessors.push(quote! {
            fn #ident(&self) -> #ty {
                self.read(#bit, |x| ::core::clone::Clone::clone(&x.#ident))
            }

            fn #setter(&self, value: #ty) {
                self.update(|x| #name {
                    #ident: value,
                    ..::core::clone::Clone::clone(x)
                })
            }
        });
    }

    Ok(quote! {
        impl ::perspective_ui::Fields for #name {
            #[allow(unused_mut, unused_variables)]
            fn changed(&self, next: &Self) -> u64 {
                let mut mask = 0u64;
                #(#comparisons)*
                mask
            }
        }

        #[allow(dead_code)]
        #vis trait #trait_name {
            #(#signatures)*
        }

        #[allow(clippy::needless_update)]
        impl #trait_name for ::perspective_ui::Store<#name> {
            #(#accessors)*
        }
    })
}
