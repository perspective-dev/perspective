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

pub mod copy_dropdown;
pub mod export_dropdown;

use std::rc::Rc;

use perspective_ui::{Dyn, View, component, html, untracked};
use web_sys::MouseEvent;

use crate::config::ExportFile;
use crate::ui::DropDownMenuItem;

/// The groups of an export or copy menu.
pub type ExportItems = Rc<Vec<DropDownMenuItem<ExportFile>>>;

/// One file of an export menu, as `group`'s `index`th.
fn item(
    values: &Dyn<ExportItems>,
    group: usize,
    index: usize,
    callback: &Rc<dyn Fn(ExportFile)>,
) -> View {
    let file = {
        let values = values.clone();
        Dyn::new(move || match values.get().get(group) {
            Some(DropDownMenuItem::Option(x)) => Some(x.clone()),
            Some(DropDownMenuItem::OptGroup(_, xs)) => xs.get(index).cloned(),
            None => None,
        })
    };

    let click = {
        let file = file.clone();
        let callback = callback.clone();
        move |_: MouseEvent| {
            if let Some(file) = untracked(|| file.get()) {
                callback(file);
            }
        }
    };

    let class = {
        let file = file.clone();
        move || {
            file.get()
                .is_some_and(|x| x.name.is_empty())
                .then_some("invalid")
        }
    };

    let name = {
        let file = file.clone();
        move || file.get().map(|x| x.name.to_string())
    };

    let suffix = move || file.get().map(|x| x.method.as_filename(x.is_chart));
    html! {
        <span onmousedown={click} class="dropdown-menu-item">
            <code class={class()}>
                <span class="export-name">{ name() }</span>
                { suffix() }
            </code>
        </span>
    }
}

/// A clickable list of export files, in groups.
#[component]
pub fn DropDownMenu(values: Dyn<ExportItems>, callback: Rc<dyn Fn(ExportFile)>) -> View {
    let is_empty = {
        let values = values.clone();
        move || values.get().is_empty()
    };

    let groups = {
        let values = values.clone();
        move || {
            values
                .get()
                .iter()
                .enumerate()
                .map(|(index, value)| match value {
                    DropDownMenuItem::Option(_) => (index, None, 1),
                    DropDownMenuItem::OptGroup(name, xs) => {
                        (index, Some(name.to_string()), xs.len())
                    },
                })
                .collect::<Vec<_>>()
        }
    };

    let group_view = move |group: usize, name: Option<String>, len: usize| match name {
        None => item(&values, group, 0, &callback),
        Some(name) => {
            let values = values.clone();
            let callback = callback.clone();
            html! {
                <span class="dropdown-group-label">{ name.clone() }</span>
                <div class="dropdown-group-container">
                    for index in 0..len {
                        {..item(&values, group, index, &callback)}
                    }
                </div>
            }
        },
    };

    html! {
        if is_empty() {
            <span class="no-results">"No Completions"</span>
        } else {
            for (group, name, len) in groups() {
                {..group_view(group, name, len)}
            }
        }
    }
}
