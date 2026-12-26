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

use serde_json::{Value, json};

use crate::{Bundle, PythonField, Schema, python, python_names, typescript};

fn bundle(roots: &[&str], definitions: Value) -> Bundle {
    Bundle {
        roots: roots.iter().map(|x| x.to_string()).collect(),
        definitions: definitions
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, schema)| (name.clone(), Schema::try_from(schema.clone()).unwrap()))
            .collect(),
    }
}

fn panel() -> Bundle {
    bundle(
        &["Panel"],
        json!({
            "Panel": {
                "description": "A panel.",
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "Its name."},
                    "title": {"type": ["string", "null"]},
                    "filter": {"type": "array", "items": {"$ref": "#/$defs/Filter"}},
                    "sizes": {"type": "object", "additionalProperties": {"type": "array", "items": {"type": "integer"}}},
                    "delta": {"type": ["array", "null"], "items": {"type": "integer"}, "x-ts-type": "Uint8Array | undefined", "x-py-type": "bytes | None"}
                },
                "required": ["name", "filter", "sizes", "delta"]
            },
            "Filter": {
                "type": "array",
                "prefixItems": [{"type": "string"}, {"enum": ["==", "!="]}, true],
                "minItems": 3,
                "maxItems": 3
            },
            "Unused": {"type": "string"}
        }),
    )
}

#[test]
fn typescript_object_fields() {
    let files = typescript(&panel()).unwrap();
    let panel = &files["Panel.d.ts"];
    assert!(panel.contains("import type { Filter } from \"./Filter.d.ts\";"));
    assert!(panel.contains("/**\n * A panel.\n */\nexport type Panel = {\n"));
    assert!(panel.contains("/**\n * Its name.\n */\nname: string,\n"));
    assert!(panel.contains("title?: string | null,\n"));
    assert!(panel.contains("filter: Array<Filter>,\n"));
    assert!(panel.contains("sizes: { [key in string]?: Array<number> },\n"));
    assert!(panel.contains("delta: Uint8Array | undefined,\n"));
}

#[test]
fn typescript_reachable_files_only() {
    let files = typescript(&panel()).unwrap();
    assert_eq!(files.keys().collect::<Vec<_>>(), [
        "Filter.d.ts",
        "JsonValue.d.ts",
        "Panel.d.ts",
        "index.d.ts"
    ]);

    assert!(files["index.d.ts"].ends_with("\n\nexport type * from \"./Panel.d.ts\";\n"));

    assert!(
        files["Filter.d.ts"].contains("export type Filter = [string, \"==\" | \"!=\", JsonValue];")
    );
    assert!(files["Filter.d.ts"].contains("import type { JsonValue } from \"./JsonValue.d.ts\";"));
}

#[test]
fn python_object_fields() {
    let module = python(&panel()).unwrap();
    assert!(module.contains("__all__ = [\"Panel\"]"));
    assert!(module.contains("class Panel(TypedDict):\n    \"\"\"A panel.\"\"\"\n"));
    assert!(module.contains("    name: str\n    \"\"\"Its name.\"\"\"\n"));
    assert!(module.contains("    title: NotRequired[Union[str, None]]\n"));
    assert!(module.contains("    filter: list[\"Filter\"]\n"));
    assert!(module.contains("    sizes: dict[str, list[int]]\n"));
    assert!(module.contains("    delta: bytes | None\n"));
    assert!(module.contains(
        "Filter: TypeAlias = Union[tuple[str, Literal[\"==\", \"!=\"], \"JsonValue\"], \
         list[Union[str, Literal[\"==\", \"!=\"], \"JsonValue\"]]]\n"
    ));
    assert!(!module.contains("Unused"));
}

#[test]
fn python_names_list_each_key_and_its_type() {
    let names = python_names(&panel()).unwrap();
    let field = |name: &str, ty: Option<&str>| PythonField {
        name: name.to_owned(),
        ty: ty.map(str::to_owned),
    };

    assert!(names["Panel"].contains(&field("title", Some("str"))));
    assert!(names["Filter"].is_empty());
    assert!(!names.contains_key("Unused"));
}

#[test]
fn recursive_inline_object() {
    let bundle = bundle(
        &["TableRef"],
        json!({
            "TableRef": {
                "anyOf": [
                    {"type": "string"},
                    {"type": "object", "properties": {"table": {"$ref": "#/$defs/TableRef"}}, "required": ["table"]}
                ]
            }
        }),
    );

    let files = typescript(&bundle).unwrap();
    assert!(!files["TableRef.d.ts"].contains("import"));
    assert!(
        files["TableRef.d.ts"].contains("export type TableRef = string | {\ntable: TableRef,\n};")
    );

    let module = python(&bundle).unwrap();
    assert!(module.contains("TableRef: TypeAlias = Union[str, \"_TableRef_1\"]\n"));
    assert!(module.contains("class _TableRef_1(TypedDict):\n    table: \"TableRef\"\n"));
}

#[test]
fn nullable_literals_and_keyword_fields() {
    let bundle = bundle(
        &["Options"],
        json!({
            "Options": {
                "type": "object",
                "properties": {
                    "mode": {"enum": ["row", null]},
                    "from": {"type": "boolean"},
                    "data-kind": {"const": 1}
                }
            }
        }),
    );

    let files = typescript(&bundle).unwrap();
    assert!(files["Options.d.ts"].contains("mode?: \"row\" | null,\n"));
    assert!(files["Options.d.ts"].contains("\"data-kind\"?: 1,\n"));

    let module = python(&bundle).unwrap();
    assert!(module.contains(
        "Options = TypedDict(\"Options\", {\"mode\": NotRequired[Union[Literal[\"row\"], None]], \
         \"from\": NotRequired[bool], \"data-kind\": NotRequired[Literal[1]]})"
    ));
}

#[test]
fn unsupported_keyword_is_an_error() {
    let bundle = bundle(
        &["Mixed"],
        json!({"Mixed": {"type": "object", "properties": {"a": {"allOf": [{"type": "string"}]}}}}),
    );

    let error = typescript(&bundle).unwrap_err();
    assert_eq!(error.definition, "Mixed");
    assert_eq!(error.path, "/properties/a");
    assert!(error.message.contains("allOf"));
}

#[test]
fn missing_definition_is_an_error() {
    let bundle = bundle(&["Root"], json!({"Root": {"$ref": "#/$defs/Gone"}}));
    let error = python(&bundle).unwrap_err();
    assert_eq!(error.definition, "Gone");
}

#[test]
fn internally_tagged_variants_keep_their_tag() {
    let bundle = bundle(
        &["Layout"],
        json!({
            "Layout": {
                "oneOf": [
                    {"type": "object", "properties": {"type": {"type": "string", "const": "split-layout"}}, "$ref": "#/$defs/Split", "required": ["type"]},
                    {"type": "object", "properties": {"type": {"type": "string", "const": "tab-layout"}}, "$ref": "#/$defs/Tab", "required": ["type"]}
                ]
            },
            "Split": {"type": "object", "properties": {"sizes": {"type": "array", "items": {"type": "number"}}}, "required": ["sizes"]},
            "Tab": {"type": "object", "properties": {"tabs": {"type": "array", "items": {"type": "string"}}}, "required": ["tabs"]}
        }),
    );

    let files = typescript(&bundle).unwrap();
    assert!(files["Layout.d.ts"].contains(
        "export type Layout = {\ntype: \"split-layout\",\n} & Split | {\ntype: \"tab-layout\",\n} \
         & Tab;"
    ));

    let module = python(&bundle).unwrap();
    assert!(module.contains("Layout: TypeAlias = Union[\"_Layout_1\", \"_Layout_2\"]\n"));
    let subclass = module
        .find("class _Layout_1(Split):\n    type: Literal[\"split-layout\"]\n")
        .unwrap();
    assert!(module.find("class Split(TypedDict):").unwrap() < subclass);
}

#[test]
fn intersection_without_typeddict_form_is_an_error() {
    let bundle = bundle(
        &["Odd"],
        json!({"Odd": {"type": "string", "pattern": "x", "anyOf": [{"type": "string"}, {"type": "null"}]}}),
    );

    assert!(typescript(&bundle).is_ok());
    assert!(python(&bundle).unwrap_err().message.contains("TypedDict"));
}
