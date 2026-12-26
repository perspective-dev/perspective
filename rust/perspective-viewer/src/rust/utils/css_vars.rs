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

use web_sys::{Element, HtmlElement};

const PAGE_SCHEME_VAR: &str = "--psp-page-color-scheme";

/// The scheme a theme resolves against when the host carries no
/// `--psp-page-color-scheme`.
const DEFAULT_PAGE_SCHEME: &str = "light dark";

const UNSET_COLOR: &str = "rgba(0, 0, 0, 0)";

/// Format `s` as a double-quoted CSS string literal.
pub fn css_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            },
            '\0' => out.push('\u{FFFD}'),
            c if c.is_ascii_control() => out.push_str(&format!("\\{:x} ", c as u32)),
            c => out.push(c),
        }
    }

    out.push('"');
    out
}

/// Escape `s` for use inside a CSS identifier, such as a custom property name.
pub fn css_ident(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\0' => out.push('\u{FFFD}'),
            c if c.is_ascii_control() => out.push_str(&format!("\\{:x} ", c as u32)),
            c if c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii() => out.push(c),
            c => {
                out.push('\\');
                out.push(c);
            },
        }
    }

    out
}

/// The computed value of custom property `name` on `elem`, trimmed, or
/// `None` when undefined, empty, or the unset value of a registered color.
pub fn read_custom_property(elem: &Element, name: &str) -> Option<String> {
    let value = web_sys::window()?
        .get_computed_style(elem)
        .ok()??
        .get_property_value(name)
        .ok()?;

    let value = value.trim();
    (!value.is_empty() && value != UNSET_COLOR).then(|| value.to_owned())
}

/// The intl string `--psp-label--{slug}--content` as inherited by `elem`,
/// unquoted, or `None` when no theme defines it.
pub fn read_intl_string(elem: &Element, slug: &str) -> Option<String> {
    let raw = read_custom_property(elem, &format!("--psp-label--{slug}--content"))?;
    let unquoted = raw
        .strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .or_else(|| raw.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
        .unwrap_or(&raw);

    Some(unquoted.replace("\\\"", "\""))
}

/// Copy the `color-scheme` computed on `host`'s parent onto `host` as
/// `--psp-page-color-scheme`, reading `normal` as `light dark`, so a theme
/// rule on a descendant can resolve against the page's scheme rather than
/// the one the host's own theme pins.
///
/// # Returns
/// Whether the scheme a theme resolves against changed.
pub fn stamp_page_color_scheme(host: &HtmlElement) -> bool {
    let style = host.style();
    let raw = style
        .get_property_value(PAGE_SCHEME_VAR)
        .unwrap_or_default();
    let before = match raw.trim() {
        "" => DEFAULT_PAGE_SCHEME,
        scheme => scheme,
    };

    let Some(parent) = host.parent_element() else {
        let _ = style.remove_property(PAGE_SCHEME_VAR);
        return before != DEFAULT_PAGE_SCHEME;
    };

    let scheme = web_sys::window()
        .and_then(|window| window.get_computed_style(&parent).ok().flatten())
        .and_then(|computed| computed.get_property_value("color-scheme").ok())
        .unwrap_or_default();

    let scheme = match scheme.trim() {
        "" | "normal" => DEFAULT_PAGE_SCHEME,
        scheme => scheme,
    };

    if raw.trim() != scheme {
        let _ = style.set_property(PAGE_SCHEME_VAR, scheme);
    }

    before != scheme
}
