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

//! The per-panel command menu: a cursor-anchored `ContextMenu` plus the
//! Export/Copy format-picker dropdowns it can spawn in place of itself. The
//! Export/Copy flows are handled end-to-end HERE (the target panel's engines
//! resolve from the `workspace` prop, like `StatusBar`'s own dropdowns);
//! every other command is emitted as a [`PanelCommand`] for the parent.
//!
//! Both stages are body-mounted modals positioned against a shared
//! session-long cursor anchor, so the menu is themed exactly like the pickers:
//! its unthemed host inherits the workspace theme from the viewer.
//!
//! One menu "session" spans right-click → (menu | picker) → dismissal:
//! `on_close` fires exactly once, when the session ends (blur dismissal, a
//! command selection, or the picker closing).

mod new_panel_menu;

use std::rc::Rc;

use perspective_js::utils::*;
use perspective_ui::{Dispatch, Dyn, Scope, Store, View, component, html, untracked};
use web_sys::HtmlElement;

use crate::components::command_menu::spec_entries;
use crate::components::main_panel::export_menus::copy_dropdown::CopyDropDownMenu;
use crate::components::main_panel::export_menus::export_dropdown::ExportDropDownMenu;
use crate::components::main_panel::msg::{ChromeMenu, ChromeSurface};
use crate::components::main_panel::panel_menu::new_panel_menu::{
    HostedTables, NewPanelMenu, NewPanelPick, derived_counts,
};
use crate::components::panel_command::PanelCommand;
use crate::components::settings_panel::Engines;
use crate::components::style::StyleSurface;
use crate::config::*;
use crate::presentation::Presentation;
use crate::queries::{ResolvedCommands, StatusState, panel_state};
use crate::tasks::{
    can_derive_view, copy_method_to_clipboard, delete_derived, export_method_to_blob,
    refresh_listings,
};
use crate::ui::context_menu::{ContextMenu, MenuEntry, MenuItem};
use crate::ui::modal::Modal;
use crate::ui::session_anchor;
use crate::utils::*;
use crate::workspace::{PanelId, Workspace};

/// Which format-picker dropdown the context menu spawned in place of itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum PickerKind {
    Export,
    Copy,
}

/// Where the menu opened and what it targets.
#[derive(Clone, PartialEq)]
pub struct PanelMenuProps {
    /// Viewport (client) coordinates the menu (and any spawned picker) anchors
    /// at.
    pub x: f64,
    pub y: f64,

    /// The right-clicked panel this menu targets — or `None` for the
    /// EMPTY-stage menu (zero panels), which offers only the "New" sub-menu
    /// (its `NewFrom` items resolve from the loaded-clients registry, no
    /// panel required).
    pub panel_id: Option<String>,

    /// The viewer chrome this menu was opened on, which reduces it to the
    /// chrome's own items and "New".
    pub chrome: Option<ChromeMenu>,

    /// Whether the target panel is currently maximized (drives the
    /// Maximize/Restore item).
    pub maximized: bool,

    /// Whether the settings sidebar is open on the active panel.
    pub is_settings_open: bool,

    /// The column whose settings are open on the active panel, if any.
    pub open_column: Option<String>,

    /// The custom commands rendered above the built-in items.
    pub commands: PtrEqRc<ResolvedCommands>,
}

pub enum PanelMenuMsg {
    /// A parent-executed command was selected.
    Command(PanelCommand),

    /// A custom command was selected, by key.
    Custom(String),

    /// Export/Copy was selected: swap the menu for the format picker.
    OpenPicker(PickerKind),

    /// The `ContextMenu` closed. Fired on backdrop dismissal AND after every
    /// item selection — swallowed when a picker was just opened (the session
    /// continues in the picker).
    MenuClosed,

    /// The picker closed (blur, or a completed export/copy).
    ClosePicker,

    /// The per-client hosted-table-name fetch (spawned at menu open, feeding
    /// the "New" sub-menu) resolved: `(client name, its table names)` per
    /// loaded client.
    TablesChanged,
}

#[derive(Clone, PartialEq, perspective_ui::Store)]
struct Model {
    /// The open format picker, if the session is in its picker stage.
    picker: Option<PickerKind>,

    /// The "New" sub-menu's data: `(client name, its hosted table names)` per
    /// open client, in registration order.
    tables: HostedTables,
}

/// What both stages of the menu share.
#[derive(Clone)]
struct Menu {
    props: Dyn<PanelMenuProps>,
    workspace: Workspace,
    presentation: Presentation,

    /// The session-long 0×0 cursor anchor element (a viewer light-DOM child)
    /// both stages' modals position against; removed on cleanup.
    anchor: HtmlElement,
    model: Store<Model>,
    link: Dispatch<PanelMenuMsg>,
}

#[component]
pub fn PanelMenu(
    props: Dyn<PanelMenuProps>,
    workspace: Workspace,
    presentation: Presentation,
    on_custom: Rc<dyn Fn(String)>,
    on_command: Rc<dyn Fn(PanelCommand)>,
    on_close: Rc<dyn Fn()>,
) -> View {
    let scope = Scope::current();
    refresh_listings(&workspace);
    let start = Model {
        picker: None,
        tables: Rc::new(workspace.open_hosted_tables()),
    };

    let (model, link) = scope.reducer(start, {
        let workspace = workspace.clone();
        move |model: &Model, msg, _| match msg {
            PanelMenuMsg::Command(cmd) => {
                on_command(cmd);
                model.clone()
            },
            PanelMenuMsg::Custom(key) => {
                on_custom(key);
                model.clone()
            },
            PanelMenuMsg::OpenPicker(kind) => Model {
                picker: Some(kind),
                ..model.clone()
            },
            PanelMenuMsg::MenuClosed => {
                if model.picker.is_none() {
                    on_close();
                }

                model.clone()
            },
            PanelMenuMsg::ClosePicker => {
                on_close();
                model.clone()
            },
            PanelMenuMsg::TablesChanged => Model {
                tables: Rc::new(workspace.open_hosted_tables()),
                ..model.clone()
            },
        }
    });

    let tables_sub = workspace
        .hosted_tables_changed()
        .add_notify_listener(&Callback::from({
            let link = link.clone();
            move |()| link.send(PanelMenuMsg::TablesChanged)
        }));

    let (x, y) = untracked(|| {
        let props = props.get();
        (props.x, props.y)
    });

    let anchor = session_anchor(presentation.viewer_elem(), x, y);
    scope.on_cleanup({
        let anchor = anchor.clone();
        move || {
            drop(tables_sub);
            anchor.remove();
        }
    });

    let menu = Menu {
        props,
        workspace,
        presentation,
        anchor,
        model: model.clone(),
        link,
    };

    html! {
        for picker in Some(model.picker()) {
            {..match picker {
                Some(kind) => menu.picker_view(kind),
                None => menu.menu_view(),
            }}
        }
    }
}

impl Menu {
    fn menu_view(&self) -> View {
        let props = untracked(|| self.props.get());
        let link = &self.link;
        let on_close: Rc<dyn Fn()> = Rc::new({
            let link = link.clone();
            move || link.send(PanelMenuMsg::MenuClosed)
        });

        let item = |label: &str, on_select: Rc<dyn Fn()>, disabled: bool| {
            MenuEntry::Item(MenuItem {
                label: label.to_owned(),
                on_select,
                disabled,
                title: None,
            })
        };

        let cmd = |cmd: PanelCommand| -> Rc<dyn Fn()> {
            let link = link.clone();
            Rc::new(move || link.send(PanelMenuMsg::Command(cmd.clone())))
        };

        let new_submenu = || Rc::new(vec![MenuEntry::Custom(self.new_submenu_body())]);
        let builtin: Vec<MenuEntry> = match (props.chrome.as_ref(), props.panel_id.as_deref()) {
            (Some(chrome), panel_id) => {
                let duplicate = chrome.column.as_ref().map(|column| {
                    item(
                        "Duplicate",
                        cmd(PanelCommand::DuplicateColumn(
                            column.index,
                            column.name.clone(),
                        )),
                        false,
                    )
                });

                let fill = chrome
                    .column
                    .as_ref()
                    .filter(|column| column.is_fillable)
                    .map(|column| {
                        item(
                            "Fill Empty",
                            cmd(PanelCommand::FillColumns(column.name.clone())),
                            false,
                        )
                    });

                let close = match chrome.surface {
                    ChromeSurface::WorkspaceSettings => Some((
                        "Close Workspace Settings",
                        PanelCommand::CloseWorkspaceSettings,
                    )),
                    ChromeSurface::ColumnSettings => {
                        Some(("Close Column Settings", PanelCommand::CloseColumnSettings))
                    },
                    ChromeSurface::StatusBar if !props.is_settings_open => None,
                    ChromeSurface::PanelSettings | ChromeSurface::StatusBar => {
                        Some(("Close Panel Settings", PanelCommand::ClosePanelSettings))
                    },
                    ChromeSurface::Layout => None,
                }
                .map(|(label, close)| item(label, cmd(close), false));

                let new = MenuEntry::Submenu {
                    label: "New".to_owned(),
                    on_select: panel_id.map(|_| cmd(PanelCommand::New)),
                    entries: new_submenu(),
                };

                duplicate
                    .into_iter()
                    .chain(fill)
                    .chain([new])
                    .chain(close)
                    .collect()
            },
            (None, None) => vec![MenuEntry::Submenu {
                label: "New".to_owned(),
                on_select: None,
                entries: new_submenu(),
            }],
            (None, Some(panel_id)) => {
                let is_master = self.workspace.is_master(&PanelId::from(panel_id));
                let panel = self.workspace.panel(&PanelId::from(panel_id));
                let can_derive = panel
                    .as_ref()
                    .is_some_and(|x| can_derive_view(&x.session, &x.renderer));

                let errored = panel
                    .as_ref()
                    .is_some_and(|x| panel_state(&x.session, &x.renderer) == StatusState::Errored);

                let is_active = self.workspace.active_id() == Some(PanelId::from(panel_id));
                let column_settings = props
                    .commands
                    .column
                    .clone()
                    .filter(|column| !is_active || props.open_column.as_ref() != Some(column))
                    .map(|column| {
                        item(
                            format!("\"{column}\' Settings").as_str(),
                            cmd(PanelCommand::ColumnSettings(column)),
                            errored,
                        )
                    });

                let panel_settings = (!is_active || !props.is_settings_open)
                    .then(|| item("Panel Settings", cmd(PanelCommand::PanelSettings), false));

                let mut entries: Vec<MenuEntry> =
                    column_settings.into_iter().chain(panel_settings).collect();

                if !entries.is_empty() {
                    entries.push(MenuEntry::Separator);
                }

                let open_picker = |kind: PickerKind| -> Rc<dyn Fn()> {
                    let link = link.clone();
                    Rc::new(move || link.send(PanelMenuMsg::OpenPicker(kind)))
                };

                entries
                    .into_iter()
                    .chain([
                        MenuEntry::Submenu {
                            label: "New".to_owned(),
                            on_select: Some(cmd(PanelCommand::New)),
                            entries: new_submenu(),
                        },
                        item("Duplicate", cmd(PanelCommand::Duplicate), errored),
                        item("Derive Table", cmd(PanelCommand::Derive), !can_derive),
                        item("Reset", cmd(PanelCommand::Reset), errored),
                        item("Export", open_picker(PickerKind::Export), errored),
                        item("Copy", open_picker(PickerKind::Copy), errored),
                        if props.maximized {
                            item("Restore", cmd(PanelCommand::Restore), false)
                        } else {
                            item("Maximize", cmd(PanelCommand::Maximize), false)
                        },
                        item(
                            if is_master { "Detail" } else { "Master" },
                            cmd(PanelCommand::ToggleMaster),
                            errored,
                        ),
                        item("Close", cmd(PanelCommand::Close), false),
                    ])
                    .collect()
            },
        };

        let on_pick: Rc<dyn Fn(String)> = Rc::new({
            let link = link.clone();
            move |key| link.send(PanelMenuMsg::Custom(key))
        });

        let mut custom = spec_entries(&on_pick, &props.commands.commands);
        if !custom.is_empty() {
            custom.push(MenuEntry::Separator);
        }

        let entries = Rc::new(custom.into_iter().chain(builtin).collect::<Vec<_>>());
        let anchor = self.anchor.clone();
        html! {
            <Modal
                tag="perspective-context-menu"
                sheet={StyleSurface::ContextMenu.static_sheet()}
                target={move || Some(anchor.clone())}
                own_focus={true}
                on_close={on_close.clone()}
            >
                <ContextMenu entries={entries.clone()} on_close={on_close.clone()} />
            </Modal>
        }
    }

    /// The "New" hover sub-menu's body, the shared [`NewPanelMenu`].
    fn new_submenu_body(&self) -> Rc<dyn Fn() -> View> {
        let menu = self.clone();
        Rc::new(move || {
            let panels = Rc::new(
                menu.workspace
                    .panel_ids()
                    .into_iter()
                    .filter_map(|id| {
                        let panel = menu.workspace.panel(&id)?;
                        let title = panel.session.get_title().filter(|t| !t.is_empty());
                        Some((id.as_str().to_owned(), title))
                    })
                    .collect::<Vec<_>>(),
            );

            let callback: Rc<dyn Fn(NewPanelPick)> = Rc::new({
                let link = menu.link.clone();
                move |pick: NewPanelPick| {
                    let cmd = match pick {
                        NewPanelPick::FromTable { client, table } => {
                            PanelMenuMsg::Command(PanelCommand::NewFrom { client, table })
                        },
                        NewPanelPick::FromPanel(id) => {
                            PanelMenuMsg::Command(PanelCommand::NewFromPanel(id))
                        },
                    };

                    link.send(cmd);
                    link.send(PanelMenuMsg::MenuClosed);
                }
            });

            let on_delete: Rc<dyn Fn(String)> = Rc::new({
                let workspace = menu.workspace.clone();
                move |name: String| {
                    let workspace = workspace.clone();
                    let effect = workspace.effects().guard();
                    ApiFuture::spawn(async move {
                        let _effect = effect;
                        delete_derived(&workspace, &name).await
                    });
                }
            });

            let model = menu.model.clone();
            html! {
                <NewPanelMenu
                    tables={move || Some(model.tables())}
                    panels={panels}
                    callback={callback}
                    derived={derived_counts(&menu.workspace)}
                    on_delete={on_delete}
                />
            }
        })
    }

    /// Export/Copy format-picker spawned in place of the context menu, anchored
    /// at the same cursor anchor and reusing the status bar's dropdown
    /// components.
    fn picker_view(&self, kind: PickerKind) -> View {
        let panel_id = untracked(|| self.props.get().panel_id);
        let Some(panel) = panel_id
            .as_deref()
            .and_then(|id| self.workspace.panel(&PanelId::from(id)))
        else {
            return View::default();
        };

        let on_close: Rc<dyn Fn()> = Rc::new({
            let link = self.link.clone();
            move || link.send(PanelMenuMsg::ClosePicker)
        });

        let anchor = self.anchor.clone();
        let target = move || Some(anchor.clone());
        let presentation = self.presentation.clone();
        let session = panel.session.clone();
        let renderer = panel.renderer;
        let workspace = self.workspace.clone();
        let link = self.link.clone();
        match kind {
            PickerKind::Export => {
                let engines = {
                    clone!(session, renderer);
                    move || Engines {
                        session: session.clone(),
                        renderer: renderer.clone(),
                    }
                };

                let callback: Rc<dyn Fn(ExportFile)> = Rc::new(move |file: ExportFile| {
                    if file.name.is_empty() {
                        return;
                    }

                    clone!(session, renderer, presentation, workspace, link);
                    ApiFuture::spawn(async move {
                        let blob = export_method_to_blob(
                            &session,
                            &renderer,
                            &presentation,
                            &workspace,
                            file.method,
                        )
                        .await?;

                        download(&file.as_filename(renderer.is_chart()), &blob)?;
                        link.send(PanelMenuMsg::ClosePicker);
                        Ok(())
                    });
                });

                html! {
                    <Modal
                        tag="perspective-export-menu"
                        sheet={StyleSurface::DropdownMenu.static_sheet()}
                        target={target}
                        own_focus={true}
                        on_close={on_close}
                    >
                        <ExportDropDownMenu engines={engines.clone()} callback={callback.clone()} />
                    </Modal>
                }
            },
            PickerKind::Copy => {
                let shown = {
                    clone!(renderer);
                    move || renderer.clone()
                };

                let callback: Rc<dyn Fn(ExportFile)> = Rc::new(move |file: ExportFile| {
                    let task = copy_method_to_clipboard(
                        &session,
                        &renderer,
                        &presentation,
                        &workspace,
                        file.method,
                    );

                    clone!(link);
                    ApiFuture::spawn(async move {
                        task.await?;
                        link.send(PanelMenuMsg::ClosePicker);
                        Ok(())
                    });
                });

                html! {
                    <Modal
                        tag="perspective-copy-menu"
                        sheet={StyleSurface::DropdownMenu.static_sheet()}
                        target={target}
                        own_focus={true}
                        on_close={on_close}
                    >
                        <CopyDropDownMenu renderer={shown.clone()} callback={callback.clone()} />
                    </Modal>
                }
            },
        }
    }
}
