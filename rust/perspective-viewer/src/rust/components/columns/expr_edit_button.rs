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

use yew::prelude::*;

use crate::presentation::{ColumnSettingsTab, ColumnSettingsTarget, OpenColumnSettings};
use crate::utils::left_click;

#[derive(PartialEq, Clone, Properties)]
pub struct ExprEditButtonProps {
    /// Column name.
    pub name: String,

    /// Is this an expression column?
    pub is_expression: bool,

    /// Is this a window column?
    #[prop_or_default]
    pub is_window: bool,

    /// Fires when the config/expresison button is clicked.
    pub on_open_expr_panel: Callback<OpenColumnSettings>,

    /// Is the expression/config panel open?
    pub is_editing: bool,

    /// Is the expression/config panel enabled? If not, show an invisible
    /// square in the same dimensions (so the layout does not jump around).
    pub is_disabled: bool,

    /// Does this column have metadata to show in the Info tab?
    #[prop_or_default]
    pub has_info: bool,
}

/// A button that goes into a column-list for a custom expression
/// when pressed, it opens up the expression editor side-panel.
#[function_component]
pub fn ExprEditButton(p: &ExprEditButtonProps) -> Html {
    let onmousedown = left_click(yew::use_callback(p.clone(), |_, p| {
        p.on_open_expr_panel
            .emit(ColumnSettingsTarget::Column(p.name.clone()).into())
    }));

    let on_info_mousedown = left_click(yew::use_callback(p.clone(), |_, p| {
        p.on_open_expr_panel.emit(OpenColumnSettings {
            target: Some(ColumnSettingsTarget::Column(p.name.clone())),
            tab: Some(ColumnSettingsTab::Info),
        })
    }));

    let mut class = classes!("expression-edit-button");
    if p.is_disabled {
        class.push("disabled");
    } else if p.is_editing {
        class.push("is-editing");
    }

    if p.has_info {
        class.push("has-info");
    }

    html! {
        <>
            if p.has_info { <span class="column-info-indicator" onmousedown={on_info_mousedown} /> }
            <span {onmousedown} {class}><span class="icon" /></span>
        </>
    }
}
