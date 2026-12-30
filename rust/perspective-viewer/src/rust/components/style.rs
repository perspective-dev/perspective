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

//! The build-time CSS bundles, one for each shadow tree the viewer draws in.
//!
//! Each `src/css` file is inlined and minified by `lightningcss` (see
//! `build.rs` + the `_viewer_bundle.css` and per-popup `_column_dropdown.css`
//! / `_filter_dropdown.css` / `_function_dropdown.css` / `_dropdown_menu.css`
//! entrypoints) into one stylesheet per "surface", which a view adopts when
//! it is mounted and which every viewer instance shares.

use perspective_ui::Sheet;

/// The CSS bundle a shadow tree adopts; each variant maps to one build-time
/// `src/css/_*.css` entrypoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StyleSurface {
    /// The `<perspective-viewer>` ShadowRoot.
    #[default]
    Viewer,
    /// Column-name completion dropdown (inverted color scheme).
    ColumnDropdown,
    /// Filter-value completion dropdown.
    FilterDropdown,
    /// Expression function-completion dropdown.
    FunctionDropdown,
    /// Copy / Export menu (non-inverted color scheme).
    DropdownMenu,
    /// Panel context menu (right-click a panel).
    ContextMenu,
}

macro_rules! surface_sheet {
    ($name:ident, $file:literal) => {
        static $name: Sheet = Sheet::new(include_str!(concat!(env!("OUT_DIR"), $file)));
    };
}

surface_sheet!(COLUMN_DROPDOWN, "/css/_column_dropdown.css");
surface_sheet!(FILTER_DROPDOWN, "/css/_filter_dropdown.css");
surface_sheet!(FUNCTION_DROPDOWN, "/css/_function_dropdown.css");
surface_sheet!(DROPDOWN_MENU, "/css/_dropdown_menu.css");
surface_sheet!(CONTEXT_MENU, "/css/_context_menu.css");
surface_sheet!(VIEWER, "/css/_viewer_bundle.css");

impl StyleSurface {
    /// The sheet a view of `perspective-ui` adopts for this surface.
    pub fn static_sheet(self) -> &'static Sheet {
        match self {
            StyleSurface::Viewer => &VIEWER,
            StyleSurface::ColumnDropdown => &COLUMN_DROPDOWN,
            StyleSurface::FilterDropdown => &FILTER_DROPDOWN,
            StyleSurface::FunctionDropdown => &FUNCTION_DROPDOWN,
            StyleSurface::DropdownMenu => &DROPDOWN_MENU,
            StyleSurface::ContextMenu => &CONTEXT_MENU,
        }
    }
}
