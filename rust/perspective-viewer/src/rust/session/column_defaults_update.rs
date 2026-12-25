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

use std::iter::IntoIterator;

use perspective_client::config::viewer::{OptionalUpdate, ViewerViewConfigUpdate};
use perspective_client::config::*;
use serde::Serialize;

use super::aggregate_hints_update::*;
use super::metadata::*;
use crate::config::PluginStaticConfig;
use crate::utils::IteratorExt;

fn resolve<T: Clone>(update: OptionalUpdate<T>, default: T) -> Option<T> {
    match update {
        OptionalUpdate::Missing => None,
        OptionalUpdate::SetDefault => Some(default),
        OptionalUpdate::Update(value) => Some(value),
    }
}

/// Drop a requested mode which is not `accepted`, with a warning, then replace
/// a `current` mode which is not `accepted` either.
fn coerce_mode<T: Copy + PartialEq + Serialize>(
    key: &str,
    update: &mut Option<T>,
    current: T,
    accepted: &[T],
    plugin: &str,
) {
    let rejected = update.take_if(|mode| !accepted.contains(mode));
    if !accepted.contains(&update.unwrap_or(current)) {
        *update = accepted.first().copied();
    }

    if let Some(mode) = rejected
        && mode != update.unwrap_or(current)
    {
        tracing::warn!(
            "Dropping `{key}`: {} is not supported by plugin \"{plugin}\" with this server",
            serde_json::json!(mode)
        );
    }
}

pub trait ViewerViewConfigUpdateExt {
    /// This update as a [`ViewConfigUpdate`], each `null` key taking the value
    /// a new panel on `plugin` and `metadata`'s table would.
    fn resolve(
        self,
        metadata: &SessionMetadata,
        plugin: Option<&PluginStaticConfig>,
    ) -> ViewConfigUpdate;
}

impl ViewerViewConfigUpdateExt for ViewerViewConfigUpdate {
    fn resolve(
        self,
        metadata: &SessionMetadata,
        plugin: Option<&PluginStaticConfig>,
    ) -> ViewConfigUpdate {
        let mut advised = ViewConfigUpdate::default();
        let advises = matches!(self.columns, OptionalUpdate::SetDefault)
            || matches!(self.group_rollup_mode, OptionalUpdate::SetDefault)
            || matches!(self.split_rollup_mode, OptionalUpdate::SetDefault);

        if advises && let Some(plugin) = plugin {
            advised.set_update_column_defaults(metadata, &ViewConfig::default(), &[], plugin);
        }

        let ViewConfig {
            group_by,
            split_by,
            sort,
            filter,
            group_rollup_mode,
            split_rollup_mode,
            filter_op,
            expressions,
            windows,
            columns,
            aggregates,
            group_by_depth,
        } = ViewConfig::default();

        ViewConfigUpdate {
            group_by: resolve(self.group_by, group_by),
            split_by: resolve(self.split_by, split_by),
            columns: resolve(self.columns, advised.columns.unwrap_or(columns)),
            filter: resolve(self.filter, filter),
            sort: resolve(self.sort, sort),
            expressions: resolve(self.expressions, expressions),
            windows: resolve(self.windows, windows),
            aggregates: resolve(self.aggregates, aggregates),
            group_by_depth: match self.group_by_depth {
                OptionalUpdate::Update(depth) => Some(depth),
                OptionalUpdate::Missing | OptionalUpdate::SetDefault => group_by_depth,
            },
            filter_op: resolve(self.filter_op, filter_op),
            group_rollup_mode: resolve(
                self.group_rollup_mode,
                advised.group_rollup_mode.unwrap_or(group_rollup_mode),
            ),
            split_rollup_mode: resolve(
                self.split_rollup_mode,
                advised.split_rollup_mode.unwrap_or(split_rollup_mode),
            ),
        }
    }
}

pub trait ViewConfigUpdateExt {
    /// Coerce this update's `group_rollup_mode` / `split_rollup_mode` to one
    /// the plugin accepts (`PluginStaticConfig::*_rollup_modes`,
    /// feature-filtered). An absent mode counts as `current`'s committed mode
    /// for the acceptance check — `ViewConfig::apply_update` KEEPS the
    /// committed mode when the update's field is `None`, so acceptance must
    /// be judged against the mode that will actually be in effect. A
    /// hardcoded-default fallback here let a plugin swap silently retain a
    /// mode the new plugin excludes (e.g. Datagrid's `split_rollup_mode:
    /// "rollup"` surviving a `restore({plugin: "Y Bar"})` onto a flat-only
    /// chart).
    ///
    /// Split out of [`Self::set_update_column_defaults`] so same-plugin
    /// restores can enforce the mode WITHOUT the column-defaulting below —
    /// that path must not touch `columns` (it would drop non-numeric color
    /// slots from a partial restore).
    fn set_update_rollup_defaults(
        &mut self,
        metadata: &SessionMetadata,
        current: &ViewConfig,
        config_static: &PluginStaticConfig,
    );

    /// Appends additional columns to the `columns` field of this
    /// `ViewConfigUpdate` by picking appropriate new columns from the
    /// `SessionMetadata`, given the necessary column requirements of the
    /// plugin provided by a `PluginStaticConfig`. For example, an "X/Y
    /// Scatter" chart needs a minimum of 2 numeric columns to be
    /// drawable.
    fn set_update_column_defaults(
        &mut self,
        metadata: &SessionMetadata,
        current: &ViewConfig,
        columns: &[Option<String>],
        config_static: &PluginStaticConfig,
    );
}

impl ViewConfigUpdateExt for ViewConfigUpdate {
    fn set_update_rollup_defaults(
        &mut self,
        metadata: &SessionMetadata,
        current: &ViewConfig,
        config_static: &PluginStaticConfig,
    ) {
        let rollup_features = metadata
            .get_features()
            .map(|x| x.get_group_rollup_modes())
            .unwrap_or_default();

        let group_rollups = config_static.get_group_rollups(&rollup_features);
        coerce_mode(
            "group_rollup_mode",
            &mut self.group_rollup_mode,
            current.group_rollup_mode,
            &group_rollups,
            &config_static.name,
        );

        let flips_to_rollup = self.group_rollup_mode.unwrap_or(current.group_rollup_mode)
            == GroupRollupMode::Total
            && self.group_by.as_ref().is_some_and(|x| !x.is_empty());

        if flips_to_rollup
            && !group_rollups.is_empty()
            && !group_rollups.contains(&GroupRollupMode::Rollup)
        {
            match group_rollups.iter().find(|x| **x != GroupRollupMode::Total) {
                Some(mode) => self.group_rollup_mode = Some(*mode),
                None => self.group_by = None,
            }

            tracing::debug!("`group_by` needs a rollup mode the plugin does not accept");
        }

        let split_rollup_features = metadata
            .get_features()
            .map(|x| x.get_split_rollup_modes())
            .unwrap_or_default();

        let split_rollups = config_static.get_split_rollups(&split_rollup_features);
        coerce_mode(
            "split_rollup_mode",
            &mut self.split_rollup_mode,
            current.split_rollup_mode,
            &split_rollups,
            &config_static.name,
        );
    }

    fn set_update_column_defaults(
        &mut self,
        metadata: &SessionMetadata,
        current: &ViewConfig,
        columns: &[Option<String>],
        config_static: &PluginStaticConfig,
    ) {
        self.set_update_rollup_defaults(metadata, current, config_static);
        let places_columns = self.columns.is_none();
        if let (None, Some(min_cols)) = (&self.columns, config_static.min_config_columns) {
            let names_len = config_static.config_column_names.len();
            // first try to take 2 numeric columns from existing config
            let numeric_config_columns = columns
                .iter()
                .flatten()
                .filter(|x| {
                    matches!(
                        metadata.get_column_table_type(x),
                        Some(ColumnType::Float | ColumnType::Integer)
                    )
                })
                .take(min_cols)
                .cloned()
                .map(Some)
                .collect::<Vec<_>>();

            if numeric_config_columns.len() == min_cols {
                self.columns = Some(
                    numeric_config_columns
                        .into_iter()
                        .pad_using(names_len, |_| None)
                        .collect::<Vec<_>>(),
                );
            } else {
                // Append numeric columns from all columns and try again
                let config_columns = numeric_config_columns
                    .clone()
                    .into_iter()
                    .chain(
                        metadata
                            .get_table_columns()
                            .into_iter()
                            .flatten()
                            .filter(|x| {
                                !numeric_config_columns
                                    .iter()
                                    .any(|y| y.as_ref() == Some(*x))
                            })
                            .filter(|x| {
                                matches!(
                                    metadata.get_column_table_type(x),
                                    Some(ColumnType::Float | ColumnType::Integer)
                                )
                            })
                            .cloned()
                            .map(Some),
                    )
                    .take(min_cols)
                    .collect::<Vec<_>>();

                if config_columns.len() == min_cols {
                    self.columns = Some(
                        config_columns
                            .into_iter()
                            .pad_using(names_len, |_| None)
                            .collect::<Vec<_>>(),
                    );
                } else {
                    self.columns = Some(
                        metadata
                            .get_table_columns()
                            .into_iter()
                            .flatten()
                            .take(min_cols)
                            .cloned()
                            .map(Some)
                            .collect::<Vec<_>>(),
                    );
                }
            }
        } else if self.columns.is_none() {
            let mut columns = columns.to_vec();
            let initial_len = self.columns.as_ref().map(|x| x.len()).unwrap_or_default();
            if let Some(last_filled) = columns.iter().rposition(|x| x.is_some()) {
                columns.truncate(last_filled + 1);
                if !config_static.config_column_names.is_empty() {
                    let names_len = config_static.config_column_names.len();
                    columns = columns
                        .into_iter()
                        .enumerate()
                        .filter(|(idx, x)| *idx < names_len || x.is_some())
                        .map(|(_, x)| x)
                        .pad_using(names_len, |_| None)
                        .collect::<Vec<_>>();
                } else {
                    columns = columns
                        .into_iter()
                        .filter(|x| x.is_some())
                        .collect::<Vec<_>>();
                }
            }

            if initial_len != columns.len() {
                self.columns = Some(columns);
            }
        }

        if places_columns {
            self.set_update_aggregate_hints(metadata, current, None, config_static);
        }
    }
}
