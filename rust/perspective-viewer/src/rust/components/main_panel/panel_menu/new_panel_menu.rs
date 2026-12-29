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
use web_sys::MouseEvent;

/// A pick in the "New" menu: a fresh panel on a hosted `Table`, or a copy of
/// an existing panel (the same operation as the context menu's "Duplicate").
#[derive(Clone, PartialEq)]
pub enum NewPanelPick {
    FromTable { client: String, table: String },
    FromPanel(String),
}

/// `(client name, its hosted table names)` per open client, as
/// `Workspace::open_hosted_tables` lists them.
pub type HostedTables = Rc<Vec<(String, Vec<String>)>>;

/// `(panel id, title)` per panel, in layout-insertion order.
pub type PanelLabels = Rc<Vec<(String, Option<String>)>>;

/// Consumer count per derived `Table` name, which marks those rows and gates
/// their delete affordance.
pub type DerivedCounts = Rc<std::collections::BTreeMap<String, usize>>;

/// One row of the tables list.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Row {
    Loading,
    Empty,
    Client(String),
    Table {
        client: String,
        table: String,
        consumers: Option<usize>,
    },
}

fn rows(tables: &Option<HostedTables>, derived: &DerivedCounts) -> Vec<Row> {
    match tables {
        None => vec![Row::Loading],
        Some(clients) if clients.iter().all(|(_, tables)| tables.is_empty()) => vec![Row::Empty],
        Some(clients) => {
            let multi = clients.len() > 1;
            clients
                .iter()
                .flat_map(|(client, tables)| {
                    multi
                        .then(|| Row::Client(client.clone()))
                        .into_iter()
                        .chain(tables.iter().map(|table| Row::Table {
                            client: client.clone(),
                            table: table.clone(),
                            consumers: derived.get(table).copied(),
                        }))
                })
                .collect()
        },
    }
}

fn pick(f: impl Fn() + 'static) -> impl Fn(MouseEvent) {
    move |_: MouseEvent| f()
}

/// The "New" menu body shared by the status bar dropdown and the context
/// menu's "New" flyout.
#[component]
pub fn NewPanelMenu(
    tables: Dyn<Option<HostedTables>>,
    panels: PanelLabels,
    callback: Rc<dyn Fn(NewPanelPick)>,
    derived: Option<DerivedCounts>,
    on_delete: Option<Rc<dyn Fn(String)>>,
) -> View {
    let derived = derived.unwrap_or_default();

    let table_rows = move || rows(&tables.get(), &derived);
    let row_view = {
        let callback = callback.clone();
        move |row: Row| match row {
            Row::Loading => html! { <span class="no-results">"Loading..."</span> },
            Row::Empty => html! { <span class="no-results">"No tables"</span> },
            Row::Client(client) => {
                html! { <span class="dropdown-group-sublabel">{ client.clone() }</span> }
            },
            Row::Table {
                client,
                table,
                consumers,
            } => {
                let onmousedown = {
                    let callback = callback.clone();
                    let table = table.clone();
                    pick(move || {
                        callback(NewPanelPick::FromTable {
                            client: client.clone(),
                            table: table.clone(),
                        })
                    })
                };

                let class = if consumers.is_some() {
                    "dropdown-menu-item is-derived"
                } else {
                    "dropdown-menu-item"
                };

                let count = consumers.filter(|x| *x > 0);
                let delete = on_delete
                    .clone()
                    .filter(|_| consumers == Some(0))
                    .map(|cb| {
                        let table = table.clone();
                        let on_delete = move |event: MouseEvent| {
                            event.prevent_default();
                            event.stop_propagation();
                            cb(table.clone());
                        };

                        html! {
                            <span
                                title="Delete this derived table"
                                onmousedown={on_delete}
                                onclick={|event: MouseEvent| event.stop_propagation()}
                                class="derived_delete"
                            />
                        }
                    });

                html! {
                    <span onmousedown={onmousedown} class={class}>
                        <span title={table.clone()} class={"dropdown-menu-label"}>
                            { table.clone() }
                        </span>
                        if let Some(count) = count {
                            <span class="derived_consumers">{ count.to_string() }</span>
                        }
                        {..delete}
                    </span>
                }
            },
        }
    };

    let panel_view = move |id: String, title: Option<String>| {
        let label = title.unwrap_or_else(|| id.clone());
        let onmousedown = {
            let callback = callback.clone();
            pick(move || callback(NewPanelPick::FromPanel(id.clone())))
        };

        html! {
            <span onmousedown={onmousedown} class="dropdown-menu-item">
                <span title={label.clone()} class={"dropdown-menu-label"}>{ label.clone() }</span>
            </span>
        }
    };

    let no_panels = panels.is_empty();
    html! {
        <div class="new-panel-menu">
            <span data-label="new-from-table" class="dropdown-group-label" />
            <div class="dropdown-group-container">
                for row in table_rows() {
                    {..row_view(row)}
                }
            </div>
            <span data-label="new-from-panel" class="dropdown-group-label" />
            <div class="dropdown-group-container">
                if no_panels {
                    <span class="no-results">"No panels"</span>
                } else {
                    for (id, title) in (*panels).clone() {
                        {..panel_view(id, title)}
                    }
                }
            </div>
        </div>
    }
}

/// Consumer counts for every derived `Table` the workspace owns.
pub fn derived_counts(workspace: &crate::workspace::Workspace) -> DerivedCounts {
    std::rc::Rc::new(
        workspace
            .derived_names()
            .into_iter()
            .map(|name| {
                let count = workspace.derived_consumers(&name);
                (name, count)
            })
            .collect(),
    )
}
