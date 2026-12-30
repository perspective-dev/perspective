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

//! The per-column `chart_type` and `stack` picker.

use std::rc::Rc;

use perspective_ui::{Dyn, View, component, html, untracked};
use wasm_bindgen::JsCast;
use web_sys::{HtmlInputElement, InputEvent};

use crate::components::style_fields::OnChange;
use crate::config::*;
use crate::ui::form::select_enum_field;
use crate::ui::widgets::IntlLabel;

/// The default config round-trips as an empty object, which resets the
/// field.
fn dispatch(config: &NumberSeriesStyleConfig, on_change: &OnChange, keys: &[String]) {
    let value = if *config == NumberSeriesStyleConfig::default() {
        serde_json::Map::new()
    } else {
        match serde_json::to_value(config) {
            Ok(serde_json::Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        }
    };

    on_change(ColumnConfigFieldUpdate {
        keys: keys.to_vec(),
        value,
    });
}

/// Changes a copy of the config and sends what changed.
type Edit = Rc<dyn Fn(&dyn Fn(&mut NumberSeriesStyleConfig))>;

#[component]
pub fn NumberSeriesStyle(
    config: Dyn<NumberSeriesStyleConfig>,
    on_change: OnChange,
    keys: Vec<String>,
) -> View {
    let edit: Edit = Rc::new({
        let config = config.clone();
        move |f| {
            let mut next = untracked(|| config.get());
            f(&mut next);
            dispatch(&next, &on_change, &keys);
        }
    });

    let chart_type = {
        let config = config.clone();
        Dyn::new(move || config.get().chart_type)
    };

    let edit_type = edit.clone();
    let select = select_enum_field(
        "chart-type",
        chart_type,
        Dyn::constant(None),
        Rc::new(move |value: Option<ChartType>| {
            edit_type(&|config| {
                config.chart_type = value.unwrap_or_default();
                if !config.chart_type.supports_stack() {
                    config.stack = None;
                }
            })
        }),
    );

    let checked = config.clone();
    html! {
        <div id="column-style-container" class="number-series-style-container">
            {..select}
            if config.get().chart_type.supports_stack() {
                <div class="row">
                    <IntlLabel name={"stack".to_owned()} />
                    <input
                        type="checkbox"
                        id="stack-checkbox"
                        prop:checked={checked.get().stack.unwrap_or(true)}
                        oninput={
                            let edit = edit.clone();
                            move |event: InputEvent| {
                                if let Some(x) = event
                                    .target()
                                    .map(|x| x.unchecked_into::<HtmlInputElement>())
                                {
                                    let next = x.checked();
                                    edit(&|config| config.stack = (!next).then_some(false));
                                }
                            }
                        }
                    />
                </div>
            }
        </div>
    }
}
