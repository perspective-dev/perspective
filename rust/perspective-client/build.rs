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

use std::io::Result;
use std::path::Path;

fn prost_build() -> Result<()> {
    println!(
        "cargo::metadata=PROTO_PATH={}",
        std::env::var("CARGO_MANIFEST_DIR").unwrap()
    );

    // This source file is included at `publish` time, but not `build` time
    // because it is initially generated from the `perspective.proto` definition
    // in the source.
    if std::env::var("CARGO_FEATURE_GENERATE_PROTO").is_ok() {
        println!("cargo:warning=MESSAGE Building in development mode");
        // let root_dir_env = std::env::var("PSP_ROOT_DIR").expect("Must set
        // PSP_ROOT_DIR"); let root_dir = Path::new(root_dir_env.as_str());
        // let proto_file = Path::join(root_dir,
        // "cpp/protos/perspective.proto");
        let proto_file = Path::new("./perspective.proto");
        let include_path = proto_file
            .parent()
            .expect("Couldn't determine parent directory of proto_file")
            .to_path_buf();

        println!("cargo:rerun-if-changed={}", proto_file.to_str().unwrap());

        // prost_build reads PROTOC from the environment.  When the
        // `protoc-bin-vendored` feature is enabled, the build script sets
        // PROTOC to that crate's prebuilt binary. When it is disabled,
        // builders must set PROTOC in the environment to a protocol
        // buffer compiler.
        #[cfg(feature = "protoc-bin-vendored")]
        unsafe {
            std::env::set_var(
                "PROTOC",
                protoc_bin_vendored::protoc_bin_path()
                    .expect("No prebuilt protoc for this host platform"),
            );
            std::env::set_var(
                "PROTOC_INCLUDE",
                protoc_bin_vendored::include_path()
                    .expect("No prebuilt protoc for this host platform"),
            );
        };
        #[cfg(not(feature = "protoc-bin-vendored"))]
        if std::env::var("PROTOC").is_err() {
            panic!(
                "generate-proto is enabled and protoc-bin-vendored is disabled.  PROTOC must be \
                 set in the environment to the path of a protocol buffer compiler"
            )
        }

        prost_build::Config::new()
            // .bytes(["ViewToArrowResp.arrow", "from_arrow"])
            .type_attribute("ViewOnUpdateResp", "#[derive(schemars::JsonSchema)]")
            .field_attribute("ViewOnUpdateResp.delta", "#[serde(with = \"serde_bytes\")]")
            .field_attribute(
                "ViewOnUpdateResp.delta",
                "#[schemars(with = \"Option<Vec<u8>>\", extend(\"x-ts-type\" = \"Uint8Array | \
                 undefined\", \"x-py-type\" = \"bytes | None\"))]",
            )
            .field_attribute(
                "ViewOnRemoveResp.indices",
                "#[serde(with = \"serde_bytes\")]",
            )
            .type_attribute("ColumnType", "#[derive(schemars::JsonSchema)]")
            .type_attribute(
                "JoinType",
                "#[derive(serde::Deserialize, schemars::JsonSchema)] #[serde(rename_all = \
                 \"snake_case\")]",
            )
            .type_attribute(
                "ListFlatten",
                "#[derive(serde::Deserialize, schemars::JsonSchema)] #[serde(rename_all = \
                 \"snake_case\")]",
            )
            .type_attribute(
                "StructFlatten",
                "#[derive(serde::Deserialize, schemars::JsonSchema)] #[serde(rename_all = \
                 \"snake_case\")]",
            )
            .type_attribute(
                "MapFlatten",
                "#[derive(serde::Deserialize, schemars::JsonSchema)] #[serde(rename_all = \
                 \"snake_case\")]",
            )
            .field_attribute("ViewToArrowResp.arrow", "#[serde(skip)]")
            .field_attribute("from_arrow", "#[serde(skip)]")
            .type_attribute(".", "#[derive(serde::Serialize)]")
            .type_attribute("ViewPort", "#[derive(serde::Deserialize)]")
            .type_attribute(
                "ViewDimensionsResp",
                "#[derive(serde::Deserialize, schemars::JsonSchema)] #[schemars(rename = \
                 \"ViewDimensions\")]",
            )
            .type_attribute("TableDescribeResp", "#[derive(serde::Deserialize)]")
            .type_attribute("TableDescribeResp.result", "#[derive(serde::Deserialize)]")
            .type_attribute("ViewDescription", "#[derive(serde::Deserialize)]")
            .type_attribute(
                "ColumnType",
                "#[derive(serde::Deserialize)]  #[serde(rename_all = \"snake_case\")]",
            )
            .type_attribute(
                "ExpressionError",
                "#[derive(serde::Deserialize, schemars::JsonSchema)]",
            )
            .type_attribute(
                "ColumnMetadata",
                "#[derive(serde::Deserialize, schemars::JsonSchema)]",
            )
            .field_attribute(
                "ColumnMetadata.description",
                "#[serde(default, skip_serializing_if = \"Option::is_none\")]",
            )
            .type_attribute(
                "ServerMetadata",
                "#[derive(serde::Deserialize, schemars::JsonSchema)]",
            )
            .field_attribute(
                "ServerMetadata.description",
                "#[serde(default, skip_serializing_if = \"Option::is_none\")]",
            )
            .type_attribute(
                "TableMetadata",
                "#[derive(serde::Deserialize, schemars::JsonSchema)]",
            )
            .field_attribute(
                "TableMetadata.description",
                "#[serde(default, skip_serializing_if = \"Option::is_none\")]",
            )
            .field_attribute(
                "TableMetadata.columns",
                "#[serde(default, skip_serializing_if = \
                 \"::std::collections::HashMap::is_empty\")]",
            )
            .compile_protos(&[proto_file], &[include_path])
            .unwrap();

        std::fs::copy(
            std::env::var("OUT_DIR").unwrap() + "/perspective.proto.rs",
            "src/rust/proto.rs",
        )?;

        std::fs::remove_file(std::env::var("OUT_DIR").unwrap() + "/perspective.proto.rs")?;
    }

    Ok(())
}

fn main() -> Result<()> {
    prost_build()?;
    Ok(())
}
