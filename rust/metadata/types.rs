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

//! The `rust/typegen` pass: each output's roots generated under the contract
//! they are used in, merged, and written.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::Path;

use perspective_client::config::*;
use perspective_client::proto::{ViewDimensionsResp as ViewDimensions, ViewOnUpdateResp};
use perspective_client::virtual_server::{AggSpec, Features, WindowAggSpec};
use perspective_client::{
    ClientInitOptions, ClientMetadata, ColumnMetadata, ColumnWindow, DeleteOptions,
    DescribeVerdict, ExprValidationResult, JoinOptions, JoinType, OnRemoveData, OnUpdateData,
    OnUpdateMode, OnUpdateOptions, RemoveCause, ServerInitOptions, ServerMetadata, SystemInfo,
    TableInitOptions, TableMetadata, TypedArrayWindow, UpdateOptions, ViewWindow,
};
use perspective_typegen::{Bundle, Schema};
use perspective_viewer::config::{
    AddPanelOptions, AgentConfigFields, AgentConfigJson, AgentDocsEntry, AgentDocsFields,
    AgentRequest, AgentRequestCredentials, AgentRequestMethod, AgentRequestTool, ClientOptions,
    ColumnConfigDefaultsOptions, ColumnConfigDefaultsSlot, CommandLocation, CommandSchema,
    CommandSchemaOptions, CommandSpec, ConfigDefaultsOptions, CustomNumberFormatConfig,
    DateFormatModifiers, DatetimeFormat, DerivedTableConfig, ExportMethod, ExportOptions,
    GetClientOptions, GetTableOptions, GetViewMode, GetViewOptions, GradientStopRgb, Notation,
    NumberFormatStyle, PanelOptions, PerspectiveCommandContext, PerspectiveCommandEventDetail,
    PerspectiveCommands, PerspectiveHit, PerspectiveHitRef, PerspectiveHitTest,
    PerspectiveViewFrame, PluginConfigDefaultsSlot, PluginStaticConfig, RenderTimerStats,
    ResizeDimensions, ResizeOptions, RestoreOptions, RestoreWorkspaceOptions, Rgb,
    SaveWorkspaceOptions, SystemRole, TableRef, ViewerConfig, ViewerConfigInitial,
    ViewerConfigUpdate, WorkspaceConfig, WorkspaceConfigUpdate,
};
use schemars::generate::SchemaSettings;
use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Map, Value, json};

use crate::{calls, stubs};

/// Definitions allowed to have different input and output schemas, each
/// keeping its input schema, with the reason.
const ACCEPTED_CONFLICTS: &[(&str, &str)] = &[(
    "TableRef",
    "an inline derived table's view fields are optional on input and always written on output; \
     the input schema types `restore()` correctly at the cost of `save()` readers seeing them as \
     optional",
)];

/// The exported roots of one output, each generated under the contract it is
/// used in: deserialize for what callers pass in, serialize for what
/// Perspective hands back.
struct Roots {
    input: SchemaGenerator,
    output: SchemaGenerator,
    names: Vec<String>,
    inline: Vec<(String, bool, Value)>,
    collisions: Vec<String>,
}

/// What one output's merge could not reconcile.
struct Report {
    conflicts: Map<String, Value>,
    accepted: Vec<String>,
    collisions: Vec<String>,
}

impl Roots {
    fn new() -> Self {
        Self {
            input: SchemaSettings::draft2020_12()
                .for_deserialize()
                .into_generator(),
            output: SchemaSettings::draft2020_12()
                .for_serialize()
                .into_generator(),
            names: vec![],
            inline: vec![],
            collisions: vec![],
        }
    }

    fn input<T: JsonSchema>(mut self) -> Self {
        self.add::<T>(false);
        self
    }

    fn output<T: JsonSchema>(mut self) -> Self {
        self.add::<T>(true);
        self
    }

    fn add<T: JsonSchema>(&mut self, output: bool) {
        let generator = if output {
            &mut self.output
        } else {
            &mut self.input
        };

        let name = T::schema_name().into_owned();
        let schema = generator.subschema_for::<T>();
        match schema
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|x| x.strip_prefix("#/$defs/"))
        {
            Some(defined) if defined == name => {},
            Some(defined) => self
                .collisions
                .push(format!("`{name}` was defined as `{defined}`")),
            None => self.inline.push((name.clone(), output, schema.to_value())),
        }

        self.names.push(name);
    }

    fn bundle(mut self) -> Result<(Bundle, Report), Box<dyn Error>> {
        let mut input = self.input.take_definitions(true);
        let mut output = self.output.take_definitions(true);
        for (name, is_output, value) in self.inline {
            if is_output {
                output.insert(name, value);
            } else {
                input.insert(name, value);
            }
        }

        let mut conflicts = Map::new();
        let mut accepted = vec![];
        let mut definitions = BTreeMap::new();
        for (name, value) in output {
            match input.get(&name) {
                Some(shared) if *shared != value => {
                    if ACCEPTED_CONFLICTS.iter().any(|(x, _)| *x == name) {
                        accepted.push(name);
                    } else {
                        conflicts.insert(name, json!({"input": shared, "output": value}));
                    }
                },
                Some(_) => {},
                None => {
                    let mut value = value;
                    drop_optional_nulls(&mut value);
                    definitions.insert(name, value);
                },
            }
        }

        definitions.extend(input);
        for name in definitions.keys() {
            let base = name.trim_end_matches(|x: char| x.is_ascii_digit());
            if base != name && definitions.contains_key(base) {
                self.collisions
                    .push(format!("`{name}` shares the name `{base}`"));
            }
        }

        let bundle = Bundle {
            roots: self.names,
            definitions: definitions
                .into_iter()
                .map(|(name, value)| Ok((name, Schema::try_from(value)?)))
                .collect::<Result<_, serde_json::Error>>()?,
        };

        Ok((bundle, Report {
            conflicts,
            accepted,
            collisions: self.collisions,
        }))
    }
}

/// Drop `null` from every property a serialize-contract object omits rather
/// than writes as `null`.
fn drop_optional_nulls(schema: &mut Value) {
    let Value::Object(map) = schema else {
        return;
    };

    let required = map
        .get("required")
        .and_then(Value::as_array)
        .map(|x| {
            x.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<BTreeSet<_>>()
        })
        .unwrap_or_default();

    if let Some(Value::Object(properties)) = map.get_mut("properties") {
        for (name, property) in properties.iter_mut() {
            if !required.contains(name) {
                strip_null(property);
            }

            drop_optional_nulls(property);
        }
    }

    for key in ["items", "additionalProperties"] {
        if let Some(value) = map.get_mut(key) {
            drop_optional_nulls(value);
        }
    }

    for key in ["anyOf", "oneOf", "prefixItems"] {
        if let Some(Value::Array(values)) = map.get_mut(key) {
            values.iter_mut().for_each(drop_optional_nulls);
        }
    }
}

fn strip_null(schema: &mut Value) {
    let Value::Object(map) = schema else {
        return;
    };

    if let Some(Value::Array(types)) = map.get_mut("type") {
        types.retain(|x| x.as_str() != Some("null"));
        if let [only] = types.as_slice() {
            let only = only.clone();
            map.insert("type".to_owned(), only);
        }
    }

    if let Some(Value::Array(values)) = map.get_mut("enum") {
        values.retain(|x| !x.is_null());
    }

    for key in ["anyOf", "oneOf"] {
        let Some(Value::Array(variants)) = map.get_mut(key) else {
            continue;
        };

        variants.retain(|x| *x != json!({"type": "null"}));
        if variants.len() == 1
            && let Some(Value::Object(only)) = variants.pop()
        {
            map.remove(key);
            for (key, value) in only {
                map.entry(key).or_insert(value);
            }
        }
    }
}

fn js_roots() -> Roots {
    Roots::new()
        .input::<ColumnType>()
        .output::<ColumnMetadata>()
        .output::<TableMetadata>()
        .output::<ClientMetadata>()
        .output::<ServerMetadata>()
        .input::<ClientInitOptions>()
        .input::<ServerInitOptions>()
        .input::<ColumnWindow>()
        .input::<DeleteOptions>()
        .input::<Features<'static>>()
        .input::<JoinOptions>()
        .output::<OnRemoveData>()
        .output::<OnUpdateData>()
        .input::<OnUpdateOptions>()
        .output::<SystemInfo<f64>>()
        .input::<TableInitOptions>()
        .input::<TypedArrayWindow>()
        .input::<UpdateOptions>()
        .output::<ViewConfig>()
        .input::<ViewConfigUpdate>()
        .input::<ViewWindow>()
        .input::<AggSpec<'static>>()
        .input::<Filter>()
        .input::<JoinType>()
        .output::<RemoveCause>()
        .input::<Scalar>()
        .input::<SortDir>()
        .output::<ViewOnUpdateResp>()
        .input::<WindowAggSpec<'static>>()
}

fn viewer_roots() -> Roots {
    Roots::new()
        .input::<ViewerConfigUpdate>()
        .input::<ViewerConfigInitial>()
        .output::<ViewerConfig>()
        .output::<WorkspaceConfig>()
        .input::<WorkspaceConfigUpdate>()
        .input::<DerivedTableConfig>()
        .input::<ExportMethod>()
        .input::<PanelOptions>()
        .input::<RestoreOptions>()
        .input::<RestoreWorkspaceOptions>()
        .input::<AddPanelOptions>()
        .input::<ClientOptions>()
        .input::<ExportOptions>()
        .input::<GetTableOptions>()
        .input::<GetClientOptions>()
        .input::<GetViewOptions>()
        .input::<PluginStaticConfig>()
        .input::<SaveWorkspaceOptions>()
        .input::<ConfigDefaultsOptions>()
        .input::<ColumnConfigDefaultsOptions>()
        .output::<PluginConfigDefaultsSlot>()
        .output::<ColumnConfigDefaultsSlot>()
        .input::<ResizeOptions>()
        .output::<RenderTimerStats>()
        .input::<AgentConfigFields>()
        .input::<CommandSchema>()
        .input::<CommandLocation>()
        .input::<CommandSchemaOptions>()
        .input::<AgentRequestTool>()
        .output::<PerspectiveHit>()
        .output::<PerspectiveHitRef>()
        .input::<CustomNumberFormatConfig>()
        .input::<NumberFormatStyle>()
        .input::<Notation>()
        .input::<DatetimeFormat>()
        .output::<DateFormatModifiers>()
        .output::<Rgb>()
        .output::<GradientStopRgb>()
        .input::<CommandSpec>()
        .output::<PerspectiveViewFrame>()
        .output::<PerspectiveHitTest>()
        .output::<PerspectiveCommandContext>()
        .output::<PerspectiveCommands>()
        .output::<PerspectiveCommandEventDetail>()
        .input::<AgentRequest>()
        .input::<AgentRequestMethod>()
        .input::<AgentRequestCredentials>()
        .input::<SystemRole>()
        .output::<AgentDocsFields>()
        .output::<AgentDocsEntry>()
        .input::<GetViewMode>()
        .input::<ResizeDimensions>()
        .input::<TableRef>()
        .input::<Filter>()
        .input::<FilterTerm>()
        .input::<FilterReducer>()
}

fn python_roots() -> Roots {
    Roots::new()
        .output::<ViewConfig>()
        .input::<ViewConfigUpdate>()
        .input::<TableInitOptions>()
        .input::<UpdateOptions>()
        .input::<ColumnType>()
        .input::<Filter>()
        .input::<Sort>()
        .input::<Aggregate>()
        .input::<Expressions>()
        .output::<ViewerConfig>()
        .input::<ViewerConfigUpdate>()
        .input::<ViewerConfigInitial>()
        .output::<WorkspaceConfig>()
        .input::<WorkspaceConfigUpdate>()
        .input::<CustomNumberFormatConfig>()
        .input::<DatetimeFormat>()
        .input::<PanelOptions>()
        .input::<RestoreOptions>()
        .input::<RestoreWorkspaceOptions>()
        .input::<AddPanelOptions>()
        .input::<ExportOptions>()
        .input::<ExportMethod>()
        .input::<ResizeOptions>()
        .output::<RenderTimerStats>()
        .input::<ViewWindow>()
        .input::<ColumnWindow>()
        .input::<JoinType>()
        .input::<OnUpdateMode>()
        .output::<DescribeVerdict>()
        .output::<ExprValidationResult>()
        .output::<ViewDimensions>()
        .input::<ClientMetadata>()
        .output::<ServerMetadata>()
        .output::<TableMetadata>()
        .output::<ColumnMetadata>()
        .output::<SystemInfo<f64>>()
        .output::<PluginStaticConfig>()
        .output::<PluginConfigDefaultsSlot>()
        .output::<ColumnConfigDefaultsSlot>()
        .input::<AgentConfigJson>()
        .input::<AgentRequestTool>()
}

fn write_typescript(bundle: &Bundle, dir: &Path) -> Result<(), Box<dyn Error>> {
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }

    fs::create_dir_all(dir)?;
    for (name, contents) in perspective_typegen::typescript(bundle)? {
        fs::write(dir.join(name), contents)?;
    }

    Ok(())
}

/// Write the js and viewer `.d.ts` sets, the Python module and the merge
/// report, failing on any conflict not in [`ACCEPTED_CONFLICTS`].
pub fn generate_types() -> Result<(), Box<dyn Error>> {
    let cwd = std::env::current_dir()?;
    let mut report = Map::new();
    let mut unresolved = false;
    let mut accepted = BTreeSet::new();
    let mut record = |label: &str, issues: Report| {
        unresolved |= !issues.conflicts.is_empty() || !issues.collisions.is_empty();
        accepted.extend(issues.accepted.iter().cloned());
        let reasons = ACCEPTED_CONFLICTS
            .iter()
            .filter(|(name, _)| issues.accepted.iter().any(|x| x == name))
            .map(|(name, reason)| ((*name).to_owned(), json!(reason)))
            .collect::<Map<_, _>>();

        report.insert(
            label.to_owned(),
            json!({
                "conflicts": issues.conflicts,
                "accepted": reasons,
                "collisions": issues.collisions,
            }),
        );
    };

    let (bundle, issues) = js_roots().bundle()?;
    write_typescript(&bundle, &cwd.join("../perspective-js/dist/types"))?;
    record("js", issues);

    let (bundle, issues) = viewer_roots().bundle()?;
    write_typescript(&bundle, &cwd.join("../perspective-viewer/dist/types"))?;
    record("viewer", issues);

    let (bundle, issues) = python_roots().bundle()?;
    let package = cwd.join("../perspective-python/perspective");
    let names = perspective_typegen::python_names(&bundle)?;
    fs::write(
        package.join("types.py"),
        perspective_typegen::python(&bundle)?,
    )?;

    fs::write(
        package.join("widget/_calls.py"),
        calls::generate(&cwd, &names)?,
    )?;

    fs::write(
        package.join("perspective.pyi"),
        stubs::generate(&cwd, &names)?,
    )?;

    record("python", issues);
    let stale = ACCEPTED_CONFLICTS
        .iter()
        .filter(|(name, _)| !accepted.contains(*name))
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();

    unresolved |= !stale.is_empty();
    report.insert("stale_accepted".to_owned(), json!(stale));
    let dir = cwd.join("../target/typegen");
    fs::create_dir_all(&dir)?;
    let path = dir.join("report.json");
    fs::write(&path, serde_json::to_string_pretty(&report)?)?;
    if unresolved {
        return Err(format!(
            "perspective-typegen could not reconcile every definition, see {}",
            path.display()
        )
        .into());
    }

    Ok(())
}
