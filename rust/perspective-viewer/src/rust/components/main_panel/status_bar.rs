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

mod global_filter_bar;
mod status_indicator;

use std::cell::RefCell;
use std::rc::Rc;

use perspective_client::config::Filter;
use perspective_ui::{Dyn, NodeRef, Scope, View, component, html, untracked};
use wasm_bindgen_futures::spawn_local;
use web_sys::*;

use self::status_indicator::StatusIndicator;
use crate::components::main_panel::export_menus::copy_dropdown::CopyDropDownMenu;
use crate::components::main_panel::export_menus::export_dropdown::ExportDropDownMenu;
use crate::components::main_panel::status_bar::global_filter_bar::GlobalFilterBar;
use crate::components::main_panel::theme_menu::{
    ThemeChoice, ThemeMenu, ThemeMenuProps, ThemeTarget,
};
use crate::components::settings_panel::Engines;
use crate::components::style::StyleSurface;
use crate::config::*;
use crate::presentation::Presentation;
use crate::queries::WorkspaceStatus;
use crate::renderer::*;
use crate::session::*;
use crate::tasks::*;
use crate::ui::modal::Modal;
use crate::utils::{Callback, download};
use crate::workspace::Workspace;
use crate::*;

#[derive(Clone)]
pub struct StatusBarProps {
    pub id: String,

    /// Fired when the reset button is clicked.
    pub on_reset: Callback<bool>,

    /// The active panel's own theme, or `None` when it follows the workspace
    /// theme.
    pub panel_theme: Option<String>,

    /// Derived from root: `settings_open && has_table_loaded`.  Used
    /// here to drive the title-input enabled state and the theme picker
    /// visibility.
    pub is_settings_open: bool,

    /// The element is an EMPTY STAGE (zero panels). Shows the theme picker
    /// without the data-bound actions (reset/export/copy/plugin extras).
    pub is_empty: bool,

    /// Whether any `Client` is loaded — gates the "New" table menu.
    pub has_clients: bool,

    /// The workspace's aggregate status, threaded to `StatusIndicator`. At
    /// zero panels this carries the element-level stage error.
    pub status: WorkspaceStatus,

    /// Whether this bar renders the `StatusIndicator`, which moves to the
    /// workspace panel's header while that panel is open.
    pub show_status: bool,

    /// Whether the workspace panel is open, which keeps this bar docked.
    pub is_workspace_open: bool,

    /// Fired when the `StatusIndicator` is clicked.
    pub on_status_click: Callback<()>,

    /// Element-level global filters (fed by master/detail selection); rendered
    /// as removable chips between the row stats and the menu icons.
    pub global_filters: Vec<Filter>,

    /// Remove the global filter at this index (a chip's ×).
    pub on_remove_global_filter: Callback<usize>,

    pub session: Session,
    pub renderer: Renderer,
    pub presentation: Presentation,

    /// The multi-panel model, so a theme change can restyle EVERY panel (not
    /// just the active one this status bar targets) — non-active panels that
    /// inherit the host theme otherwise render stale CSS until they redraw.
    pub workspace: Workspace,

    /// The slot the active panel's plugin puts its own controls in.
    pub extra_slot: String,
}

impl PartialEq for StatusBarProps {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.session == other.session
            && self.renderer == other.renderer
            && self.presentation == other.presentation
            && self.panel_theme == other.panel_theme
            && self.is_settings_open == other.is_settings_open
            && self.is_empty == other.is_empty
            && self.has_clients == other.has_clients
            && self.status == other.status
            && self.show_status == other.show_status
            && self.is_workspace_open == other.is_workspace_open
            && self.global_filters == other.global_filters
            && self.extra_slot == other.extra_slot
    }
}

pub enum StatusBarMsg {
    Reset(MouseEvent),
    Export,
    Copy,
    CloseExport,
    CloseCopy,
    Eject,
    Theme,
    CloseTheme,
    SetTheme(ThemeTarget, ThemeChoice),
    PreviewTheme(ThemeTarget, Option<ThemeChoice>),
    PointerEvent(web_sys::PointerEvent),
}

/// The buttons whose menus are open.
#[derive(Clone, Default, PartialEq, perspective_ui::Store)]
struct Targets {
    copy_target: Option<HtmlElement>,
    export_target: Option<HtmlElement>,
    theme_target: Option<HtmlElement>,
}

/// The bar's elements, and the panel showing a hovered theme.
#[derive(Clone, Default)]
struct Refs {
    copy_ref: NodeRef,
    export_ref: NodeRef,
    theme_ref: NodeRef,
    empty_theme_ref: NodeRef,
    statusbar_ref: NodeRef,
    panel_preview: Rc<RefCell<Option<Renderer>>>,
}

/// Show `choice` on a target without choosing it, or the target's own theme
/// again for `None`.
fn preview_theme(
    props: &StatusBarProps,
    panel_preview: &RefCell<Option<Renderer>>,
    target: ThemeTarget,
    choice: Option<ThemeChoice>,
) {
    match target {
        ThemeTarget::Panel => {
            let renderer = props.renderer.clone();
            let preview = choice.map(|choice| match choice {
                ThemeChoice::Named(theme) => Some(theme),
                ThemeChoice::Clear => None,
            });

            let next = preview.is_some().then(|| renderer.clone());
            let previous = panel_preview
                .replace(next)
                .filter(|previous| *previous != renderer);

            if let Some(previous) = &previous {
                previous.preview_theme(None);
            }

            renderer.preview_theme(preview);
            for renderer in previous.into_iter().chain([renderer]) {
                renderer.stamp_theme(None);
                ApiFuture::spawn(async move { renderer.restyle_stale().await });
            }
        },
        ThemeTarget::Workspace => {
            let theme = choice.and_then(|choice| match choice {
                ThemeChoice::Named(theme) => Some(theme),
                ThemeChoice::Clear => {
                    let presentation = props.presentation.store().peek();
                    presentation.available_themes.first().cloned()
                },
            });

            if let Err(e) = props.presentation.preview_workspace_theme(theme) {
                web_sys::console::warn_1(&e.into());
            }

            restyle_followers(&props.workspace);
        },
    }
}

fn update(props: &StatusBarProps, refs: &Refs, targets: &Targets, msg: StatusBarMsg) -> Targets {
    match msg {
        StatusBarMsg::Reset(event) => {
            let all = event.shift_key();
            props.on_reset.emit(all);
            targets.clone()
        },
        StatusBarMsg::SetTheme(target, choice) => {
            let theme = match choice {
                ThemeChoice::Named(theme) => Some(theme),
                ThemeChoice::Clear => None,
            };

            match target {
                ThemeTarget::Panel => update_theme(
                    &props.session,
                    &props.renderer,
                    &props.presentation,
                    &props.workspace,
                    theme,
                ),
                ThemeTarget::Workspace => {
                    if let Err(e) =
                        update_workspace_theme(&props.presentation, &props.workspace, theme)
                    {
                        web_sys::console::warn_1(&e.into());
                    }
                },
            }

            preview_theme(props, &refs.panel_preview, ThemeTarget::Panel, None);
            Targets {
                theme_target: None,
                ..targets.clone()
            }
        },
        StatusBarMsg::PreviewTheme(target, theme) => {
            preview_theme(props, &refs.panel_preview, target, theme);
            targets.clone()
        },
        StatusBarMsg::Theme if targets.theme_target.is_none() => Targets {
            theme_target: refs
                .theme_ref
                .cast::<HtmlElement>()
                .or_else(|| refs.empty_theme_ref.cast::<HtmlElement>()),
            ..targets.clone()
        },
        StatusBarMsg::Theme | StatusBarMsg::CloseTheme => {
            preview_theme(props, &refs.panel_preview, ThemeTarget::Panel, None);
            preview_theme(props, &refs.panel_preview, ThemeTarget::Workspace, None);
            Targets {
                theme_target: None,
                ..targets.clone()
            }
        },
        StatusBarMsg::Export => Targets {
            export_target: match targets.export_target {
                Some(_) => None,
                None => refs.export_ref.cast::<HtmlElement>(),
            },
            ..targets.clone()
        },
        StatusBarMsg::Copy => Targets {
            copy_target: match targets.copy_target {
                Some(_) => None,
                None => refs.copy_ref.cast::<HtmlElement>(),
            },
            ..targets.clone()
        },
        StatusBarMsg::CloseExport => Targets {
            export_target: None,
            ..targets.clone()
        },
        StatusBarMsg::CloseCopy => Targets {
            copy_target: None,
            ..targets.clone()
        },
        StatusBarMsg::Eject => {
            props.presentation.on_eject.emit(());
            targets.clone()
        },
        StatusBarMsg::PointerEvent(event) => {
            if event.target().map(JsValue::from)
                == refs.statusbar_ref.cast::<HtmlElement>().map(JsValue::from)
            {
                props.presentation.statusbar_pointer_event.emit(event);
            }

            targets.clone()
        },
    }
}

/// What the bar's parts read of its properties and the stores.
#[derive(Clone)]
struct Bar {
    props: Dyn<StatusBarProps>,
    link: perspective_ui::Dispatch<StatusBarMsg>,
    refs: Refs,
}

impl Bar {
    fn is_loaded(&self) -> bool {
        let session_props = self.props.get().session.store().get();
        matches!(session_props.has_table, Some(TableLoadState::Loaded))
    }

    fn is_errored(&self) -> bool {
        let props = self.props.get();
        props.session.store().get().is_errored()
            || props.renderer.store().render_error().is_some()
            || (props.is_empty && props.status.error.is_some())
    }

    fn is_menu(&self) -> bool {
        let props = self.props.get();
        !props.is_empty && self.is_loaded() && props.is_settings_open
    }

    fn is_settings(&self) -> bool {
        let props = self.props.get();
        props.is_empty
            || !self.is_loaded()
            || self.is_errored()
            || props.is_settings_open
            || props.is_workspace_open
    }

    fn class_names(&self) -> Vec<&'static str> {
        let props = self.props.get();
        let mut class = vec![];
        if !props.is_settings_open {
            class.push("settings-closed");
        };

        if !self.is_loaded() {
            class.push("updating");
        }

        if !props.show_status {
            class.push("workspace-open");
        }

        class
    }

    fn has_themes(&self) -> bool {
        let presentation_props = self.props.get().presentation.store().get();
        presentation_props.available_themes.len() > 1
    }

    fn hover_class(&self) -> &'static str {
        if self.is_errored() {
            "hover-target disabled"
        } else {
            "hover-target"
        }
    }

    /// A mouse handler which sends `msg` for the primary button, unless the
    /// bar is errored.
    fn press(
        &self,
        guarded: bool,
        msg: impl Fn(MouseEvent) -> StatusBarMsg + 'static,
    ) -> impl Fn(MouseEvent) + Clone + 'static {
        let bar = self.clone();
        let msg = Rc::new(msg);
        move |event: MouseEvent| {
            if event.button() == 0 && !(guarded && untracked(|| bar.is_errored())) {
                bar.link.send(msg(event));
            }
        }
    }

    fn theme_button(&self, theme_ref: &NodeRef) -> View {
        let ontheme = self.press(false, |event| {
            event.prevent_default();
            StatusBarMsg::Theme
        });

        let shown = self.clone();
        let theme_ref = theme_ref.clone();
        html! {
            if shown.has_themes() {
                <span ref={theme_ref.clone()} onmousedown={ontheme.clone()} class="hover-target">
                    <span id="theme" class="button">
                        <span class="icon" />
                        <span class="icon-label" />
                    </span>
                </span>
            }
        }
    }

    fn menu_bar(&self) -> View {
        let onexport = self.press(true, |event| {
            event.prevent_default();
            StatusBarMsg::Export
        });

        let oncopy = self.press(true, |event| {
            event.prevent_default();
            StatusBarMsg::Copy
        });

        let onreset = self.press(true, StatusBarMsg::Reset);
        let extra_slot = {
            let props = self.props.clone();
            move || props.get().extra_slot
        };

        let reset_class = self.clone();
        let export_class = self.clone();
        let copy_class = self.clone();
        html! {
            <div id="menu-bar" class="section">
                {..self.theme_button(&self.refs.theme_ref)}
                <div id="plugin-settings">
                    <slot name={extra_slot()} />
                </div>
                <span class={reset_class.hover_class()}>
                    <span id="reset" onmousedown={onreset} class="button">
                        <span class="icon shift-alt-icon" />
                        <span class="icon-label" />
                    </span>
                </span>
                <span
                    ref={self.refs.export_ref.clone()}
                    onmousedown={onexport}
                    class={export_class.hover_class()}
                >
                    <span id="export" class="button">
                        <span class="icon" />
                        <span class="icon-label" />
                    </span>
                </span>
                <span
                    ref={self.refs.copy_ref.clone()}
                    onmousedown={oncopy}
                    class={copy_class.hover_class()}
                >
                    <span id="copy" class="button">
                        <span class="icon" />
                        <span class="icon-label" />
                    </span>
                </span>
            </div>
        }
    }

    fn docked(&self, targets: &perspective_ui::Store<Targets>) -> View {
        let bar = self.clone();
        let props = self.props.clone();
        let id = untracked(|| props.get().id);
        let onpointerdown = {
            let link = self.link.clone();
            move |event: PointerEvent| link.send(StatusBarMsg::PointerEvent(event))
        };

        let onclose = self.press(false, |_| StatusBarMsg::Eject);
        let class = {
            let bar = bar.clone();
            move || {
                let class = bar.class_names();
                (!class.is_empty()).then(|| class.join(" "))
            }
        };

        let show_status = {
            let props = props.clone();
            move || props.get().show_status
        };

        let class_name = {
            let props = props.clone();
            move || props.get().status.state.class_name()
        };

        let on_toggle: Rc<dyn Fn()> = Rc::new({
            let props = props.clone();
            move || untracked(|| props.get()).on_status_click.emit(())
        });

        let has_filters = {
            let props = props.clone();
            move || !props.get().global_filters.is_empty()
        };

        let filters = {
            let props = props.clone();
            move || props.get().global_filters
        };

        let on_remove: Rc<dyn Fn(usize)> = Rc::new({
            let props = props.clone();
            move |index| {
                untracked(|| props.get())
                    .on_remove_global_filter
                    .emit(index)
            }
        });

        let is_empty = {
            let props = props.clone();
            move || props.get().is_empty
        };

        let is_menu = {
            let bar = bar.clone();
            move || bar.is_menu()
        };

        let is_settings_closed = {
            let props = props.clone();
            move || !props.get().is_settings_open
        };

        let engines = {
            let props = props.clone();
            Dyn::new(move || {
                let props = props.get();
                Engines {
                    session: props.session,
                    renderer: props.renderer,
                }
            })
        };

        let renderer = {
            let props = props.clone();
            move || props.get().renderer
        };

        let on_copy_select: Rc<dyn Fn(ExportFile)> = Rc::new({
            let props = props.clone();
            let link = self.link.clone();
            move |x: ExportFile| {
                let props = untracked(|| props.get());
                let task = copy_method_to_clipboard(
                    &props.session,
                    &props.renderer,
                    &props.presentation,
                    &props.workspace,
                    x.method,
                );

                let link = link.clone();
                spawn_local(async move {
                    match task.await {
                        Ok(()) => link.send(StatusBarMsg::CloseCopy),
                        Err(e) => web_sys::console::warn_1(&e.into()),
                    }
                })
            }
        });

        let on_export_select: Rc<dyn Fn(ExportFile)> = Rc::new({
            let props = props.clone();
            let link = self.link.clone();
            move |x: ExportFile| {
                if !x.name.is_empty() {
                    let props = untracked(|| props.get());
                    let link = link.clone();
                    spawn_local(async move {
                        let result = export_method_to_blob(
                            &props.session,
                            &props.renderer,
                            &props.presentation,
                            &props.workspace,
                            x.method,
                        )
                        .await
                        .and_then(|val| download(&x.as_filename(props.renderer.is_chart()), &val));

                        if let Err(e) = result {
                            web_sys::console::warn_1(&e.into());
                        }

                        link.send(StatusBarMsg::CloseExport);
                    })
                }
            }
        });

        let close = |msg: fn() -> StatusBarMsg| -> Rc<dyn Fn()> {
            let link = self.link.clone();
            Rc::new(move || link.send(msg()))
        };

        let on_close_copy = close(|| StatusBarMsg::CloseCopy);
        let on_close_export = close(|| StatusBarMsg::CloseExport);
        let on_close_theme = close(|| StatusBarMsg::CloseTheme);
        let on_select_theme: Rc<dyn Fn(ThemeTarget, ThemeChoice)> = Rc::new({
            let link = self.link.clone();
            move |target, choice| link.send(StatusBarMsg::SetTheme(target, choice))
        });

        let on_preview_theme: Rc<dyn Fn(ThemeTarget, Option<ThemeChoice>)> = Rc::new({
            let link = self.link.clone();
            move |target, theme| link.send(StatusBarMsg::PreviewTheme(target, theme))
        });

        let themes = {
            move || {
                let props = props.get();
                let presentation_props = props.presentation.store().get();
                let shown_workspace_theme = presentation_props.workspace_theme.clone();
                ThemeMenuProps {
                    themes: presentation_props.available_themes.clone(),
                    has_panel: !props.is_empty,
                    panel_theme: props.panel_theme.clone().filter(|_| !props.is_empty),
                    workspace_theme: shown_workspace_theme
                        .clone()
                        .filter(|_| presentation_props.is_workspace_theme_set),
                    shown_workspace_theme,
                }
            }
        };

        let copy_target = targets.clone();
        let export_target = targets.clone();
        let theme_target = targets.clone();
        let empty_bar = bar.clone();
        let menu_bar = bar;
        html! {
            <div
                ref={self.refs.statusbar_ref.clone()}
                id={id.clone()}
                onpointerdown={onpointerdown}
                class={class()}
            >
                if show_status() {
                    <StatusIndicator class_name={class_name.clone()} on_toggle={on_toggle.clone()} />
                }
                if has_filters() {
                    <GlobalFilterBar filters={filters.clone()} on_remove={on_remove.clone()} />
                }
                <div id="spacer" />
                if is_empty() {
                    <div id="menu-bar" class="section">
                        {..empty_bar.theme_button(&empty_bar.refs.empty_theme_ref)}
                    </div>
                }
                if is_menu() {
                    {..menu_bar.menu_bar()}
                }
                if is_settings_closed() {
                    <div id="close_button" onmousedown={onclose.clone()} class="noselect">
                        <span class="icon" />
                    </div>
                }
            </div>
            <Modal
                tag="perspective-copy-menu"
                sheet={StyleSurface::DropdownMenu.static_sheet()}
                target={move || copy_target.copy_target()}
                own_focus={true}
                on_close={on_close_copy}
            >
                <CopyDropDownMenu renderer={renderer.clone()} callback={on_copy_select.clone()} />
            </Modal>
            <Modal
                tag="perspective-export-menu"
                sheet={StyleSurface::DropdownMenu.static_sheet()}
                target={move || export_target.export_target()}
                own_focus={true}
                on_close={on_close_export}
            >
                <ExportDropDownMenu engines={engines.clone()} callback={on_export_select.clone()} />
            </Modal>
            <Modal
                tag="perspective-theme-menu"
                sheet={StyleSurface::DropdownMenu.static_sheet()}
                target={move || theme_target.theme_target()}
                own_focus={true}
                on_close={on_close_theme}
            >
                <ThemeMenu
                    props={themes.clone()}
                    on_select={on_select_theme.clone()}
                    on_preview={on_preview_theme.clone()}
                />
            </Modal>
        }
    }

    fn floating(&self) -> View {
        let id = untracked(|| self.props.get().id);
        let onclose = self.press(false, |_| StatusBarMsg::Eject);
        let bar = self.clone();
        let class = move || {
            let mut class = bar.class_names();
            class.push("floating");
            class.join(" ")
        };

        html! {
            <div id={id.clone()} class={class()}>
                <div id="close_button" onmousedown={onclose} class="noselect" />
            </div>
        }
    }
}

/// A toolbar with buttons, and `Table` & `View` status information.
#[component]
pub fn StatusBar(props: Dyn<StatusBarProps>) -> View {
    let scope = Scope::current();
    let refs = Refs::default();
    let (targets, link) = scope.reducer(Targets::default(), {
        let props = props.clone();
        let refs = refs.clone();
        move |targets: &Targets, msg, _| update(&untracked(|| props.get()), &refs, targets, msg)
    });

    scope.on_cleanup({
        let props = props.clone();
        let refs = refs.clone();
        move || {
            let props = untracked(|| props.get());
            preview_theme(&props, &refs.panel_preview, ThemeTarget::Panel, None);
            preview_theme(&props, &refs.panel_preview, ThemeTarget::Workspace, None);
        }
    });

    let bar = Bar { props, link, refs };
    let is_settings = {
        let bar = bar.clone();
        move || bar.is_settings()
    };

    html! {
        if is_settings() {
            {..bar.docked(&targets)}
        } else {
            {..bar.floating()}
        }
    }
}
