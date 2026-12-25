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

fn offers_aggregate(metadata: &SessionMetadata, column: &str, aggregate: &str) -> bool {
    let Some(features) = metadata.get_features() else {
        return false;
    };

    let mut options = features.aggregates.iter().filter(|(coltype, _)| {
        metadata
            .get_column_table_type(column)
            .is_none_or(|x| x as u32 == **coltype)
    });

    options.any(|(_, x)| {
        x.aggregates
            .iter()
            .any(|y| y.name == aggregate && y.args.is_empty())
    })
}

pub trait AggregateHintsUpdate {
    /// Write the aggregate `to` suggests for each column this update places in
    /// a new slot, replacing any aggregate of a column it adds, and for a
    /// column already placed only the one `from` suggested for the slot it
    /// left.
    fn set_update_aggregate_hints(
        &mut self,
        metadata: &SessionMetadata,
        current: &ViewConfig,
        from: Option<&PluginStaticConfig>,
        to: &PluginStaticConfig,
    );
}

impl AggregateHintsUpdate for ViewConfigUpdate {
    fn set_update_aggregate_hints(
        &mut self,
        metadata: &SessionMetadata,
        current: &ViewConfig,
        from: Option<&PluginStaticConfig>,
        to: &PluginStaticConfig,
    ) {
        let columns = self.columns.as_ref().unwrap_or(&current.columns);
        let mut aggregates = self
            .aggregates
            .clone()
            .unwrap_or_else(|| current.aggregates.clone());

        let mut changed = false;
        for (index, name) in columns.iter().enumerate() {
            let (Some(name), Some(hint)) = (name, to.column_aggregate(index)) else {
                continue;
            };

            let was = current
                .columns
                .iter()
                .position(|x| x.as_ref() == Some(name));

            let left = from
                .zip(was)
                .map(|(from, was)| (from.column_slot(was), from.column_aggregate(was)));

            if left.is_some_and(|(slot, _)| slot == to.column_slot(index)) {
                continue;
            }

            let is_replaceable = match aggregates.get(name) {
                _ if was.is_none() => true,
                None => true,
                Some(Aggregate::SingleAggregate(x)) => {
                    x.as_str() != hint && left.and_then(|(_, left)| left) == Some(x.as_str())
                },
                Some(Aggregate::MultiAggregate(..)) => false,
            };

            if !is_replaceable {
                continue;
            }

            if offers_aggregate(metadata, name, hint) {
                aggregates.insert(name.clone(), Aggregate::SingleAggregate(hint.to_owned()));
                changed = true;
            } else {
                tracing::warn!(
                    "Aggregate \"{hint}\" is not available for column \"{name}\", using its \
                     default"
                );

                changed |= aggregates.remove(name).is_some();
            }
        }

        if changed {
            self.aggregates = Some(aggregates);
        }
    }
}
