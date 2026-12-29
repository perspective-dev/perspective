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

use perspective_ui::{Dyn, View, component, html};

use super::DropDownMenu;
use crate::config::*;
use crate::renderer::*;
use crate::ui::DropDownMenuItem;

type CopyDropDownMenuItem = DropDownMenuItem<ExportFile>;

/// The formats a panel's view can be copied to the clipboard as.
#[component]
pub fn CopyDropDownMenu(renderer: Dyn<Renderer>, callback: Rc<dyn Fn(ExportFile)>) -> View {
    let values = move || {
        let renderer = renderer.get();
        let is_chart = renderer.is_chart();
        let has_selection = renderer.get_selection().is_some();
        Rc::new(get_menu_items(is_chart, has_selection))
    };

    html! {
        <div id="test" />
        <DropDownMenu values={values} callback={callback} />
    }
}

fn get_menu_items(is_chart: bool, has_selection: bool) -> Vec<CopyDropDownMenuItem> {
    let mut items = vec![
        CopyDropDownMenuItem::OptGroup(
            "Current View".into(),
            if is_chart {
                vec![
                    ExportMethod::Csv.new_file("clipboard", is_chart),
                    ExportMethod::Json.new_file("clipboard", is_chart),
                    ExportMethod::Ndjson.new_file("clipboard", is_chart),
                    ExportMethod::Plugin.new_file("clipboard", is_chart),
                ]
            } else {
                vec![
                    ExportMethod::Csv.new_file("clipboard", is_chart),
                    ExportMethod::Json.new_file("clipboard", is_chart),
                    ExportMethod::Ndjson.new_file("clipboard", is_chart),
                ]
            },
        ),
        CopyDropDownMenuItem::OptGroup("All".into(), vec![
            ExportMethod::CsvAll.new_file("clipboard", is_chart),
            ExportMethod::JsonAll.new_file("clipboard", is_chart),
            ExportMethod::NdjsonAll.new_file("clipboard", is_chart),
        ]),
        CopyDropDownMenuItem::OptGroup("Config".into(), vec![
            ExportMethod::JsonConfig.new_file("clipboard", is_chart),
        ]),
    ];

    if has_selection {
        items.insert(
            0,
            CopyDropDownMenuItem::OptGroup(
                "Current Selection".into(),
                if is_chart {
                    vec![
                        ExportMethod::CsvSelected.new_file("clipboard", is_chart),
                        ExportMethod::JsonSelected.new_file("clipboard", is_chart),
                        ExportMethod::NdjsonSelected.new_file("clipboard", is_chart),
                    ]
                } else {
                    vec![
                        ExportMethod::CsvSelected.new_file("clipboard", is_chart),
                        ExportMethod::JsonSelected.new_file("clipboard", is_chart),
                        ExportMethod::NdjsonSelected.new_file("clipboard", is_chart),
                        ExportMethod::Plugin.new_file("clipboard", is_chart),
                    ]
                },
            ),
        )
    }

    items
}
