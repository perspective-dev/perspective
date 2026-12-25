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

//! Shared readers over the Rust sources whose signatures become Python ones.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::Path;

use perspective_typegen::PythonField;
use syn::{Attribute, Expr, ExprLit, GenericArgument, Lit, PathArguments, Token, Type};

/// The names `perspective.types` declares, with each `TypedDict`'s keys.
pub type PythonNames = BTreeMap<String, Vec<PythonField>>;

pub fn parse(path: &Path) -> Result<syn::File, Box<dyn Error>> {
    let source = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(syn::parse_file(&source).map_err(|e| format!("{}: {e}", path.display()))?)
}

pub fn attribute<'a>(attrs: &'a [Attribute], name: &str) -> Option<&'a Attribute> {
    attrs.iter().find(|x| x.path().is_ident(name))
}

/// The value of `key` in any attribute `name`, as in
/// `#[wasm_bindgen(js_name = "key")]`.
pub fn attribute_value(attrs: &[Attribute], name: &str, key: &str) -> syn::Result<Option<String>> {
    let mut value = None;
    for attr in attrs.iter().filter(|x| x.path().is_ident(name)) {
        if matches!(attr.meta, syn::Meta::Path(_)) {
            continue;
        }

        attr.parse_nested_meta(|meta| {
            if !meta.input.peek(Token![=]) {
                return Ok(());
            }

            let expr = meta.value()?.parse::<Expr>()?;
            if meta.path.is_ident(key) {
                value = match &expr {
                    Expr::Lit(ExprLit {
                        lit: Lit::Str(x), ..
                    }) => Some(x.value()),
                    Expr::Path(x) => x.path.get_ident().map(ToString::to_string),
                    _ => None,
                };
            }

            Ok(())
        })?;
    }

    Ok(value)
}

/// The first sentence of an item's rustdoc, its intra-doc links reduced to
/// code.
pub fn summary(attrs: &[Attribute]) -> String {
    let mut out = String::new();
    for attr in attrs.iter().filter(|x| x.path().is_ident("doc")) {
        let syn::Meta::NameValue(meta) = &attr.meta else {
            continue;
        };

        let Expr::Lit(ExprLit {
            lit: Lit::Str(line),
            ..
        }) = &meta.value
        else {
            continue;
        };

        let line = line.value();
        if line.trim().is_empty() && !out.is_empty() {
            break;
        }

        out.push_str(line.trim());
        out.push(' ');
    }

    let end = out
        .match_indices(". ")
        .map(|(idx, _)| idx)
        .find(|idx| !["e.g", "i.e"].iter().any(|x| out[..*idx].ends_with(x)));

    let text = match end {
        Some(end) => &out[..=end],
        None => out.trim_end(),
    };

    if text.starts_with('@') {
        return String::new();
    }

    text.replace("perspective_js::", "")
        .replace("perspective_server::", "")
        .replace("[`", "`")
        .replace("`]", "`")
        .replace("`Self::", "`")
        .replace("`crate::", "`")
        .replace("::", ".")
}

/// The last segment of a path type.
pub fn type_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(x) => Some(x.path.segments.last()?.ident.to_string()),
        Type::Reference(x) => type_name(&x.elem),
        _ => None,
    }
}

/// The type arguments of a path type.
pub fn type_arguments(ty: &Type) -> Vec<&Type> {
    let ty = match ty {
        Type::Reference(x) => &*x.elem,
        ty => ty,
    };

    let Type::Path(ty) = ty else {
        return vec![];
    };

    match ty.path.segments.last().map(|x| &x.arguments) {
        Some(PathArguments::AngleBracketed(x)) => x
            .args
            .iter()
            .filter_map(|x| match x {
                GenericArgument::Type(ty) => Some(ty),
                _ => None,
            })
            .collect(),
        _ => vec![],
    }
}

/// `T` when `ty` is `name<T>`.
pub fn unwrap<'a>(ty: &'a Type, name: &str) -> Option<&'a Type> {
    if type_name(ty)? != name {
        return None;
    }

    type_arguments(ty).first().copied()
}

/// A Python type expression with `None` joined on when `nullable`.
pub fn optional(ty: &str, nullable: bool) -> String {
    if nullable && ty != "None" && !ty.ends_with("| None") {
        format!("{ty} | None")
    } else {
        ty.to_owned()
    }
}

/// The identifiers of `code` that `known` holds, for an `import`.
pub fn imports<'a>(code: &str, known: impl IntoIterator<Item = &'a String>) -> Vec<&'a String> {
    let words = code
        .split(|x: char| !x.is_ascii_alphanumeric() && x != '_')
        .collect::<BTreeSet<_>>();

    known
        .into_iter()
        .filter(|x| words.contains(x.as_str()))
        .collect()
}

/// A Python docstring holding `text`, or nothing when it is empty.
pub fn docstring(indent: &str, text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("{indent}\"\"\"{text}\"\"\"\n")
}

/// `name` in snake case.
pub fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for x in name.chars() {
        if x.is_ascii_uppercase() {
            out.push('_');
        }

        out.push(x.to_ascii_lowercase());
    }

    out
}
