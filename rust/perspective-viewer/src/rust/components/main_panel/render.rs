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

//! What `MainPanel` shows: the shared status bar, the `<regular-layout>` cells
//! (one forwarding `<slot>` wrapper per panel), the per-panel `<PanelTab>`s,
//! and the cursor-anchored `<PanelMenu>`.

use std::rc::Rc;

use perspective_ui::{Dyn, Store, View, foreign, html, untracked};
use wasm_bindgen::prelude::*;

use super::layout_frame::{LayoutFrame, sync_attributes};
use super::{Context, Link, MainPanel, MainPanelMsg, MainPanelProps, MenuOrigin};
use crate::components::main_panel::panel_menu::{PanelMenu, PanelMenuProps};
use crate::components::main_panel::panel_tab::{PanelTab, PanelTabCallbacks, PanelTabProps};
use crate::components::main_panel::render_warning::RenderWarning;
use crate::components::main_panel::status_bar::{StatusBar, StatusBarProps};
use crate::components::settings_panel::Engines;
use crate::js::RegularLayout;
use crate::session::TableLoadState;
use crate::utils::{css_ident, css_string};
use crate::workspace::PanelId;

/// What the main panel shows, as of the last time it was drawn.
#[derive(Clone, Default, PartialEq, perspective_ui::Store)]
pub(super) struct Shown {
    /// The classes of the panel container.
    class: Option<String>,

    /// The name and classes of each `<regular-layout>` cell.
    cells: Vec<(String, String)>,

    /// The `--regular-layout-<id>--title` properties of the titled panels.
    title_style: String,
    tabs: Vec<PanelTabProps>,

    /// The staged panels, whose plugins are delivered outside the layout.
    staging: Vec<String>,
    menu: Option<PanelMenuProps>,
    status_bar: Option<StatusBarProps>,
}

impl MainPanel {
    pub(super) fn shown(&self, ctx: &Context) -> Shown {
        let MainPanelProps {
            presentation,
            renderer,
            session,
            ..
        } = ctx.props();

        let session_props = session.store().peek();
        let renderer_props = renderer.store().peek();
        let presentation_props = presentation.store().peek();
        let is_settings_open = ctx.props().is_settings_open;
        let mut class = vec![];
        if !is_settings_open {
            class.push("settings-closed");
        }

        if session_props.title.is_some() {
            class.push("titled");
        }

        let active_slot = renderer.slot_name();
        let placed_count = ctx.props().workspace.placed_count();
        let closing = self
            .inserted
            .iter()
            .filter(|name| !ctx.props().panel_ids.iter().any(|id| id.as_str() == *name))
            .map(|name| PanelId::from(name.as_str()))
            .collect::<Vec<_>>();

        let cells = ctx
            .props()
            .panel_ids
            .iter()
            .filter(|id| !ctx.props().workspace.is_staged(id))
            .map(|id| (id, false))
            .chain(closing.iter().map(|id| (id, true)))
            .map(|(id, is_closing)| {
                let name = id.as_str().to_owned();
                let mut class = vec!["rl-panel"];
                if is_closing {
                    class.push("closing");
                }

                if placed_count > 1 {
                    if active_slot.as_deref() == Some(name.as_str()) {
                        class.push("active");
                    }
                } else {
                    class.push("single");
                }

                (name, class.join(" "))
            })
            .collect();

        let title_style = ctx
            .props()
            .panel_titles
            .iter()
            .filter_map(|(id, title)| {
                title.as_ref().map(|t| {
                    format!(
                        "--regular-layout-{}--title:{};",
                        css_ident(id.as_str()),
                        css_string(t)
                    )
                })
            })
            .collect::<String>();

        let draggable = placed_count > 1;
        let single = !draggable;
        let is_bar_docked = is_settings_open
            || ctx.props().is_workspace_open
            || !matches!(session_props.has_table, Some(TableLoadState::Loaded))
            || session_props.is_errored()
            || renderer_props.render_error.is_some();

        let status_tab = (!is_bar_docked && ctx.props().show_status)
            .then(|| {
                let lone = single
                    .then(|| ctx.props().panel_ids.first())
                    .flatten()
                    .map(|id| id.as_str().to_owned());

                self.maximized
                    .clone()
                    .or_else(|| self.top_left_tab.clone())
                    .or(lone)
            })
            .flatten();

        let closing_tabs = closing.iter().filter_map(|id| {
            let panel = ctx.props().workspace.closing_panel(id)?;
            let title = panel.session.get_title().filter(|t| !t.is_empty());
            let theme = panel
                .renderer
                .theme()
                .or_else(|| presentation_props.workspace_theme.clone());

            Some((id, panel.session, title, theme, true))
        });

        let tabs = ctx
            .props()
            .panel_ids
            .iter()
            .filter(|id| !ctx.props().workspace.is_staged(id))
            .filter_map(|id| {
                let panel = ctx.props().workspace.panel(id)?;
                let name = id.as_str();
                let title = ctx
                    .props()
                    .panel_titles
                    .iter()
                    .find(|(pid, _)| pid == name)
                    .and_then(|(_, t)| t.clone());

                let theme = ctx.props().effective_panel_theme(name);
                Some((id, panel.session, title, theme, false))
            })
            .chain(closing_tabs)
            .map(|(id, session, title, theme, is_closing)| {
                let name = id.as_str().to_owned();
                let active = !is_closing && active_slot.as_deref() == Some(name.as_str());
                let visible = !self.hidden_tabs.contains(name.as_str());
                let is_master = !is_closing && ctx.props().panel_masters.contains(id);
                let status = (!is_closing && status_tab.as_deref() == Some(name.as_str()))
                    .then(|| ctx.props().status.clone());

                let errored = !is_closing
                    && ctx
                        .props()
                        .status
                        .errored
                        .iter()
                        .any(|(x, _)| x.as_str() == name);

                PanelTabProps {
                    panel_id: name,
                    title,
                    session,
                    theme,
                    active,
                    visible,
                    status,
                    errored,
                    is_master,
                    single,
                    closable: !is_closing,
                    is_settings_open,
                    closing: is_closing,
                    draggable: draggable && !is_closing,
                }
            })
            .collect::<Vec<_>>();

        let staging = ctx
            .props()
            .panel_ids
            .iter()
            .filter(|id| ctx.props().workspace.is_staged(id))
            .map(|id| id.as_str().to_owned())
            .collect();

        let menu = self.context_menu.as_ref().map(|menu| {
            let id = &menu.panel;
            let maximized = id
                .as_deref()
                .is_some_and(|id| self.maximized.as_deref() == Some(id));

            PanelMenuProps {
                x: menu.x,
                y: menu.y,
                panel_id: id.clone(),
                chrome: menu.chrome.clone(),
                maximized,
                is_settings_open: ctx.props().is_settings_open,
                open_column: presentation_props.open_column_settings.name(),
                commands: self.context_menu_commands.clone(),
            }
        });

        let status_bar = StatusBarProps {
            id: "status_bar".to_owned(),
            on_reset: ctx.props().on_reset.clone(),
            panel_theme: ctx.props().renderer.theme(),
            is_settings_open: ctx.props().is_settings_open,
            is_empty: ctx.props().is_empty,
            has_clients: ctx.props().has_clients,
            status: ctx.props().status.clone(),
            show_status: ctx.props().show_status,
            is_workspace_open: ctx.props().is_workspace_open,
            on_status_click: ctx.props().on_status_click.clone(),
            global_filters: ctx.props().global_filters.clone(),
            on_remove_global_filter: ctx.props().on_remove_global_filter.clone(),
            session: session.clone(),
            renderer: renderer.clone(),
            presentation: presentation.clone(),
            workspace: ctx.props().workspace.clone(),
            extra_slot: renderer
                .slot_name()
                .map(|id| format!("statusbar-extra-{id}"))
                .unwrap_or_else(|| "statusbar-extra".to_owned()),
        };

        Shown {
            class: (!class.is_empty()).then(|| class.join(" ")),
            cells,
            title_style,
            tabs,
            staging,
            menu,
            status_bar: Some(status_bar),
        }
    }
}

/// The parts a tab's view takes from what is shown, by its panel's id.
fn tab_view(
    name: String,
    shown: &Store<Shown>,
    viewer: &web_sys::HtmlElement,
    callbacks: &PanelTabCallbacks,
) -> View {
    let find = {
        let shown = shown.clone();
        let name = name.clone();
        move || shown.tabs().into_iter().find(|x| x.panel_id == name)
    };

    let Some(start) = untracked(&find) else {
        return View::default();
    };

    let last = std::cell::RefCell::new(start);
    let tab = move || {
        if let Some(next) = find() {
            *last.borrow_mut() = next;
        }

        last.borrow().clone()
    };

    html! {
        <PanelTab
            viewer={viewer.clone()}
            panel_id={name}
            tab={tab}
            callbacks={callbacks.clone()}
        />
    }
}

/// The view of the main panel, over what it shows.
pub(super) fn main_panel_view(
    props: Dyn<MainPanelProps>,
    shown: Store<Shown>,
    link: Link,
    layout: web_sys::HtmlElement,
    main_panel_ref: perspective_ui::NodeRef,
) -> View {
    let peek = {
        let props = props.clone();
        move || untracked(|| props.get())
    };

    let viewer_elem = peek().presentation.viewer_elem().clone();
    let on_select: Rc<dyn Fn(String)> = Rc::new({
        let layout = layout.clone();
        move |id: String| {
            let _ = layout.unchecked_ref::<RegularLayout>().select_by_user(&id);
        }
    });

    let callbacks = PanelTabCallbacks {
        on_open_workspace: Rc::new({
            let peek = peek.clone();
            move || peek().on_status_click.emit(())
        }),
        on_select: on_select.clone(),
        on_close: Rc::new({
            let peek = peek.clone();
            move |id| peek().on_close_panel.emit(id)
        }),
        on_open_settings: Rc::new({
            let peek = peek.clone();
            move |id: String| {
                let props = peek();
                on_select(id.clone());
                props.on_activate_panel.emit(id);
                props.on_settings.emit(());
            }
        }),
        on_context_menu: Rc::new({
            let link = link.clone();
            move |id, x, y| {
                link.send_message(MainPanelMsg::ContextMenu(Some(id), x, y, MenuOrigin::Tab))
            }
        }),
        on_rename: Rc::new({
            let peek = peek.clone();
            move |id: String, title| {
                if let Some(panel) = peek().workspace.panel(&PanelId::from(id.as_str())) {
                    panel.session.set_title(title);
                }
            }
        }),
    };

    let cells = {
        let shown = shown.clone();
        move || {
            shown
                .cells()
                .into_iter()
                .map(|(name, _)| name)
                .collect::<Vec<_>>()
        }
    };

    let cell = {
        let shown = shown.clone();
        move |name: String| {
            let class = {
                let shown = shown.clone();
                let name = name.clone();
                let last = std::cell::RefCell::new(String::new());
                move || {
                    if let Some((_, class)) = shown.cells().into_iter().find(|(x, _)| *x == name) {
                        *last.borrow_mut() = class;
                    }

                    last.borrow().clone()
                }
            };

            html! { <LayoutFrame name={name} class={class} /> }
        }
    };

    let frames = html! {
        for name in cells() {
            {..cell(name)}
        }
    };

    let _ = layout.append_child(frames.node());
    sync_attributes(&layout, {
        let shown = shown.clone();
        Dyn::new(move || vec![("style", shown.title_style())])
    });

    let tabs = {
        let shown = shown.clone();
        move || {
            shown
                .tabs()
                .into_iter()
                .map(|x| x.panel_id)
                .collect::<Vec<_>>()
        }
    };

    let onpointerdown = {
        let link = link.clone();
        move |event: web_sys::PointerEvent| link.send_message(MainPanelMsg::PointerEvent(event))
    };

    let engines = {
        move || {
            let props = props.get();
            Engines {
                session: props.session,
                renderer: props.renderer,
            }
        }
    };

    let (workspace, presentation) = {
        let props = peek();
        (props.workspace, props.presentation)
    };

    let on_custom: Rc<dyn Fn(String)> = Rc::new({
        let link = link.clone();
        move |key| link.send_message(MainPanelMsg::CustomCommand(key))
    });

    let on_command: Rc<dyn Fn(_)> = Rc::new({
        let link = link.clone();
        move |cmd| link.send_message(MainPanelMsg::Command(cmd))
    });

    let on_close: Rc<dyn Fn()> = Rc::new(move || link.send_message(MainPanelMsg::CloseContextMenu));
    let has_bar = shown.clone();
    let bar = shown.clone();
    let class = shown.clone();
    let tab_source = shown.clone();
    let staging = shown.clone();
    let has_menu = shown.clone();
    let menu = Dyn::new({
        let last = std::cell::RefCell::new(None);
        move || {
            if let Some(next) = shown.menu() {
                *last.borrow_mut() = Some(next);
            }

            last.borrow().clone().unwrap()
        }
    });

    html! {
        if has_bar.status_bar().is_some() {
            <StatusBar props={
                let bar = bar.clone();
                move || bar.status_bar().unwrap()
            } />
        }
        <div
            id="main_panel_container"
            ref={main_panel_ref}
            onpointerdown={onpointerdown}
            class={class.class()}
        >
            <RenderWarning engines={engines} />
            {..foreign(&layout)}
            for name in tabs() {
                {..tab_view(name, &tab_source, &viewer_elem, &callbacks)}
            }
            for name in staging.staging() {
                <div data-panel={name.clone()} class={"psp-staging"}>
                    <slot name={name} />
                </div>
            }
        </div>
        if has_menu.menu().is_some() {
            <PanelMenu
                props={menu.clone()}
                workspace={workspace.clone()}
                presentation={presentation.clone()}
                on_custom={on_custom.clone()}
                on_command={on_command.clone()}
                on_close={on_close.clone()}
            />
        }
    }
}
