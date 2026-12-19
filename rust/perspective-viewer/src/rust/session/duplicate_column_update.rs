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

use perspective_client::config::*;

use super::SessionMetadata;
use super::aggregate_hints_update::*;
use crate::config::PluginStaticConfig;

pub trait DuplicateColumnUpdate {
    /// Create an update for this `ViewConfig` which adds a duplicate of the
    /// column `source` to `columns` at `index`.
    fn create_duplicate_column_update(
        &self,
        source: &str,
        index: usize,
        metadata: &SessionMetadata,
        config_static: &PluginStaticConfig,
    ) -> ViewConfigUpdate;

    /// Create an update for this `ViewConfig` which adds a duplicate of the
    /// column `source` to each empty positional slot of `columns`.
    fn create_fill_columns_update(
        &self,
        source: &str,
        metadata: &SessionMetadata,
        config_static: &PluginStaticConfig,
    ) -> ViewConfigUpdate;

    /// The positional slots of `columns` which hold no column.
    fn empty_column_slots(&self, config_static: &PluginStaticConfig)
    -> impl Iterator<Item = usize>;

    /// The index in `columns` which takes a duplicate of the column at
    /// `index`.
    fn duplicate_column_index(&self, index: usize, config_static: &PluginStaticConfig) -> usize;
}

impl DuplicateColumnUpdate for ViewConfig {
    fn create_duplicate_column_update(
        &self,
        source: &str,
        index: usize,
        metadata: &SessionMetadata,
        config_static: &PluginStaticConfig,
    ) -> ViewConfigUpdate {
        let is_column = |name: &str| {
            metadata.get_column_table_type(name).is_some()
                || self.expressions.contains_key(name)
                || self.windows.contains_key(name)
        };

        let base = source
            .rsplit_once(' ')
            .filter(|(base, n)| {
                !n.is_empty() && n.bytes().all(|x| x.is_ascii_digit()) && is_column(base)
            })
            .map_or(source, |(base, _)| base);

        let window = self.windows.get(source);
        let expression = self
            .expressions
            .get(source)
            .cloned()
            .unwrap_or_else(|| format!("\"{source}\""));

        let is_unused_duplicate = |name: &str| {
            let is_same = match window {
                Some(window) => self.windows.get(name) == Some(window),
                None => self.expressions.get(name) == Some(&expression),
            };

            is_same && !self.columns.iter().flatten().any(|x| x == name)
        };

        let (alias, is_new) = (1..)
            .map(|i| format!("{base} {i}"))
            .find_map(|name| {
                if !is_column(&name) {
                    Some((name, true))
                } else if is_unused_duplicate(&name) {
                    Some((name, false))
                } else {
                    None
                }
            })
            .unwrap();

        let mut update = ViewConfigUpdate::default();
        match window {
            _ if !is_new => {},
            Some(window) => {
                let mut windows = self.windows.clone();
                windows.insert(alias.clone(), window.clone());
                update.windows = Some(windows);
            },
            None => {
                let mut expressions = self.expressions.clone();
                expressions.insert(&Expression::new(
                    Some(alias.as_str().into()),
                    expression.into(),
                ));

                update.expressions = Some(expressions);
            },
        }

        let is_aggregate_kept = !is_new && self.aggregates.contains_key(&alias);
        if !is_aggregate_kept && let Some(aggregate) = self.aggregates.get(source) {
            let mut aggregates = self.aggregates.clone();
            aggregates.insert(alias.clone(), aggregate.clone());
            update.aggregates = Some(aggregates);
        }

        let mut columns = self.columns.clone();
        let is_to_empty = columns.get(index).is_some_and(|x| x.is_none());
        if config_static.is_swap(index) || is_to_empty {
            if index >= columns.len() {
                columns.resize(index + 1, None);
            }

            columns[index] = Some(alias);
        } else {
            columns.insert(index.min(columns.len()), Some(alias));
        }

        update.columns = Some(columns);
        update.set_update_aggregate_hints(metadata, self, Some(config_static), config_static);
        update
    }

    fn create_fill_columns_update(
        &self,
        source: &str,
        metadata: &SessionMetadata,
        config_static: &PluginStaticConfig,
    ) -> ViewConfigUpdate {
        let mut config = self.clone();
        let mut update = ViewConfigUpdate::default();
        for index in self.empty_column_slots(config_static) {
            let next =
                config.create_duplicate_column_update(source, index, metadata, config_static);

            config.apply_update(next.clone());
            update.columns = next.columns.or(update.columns);
            update.expressions = next.expressions.or(update.expressions);
            update.windows = next.windows.or(update.windows);
            update.aggregates = next.aggregates.or(update.aggregates);
        }

        update
    }

    fn empty_column_slots(
        &self,
        config_static: &PluginStaticConfig,
    ) -> impl Iterator<Item = usize> {
        (0..config_static.positional_columns())
            .filter(|i| self.columns.get(*i).is_none_or(|x| x.is_none()))
    }

    fn duplicate_column_index(&self, index: usize, config_static: &PluginStaticConfig) -> usize {
        if !config_static.is_swap(index) {
            return index + 1;
        }

        let positional = config_static.positional_columns();
        (index + 1..positional)
            .find(|i| self.columns.get(*i).is_none_or(|x| x.is_none()))
            .unwrap_or(positional)
    }
}
