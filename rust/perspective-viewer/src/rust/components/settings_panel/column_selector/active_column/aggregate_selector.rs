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

use std::collections::HashSet;
use std::rc::Rc;

use perspective_client::config::*;
use perspective_ui::{Dyn, Scope, View, component, html, untracked};

use crate::components::settings_panel::Engines;
use crate::session::*;
use crate::tasks::apply_and_render;
use crate::ui::form::{Select, SelectEntry};
use crate::utils::spawn_owned;

pub fn set_aggregate(engines: &Engines, column: &str, aggregate: Aggregate) {
    let Engines { session, renderer } = engines;
    let mut aggregates = session.store().peek().config.aggregates.clone();
    aggregates.insert(column.to_owned(), aggregate);
    let config = ViewConfigUpdate {
        aggregates: Some(aggregates),
        ..ViewConfigUpdate::default()
    };

    if let Ok(task) = apply_and_render(session, renderer, config) {
        spawn_owned("aggregate-selector", task);
    }
}

/// The aggregates `column` can have, in the order the dropdown lists them:
/// the plain ones, then each group of those which take a second column.
pub fn get_dropdown_aggregates(
    session: &Session,
    column: &str,
) -> Vec<(Option<String>, Aggregate)> {
    let aggregates = session
        .store()
        .metadata()
        .get_column_aggregates(column)
        .map(|x| x.collect::<Vec<_>>())
        .unwrap_or_default();

    let mut seen = HashSet::new();
    let multi_aggregates2 = aggregates
        .clone()
        .into_iter()
        .flat_map(|x| match x {
            Aggregate::MultiAggregate(x, _) => Some(x),
            _ => None,
        })
        .filter(|x| seen.insert(x.clone()))
        .flat_map(|x| {
            aggregates
                .iter()
                .filter(|y| {
                    matches!(
                        y,
                        Aggregate::MultiAggregate(z, _) if &x == z
                    )
                })
                .cloned()
                .map(|y| (Some(x.to_string()), y))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();

    aggregates
        .iter()
        .filter(|x| matches!(x, Aggregate::SingleAggregate(_)))
        .cloned()
        .map(|x| (None, x))
        .chain(multi_aggregates2)
        .collect::<Vec<_>>()
}

fn entries(aggregates: &[(Option<String>, Aggregate)]) -> Vec<SelectEntry> {
    let mut entries: Vec<SelectEntry> = vec![];
    for (group, aggregate) in aggregates {
        match (group, entries.last_mut()) {
            (None, _) => entries.push(SelectEntry::Option(aggregate.to_string())),
            (Some(group), Some(SelectEntry::Group(name, values))) if name == group => {
                values.push(aggregate.to_string())
            },
            (Some(group), _) => entries.push(SelectEntry::Group(group.clone(), vec![
                aggregate.to_string(),
            ])),
        }
    }

    entries
}

/// The aggregate of an active column, where the view is aggregated.
#[component]
pub fn AggregateSelector(column: String, engines: Dyn<Engines>) -> View {
    let scope = Scope::current();
    let aggregates = scope.memo({
        let engines = engines.clone();
        let column = column.clone();
        move || Rc::new(get_dropdown_aggregates(&engines.get().session, &column))
    });

    let aggregate = Dyn::new({
        let engines = engines.clone();
        let column = column.clone();
        move || {
            let config = engines.get().session.store().config();
            config.aggregates.get(&column).cloned()
        }
    });

    let selected = {
        let engines = engines.clone();
        let aggregate = aggregate.clone();
        let column = column.clone();
        move || {
            let metadata = engines.get().session.store().metadata();
            aggregate
                .get()
                .or_else(|| {
                    metadata.get_column_table_type(&column).and_then(|x| {
                        metadata.get_features().and_then(|y| {
                            y.aggregates.get(&(x as u32)).and_then(|z| {
                                z.aggregates
                                    .first()
                                    .map(|q| Aggregate::SingleAggregate(q.name.clone()))
                            })
                        })
                    })
                })
                .unwrap_or_else(|| Aggregate::SingleAggregate("".to_string()))
                .to_string()
        }
    };

    let label = move || {
        aggregate.get().as_ref().map(|x| match x {
            Aggregate::SingleAggregate(_) => "".to_string(),
            Aggregate::MultiAggregate(x, _) => x.to_string(),
        })
    };

    let values = {
        let aggregates = aggregates.clone();
        move || Rc::new(entries(&aggregates.get()))
    };

    let callback: Rc<dyn Fn(usize)> = Rc::new(move |index| {
        let picked = untracked(|| aggregates.get().get(index).map(|x| x.1.clone()));
        if let Some(aggregate) = picked {
            set_aggregate(&untracked(|| engines.get()), &column, aggregate);
        }
    });

    html! {
        <div class="aggregate-selector-wrapper">
            <Select
                wrapper_class="aggregate-selector"
                entries={values}
                label={label}
                selected={selected}
                on_select={callback}
            />
        </div>
    }
}
