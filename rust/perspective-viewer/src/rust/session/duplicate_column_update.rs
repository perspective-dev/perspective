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
use crate::config::PluginStaticConfig;

#[extend::ext(name = DuplicateColumnUpdate)]
pub impl ViewConfig {
    /// Create an update for this `ViewConfig` which adds a duplicate of the
    /// column `source` to `columns` at `index`.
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

        let alias = (1..)
            .map(|i| format!("{base} {i}"))
            .find(|name| !is_column(name))
            .unwrap();

        let mut update = ViewConfigUpdate::default();
        if let Some(window) = self.windows.get(source) {
            let mut windows = self.windows.clone();
            windows.insert(alias.clone(), window.clone());
            update.windows = Some(windows);
        } else {
            let expression = self
                .expressions
                .get(source)
                .cloned()
                .unwrap_or_else(|| format!("\"{source}\""));

            let mut expressions = self.expressions.clone();
            expressions.insert(&Expression::new(
                Some(alias.as_str().into()),
                expression.into(),
            ));

            update.expressions = Some(expressions);
        }

        if let Some(aggregate) = self.aggregates.get(source) {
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
        update
    }

    /// The index in `columns` which takes a duplicate of the column at
    /// `index`.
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
