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

use perspective_ui::{Dyn, Scope, View, after_commit, component, html};
use web_sys::MouseEvent;

use crate::utils::PtrEqRc;

#[derive(Debug)]
pub enum PluginSelectorMsg {
    ComponentSelectPlugin(String),
    OpenMenu,

    /// The selected plugin or the plugins to choose from changed.
    Changed,
}

use PluginSelectorMsg::*;

/// Whether the menu is open, and whether the selector shows it.
#[derive(Clone, Default, PartialEq, perspective_ui::Store)]
struct Menu {
    is_open: bool,
    shown: bool,
}

/// The active plugin, which opens a menu of the others.
#[component]
pub fn PluginSelector(
    plugin_name: Dyn<Option<String>>,
    available_plugins: Dyn<PtrEqRc<Vec<String>>>,
    on_select_plugin: Rc<dyn Fn(String)>,
) -> View {
    let scope = Scope::current();
    let (menu, link) = scope.reducer(Menu::default(), move |menu: &Menu, msg, _| match msg {
        ComponentSelectPlugin(plugin_name) => {
            on_select_plugin(plugin_name);
            Menu {
                is_open: false,
                shown: menu.shown,
            }
        },
        OpenMenu => Menu {
            is_open: !menu.is_open,
            shown: !menu.is_open,
        },
        Changed => Menu {
            is_open: menu.is_open,
            shown: menu.is_open,
        },
    });

    scope.effect({
        let plugin_name = plugin_name.clone();
        let available_plugins = available_plugins.clone();
        let link = link.clone();
        move || {
            plugin_name.get();
            available_plugins.get();
            let link = link.clone();
            after_commit(move || link.send(Changed));
        }
    });

    let selected = { Dyn::new(move || plugin_name.get().unwrap_or_default()) };

    let items = {
        let selected = selected.clone();
        move || {
            let plugin_name = selected.get();
            available_plugins
                .get()
                .iter()
                .filter(|x| x.as_str() != plugin_name.as_str())
                .cloned()
                .collect::<Vec<_>>()
        }
    };

    let open: Rc<dyn Fn(String)> = Rc::new({
        let link = link.clone();
        move |_| link.send(OpenMenu)
    });

    let select: Rc<dyn Fn(String)> = Rc::new(move |name| link.send(ComponentSelectPlugin(name)));
    let class = {
        let menu = menu.clone();
        move || menu.shown().then_some("open")
    };

    html! {
        <div id="plugin_selector_container" class={class()}>
            {..plugin_select(selected, open.clone())}
            <div id="plugin_selector_border" />
            if menu.shown() {
                <div class="plugin-selector-options scrollable">
                    for name in items() {
                        {..plugin_select(Dyn::constant(name), select.clone())}
                    }
                </div>
            }
        </div>
    }
}

fn plugin_select(name: Dyn<String>, on_click: Rc<dyn Fn(String)>) -> View {
    let style = {
        let name = name.clone();
        move || {
            let name = name.get();
            let path: String = name
                .chars()
                .map(|x| {
                    if x.is_alphanumeric() {
                        x.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .collect();

            format!("--default-column-title:var(--psp-plugin-name--{path}--content, \"{name}\")")
        }
    };

    let plugin = name.clone();
    let onclick = move |_: MouseEvent| on_click(perspective_ui::untracked(|| name.get()));
    html! {
        <div
            data-plugin={plugin.get()}
            style={style()}
            onclick={onclick}
            class={"plugin-select-item"}
        >
            <span class="icon" />
            <span class="plugin-select-item-name" />
        </div>
    }
}
