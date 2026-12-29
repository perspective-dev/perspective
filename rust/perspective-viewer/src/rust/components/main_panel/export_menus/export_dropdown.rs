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

use std::rc::Rc;

use perspective_ui::{Dyn, NodeRef, Scope, View, component, html, untracked};

use super::DropDownMenu;
use crate::components::settings_panel::Engines;
use crate::config::*;
use crate::ui::DropDownMenuItem;

pub type ExportDropDownMenuItem = DropDownMenuItem<ExportFile>;

pub enum ExportDropDownMenuMsg {
    TitleChange,
}

#[derive(Clone, Default, PartialEq, perspective_ui::Store)]
struct Model {
    title: String,
    invalid: bool,
}

/// The formats a panel's view can be saved as, under an editable file name.
#[component]
pub fn ExportDropDownMenu(engines: Dyn<Engines>, callback: Rc<dyn Fn(ExportFile)>) -> View {
    let scope = Scope::current();
    let input_ref = NodeRef::default();
    let start = Model {
        title: untracked(|| {
            let Engines { session, renderer } = engines.get();
            session
                .get_title()
                .filter(|title| !title.is_empty())
                .or_else(|| renderer.slot_name())
                .unwrap_or_else(|| "untitled".to_owned())
        }),
        invalid: false,
    };

    let (model, link) = scope.reducer(start, {
        let input_ref = input_ref.clone();
        move |model: &Model, msg, _| match msg {
            ExportDropDownMenuMsg::TitleChange => {
                let Some(input) = input_ref.cast::<web_sys::HtmlInputElement>() else {
                    return model.clone();
                };

                let title = input.value();
                Model {
                    invalid: title.is_empty(),
                    title,
                }
            },
        }
    });

    let values = {
        let model = model.clone();
        move || {
            let is_chart = engines.get().renderer.is_chart();
            Rc::new(get_menu_items(&model.title(), is_chart))
        }
    };

    let class = {
        let model = model.clone();
        move || model.invalid().then_some("invalid")
    };

    html! {
        <span class="dropdown-group-label">"Save as"</span>
        <input
            oninput={move |_| link.send(ExportDropDownMenuMsg::TitleChange)}
            ref={input_ref}
            prop:value={model.title()}
            class={class()}
        />
        <DropDownMenu values={values} callback={callback} />
    }
}

fn get_menu_items(name: &str, is_chart: bool) -> Vec<ExportDropDownMenuItem> {
    vec![
        ExportDropDownMenuItem::OptGroup(
            "Current View".into(),
            if is_chart {
                vec![
                    ExportMethod::Csv.new_file(name, is_chart),
                    ExportMethod::Json.new_file(name, is_chart),
                    ExportMethod::Ndjson.new_file(name, is_chart),
                    ExportMethod::Arrow.new_file(name, is_chart),
                    ExportMethod::ArrowLz4.new_file(name, is_chart),
                    ExportMethod::ArrowZstd.new_file(name, is_chart),
                    ExportMethod::Html.new_file(name, is_chart),
                    ExportMethod::Plugin.new_file(name, is_chart),
                ]
            } else {
                vec![
                    ExportMethod::Csv.new_file(name, is_chart),
                    ExportMethod::Json.new_file(name, is_chart),
                    ExportMethod::Ndjson.new_file(name, is_chart),
                    ExportMethod::Arrow.new_file(name, is_chart),
                    ExportMethod::ArrowLz4.new_file(name, is_chart),
                    ExportMethod::ArrowZstd.new_file(name, is_chart),
                    ExportMethod::Html.new_file(name, is_chart),
                ]
            },
        ),
        ExportDropDownMenuItem::OptGroup("All".into(), vec![
            ExportMethod::CsvAll.new_file(name, is_chart),
            ExportMethod::JsonAll.new_file(name, is_chart),
            ExportMethod::NdjsonAll.new_file(name, is_chart),
            ExportMethod::ArrowAll.new_file(name, is_chart),
            ExportMethod::ArrowLz4All.new_file(name, is_chart),
            ExportMethod::ArrowZstdAll.new_file(name, is_chart),
        ]),
        ExportDropDownMenuItem::OptGroup("Config".into(), vec![
            ExportMethod::JsonConfig.new_file(name, is_chart),
        ]),
    ]
}
