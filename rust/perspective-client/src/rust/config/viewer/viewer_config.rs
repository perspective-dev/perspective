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

use std::collections::HashMap;
use std::ops::Deref;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    ColumnConfigUpdate, OptionalUpdate, PluginConfigUpdate, PluginUpdate, SettingsUpdate, TableRef,
    TableUpdate, ThemeUpdate, TitleUpdate, UnknownKeys, VersionUpdate,
};
use crate::config::{
    Aggregate, Expressions, Filter, FilterReducer, GroupRollupMode, Sort, SplitRollupMode,
    ViewConfig, ViewConfigUpdate, Windows,
};

/// Per-column plugin styling keyed by column name, each value opaque to the
/// viewer and shaped by the active plugin.
pub type ColumnConfigMap = HashMap<String, serde_json::Map<String, Value>>;

/// The message of the error raised when a panel is created without a `table`.
pub const CREATE_REQUIRES_TABLE: &str = "Cannot create a panel without a `table` — `load()` a \
                                         `Client` and include `table` in the config, or use \
                                         `addPanel()`";

/// Why a [`ViewerConfigUpdate`] could not become a panel's
/// [`ViewerConfigInitial`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ViewerConfigError {
    /// The update names no `table`.
    #[error("{}", CREATE_REQUIRES_TABLE)]
    CreateRequiresTable,

    /// The `table` is an inline derived-table definition which no restore
    /// boundary has resolved to a name.
    #[error("Unresolved inline derived table")]
    UnresolvedTableRef,
}

/// The state of an entire `<perspective-viewer>` element and its plugin: the
/// element-level `settings` flag plus the per-panel [`PanelViewerConfig`].
/// The split exists so the workspace config format can serialize panel
/// entries *without* a `settings` key (it is element-level state there,
/// carried by the top-level `active` field instead), while the single-panel
/// format flattens back to the legacy shape.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq, schemars::JsonSchema)]
#[schemars(rename = "ViewerConfig")]
pub struct ViewerConfig<V = String, T = TableRef> {
    /// Whether the settings sidebar is open.
    pub settings: bool,

    /// The `@perspective-dev/viewer` version that wrote this config,
    /// stamped on save and named in the error when such a config is rejected.
    /// Callers do not set it.
    pub version: V,

    /// The panel state.
    #[serde(flatten)]
    pub panel: PanelViewerConfig<T>,
}

/// The per-panel state of a [`ViewerConfig`] — everything except the
/// element-level `settings` flag and `version` stamp. This is the `panels`
/// entry type of the workspace config format.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq, schemars::JsonSchema)]
#[schemars(rename = "PanelViewerConfig")]
pub struct PanelViewerConfig<T = TableRef> {
    /// The `@perspective-dev/viewer` version that wrote this entry, which a
    /// saved workspace omits in favor of its own `version`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub version: Option<String>,

    /// Per-column styling, keyed by column name. The viewer treats the
    /// values as opaque — their shape is defined by the ACTIVE plugin,
    /// so a config written for one plugin may carry keys another
    /// ignores. Query the live shape with the `get_style_schema` agent
    /// tool, or the plugin's `column_config_schema()`.
    pub columns_config: ColumnConfigMap,

    /// Name of the visualization plugin, from the set registered on the
    /// page (the `list_plugins` agent tool, or the plugin picker). This
    /// also decides what the view fields MEAN visually: `columns` is
    /// positional and each plugin reads the positions differently, and
    /// `group_by`/`split_by` draw different things per plugin.
    pub plugin: String,

    /// Plugin-wide settings (as opposed to the per-column
    /// [`Self::columns_config`]). Opaque to the viewer and defined by
    /// the active plugin; see `get_style_schema`.
    pub plugin_config: serde_json::Map<String, Value>,

    /// The `Table` this panel renders: its hosted name in a
    /// [`WorkspaceConfig`](super::WorkspaceConfig) `panels` entry
    /// (`T = String`), and a [`TableRef`] — a name, or a recursively inlined
    /// derived-table definition — in the single-panel `save()` format.
    pub table: T,

    /// The name of the `Client` hosting `table`, present only when another
    /// loaded `Client` hosts a `Table` of the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,

    /// This panel's own theme NAME (e.g. `"Pro Dark"`) — not a CSS value.
    /// Valid names are the Perspective themes loaded on the page, which
    /// `resetThemes()` re-scans. Omitted when the panel follows the workspace
    /// theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,

    /// Panel title, shown in its tab. `None` renders the default title.
    pub title: Option<String>,

    /// The engine view config.
    #[serde(flatten)]
    pub view_config: ViewConfig,

    /// Rejects keys no field above consumed.
    #[serde(flatten, skip_serializing)]
    #[schemars(skip)]
    pub unknown: UnknownKeys,
}

impl<V, T> Deref for ViewerConfig<V, T> {
    type Target = PanelViewerConfig<T>;

    fn deref(&self) -> &Self::Target {
        &self.panel
    }
}

impl<T> PanelViewerConfig<T> {
    /// The same config with the `table` slot mapped, which is how the
    /// single-panel emitters convert a bound name to its inline form.
    pub fn map_table<U>(self, f: impl FnOnce(T) -> U) -> PanelViewerConfig<U> {
        PanelViewerConfig {
            version: self.version,
            columns_config: self.columns_config,
            plugin: self.plugin,
            plugin_config: self.plugin_config,
            table: f(self.table),
            client: self.client,
            theme: self.theme,
            title: self.title,
            view_config: self.view_config,
            unknown: self.unknown,
        }
    }
}

impl<V, T> ViewerConfig<V, T> {
    /// The same config with the `table` slot mapped.
    pub fn map_table<U>(self, f: impl FnOnce(T) -> U) -> ViewerConfig<V, U> {
        ViewerConfig {
            settings: self.settings,
            version: self.version,
            panel: self.panel.map_table(f),
        }
    }
}

/// An opaque plugin-defined settings value.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct PluginConfig(serde_json::Value);

impl Deref for PluginConfig {
    type Target = Value;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The `restore()` argument: a field-wise update of a panel's state, where an
/// absent or `undefined` key is unchanged, `null` resets and a value replaces.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema, PartialEq, Serialize)]
#[schemars(deny_unknown_fields)]
pub struct ViewerConfigUpdate {
    /// The `@perspective-dev/viewer` version a saved config was written
    /// by, named in the error when such a config is rejected. Omit it — the
    /// viewer stamps the current version on save.
    #[serde(default)]
    pub version: VersionUpdate,

    /// Name of the visualization plugin to switch to, from the set
    /// registered on the page (the `list_plugins` agent tool, or the
    /// plugin picker). Changing it changes what the view fields MEAN:
    /// `columns` is positional and every plugin reads the positions
    /// differently, and `group_by`/`split_by` draw different things per
    /// plugin — so read the new plugin's roles before writing `columns`
    /// for it.
    #[serde(default)]
    pub plugin: PluginUpdate,

    /// Panel title, shown in its tab. `null` restores the default
    /// title; omitting the field leaves the current one.
    #[serde(default)]
    pub title: TitleUpdate,

    /// The `Table` to render: a name as hosted on this panel's `Client`,
    /// or an inline derived-table definition to materialize (reusing a
    /// structurally identical derived `Table` when one exists). Rebinding
    /// an existing panel keeps the rest of the config, so column names
    /// that do not exist in the new table will fail validation.
    #[serde(default)]
    pub table: TableUpdate,

    /// The name of the `Client` hosting `table`, which qualifies only a
    /// `table` in the same update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,

    /// This panel's own theme NAME (e.g. `"Pro Dark"`) — not a CSS value.
    /// Valid names are the Perspective themes loaded on the page, re-scanned
    /// by `resetThemes()`. `null` makes the panel follow the workspace theme.
    #[serde(default)]
    pub theme: ThemeUpdate,

    /// Whether the settings sidebar is OPEN. Purely cosmetic chrome —
    /// it does not affect what the viewer renders, and it is
    /// element-level rather than per-panel.
    #[serde(default)]
    pub settings: SettingsUpdate,

    /// Plugin-wide settings (as opposed to the per-column
    /// [`Self::columns_config`]). The viewer passes these through
    /// opaquely — their valid keys are defined by the ACTIVE plugin and
    /// vary by plugin and by state, so query them with the
    /// `get_style_schema` agent tool rather than guessing.
    #[serde(default)]
    pub plugin_config: PluginConfigUpdate,

    /// Per-column styling — formatting, colors, and other per-column
    /// controls — keyed by column name. Opaque to the viewer and
    /// plugin-defined like [`Self::plugin_config`]; `get_style_schema`
    /// reports the valid keys for a given column under the active
    /// plugin.
    #[serde(default)]
    pub columns_config: ColumnConfigUpdate,

    /// The view config update.
    #[serde(flatten)]
    pub view_config: ViewerViewConfigUpdate,

    /// Rejects keys no field above consumed.
    #[serde(flatten, skip_serializing)]
    #[schemars(skip)]
    pub unknown: UnknownKeys,
}

/// The view config keys of a [`ViewerConfigUpdate`], each absent (unchanged),
/// `null` (reset) or a value (replaced), which the viewer resolves against the
/// panel's current state into a [`ViewConfigUpdate`].
#[derive(Clone, Debug, Default, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ViewerViewConfigUpdate {
    /// A group by _groups_ the dataset by the unique values of each column used
    /// as a group by - a close analogue in SQL to the `GROUP BY` statement.
    /// The underlying dataset is aggregated to show the values belonging to
    /// each group, and a total row is calculated for each group, showing
    /// the currently selected aggregated value (e.g. `sum`) of the column.
    /// Group by are useful for hierarchies, categorizing data and
    /// attributing values, i.e. showing the number of units sold based on
    /// State and City. In Perspective, group by are represented as an array
    /// of string column names to pivot, are applied in the order provided;
    /// For example, a group by of `["State", "City", "Postal Code"]` shows
    /// the values for each Postal Code, which are grouped by City,
    /// which are in turn grouped by State.
    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub group_by: OptionalUpdate<Vec<String>>,

    /// A split by _splits_ the dataset by the unique values of each column used
    /// as a split by. The underlying dataset is not aggregated, and a new
    /// column is created for each unique value of the split by. Each newly
    /// created column contains the parts of the dataset that correspond to
    /// the column header, i.e. a `View` that has `["State"]` as its split
    /// by will have a new column for each state. In Perspective, Split By
    /// are represented as an array of string column names to pivot.
    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub split_by: OptionalUpdate<Vec<String>>,

    /// The `columns` property specifies which columns should be included in the
    /// [`crate::View`]'s output. This allows users to show or hide a specific
    /// subset of columns, as well as control the order in which columns
    /// appear to the user. This is represented in Perspective as an array
    /// of string column names.
    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub columns: OptionalUpdate<Vec<Option<String>>>,

    /// The `filter` property specifies columns on which the query can be
    /// filtered, returning rows that pass the specified filter condition.
    /// This is analogous to the `WHERE` clause in SQL. There is no limit on
    /// the number of columns where `filter` is applied, but the resulting
    /// dataset is one that passes all the filter conditions, i.e. the
    /// filters are joined with an `AND` condition.
    ///
    /// Perspective represents `filter` as an array of arrays, with the values
    /// of each inner array being a string column name, a string filter
    /// operator, and a filter operand in the type of the column.
    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub filter: OptionalUpdate<Vec<Filter>>,

    /// The `sort` property specifies columns on which the query should be
    /// sorted, analogous to `ORDER BY` in SQL. A column can be sorted
    /// regardless of its data type, and sorts can be applied in ascending
    /// or descending order. Perspective represents `sort` as an array of
    /// arrays, with the values of each inner array being a string column
    /// name and a string sort direction. When `column-pivots` are applied,
    /// the additional sort directions `"col asc"` and `"col desc"` will
    /// determine the order of pivot columns groups.
    ///
    /// `sort` is the ONLY thing that orders a `View`'s rows — without it
    /// they keep the `Table`'s natural (insertion) order, which any
    /// consumer reading rows sequentially will reflect. Not to be
    /// confused with a window column's `order_by`, which orders rows
    /// WITHIN a window frame and does not reorder the `View`.
    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub sort: OptionalUpdate<Vec<Sort>>,

    /// The `expressions` property specifies _new_ columns in Perspective that
    /// are created using existing column values or arbitary scalar values
    /// defined within the expression. In `<perspective-viewer>`,
    /// expressions are added using the "New Column" button in the side
    /// panel.
    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub expressions: OptionalUpdate<Expressions>,

    /// The `windows` property declares ordered, partitioned rolling
    /// computations (moving aggregates, cumulative sums) as _new_ columns
    /// keyed by output alias (`{"name": {...spec}}`, symmetric with
    /// `expressions`), analogous to SQL window functions. See
    /// [`crate::config::WindowSpec`].
    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub windows: OptionalUpdate<Windows>,

    /// Aggregates perform a calculation over an entire column, and are
    /// displayed when one or more [Group By](#group-by) are applied to the
    /// `View`. Aggregates can be specified by the user, or Perspective will
    /// use the following sensible default aggregates based on column type:
    ///
    /// - "sum" for `integer` and `float` columns
    /// - "count" for all other columns
    ///
    /// Perspective provides a selection of aggregate functions that can be
    /// applied to columns in the `View` constructor using a dictionary of
    /// column name to aggregate function name.
    ///
    /// An aggregate also determines the column's RESULT TYPE, which need
    /// not match the input: `"count"` yields an `integer` whatever it
    /// counts, so a `date` column left on the default `"count"` is an
    /// `integer` in the resulting `View` — no longer a date. Set an
    /// aggregate that preserves the type (e.g. `"any"`, `"last"`) when
    /// the original type matters, such as a date used as a chart axis.
    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub aggregates: OptionalUpdate<HashMap<String, Aggregate>>,

    #[serde(default, skip_serializing)]
    pub group_by_depth: OptionalUpdate<u32>,

    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub filter_op: OptionalUpdate<FilterReducer>,

    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub group_rollup_mode: OptionalUpdate<GroupRollupMode>,

    #[serde(default, skip_serializing_if = "OptionalUpdate::is_missing")]
    pub split_rollup_mode: OptionalUpdate<SplitRollupMode>,
}

impl ViewerViewConfigUpdate {
    /// This update as a new panel's [`ViewConfigUpdate`], which has no prior
    /// state, so `null` and absent both mean default.
    pub fn into_initial(self) -> ViewConfigUpdate {
        ViewConfigUpdate {
            group_by: down(self.group_by),
            split_by: down(self.split_by),
            columns: down(self.columns),
            filter: down(self.filter),
            sort: down(self.sort),
            expressions: down(self.expressions),
            windows: down(self.windows),
            aggregates: down(self.aggregates),
            group_by_depth: down(self.group_by_depth),
            filter_op: down(self.filter_op),
            group_rollup_mode: down(self.group_rollup_mode),
            split_rollup_mode: down(self.split_rollup_mode),
        }
    }
}

impl From<ViewConfigUpdate> for ViewerViewConfigUpdate {
    fn from(value: ViewConfigUpdate) -> Self {
        ViewerViewConfigUpdate {
            group_by: up(value.group_by),
            split_by: up(value.split_by),
            columns: up(value.columns),
            filter: up(value.filter),
            sort: up(value.sort),
            expressions: up(value.expressions),
            windows: up(value.windows),
            aggregates: up(value.aggregates),
            group_by_depth: up(value.group_by_depth),
            filter_op: up(value.filter_op),
            group_rollup_mode: up(value.group_rollup_mode),
            split_rollup_mode: up(value.split_rollup_mode),
        }
    }
}

/// The initial configuration of a NEW panel (`addPanel`, `restore`'s
/// panel-creating upsert, `restoreWorkspace` `panels` entries). Unlike
/// [`ViewerConfigUpdate`] — a patch against existing state — creation has
/// no prior state: `table` is REQUIRED (a placed panel without a table
/// binding would be permanently blank), absent fields mean "default"
/// rather than "leave unchanged" (so no [`OptionalUpdate`] tri-state), and
/// there is no `settings` field (element-level, not per-panel).
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[schemars(deny_unknown_fields)]
pub struct ViewerConfigInitial {
    /// Name of the `Table` the new panel renders, as hosted on the
    /// `Client`. REQUIRED: a placed panel with no table binding would be
    /// permanently blank.
    pub table: String,

    /// The name of the `Client` hosting `table`, present only when another
    /// loaded `Client` hosts a `Table` of the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,

    /// The `@perspective-dev/viewer` version a saved config was written
    /// by. Omit it when creating a panel.
    pub version: Option<String>,

    /// Name of the visualization plugin, from the set registered on the
    /// page (the `list_plugins` agent tool, or the plugin picker).
    /// Decides what the view fields MEAN: `columns` is positional and
    /// every plugin reads the positions differently, and
    /// `group_by`/`split_by` draw different things per plugin. Absent
    /// uses the default plugin.
    pub plugin: Option<String>,

    /// Panel title, shown in its tab. Absent renders the default title.
    pub title: Option<String>,

    /// This panel's own theme NAME (e.g. `"Pro Dark"`) — not a CSS value.
    /// Valid names are the Perspective themes loaded on the page. Absent, the
    /// panel follows the workspace theme.
    pub theme: Option<String>,

    /// Plugin-wide settings (as opposed to the per-column
    /// [`Self::columns_config`]). Opaque to the viewer and defined by
    /// the ACTIVE plugin; query the valid keys with `get_style_schema`
    /// rather than guessing.
    pub plugin_config: Option<serde_json::Map<String, Value>>,

    /// Per-column styling — formatting, colors, and other per-column
    /// controls — keyed by column name. Plugin-defined like
    /// [`Self::plugin_config`]; see `get_style_schema`.
    pub columns_config: Option<ColumnConfigMap>,

    /// The engine view config update.
    #[serde(flatten)]
    pub view_config: ViewConfigUpdate,

    /// Rejects keys no field above consumed.
    #[serde(flatten, skip_serializing)]
    #[schemars(skip)]
    pub unknown: UnknownKeys,
}

impl ViewerConfigInitial {
    /// A default panel bound to `table`.
    pub fn new(table: impl Into<String>) -> Self {
        Self {
            table: table.into(),
            client: None,
            version: None,
            plugin: None,
            title: None,
            theme: None,
            plugin_config: None,
            columns_config: None,
            view_config: ViewConfigUpdate::default(),
            unknown: UnknownKeys,
        }
    }

    /// This config as an update which leaves an existing panel as a new one
    /// would be, by resetting every field it omits.
    pub fn into_replacement(self) -> ViewerConfigUpdate {
        let view = self.view_config;
        let view_config = ViewerViewConfigUpdate {
            group_by: view.group_by.into(),
            split_by: view.split_by.into(),
            columns: view.columns.into(),
            filter: view.filter.into(),
            sort: view.sort.into(),
            expressions: view.expressions.into(),
            windows: view.windows.into(),
            aggregates: view.aggregates.into(),
            group_by_depth: view.group_by_depth.into(),
            filter_op: view.filter_op.into(),
            group_rollup_mode: view.group_rollup_mode.into(),
            split_rollup_mode: view.split_rollup_mode.into(),
        };

        ViewerConfigUpdate {
            version: up(self.version),
            plugin: self.plugin.into(),
            title: self.title.into(),
            table: OptionalUpdate::Update(self.table.into()),
            client: self.client,
            theme: self.theme.into(),
            settings: OptionalUpdate::Missing,
            plugin_config: self.plugin_config.into(),
            columns_config: self.columns_config.into(),
            view_config,
            unknown: self.unknown,
        }
    }
}

fn up<T: Clone>(value: Option<T>) -> OptionalUpdate<T> {
    match value {
        Some(value) => OptionalUpdate::Update(value),
        None => OptionalUpdate::Missing,
    }
}

impl From<ViewerConfigInitial> for ViewerConfigUpdate {
    fn from(value: ViewerConfigInitial) -> Self {
        ViewerConfigUpdate {
            version: up(value.version),
            plugin: up(value.plugin),
            title: up(value.title),
            table: OptionalUpdate::Update(value.table.into()),
            client: value.client,
            theme: up(value.theme),
            settings: OptionalUpdate::Missing,
            plugin_config: up(value.plugin_config),
            columns_config: up(value.columns_config),
            view_config: value.view_config.into(),
            unknown: value.unknown,
        }
    }
}

fn down<T: Clone>(value: OptionalUpdate<T>) -> Option<T> {
    match value {
        OptionalUpdate::Update(value) => Some(value),
        OptionalUpdate::Missing | OptionalUpdate::SetDefault => None,
    }
}

impl TryFrom<ViewerConfigUpdate> for ViewerConfigInitial {
    type Error = ViewerConfigError;

    fn try_from(value: ViewerConfigUpdate) -> Result<Self, Self::Error> {
        let ViewerConfigUpdate {
            version,
            plugin,
            title,
            table,
            client,
            theme,
            settings: _settings,
            plugin_config,
            columns_config,
            view_config,
            unknown,
        } = value;

        let OptionalUpdate::Update(table) = table else {
            return Err(ViewerConfigError::CreateRequiresTable);
        };

        let table = table.name()?.to_owned();

        Ok(Self {
            table,
            client,
            version: down(version),
            plugin: down(plugin),
            title: down(title),
            theme: down(theme),
            plugin_config: down(plugin_config),
            columns_config: down(columns_config),
            view_config: view_config.into_initial(),
            unknown,
        })
    }
}

impl std::fmt::Display for ViewerConfigUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            serde_json::to_string(self).map_err(|_| std::fmt::Error)?
        )
    }
}
