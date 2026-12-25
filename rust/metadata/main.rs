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
//!     - TypeScript types, via `rust/typegen`
//! - `perspective-viewer`
//!     - TypeScript types, via `rust/typegen`
//!     - JSON Schema (draft 2020-12) for the agent's tool parameters
//! - `perspective-python`
//!     - The `perspective.types` module, via `rust/typegen`
//!     - The `perspective.widget._calls` module and the extension module's
//!       stub, from Rust signatures
//!
//! The `metadata` binary must be run for these assets to be updated in
//! your local dev tree!

use std::error::Error;
use std::fmt::Write;
use std::fs;

use perspective_viewer::config::{ViewerConfigInitial, ViewerConfigUpdate, WorkspaceConfigUpdate};

mod calls;
mod signatures;
mod stubs;
mod types;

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
    generate_json_schemas()?;
    types::generate_types()?;
    generate_exprtk_docs()?;
    generate_python_cargo_licenses()?;
    Ok(())
}
