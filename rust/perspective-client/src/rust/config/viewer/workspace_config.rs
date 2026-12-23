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

use std::collections::{BTreeMap, BTreeSet};

use super::css::CssKind;
use super::{
    OptionalUpdate, PanelViewerConfig, UnknownKeys, ViewerConfigError, ViewerConfigInitial,
    WorkspaceLayout,
};
use crate::config::{Filter, ViewConfig};

/// A derived `Table`'s definition: the `Table` its source `View` reads, and
/// the config of that `View`; generic over the `table` slot, which is a name
/// in the workspace `derived_tables` map and a recursive [`TableRef`] when
/// inlined in a single-panel config.
#[derive(Clone, Debug, PartialEq, schemars::JsonSchema, serde::Deserialize, serde::Serialize)]
#[schemars(inline, rename = "DerivedTableConfig")]
pub struct DerivedTableConfig<T = String> {
    /// The `Table` this derivation reads, which may itself be another
    /// derived `Table`.
    pub table: T,

    /// The name of the `Client` hosting `table`, present only when another
    /// loaded `Client` hosts a `Table` of the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,

    /// The source `View`'s config.
    #[serde(flatten)]
    pub view_config: ViewConfig,

    /// Rejects keys no field above consumed.
    #[serde(flatten, skip_serializing)]
    #[schemars(skip)]
    pub unknown: UnknownKeys,
}

/// What may occupy a `table` position in a single-panel config: a hosted
/// `Table`'s name, or an inline derived-table definition recursing through
/// its own `table` field until a concrete name.
#[derive(Clone, Debug, PartialEq, schemars::JsonSchema, serde::Serialize)]
#[serde(untagged)]
pub enum TableRef {
    /// A hosted `Table`'s name.
    Name(String),

    /// An inline derived-table definition.
    Derived(Box<DerivedTableConfig<TableRef>>),
}

impl Default for TableRef {
    fn default() -> Self {
        Self::Name(String::default())
    }
}

impl From<String> for TableRef {
    fn from(value: String) -> Self {
        Self::Name(value)
    }
}

impl TableRef {
    /// The concrete `Table` name, or an error for an inline definition which
    /// a restore boundary has not resolved.
    pub fn name(&self) -> Result<&str, ViewerConfigError> {
        match self {
            Self::Name(name) => Ok(name),
            Self::Derived(_) => Err(ViewerConfigError::UnresolvedTableRef),
        }
    }
}

impl<'de> serde::Deserialize<'de> for TableRef {
    /// Hand-written (not `untagged`) so a malformed inline definition
    /// reports its own error instead of "data did not match any variant".
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct TableRefVisitor;
        impl<'de> serde::de::Visitor<'de> for TableRefVisitor {
            type Value = TableRef;

            fn expecting(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                fmt.write_str("a table name or an inline derived table definition")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(TableRef::Name(value.to_owned()))
            }

            fn visit_map<A>(self, map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let config = <DerivedTableConfig<TableRef> as serde::Deserialize>::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?;

                Ok(TableRef::Derived(Box::new(config)))
            }
        }

        deserializer.deserialize_any(TableRefVisitor)
    }
}

/// The workspace config format (`{version, active?, layout, panels}`) —
/// the multi-panel counterpart of the single-panel [`ViewerConfig`] — as
/// emitted by `saveWorkspace()`.
///
/// - `panels` entries are [`PanelViewerConfig`]s: per-panel state only, no
///   `settings` key (element-level state) and no `version` of their own.
/// - `active` names the panel targeted by the *open* settings sidebar; it is
///   omitted when the sidebar is closed.
///
/// [`ViewerConfig`]: super::ViewerConfig
#[derive(Debug, PartialEq, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
pub struct WorkspaceConfig {
    /// The `@perspective-dev/viewer` version that wrote this workspace.
    pub version: String,

    /// The panel targeted by the open settings sidebar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,

    /// The theme name of the element's own interface, which a panel with no
    /// `theme` of its own also takes; omitted when it is the first registered
    /// theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,

    /// The panel arrangement, `{}` when there are no panels.
    pub layout: WorkspaceLayout,

    /// `BTreeMap` (not `HashMap`) so `save()` serializes panels in a
    /// DETERMINISTIC (sorted) key order — a fresh `HashMap` per call
    /// iterates in a per-instance random order, which made consecutive
    /// `save()` outputs byte-unstable.
    pub panels: BTreeMap<String, PanelViewerConfig<String>>,

    /// Named derived `Table`s, each a `View` of its `table` promoted to a
    /// `Table`. A `BTreeMap` for the same determinism reason as `panels`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub derived_tables: BTreeMap<String, DerivedTableConfig>,

    /// The element-level global (master/detail cross-) filters. A transient
    /// overlay on every detail panel's view — persisted here, never in a
    /// per-panel entry. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub global_filters: Vec<Filter>,

    /// The MASTER (filter-source) panels' ids, referencing `panels` keys.
    /// Roles are layout state (like the panel arrangement), so they persist;
    /// which master contributed which clause does not — restored
    /// `global_filters` are one unattributed bucket. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masters: Vec<String>,

    /// Named color-scale definitions shared by every panel: CSS custom
    /// property name (`--psp-user--<kind>-<name>`) → canonical CSS
    /// value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub palette: BTreeMap<String, String>,

    /// Rejects keys no field above consumed.
    #[serde(flatten, skip_serializing)]
    #[schemars(skip)]
    pub unknown: UnknownKeys,
}

/// The `restoreWorkspace()` argument: a field-wise update of the element's
/// workspace state, like [`ViewerConfigUpdate`] for a panel, where an absent
/// or `undefined` key is unchanged, `null` resets and a value replaces.
///
/// [`ViewerConfigUpdate`]: super::ViewerConfigUpdate
#[derive(schemars::JsonSchema, serde::Deserialize)]
#[schemars(deny_unknown_fields)]
pub struct WorkspaceConfigUpdate {
    /// The `@perspective-dev/viewer` version a saved workspace was written
    /// by, named in the error when such a workspace is rejected; `null` is
    /// ignored with a warning.
    #[serde(default)]
    pub version: OptionalUpdate<String>,

    /// The panel to activate with the settings sidebar open, by `panels` key
    /// or existing panel id; `null` closes the sidebar.
    #[serde(default)]
    pub active: OptionalUpdate<String>,

    /// The theme name of the element's own interface (status bar, settings
    /// panels, menus), which a panel with no `theme` of its own also takes;
    /// `null` selects the first registered theme.
    #[serde(default)]
    pub theme: OptionalUpdate<String>,

    /// The layout tree to stage, naming `panels` keys (or, without `panels`,
    /// existing panel ids) at most once; a panel it omits is dropped, and
    /// `{}` or `null` places none.
    #[serde(default)]
    pub layout: OptionalUpdate<WorkspaceLayout>,

    /// The complete replacement panel set, each [`ViewerConfigInitial`] entry
    /// creating a new panel (`{}` or `null` empties the element); absent keeps
    /// the existing panels.
    #[serde(default)]
    pub panels: OptionalUpdate<BTreeMap<String, ViewerConfigInitial>>,

    /// The complete replacement set of derived `Table`s, in any order (they
    /// are built parent-first); absent keeps the current ones, `{}` or `null`
    /// deletes them all.
    #[serde(default)]
    pub derived_tables: OptionalUpdate<BTreeMap<String, DerivedTableConfig>>,

    /// The element-level cross-filter set applied to every detail panel as
    /// one unattributed bucket, replacing the current set; `null` clears it.
    #[serde(default)]
    pub global_filters: OptionalUpdate<Vec<Filter>>,

    /// The master (filter-source) panels by `panels` key or existing panel
    /// id, unknown ids dropped with a warning; `null` demotes every panel.
    #[serde(default)]
    pub masters: OptionalUpdate<Vec<String>>,

    /// Named color-scale definitions applied to the host (see
    /// [`WorkspaceConfig::palette`]), replacing the previous palette; `null`
    /// clears it.
    #[serde(default)]
    pub palette: OptionalUpdate<BTreeMap<String, String>>,

    /// Rejects keys no field above consumed.
    #[serde(flatten)]
    #[schemars(skip)]
    pub unknown: UnknownKeys,
}

/// Why a [`WorkspaceConfigUpdate`] is not valid.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct WorkspaceConfigError {
    /// A JSON pointer to the value at fault.
    pub pointer: String,
    pub message: String,
}

impl WorkspaceConfigUpdate {
    /// This update as it applies after an `earlier` one whose panels it
    /// replaces.
    pub fn replacing(self, mut earlier: Self) -> Self {
        earlier.theme.merge(self.theme);
        earlier.derived_tables.merge(self.derived_tables);
        earlier.global_filters.merge(self.global_filters);
        earlier.palette.merge(self.palette);
        Self {
            theme: earlier.theme,
            derived_tables: earlier.derived_tables,
            global_filters: earlier.global_filters,
            palette: earlier.palette,
            ..self
        }
    }

    /// This update without the `panels` its `layout` does not place and with
    /// its `palette` canonicalized, if every field is valid and consistent with
    /// the others.
    pub fn validate(mut self) -> Result<Self, WorkspaceConfigError> {
        let invalid = |field| {
            move |message| WorkspaceConfigError {
                pointer: format!("/{field}"),
                message,
            }
        };

        let layout = match &self.layout {
            OptionalUpdate::Missing => None,
            OptionalUpdate::SetDefault => Some(&WorkspaceLayout::Empty {}),
            OptionalUpdate::Update(layout) => Some(layout),
        };

        if let (Some(layout), OptionalUpdate::Update(panels)) = (layout, &mut self.panels) {
            let ids = panels.keys().cloned().collect::<Vec<_>>();
            for id in layout.validate(&ids).map_err(invalid("layout"))? {
                tracing::warn!("`layout` does not place panel \"{id}\", dropping it");
                panels.remove(&id);
            }
        }

        if let OptionalUpdate::Update(derived) = &self.derived_tables {
            topo_order(derived)?;
        }

        if let OptionalUpdate::Update(palette) = self.palette {
            let palette = canonical_palette(palette).map_err(invalid("palette"))?;
            self.palette = OptionalUpdate::Update(palette);
        }

        Ok(self)
    }
}

/// Order `configs` parents-first, or report the names forming a cycle.
pub fn topo_order(
    configs: &BTreeMap<String, DerivedTableConfig>,
) -> Result<Vec<String>, WorkspaceConfigError> {
    let mut pending = configs.keys().cloned().collect::<BTreeSet<_>>();
    let mut out = Vec::with_capacity(configs.len());
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .filter(|name| {
                let parent = &configs[*name].table;
                !pending.contains(parent)
            })
            .cloned()
            .collect::<Vec<_>>();

        if let (true, Some(first)) = (ready.is_empty(), pending.first()) {
            let name = first.replace('~', "~0").replace('/', "~1");
            let cycle = pending.into_iter().collect::<Vec<_>>().join("`, `");
            return Err(WorkspaceConfigError {
                pointer: format!("/derived_tables/{name}"),
                message: format!("`derived_tables` has a dependency cycle among `{cycle}`"),
            });
        }

        for name in ready {
            pending.remove(&name);
            out.push(name);
        }
    }

    Ok(out)
}

/// Canonicalize a restored palette map: each key's `--psp-user--<kind>-`
/// prefix selects the reader that canonicalizes its value.
fn canonical_palette(
    palette: BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    palette
        .into_iter()
        .map(|(name, value)| {
            let kind = CssKind::of_var(&name).ok_or_else(|| {
                format!(
                    "`palette` key `{name}` must start with `--psp-user--gradient-`, \
                     `--psp-user--palette-` or `--psp-user--color-`"
                )
            })?;

            let canonical = kind
                .canonicalize(&value)
                .map_err(|error| format!("`palette[\"{name}\"]`: {error}"))?;

            Ok((name, canonical))
        })
        .collect()
}
