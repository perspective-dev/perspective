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

//! The workspace panel's Tables tab, listing each `Client`'s hosted `Table`s
//! with their status and lineage.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use perspective_client::JoinType;
use perspective_js::utils::*;
use perspective_ui::{
    Dispatch, Dyn, Scope, Store, View, after_commit, component, foreign, html, untracked,
};
use wasm_bindgen::JsCast;
use web_sys::{Element, Event, InputEvent, MouseEvent};

use super::join_form::{JoinField, JoinForm, input_value, join_type_name};
use super::table_rows::{TableKind, table_rows};
use crate::components::view_label::ViewLabels;
use crate::queries::{ClientStatus, StatusError, StatusState, WorkspaceStatus};
use crate::tasks::{
    WorkspaceHost, create_join, create_table_panel, delete_derived, delete_join, reconnect_client,
    refresh_listings,
};
use crate::ui::reducer::reducer;
use crate::ui::widgets::{ControlGroup, ErrorDialog};
use crate::ui::{intl_content_style, markdown_fragment};
use crate::utils::Callback;

pub enum TablesTabMsg {
    /// A `Client`'s listing or a table's consumers changed.
    Changed,

    /// A `Client` was loaded.
    ClientRegistered,

    /// The status, the panels or the active panel changed.
    Shown,
    Reconnect(String),

    /// Create a panel for the `Table` (second) of the `Client` (first).
    NewPanel(String, String),

    /// Show or hide the description of the `Table` (second) of the `Client`
    /// (first).
    ToggleInfo(String, String),

    /// Show or hide the descriptions of the named `Client` and its server.
    ToggleClientInfo(String),

    /// Show the descriptions of the named `Client` and its server.
    ShowClientInfo(String),
    Delete(String),
    Failed(String),
    OpenJoin(String),
    CloseJoin,
    JoinInput(JoinField, String),

    /// The columns of the `Table` named by the first field resolved.
    JoinColumns(String, Vec<String>),
    SubmitJoin,
    JoinFinished(Result<(), String>),
}

#[derive(Clone, PartialEq)]
struct Row {
    name: String,
    kind: &'static str,
    padding: usize,
    consumers: usize,
    has_new: bool,
    has_delete: bool,
    has_info: bool,

    /// The description, while it is shown.
    description: Option<String>,
}

#[derive(Clone, PartialEq)]
struct PanelRow {
    id: String,
    text: String,
    is_active: bool,
    is_disabled: bool,
}

#[derive(Clone, PartialEq)]
struct Join {
    tables: Vec<String>,
    columns: Vec<String>,
    left: String,
    right: String,
    on: String,
    right_on: String,
    join_type: &'static str,
    name: String,
    error: Option<String>,
    can_submit: bool,
}

#[derive(Clone, PartialEq)]
struct Section {
    name: String,
    status: &'static str,
    server: Option<String>,
    has_info: bool,

    /// The `Client`'s and server's descriptions, while they are shown.
    descriptions: Vec<String>,
    is_info_expanded: bool,
    is_default: bool,
    is_lost: bool,
    panel_count: usize,
    error: Option<StatusError>,
    can_reconnect: bool,
    listing_error: Option<String>,
    is_loading: bool,
    panels: Vec<PanelRow>,
    rows: Vec<Row>,
    join: Option<Join>,
}

#[derive(Clone, Default, perspective_ui::Store)]
struct Model {
    join: Option<JoinForm>,
    error: Option<String>,

    /// The (`Client`, `Table`) names whose descriptions are shown.
    expanded: BTreeSet<(String, String)>,

    /// The `Client` names whose (and whose server's) descriptions are shown.
    expanded_clients: BTreeSet<String>,
    clients: Rc<Vec<Rc<Section>>>,
}

/// What the tab's messages are handled with.
#[derive(Clone)]
struct Tables {
    host: WorkspaceHost,
    status: Dyn<WorkspaceStatus>,
    panels: Dyn<ViewLabels>,
    active_panel: Dyn<Option<String>>,
}

impl Tables {
    fn fetch_columns(&self, link: &Dispatch<TablesTabMsg>, client: &str, table: String) {
        let Some(client) = self.host.workspace.client(client) else {
            return;
        };

        let link = link.clone();
        ApiFuture::spawn(async move {
            let columns = client.open_table(table.clone()).await?.columns().await?;
            link.send(TablesTabMsg::JoinColumns(table, columns));
            Ok(())
        });
    }

    fn client_tables(&self, client: &str) -> Vec<String> {
        self.host
            .workspace
            .client_listing(client)
            .tables
            .unwrap_or_default()
    }

    fn section(&self, model: &Model, client: &ClientStatus, orphans: bool) -> Section {
        let workspace = &self.host.workspace;
        let listing = workspace.client_listing(&client.name);
        let has_actions = client.is_open && listing.error.is_none();
        let is_listed = !client.is_open || listing.error.is_none();
        let tables = listing
            .tables
            .clone()
            .filter(|_| is_listed)
            .unwrap_or_default();

        let derived = workspace.derived_configs();
        let pending = workspace.derived_pending().into_keys().collect();
        let joins = workspace.joins().into_keys().collect();
        let rows = table_rows(&tables, &derived, &pending, &joins, orphans && is_listed)
            .into_iter()
            .map(|row| {
                let consumers = workspace.table_consumers(&row.name);
                let description = listing
                    .metadata
                    .get(&row.name)
                    .and_then(|x| x.description.clone());

                let key = (client.name.clone(), row.name.clone());
                let is_expanded = model.expanded.contains(&key);
                Row {
                    kind: row.kind.class(),
                    padding: 8 + 12 * row.depth,
                    consumers,
                    has_new: has_actions && row.kind != TableKind::Pending,
                    has_delete: has_actions && row.kind.is_owned() && consumers == 0,
                    has_info: description.is_some(),
                    description: description.filter(|_| is_expanded),
                    name: row.name,
                }
            })
            .collect();

        let status = match client.state() {
            StatusState::Errored => "errored",
            StatusState::Loading => "loading",
            StatusState::Pending => "pending",
            StatusState::Updating => "updating",
            StatusState::Normal | StatusState::Uninitialized => "connected",
        };

        let active = self.active_panel.get();
        let panels = self
            .panels
            .get()
            .iter()
            .filter(|view| client.panels.iter().any(|x| x.as_str() == view.id))
            .map(|view| PanelRow {
                id: view.id.clone(),
                text: view.title.clone().unwrap_or_else(|| view.id.clone()),
                is_active: active.as_deref() == Some(view.id.as_str()),
                is_disabled: !(client.is_open && view.derivable),
            })
            .collect();

        let join = model
            .join
            .as_ref()
            .filter(|form| form.client == client.name)
            .map(|form| Join {
                tables: self.client_tables(&form.client),
                columns: form.columns.clone(),
                left: form.left.clone(),
                right: form.right.clone(),
                on: form.on.clone(),
                right_on: form.right_on.clone(),
                join_type: join_type_name(form.join_type),
                name: form.name.clone(),
                error: form.error.clone(),
                can_submit: form.is_valid() && has_actions && !form.submitting,
            });

        let descriptions = [
            client.description.clone(),
            listing.server_description.clone(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();

        let has_info = !descriptions.is_empty();
        let is_info_expanded = has_info && model.expanded_clients.contains(&client.name);
        Section {
            name: client.name.clone(),
            status,
            server: listing.server_name.clone(),
            has_info,
            descriptions: if is_info_expanded {
                descriptions
            } else {
                vec![]
            },
            is_info_expanded,
            is_default: client.is_default,
            is_lost: !client.is_open,
            panel_count: client.panels.len(),
            error: client.error.clone(),
            can_reconnect: client.can_reconnect,
            listing_error: listing.error.clone().filter(|_| client.is_open),
            is_loading: client.is_open && listing.tables.is_none() && listing.error.is_none(),
            panels,
            rows,
            join,
        }
    }

    /// Every `Client`'s section, sharing with `previous` those which did not
    /// change.
    fn clients(&self, model: &Model, previous: &Rc<Vec<Rc<Section>>>) -> Rc<Vec<Rc<Section>>> {
        let clients = self
            .status
            .get()
            .clients
            .iter()
            .enumerate()
            .map(|(index, client)| {
                let section = self.section(model, client, index == 0);
                match previous.iter().find(|x| x.name == section.name) {
                    Some(same) if **same == section => same.clone(),
                    _ => Rc::new(section),
                }
            })
            .collect::<Vec<_>>();

        let is_same = clients.len() == previous.len()
            && clients
                .iter()
                .zip(previous.iter())
                .all(|(a, b)| Rc::ptr_eq(a, b));

        if is_same {
            previous.clone()
        } else {
            Rc::new(clients)
        }
    }

    fn update(&self, model: &Model, msg: TablesTabMsg, link: &Dispatch<TablesTabMsg>) -> Model {
        let mut next = model.clone();
        let workspace = &self.host.workspace;
        match msg {
            TablesTabMsg::Changed => {
                next.expanded.retain(|(client, table)| {
                    workspace
                        .client_listing(client)
                        .metadata
                        .get(table)
                        .is_some_and(|x| x.description.is_some())
                });

                next.expanded_clients.retain(|name| {
                    workspace.client(name).is_some_and(|client| {
                        client.get_metadata().description.is_some()
                            || workspace.client_listing(name).server_description.is_some()
                    })
                });
            },
            TablesTabMsg::Shown => {},
            TablesTabMsg::ToggleClientInfo(client) => {
                if !next.expanded_clients.remove(&client) {
                    next.expanded_clients.insert(client);
                }
            },
            TablesTabMsg::ShowClientInfo(client) => {
                next.expanded_clients.insert(client);
            },
            TablesTabMsg::ToggleInfo(client, table) => {
                let key = (client, table);
                if !next.expanded.remove(&key) {
                    next.expanded.insert(key);
                }
            },
            TablesTabMsg::ClientRegistered => refresh_listings(workspace),
            TablesTabMsg::NewPanel(client, table) => {
                next.error = None;
                let host = self.host.clone();
                let open = host
                    .workspace
                    .client(&client)
                    .filter(|x| x.connection().is_open());

                match open {
                    None => {
                        next.error = Some(format!("`Client` \"{client}\" is not connected"));
                    },
                    Some(client) => {
                        let link = link.clone();
                        let effect = host.workspace.effects().guard();
                        ApiFuture::spawn(async move {
                            let _effect = effect;
                            if let Err(err) = create_table_panel(&host, client, table).await {
                                link.send(TablesTabMsg::Failed(format!("{err}")));
                            }

                            Ok(())
                        });
                    },
                }
            },
            TablesTabMsg::Reconnect(client) => {
                let host = self.host.clone();
                let effect = host.workspace.effects().guard();
                ApiFuture::spawn(async move {
                    let _effect = effect;
                    let _ = reconnect_client(&host.workspace, &host.presentation, &client).await;
                    Ok(())
                });
            },
            TablesTabMsg::Delete(name) => {
                next.error = None;
                let workspace = workspace.clone();
                let link = link.clone();
                let effect = workspace.effects().guard();
                ApiFuture::spawn(async move {
                    let _effect = effect;
                    let result = if workspace.is_derived(&name) {
                        delete_derived(&workspace, &name).await
                    } else {
                        delete_join(&workspace, &name).await
                    };

                    if let Err(err) = result {
                        link.send(TablesTabMsg::Failed(format!("{err}")));
                    }

                    Ok(())
                });
            },
            TablesTabMsg::Failed(error) => next.error = Some(error),
            TablesTabMsg::OpenJoin(client) => {
                let tables = self.client_tables(&client);
                let form = JoinForm::new(client, &tables);
                self.fetch_columns(link, &form.client, form.left.clone());
                next.join = Some(form);
            },
            TablesTabMsg::CloseJoin => next.join = None,
            TablesTabMsg::JoinInput(field, value) => {
                if let Some(form) = next.join.as_mut()
                    && let Some(left) = form.input(field, value)
                {
                    let client = form.client.clone();
                    self.fetch_columns(link, &client, left);
                }
            },
            TablesTabMsg::JoinColumns(table, columns) => {
                if let Some(form) = next.join.as_mut() {
                    form.set_columns(&table, columns);
                }
            },
            TablesTabMsg::SubmitJoin => {
                if let Some(form) = next.join.as_mut() {
                    let spec = form.submit();
                    let client = form.client.clone();
                    let workspace = workspace.clone();
                    let link = link.clone();
                    let effect = workspace.effects().guard();
                    ApiFuture::spawn(async move {
                        let _effect = effect;
                        let result = create_join(&workspace, &client, spec).await;
                        link.send(TablesTabMsg::JoinFinished(
                            result.map(|_| ()).map_err(|err| format!("{err}")),
                        ));

                        Ok(())
                    });
                }
            },
            TablesTabMsg::JoinFinished(Ok(())) => next.join = None,
            TablesTabMsg::JoinFinished(Err(error)) => {
                if let Some(form) = next.join.as_mut() {
                    form.fail(error);
                }
            },
        }

        next.clients = self.clients(&next, &model.clients);
        next
    }
}

/// The tab's model, and where its messages are sent.
#[derive(Clone)]
struct Tab {
    model: Store<Model>,
    link: Dispatch<TablesTabMsg>,
}

impl Tab {
    fn client_names(&self) -> Vec<String> {
        self.model
            .clients()
            .iter()
            .map(|x| x.name.clone())
            .collect()
    }

    fn find(&self, name: &str) -> Option<Rc<Section>> {
        self.model
            .clients()
            .iter()
            .find(|x| x.name == name)
            .cloned()
    }

    fn row(&self, client: &str, name: &str) -> Option<Row> {
        self.find(client)?
            .rows
            .iter()
            .find(|x| x.name == name)
            .cloned()
    }

    fn panel(&self, client: &str, id: &str) -> Option<PanelRow> {
        self.find(client)?
            .panels
            .iter()
            .find(|x| x.id == id)
            .cloned()
    }

    /// A value read from the model, which changes only when it differs.
    fn shown<T: PartialEq + Clone + 'static>(&self, f: impl Fn(&Tab) -> T + 'static) -> Dyn<T> {
        let tab = self.clone();
        let memo = Scope::current().memo(move || f(&tab));
        Dyn::new(move || memo.get())
    }
}

fn label(var: &str) -> String {
    intl_content_style(var)
}

fn markdown(text: &str) -> View {
    foreign(&markdown_fragment(text))
}

#[component]
pub fn TablesTab(
    host: WorkspaceHost,
    status: Dyn<WorkspaceStatus>,
    panels: Dyn<ViewLabels>,
    active_panel: Dyn<Option<String>>,
    on_close_panel: Rc<dyn Fn(String)>,
    on_activate_panel: Rc<dyn Fn(String)>,
) -> View {
    let scope = Scope::current();
    let tables = Tables {
        host,
        status,
        panels,
        active_panel,
    };

    let workspace = &tables.host.workspace;
    refresh_listings(workspace);
    let (model, link) = reducer(&scope, Model::default(), {
        let tables = tables.clone();
        move |model: &Model, msg, link| untracked(|| tables.update(model, msg, link))
    });

    link.send(TablesTabMsg::Shown);
    let changed = Callback::from({
        let link = link.clone();
        move |()| link.send(TablesTabMsg::Changed)
    });

    let registered = Callback::from({
        let link = link.clone();
        move |()| link.send(TablesTabMsg::ClientRegistered)
    });

    let subs = vec![
        workspace
            .hosted_tables_changed()
            .add_notify_listener(&changed),
        workspace
            .client_registered()
            .add_notify_listener(&registered),
        workspace.bindings_changed().add_notify_listener(&changed),
    ];

    scope.on_cleanup(move || drop(subs));
    scope.effect({
        let tables = tables.clone();
        let link = link.clone();
        let is_built = Cell::new(false);
        move || {
            tables.status.get();
            tables.panels.get();
            tables.active_panel.get();
            if is_built.replace(true) {
                let link = link.clone();
                after_commit(move || link.send(TablesTabMsg::Shown));
            }
        }
    });

    let tab = Tab { model, link };
    let actions = PanelActions {
        on_close_panel,
        on_activate_panel,
    };

    html! {
        <div id="workspace-tables-overflow" class="scrollable">
            <div id="workspace-tables" class="sidebar_column">
                if tab.model.error().is_some() {
                    <div id="workspace-tables-error" class="error">{ tab.model.error() }</div>
                }
                if tab.model.clients().is_empty() {
                    <span style={label("tables-no-clients")} class={"no-results ws-label"} />
                }
                for name in tab.client_names() {
                    <ClientSection tab={tab.clone()} name={name} actions={actions.clone()} />
                }
            </div>
        </div>
    }
}

#[derive(Clone)]
struct PanelActions {
    on_close_panel: Rc<dyn Fn(String)>,
    on_activate_panel: Rc<dyn Fn(String)>,
}

fn panel_ids(section: &Dyn<Option<Rc<Section>>>) -> Vec<String> {
    let section = section.get();
    section
        .iter()
        .flat_map(|x| x.panels.iter().map(|x| x.id.clone()))
        .collect()
}

fn table_names(section: &Dyn<Option<Rc<Section>>>) -> Vec<String> {
    let section = section.get();
    section
        .iter()
        .flat_map(|x| x.rows.iter().map(|x| x.name.clone()))
        .collect()
}

#[component]
fn ClientSection(tab: Tab, name: String, actions: PanelActions) -> View {
    let section = tab.shown({
        let name = name.clone();
        move |tab| tab.find(&name)
    });

    let _on_join = {
        let tab = tab.clone();
        let name = name.clone();
        move |_: MouseEvent| tab.link.send(TablesTabMsg::OpenJoin(name.clone()))
    };

    let summary: Rc<dyn Fn() -> View> = Rc::new({
        let tab = tab.clone();
        let name = name.clone();
        let section = section.clone();
        move || {
            html! {
                <ClientSummary
                    tab={tab.clone()}
                    name={name.clone()}
                    section={section.clone()}
                />
            }
        }
    });

    let class = section.clone();
    let group = name.clone();
    html! {
        <ControlGroup
            group_key={group}
            class={
                move || {
                    if class.get().is_some_and(|x| x.is_lost) {
                        "ws-client is-lost".to_owned()
                    } else {
                        "ws-client".to_owned()
                    }
                }
            }
            open={true}
            summary={summary.clone()}
        >
            if section.get().is_some_and(|x| x.is_info_expanded) {
                <div class="ws-client-description">
                    match section.get().map(|x| x.descriptions.clone()).unwrap_or_default() {
                        descriptions => {
                            for index in 0..descriptions.len() {
                                {..markdown(&descriptions[index])}
                            }
                        }
                    }
                </div>
            }
            match section.get().and_then(|x| x.error.clone().map(|error| (error, x.can_reconnect))) {
                Some((error, can_reconnect)) => {
                    <ErrorDialog
                        class="ws-client-error"
                        error={error}
                        on_reconnect?={can_reconnect.then(|| {
                            let tab = tab.clone();
                            let name = name.clone();
                            Rc::new(move || tab.link.send(TablesTabMsg::Reconnect(name.clone())))
                                as Rc<dyn Fn()>
                        })}
                    />
                }
                None => {}
            }
            if section.get().is_some_and(|x| x.listing_error.is_some()) {
                <div class="ws-client-listing-error error">
                    { section.get().and_then(|x| x.listing_error.clone()) }
                </div>
            }
            if section.get().is_some_and(|x| x.is_loading) {
                <span
                    style={label("tables-loading")}
                    class={"ws-client-loading no-results ws-label"}
                />
            }
            if section.get().is_some_and(|x| !x.panels.is_empty()) {
                <div class="ws-views">
                    <span style={label("views")} class={"ws-section-label ws-label"} />
                    for id in panel_ids(&section) {
                        <ViewRow
                            tab={tab.clone()}
                            client={name.clone()}
                            id={id}
                            actions={actions.clone()}
                        />
                    }
                </div>
            }
            if section.get().is_some_and(|x| !x.rows.is_empty()) {
                <div class="ws-tables">
                    <span style={label("tables-tab")} class={"ws-section-label ws-label"} />
                    for table in table_names(&section) {
                        <TableRowView tab={tab.clone()} client={name.clone()} table={table} />
                    }
                </div>
            } else {
                <span style={label("no-table")} class={"ws-section-label ws-label"} />
            }
            if section.get().is_some_and(|x| x.join.is_some()) {
                <JoinView tab={tab.clone()} client={name.clone()} />
            }
        </ControlGroup>
    }
}

#[component]
fn ClientSummary(tab: Tab, name: String, section: Dyn<Option<Rc<Section>>>) -> View {
    html! {
        <span
            class={format!(
                "ws-client-status {}",
                section.get().map(|x| x.status).unwrap_or_default()
            )}
        />
        <span title={name.clone()} class={"ws-client-name"}>{ name.clone() }</span>
        if section.get().is_some_and(|x| x.server.is_some()) {
            <span title={section.get().and_then(|x| x.server.clone())} class={"ws-client-server"}>
                { section.get().and_then(|x| x.server.clone()) }
            </span>
        }
        if section.get().is_some_and(|x| x.has_info) {
            <span
                title="Description"
                onclick={
                    let tab = tab.clone();
                    let name = name.clone();
                    move |event: MouseEvent| {
                        event.prevent_default();
                        event.stop_propagation();
                        let closed = event
                            .target()
                            .and_then(|x| x.dyn_into::<Element>().ok())
                            .and_then(|x| x.closest("details").ok().flatten())
                            .filter(|x| !x.has_attribute("open"));

                        let name = name.clone();
                        match closed {
                            Some(details) => {
                                let _ = details.set_attribute("open", "");
                                tab.link.send(TablesTabMsg::ShowClientInfo(name));
                            },
                            None => tab.link.send(TablesTabMsg::ToggleClientInfo(name)),
                        }
                    }
                }
                class={if section.get().is_some_and(|x| x.is_info_expanded) {
                    "ws-client-info is-expanded"
                } else {
                    "ws-client-info"
                }}
            />
        }
        if section.get().is_some_and(|x| x.is_default) {
            <span style={label("client-default")} class={"ws-client-default ws-label"} />
        }
        if section.get().is_some_and(|x| x.panel_count > 0) {
            <span class="ws-client-panels">{ section.get().map(|x| x.panel_count) }</span>
        }
    }
}

#[component]
fn ViewRow(tab: Tab, client: String, id: String, actions: PanelActions) -> View {
    let row = tab.shown({
        let id = id.clone();
        move |tab| tab.panel(&client, &id)
    });

    let PanelActions {
        on_close_panel,
        on_activate_panel,
    } = actions;

    html! {
        <div
            data-panel={id.clone()}
            class={
                let row = row.get();
                let mut class = "ws-view".to_owned();
                if row.as_ref().is_some_and(|x| x.is_disabled) {
                    class.push_str(" is-disabled");
                }

                if row.as_ref().is_some_and(|x| x.is_active) {
                    class.push_str(" is-active");
                }

                class
            }
        >
            <span
                title={row.get().map(|x| x.text)}
                onclick={
                    let id = id.clone();
                    let on_activate_panel = on_activate_panel.clone();
                    move |_: MouseEvent| on_activate_panel(id.clone())
                }
                class={"ws-view-activate"}
            >
                if row.get().is_some_and(|x| x.is_active) {
                    <span class="ws-view-active" />
                } else {
                    <span class="ws-table-spacer" />
                }
                <span class="ws-table-name">{ row.get().map(|x| x.text) }</span>
            </span>
            <span
                title="Close this panel"
                onclick={
                    let id = id.clone();
                    let on_close_panel = on_close_panel.clone();
                    move |_: MouseEvent| on_close_panel(id.clone())
                }
                class="ws-view-close"
            />
        </div>
    }
}

#[component]
fn TableRowView(tab: Tab, client: String, table: String) -> View {
    let row = tab.shown({
        let client = client.clone();
        let table = table.clone();
        move |tab| tab.row(&client, &table)
    });

    html! {
        <div
            data-table={table.clone()}
            style={row.get().map(|x| format!("padding-left:{}px", x.padding))}
            class={
                let row = row.get();
                let mut class = "ws-table".to_owned();
                if let Some(row) = row {
                    class.push(' ');
                    class.push_str(row.kind);
                    if row.has_info {
                        class.push_str(" has-info");
                    }

                    if row.description.is_some() {
                        class.push_str(" is-expanded");
                    }
                }

                class
            }
        >
            if row.get().is_some_and(|x| x.has_new) {
                <span
                    title="New panel"
                    onclick={
                        let tab = tab.clone();
                        let client = client.clone();
                        let table = table.clone();
                        move |_: MouseEvent| {
                            tab.link
                                .send(TablesTabMsg::NewPanel(client.clone(), table.clone()))
                        }
                    }
                    class="ws-table-new"
                />
            } else {
                <span class="ws-table-spacer" />
            }
            <span title={table.clone()} class={"ws-table-name"}>{ table.clone() }</span>
            if row.get().is_some_and(|x| x.consumers > 0) {
                <span class="ws-table-consumers">{ row.get().map(|x| x.consumers) }</span>
            }
            if row.get().is_some_and(|x| x.has_info) {
                <span
                    title="Description"
                    onclick={
                        let tab = tab.clone();
                        let client = client.clone();
                        let table = table.clone();
                        move |_: MouseEvent| {
                            tab.link
                                .send(TablesTabMsg::ToggleInfo(client.clone(), table.clone()))
                        }
                    }
                    class="ws-table-info"
                />
            }
            if row.get().is_some_and(|x| x.has_delete) {
                <span
                    title="Delete this table"
                    onclick={
                        let tab = tab.clone();
                        let table = table.clone();
                        move |_: MouseEvent| tab.link.send(TablesTabMsg::Delete(table.clone()))
                    }
                    class="ws-table-delete"
                />
            }
        </div>
        if row.get().is_some_and(|x| x.description.is_some()) {
            <div
                data-table={table.clone()}
                style={row.get().map(|x| format!("margin-left:{}px", x.padding))}
                class={"ws-table-description"}
            >
                match row.get().and_then(|x| x.description).unwrap_or_default() {
                    description => {
                        {..markdown(&description)}
                    }
                }
            </div>
        }
    }
}

#[component]
fn JoinView(tab: Tab, client: String) -> View {
    let join = tab.shown(move |tab| tab.find(&client).and_then(|x| x.join.clone()));

    let select = |field: JoinField| {
        let tab = tab.clone();
        move |event: Event| {
            tab.link
                .send(TablesTabMsg::JoinInput(field, input_value(&event)))
        }
    };

    let typed = |field: JoinField| {
        let tab = tab.clone();
        move |event: InputEvent| {
            tab.link
                .send(TablesTabMsg::JoinInput(field, input_value(event.as_ref())))
        }
    };

    let on_left = select(JoinField::Left);
    let on_right = select(JoinField::Right);
    let on_on = select(JoinField::On);
    let on_type = select(JoinField::Type);
    let on_right_on = typed(JoinField::RightOn);
    let on_name = typed(JoinField::Name);
    let types = [JoinType::Inner, JoinType::Left, JoinType::Outer].map(join_type_name);
    let get = Dyn::new(move || {
        join.get().unwrap_or(Join {
            tables: vec![],
            columns: vec![],
            left: String::new(),
            right: String::new(),
            on: String::new(),
            right_on: String::new(),
            join_type: "inner",
            name: String::new(),
            error: None,
            can_submit: false,
        })
    });

    html! {
        <div id="workspace-join-form" class="ws-join-form">
            <label style={label("join-left")} class={"ws-label"} />
            <select id="workspace-join-left" onchange={on_left}>
                for value in get.get().tables {
                    <option
                        value={value.clone()}
                        selected={(get.get().left == value).then_some("selected")}
                    >
                        { value }
                    </option>
                }
            </select>
            <label style={label("join-right")} class={"ws-label"} />
            <select id="workspace-join-right" onchange={on_right}>
                for value in get.get().tables {
                    <option
                        value={value.clone()}
                        selected={(get.get().right == value).then_some("selected")}
                    >
                        { value }
                    </option>
                }
            </select>
            <label style={label("join-on")} class={"ws-label"} />
            <select id="workspace-join-on" onchange={on_on}>
                for value in get.get().columns {
                    <option
                        value={value.clone()}
                        selected={(get.get().on == value).then_some("selected")}
                    >
                        { value }
                    </option>
                }
            </select>
            <label style={label("join-right-on")} class={"ws-label"} />
            <input
                id="workspace-join-right-on"
                prop:value={get.get().right_on}
                placeholder={get.get().on}
                oninput={on_right_on}
            />
            <label style={label("join-type")} class={"ws-label"} />
            <select id="workspace-join-type" onchange={on_type}>
                for name in types {
                    <option
                        value={name}
                        selected={(get.get().join_type == name).then_some("selected")}
                    >
                        { name }
                    </option>
                }
            </select>
            <label style={label("join-name")} class={"ws-label"} />
            <input id="workspace-join-name" prop:value={get.get().name} oninput={on_name} />
            if get.get().error.is_some() {
                <div id="workspace-join-error" class="error">{ get.get().error }</div>
            }
            <div class="sidebar-controls">
                <button
                    id="workspace-join-create"
                    style={label("join-create")}
                    onclick={
                        let tab = tab.clone();
                        move |_: MouseEvent| tab.link.send(TablesTabMsg::SubmitJoin)
                    }
                    disabled={(!get.get().can_submit).then_some("disabled")}
                    class={"ws-label"}
                />
                <button
                    id="workspace-join-cancel"
                    style={label("join-cancel")}
                    onclick={
                        let tab = tab.clone();
                        move |_: MouseEvent| tab.link.send(TablesTabMsg::CloseJoin)
                    }
                    class={"ws-label"}
                />
            </div>
        </div>
    }
}
