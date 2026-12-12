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

#![recursion_limit = "1024"]

//! This module generates metadata for other crates:
//!
//! - `perspective-client`
//!     - Generate `proto.rs` protobuf client bindings, via a prebuilt `protoc`
//!       (`protoc-bin-vendored`).
//! - `perspective-js`
//!     - TypeScript types
//! - `perspective-viewer`
//!     - TypeScript types
//!     - JSON Schema (draft 2020-12) for the agent's tool parameters
//!
//! The `metadata` binary must be run for these assets to be updated in
//! your local dev tree!

use std::error::Error;
use std::fmt::Write;
use std::fs;
use std::path::Path;

use perspective_client::config::*;
use perspective_client::virtual_server::Features;
use perspective_client::{
    ClientInitOptions, ColumnMetadata, ColumnWindow, DeleteOptions, JoinOptions, OnRemoveData,
    OnUpdateData, OnUpdateOptions, ServerInitOptions, SystemInfo, TableInitOptions, TableMetadata,
    TypedArrayWindow, UpdateOptions, ViewWindow,
};
use perspective_viewer::config::{
    AddPanelOptions, ClientOptions, ColumnConfigDefaultsOptions, CommandLocation, CommandSchema,
    CommandSchemaOptions, ConfigDefaultsOptions, CustomNumberFormatConfig, DatetimeFormat,
    ExportMethod, ExportOptions, GetClientOptions, GetTableOptions, GetViewOptions, Notation,
    NumberFormatStyle, PanelOptions, PerspectiveHit, PerspectiveHitRef, PluginStaticConfig,
    RestoreOptions, RestoreWorkspaceOptions, SaveWorkspaceOptions, ViewerConfig,
    ViewerConfigInitial, ViewerConfigUpdate, WorkspaceConfig, WorkspaceConfigUpdate,
};
use ts_rs::TS;

/// Replaces every ts-rs `.ts` module under `dir` with a `.d.ts` declaration
/// that imports its siblings as `.d.ts`.
fn into_declarations(dir: &Path) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            into_declarations(&path)?;
            continue;
        }

        let Some(stem) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".ts"))
            .filter(|stem| !stem.ends_with(".d"))
        else {
            continue;
        };

        let declaration = fs::read_to_string(&path)?
            .lines()
            .map(|line| match line.strip_suffix(".ts\";") {
                Some(head) if line.starts_with("import type ") => format!("{head}.d.ts\";"),
                _ => line.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n");

        fs::write(dir.join(format!("{stem}.d.ts")), declaration + "\n")?;
        fs::remove_file(&path)?;
    }

    Ok(())
}

pub fn generate_type_bindings_viewer() -> Result<(), Box<dyn Error>> {
    let path = std::env::current_dir()?.join("../perspective-viewer/dist/ts-rs");

    // The directory is 100% generated: wipe before export so types removed
    // from the export graph cannot linger as stale orphans (the
    // `ColumnConfigValues.ts` class of confusion).
    if path.exists() {
        fs::remove_dir_all(&path)?;
    }

    fs::create_dir_all(&path)?;
    ViewerConfigUpdate::export_all_to(&path)?;
    ViewerConfigInitial::export_all_to(&path)?;
    ViewerConfig::<String>::export_all_to(&path)?;
    WorkspaceConfig::export_all_to(&path)?;
    WorkspaceConfigUpdate::export_all_to(&path)?;
    ExportMethod::export_all_to(&path)?;
    PanelOptions::export_all_to(&path)?;
    RestoreOptions::export_all_to(&path)?;
    RestoreWorkspaceOptions::export_all_to(&path)?;
    AddPanelOptions::export_all_to(&path)?;
    ClientOptions::export_all_to(&path)?;
    ExportOptions::export_all_to(&path)?;
    GetTableOptions::export_all_to(&path)?;
    GetClientOptions::export_all_to(&path)?;
    GetViewOptions::export_all_to(&path)?;
    PluginStaticConfig::export_all_to(&path)?;
    OnUpdateData::export_all_to(&path)?;
    SaveWorkspaceOptions::export_all_to(&path)?;
    ConfigDefaultsOptions::export_all_to(&path)?;
    ColumnConfigDefaultsOptions::export_all_to(&path)?;
    CommandSchema::export_all_to(&path)?;
    CommandLocation::export_all_to(&path)?;
    CommandSchemaOptions::export_all_to(&path)?;
    PerspectiveHit::export_all_to(&path)?;
    PerspectiveHitRef::export_all_to(&path)?;

    // The column-format wire types (`columns_config` values): the
    // flattened style/notation families export separately (ts-rs cannot
    // flatten `Option<enum>`) and are re-composed in `column-format.ts`.
    CustomNumberFormatConfig::export_all_to(&path)?;
    NumberFormatStyle::export_all_to(&path)?;
    Notation::export_all_to(&path)?;
    DatetimeFormat::export_all_to(&path)?;
    into_declarations(&path)
}

/// One JSON Schema per config type the `<perspective-viewer>` agent accepts
/// as a tool argument, as `rust/target/json_schema/<Type>.json` — a build
/// intermediate (cleaned and git-ignored with the rest of `rust/target`).
/// The viewer build's `tools.mjs` bundles them into
/// `dist/docs/perspective-docs.json`, from which the agent splices them into
/// its tool parameters. Draft 2020-12 is pinned explicitly (it is also
/// schemars' current default) because the Anthropic API rejects anything
/// else.
pub fn generate_json_schemas() -> Result<(), Box<dyn Error>> {
    let path = std::env::current_dir()?.join("../target/json_schema");

    // 100% generated: wipe so a type dropped from this list cannot linger as
    // a stale file.
    if path.exists() {
        fs::remove_dir_all(&path)?;
    }

    fs::create_dir_all(&path)?;
    fn root_schema<T: schemars::JsonSchema>() -> schemars::Schema {
        schemars::generate::SchemaSettings::draft2020_12()
            .into_generator()
            .into_root_schema_for::<T>()
    }

    for (name, schema) in [
        ("ViewerConfigUpdate", root_schema::<ViewerConfigUpdate>()),
        ("ViewerConfigInitial", root_schema::<ViewerConfigInitial>()),
        (
            "WorkspaceConfigUpdate",
            root_schema::<WorkspaceConfigUpdate>(),
        ),
    ] {
        let json = serde_json::to_string_pretty(&schema)?;
        fs::write(path.join(format!("{name}.json")), json)?;
    }

    Ok(())
}

fn generate_exprtk_docs() -> Result<(), Box<dyn Error>> {
    let mut txt = "<br/>\n\n# Perspective ExprTK Extensions\n\n".to_string();
    for rec in perspective_client::config::COMPLETIONS {
        writeln!(
            txt,
            "- `{}` {}",
            rec.insert_text,
            rec.documentation.replace("\n", " "),
        )?;
    }

    fs::create_dir_all("../perspective-client/docs/")?;
    fs::write("../perspective-client/docs/expression_gen.md", txt)?;
    Ok(())
}

#[doc(hidden)]
pub fn generate_type_bindings_js() -> Result<(), Box<dyn Error>> {
    let path = std::env::current_dir()?.join("../perspective-js/dist/ts-rs");
    if path.exists() {
        fs::remove_dir_all(&path)?;
    }

    fs::create_dir_all(&path)?;
    ColumnType::export_all_to(&path)?;
    ColumnMetadata::export_all_to(&path)?;
    TableMetadata::export_all_to(&path)?;
    ClientInitOptions::export_all_to(&path)?;
    ServerInitOptions::export_all_to(&path)?;
    ColumnWindow::export_all_to(&path)?;
    DeleteOptions::export_all_to(&path)?;
    Features::export_all_to(&path)?;
    JoinOptions::export_all_to(&path)?;
    OnRemoveData::export_all_to(&path)?;
    OnUpdateData::export_all_to(&path)?;
    OnUpdateOptions::export_all_to(&path)?;
    SystemInfo::<f64>::export_all_to(&path)?;
    TableInitOptions::export_all_to(&path)?;
    TypedArrayWindow::export_all_to(&path)?;
    UpdateOptions::export_all_to(&path)?;
    ViewConfig::export_all_to(&path)?;
    ViewConfigUpdate::export_all_to(&path)?;
    ViewWindow::export_all_to(&path)?;
    ViewWindow::export_all_to(&path)?;
    into_declarations(&path)
}

/// The packages in a `cargo-bundle-licenses` YAML bundle which have a license
/// with no text.
fn packages_without_license_text(bundle: &str) -> Vec<&str> {
    let mut package = "";
    let mut missing = vec![];
    for line in bundle.lines() {
        if let Some(name) = line.strip_prefix("- package_name: ") {
            package = name;
        } else if line.trim() == "text: NOT FOUND" && missing.last() != Some(&package) {
            missing.push(package);
        }
    }

    missing
}

/// Generates the Python wheel's third-party license bundle, filling the
/// packages which ship no license file from `license_overrides.yml`.
#[doc(hidden)]
pub fn generate_python_cargo_licenses() -> Result<(), Box<dyn Error>> {
    use std::fs::File;
    use std::process::{Command, Stdio};
    let overrides = std::env::current_dir()?.join("license_overrides.yml");
    let python_dir = std::env::current_dir()?.join("../perspective-python");
    let bundler = env!("CARGO_BIN_FILE_CARGO_BUNDLE_LICENSES_cargo-bundle-licenses");
    let license_path = python_dir.join("LICENSE_THIRDPARTY_cargo.yml");
    let license_file = File::create(&license_path)?;
    Command::new(bundler)
        .arg("--format=yaml")
        .arg("--previous")
        .arg(overrides)
        .env("RUST_LOG", "error")
        .current_dir(python_dir)
        .stdout(Stdio::from(license_file))
        .spawn()?
        .wait()?;

    let bundle = fs::read_to_string(&license_path)?;
    let missing = packages_without_license_text(&bundle);
    if !missing.is_empty() {
        eprintln!(
            "warning: no license text for {} in {}; add it to rust/metadata/license_overrides.yml",
            missing.join(", "),
            license_path.display(),
        );
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    generate_type_bindings_js()?;
    generate_type_bindings_viewer()?;
    generate_json_schemas()?;
    generate_exprtk_docs()?;
    generate_python_cargo_licenses()?;
    Ok(())
}
