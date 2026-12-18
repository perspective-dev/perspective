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

use std::collections::{BTreeSet, VecDeque};

use serde_json::{Map, Value};

use crate::{Bundle, Error};

const ANNOTATIONS: &[&str] = &[
    "$comment",
    "$schema",
    "default",
    "deprecated",
    "description",
    "examples",
    "exclusiveMaximum",
    "exclusiveMinimum",
    "format",
    "maxItems",
    "maxLength",
    "maxProperties",
    "maximum",
    "minItems",
    "minLength",
    "minProperties",
    "minimum",
    "pattern",
    "readOnly",
    "title",
    "uniqueItems",
    "writeOnly",
];

const KEYWORDS: &[&str] = &[
    "$ref",
    "additionalProperties",
    "anyOf",
    "const",
    "enum",
    "items",
    "oneOf",
    "prefixItems",
    "properties",
    "required",
    "type",
    "x-py-type",
    "x-ts-type",
];

const DEFS: &str = "#/$defs/";

/// A type expression in the closed subset of JSON Schema this crate reads.
#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Any,
    Null,
    Bool,
    Int,
    Float,
    Str,
    Literal(Vec<Value>),
    Array(Box<Ty>),
    Tuple(Vec<Ty>),
    Map(Box<Ty>),
    Object(Vec<Field>),
    Ref(String),
    Union(Vec<Ty>),
    Intersection(Vec<Ty>),
    Override {
        ts: Option<String>,
        py: Option<String>,
        ty: Box<Ty>,
    },
}

/// One property of an object type.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Ty,
    pub required: bool,
    pub description: Option<String>,
}

/// A named definition.
pub struct Def {
    pub name: String,
    pub ty: Ty,
    pub description: Option<String>,
}

/// The definitions reachable from a bundle's roots, roots first.
pub struct Model {
    pub roots: Vec<String>,
    pub defs: Vec<Def>,
}

impl Ty {
    /// Whether this expression mentions [`Ty::Any`] anywhere.
    pub fn uses_any(&self) -> bool {
        match self {
            Ty::Any => true,
            Ty::Array(ty) | Ty::Map(ty) => ty.uses_any(),
            Ty::Tuple(tys) | Ty::Union(tys) | Ty::Intersection(tys) => tys.iter().any(Ty::uses_any),
            Ty::Object(fields) => fields.iter().any(|field| field.ty.uses_any()),
            Ty::Override { ty, .. } => ty.uses_any(),
            _ => false,
        }
    }

    /// Every definition this expression references.
    pub fn refs(&self, out: &mut BTreeSet<String>) {
        match self {
            Ty::Ref(name) => {
                out.insert(name.clone());
            },
            Ty::Array(ty) | Ty::Map(ty) => ty.refs(out),
            Ty::Tuple(tys) | Ty::Union(tys) | Ty::Intersection(tys) => {
                tys.iter().for_each(|ty| ty.refs(out))
            },
            Ty::Object(fields) => fields.iter().for_each(|field| field.ty.refs(out)),
            Ty::Override { ty, .. } => ty.refs(out),
            _ => {},
        }
    }
}

impl Model {
    /// Parse every definition reachable from `bundle`'s roots.
    pub fn parse(bundle: &Bundle) -> Result<Model, Error> {
        let mut defs = vec![];
        let mut seen = BTreeSet::new();
        let mut queue = bundle.roots.iter().cloned().collect::<VecDeque<_>>();
        while let Some(name) = queue.pop_front() {
            if !seen.insert(name.clone()) {
                continue;
            }

            let schema = bundle.definitions.get(&name).ok_or_else(|| Error {
                definition: name.clone(),
                path: String::new(),
                message: "referenced but not defined".to_owned(),
            })?;

            let parser = Parser { definition: &name };
            let ty = parser.parse(schema.as_value(), "")?;
            let mut refs = BTreeSet::new();
            ty.refs(&mut refs);
            queue.extend(refs.into_iter().filter(|x| !seen.contains(x)));
            defs.push(Def {
                description: description(schema.as_value()),
                name,
                ty,
            });
        }

        let roots = bundle.roots.iter().collect::<BTreeSet<_>>().len();
        defs[roots..].sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Model {
            roots: bundle.roots.clone(),
            defs,
        })
    }
}

fn description(value: &Value) -> Option<String> {
    value
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

struct Parser<'a> {
    definition: &'a str,
}

impl Parser<'_> {
    fn error(&self, path: &str, message: impl Into<String>) -> Error {
        Error {
            definition: self.definition.to_owned(),
            path: path.to_owned(),
            message: message.into(),
        }
    }

    fn parse(&self, value: &Value, path: &str) -> Result<Ty, Error> {
        let map = match value {
            Value::Bool(true) => return Ok(Ty::Any),
            Value::Object(map) => map,
            _ => return Err(self.error(path, "not a supported schema")),
        };

        if let Some(key) = map
            .keys()
            .find(|key| !ANNOTATIONS.contains(&key.as_str()) && !KEYWORDS.contains(&key.as_str()))
        {
            return Err(self.error(path, format!("unsupported keyword `{key}`")));
        }

        let ts = self.string(map, "x-ts-type", path)?;
        let py = self.string(map, "x-py-type", path)?;
        let ty = self.parse_map(map, path)?;
        Ok(if ts.is_some() || py.is_some() {
            Ty::Override {
                ts,
                py,
                ty: Box::new(ty),
            }
        } else {
            ty
        })
    }

    fn string(
        &self,
        map: &Map<String, Value>,
        key: &str,
        path: &str,
    ) -> Result<Option<String>, Error> {
        match map.get(key) {
            None => Ok(None),
            Some(Value::String(value)) => Ok(Some(value.clone())),
            Some(_) => Err(self.error(path, format!("`{key}` is not a string"))),
        }
    }

    fn parse_map(&self, map: &Map<String, Value>, path: &str) -> Result<Ty, Error> {
        let mut parts = vec![];
        if let Some(reference) = map.get("$ref") {
            match reference.as_str().and_then(|x| x.strip_prefix(DEFS)) {
                Some(name) => parts.push(Ty::Ref(name.to_owned())),
                None => {
                    return Err(
                        self.error(path, format!("`$ref` {reference} is not into `{DEFS}`"))
                    );
                },
            }
        }

        for key in ["anyOf", "oneOf"] {
            if let Some(variants) = map.get(key) {
                let variants = variants
                    .as_array()
                    .ok_or_else(|| self.error(path, format!("`{key}` is not an array")))?;

                parts.push(union(
                    variants
                        .iter()
                        .enumerate()
                        .map(|(idx, variant)| self.parse(variant, &format!("{path}/{key}/{idx}")))
                        .collect::<Result<Vec<_>, _>>()?,
                ));
            }
        }

        if parts.is_empty() {
            return self.base(map, path);
        }

        if structural(map) {
            parts.insert(0, self.base(map, path)?);
        }

        Ok(intersection(parts))
    }

    fn base(&self, map: &Map<String, Value>, path: &str) -> Result<Ty, Error> {
        if let Some(value) = map.get("const") {
            return self.literals(std::slice::from_ref(value), path);
        }

        if let Some(values) = map.get("enum") {
            return match values.as_array() {
                Some(values) => self.literals(values, &format!("{path}/enum")),
                None => Err(self.error(path, "`enum` is not an array")),
            };
        }

        match map.get("type") {
            None if map.contains_key("properties") => self.typed("object", map, path),
            None if map.contains_key("items") || map.contains_key("prefixItems") => {
                self.typed("array", map, path)
            },
            None => Ok(Ty::Any),
            Some(Value::String(name)) => self.typed(name, map, path),
            Some(Value::Array(names)) => Ok(union(
                names
                    .iter()
                    .map(|name| match name.as_str() {
                        Some(name) => self.typed(name, map, path),
                        None => Err(self.error(path, "`type` entry is not a string")),
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            Some(_) => Err(self.error(path, "`type` is not a string or array")),
        }
    }

    fn literals(&self, values: &[Value], path: &str) -> Result<Ty, Error> {
        let mut literals = vec![];
        let mut nullable = false;
        for value in values {
            match value {
                Value::Null => nullable = true,
                Value::Bool(_) | Value::Number(_) | Value::String(_) => {
                    literals.push(value.clone())
                },
                _ => return Err(self.error(path, format!("non-scalar literal {value}"))),
            }
        }

        let mut tys = vec![];
        if !literals.is_empty() {
            tys.push(Ty::Literal(literals));
        }

        if nullable {
            tys.push(Ty::Null);
        }

        Ok(union(tys))
    }

    fn typed(&self, name: &str, map: &Map<String, Value>, path: &str) -> Result<Ty, Error> {
        match name {
            "null" => Ok(Ty::Null),
            "boolean" => Ok(Ty::Bool),
            "integer" => Ok(Ty::Int),
            "number" => Ok(Ty::Float),
            "string" => Ok(Ty::Str),
            "array" => self.array(map, path),
            "object" => self.object(map, path),
            name => Err(self.error(path, format!("unsupported `type` {name}"))),
        }
    }

    fn array(&self, map: &Map<String, Value>, path: &str) -> Result<Ty, Error> {
        if let Some(items) = map.get("prefixItems") {
            let items = items
                .as_array()
                .ok_or_else(|| self.error(path, "`prefixItems` is not an array"))?;

            if !matches!(map.get("items"), None | Some(Value::Bool(false))) {
                return Err(self.error(path, "`prefixItems` with open `items`"));
            }

            return Ok(Ty::Tuple(
                items
                    .iter()
                    .enumerate()
                    .map(|(idx, item)| self.parse(item, &format!("{path}/prefixItems/{idx}")))
                    .collect::<Result<_, _>>()?,
            ));
        }

        Ok(Ty::Array(Box::new(match map.get("items") {
            Some(items) => self.parse(items, &format!("{path}/items"))?,
            None => Ty::Any,
        })))
    }

    fn object(&self, map: &Map<String, Value>, path: &str) -> Result<Ty, Error> {
        let properties = match map.get("properties") {
            None => None,
            Some(Value::Object(properties)) => Some(properties),
            Some(_) => return Err(self.error(path, "`properties` is not an object")),
        };

        let additional = map.get("additionalProperties");
        let Some(properties) = properties.filter(|x| !x.is_empty()) else {
            return Ok(match additional {
                Some(Value::Bool(false)) => Ty::Object(vec![]),
                None | Some(Value::Bool(true)) => Ty::Map(Box::new(Ty::Any)),
                Some(schema) => Ty::Map(Box::new(
                    self.parse(schema, &format!("{path}/additionalProperties"))?,
                )),
            });
        };

        if !matches!(additional, None | Some(Value::Bool(_))) {
            return Err(self.error(path, "`properties` with an `additionalProperties` schema"));
        }

        let required = map
            .get("required")
            .and_then(Value::as_array)
            .map(|x| x.iter().filter_map(Value::as_str).collect::<BTreeSet<_>>())
            .unwrap_or_default();

        properties
            .iter()
            .map(|(name, schema)| {
                Ok(Field {
                    ty: self.parse(schema, &format!("{path}/properties/{name}"))?,
                    required: required.contains(name.as_str()),
                    description: description(schema),
                    name: name.clone(),
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Ty::Object)
    }
}

/// Whether `map` constrains its value beyond the `$ref`, `anyOf` or `oneOf`
/// beside it.
fn structural(map: &Map<String, Value>) -> bool {
    map.keys().any(|key| {
        matches!(
            key.as_str(),
            "properties" | "items" | "prefixItems" | "enum" | "const" | "additionalProperties"
        )
    }) || map
        .get("type")
        .is_some_and(|x| x.as_str() != Some("object"))
}

/// The intersection of `tys`, flattened, collapsing to its only member.
pub fn intersection(tys: Vec<Ty>) -> Ty {
    let mut members = vec![];
    for ty in tys {
        match ty {
            Ty::Intersection(inner) => members.extend(inner),
            ty => members.push(ty),
        }
    }

    match members.len() {
        1 => members.pop().unwrap(),
        _ => Ty::Intersection(members),
    }
}

/// The union of `tys`, flattened and deduplicated, collapsing to its only
/// member.
pub fn union(tys: Vec<Ty>) -> Ty {
    let mut members: Vec<Ty> = vec![];
    for ty in tys {
        let flat = match ty {
            Ty::Union(inner) => inner,
            ty => vec![ty],
        };

        for ty in flat {
            if !members.contains(&ty) {
                members.push(ty);
            }
        }
    }

    match members.len() {
        1 => members.pop().unwrap(),
        _ => Ty::Union(members),
    }
}
