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

//! `perspective/perspective.pyi`, the types of the native extension module's
//! classes and functions, from its PyO3 signatures.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use syn::parse::ParseStream;
use syn::{
    Attribute, Expr, ExprLit, FnArg, Ident, ImplItem, ImplItemFn, Item, Lit, Pat, ReturnType,
    Signature, Stmt, Token, Type, parenthesized,
};

use crate::signatures::*;

/// The Python types PyO3's cannot express or widen, by class (without its `Py`
/// or `Async` prefix), method and parameter, or `return`, where `*` is any
/// method and `{Table}` the class of the same flavor.
const TYPES: &[(&str, &str)] = &[
    (
        "Client.__init__.handle_request",
        "Callable[[bytes], object]",
    ),
    ("Client.__init__.handle_close", "Callable[[], object]"),
    ("Client.__init__.close_cb", "Callable[[], object]"),
    ("Client.__init__.metadata", "ClientMetadata"),
    ("Client.__eq__.other", "object"),
    ("Client.table.input", "object"),
    ("Client.table.index", "TableIndex"),
    ("Client.table.name", "str"),
    ("Client.table.format", "TableReadFormat"),
    ("Client.table.list_flatten", "ListFlatten"),
    ("Client.table.struct_flatten", "StructFlatten"),
    ("Client.table.map_flatten", "MapFlatten"),
    ("Client.table.schema", "dict[str, ColumnType | type]"),
    ("Client.table.metadata", "TableMetadata"),
    ("Client.join.left", "{Table} | str"),
    ("Client.join.right", "{Table} | str"),
    ("Client.join.join_type", "JoinType"),
    (
        "Client.get_hosted_table_metadata.return",
        "dict[str, TableMetadata]",
    ),
    (
        "Client.on_hosted_tables_update.callback",
        "Callable[[], object]",
    ),
    (
        "Client.on_hosted_tables_update.callback_py",
        "Callable[[], object]",
    ),
    ("Client.system_info.return", "SystemInfo"),
    ("Client.get_metadata.return", "ClientMetadata"),
    ("Client.get_server_metadata.return", "ServerMetadata"),
    ("Table.get_index.return", "TableIndex"),
    ("Table.on_delete.callback", "Callable[[], object]"),
    ("Table.on_delete.callback_py", "Callable[[], object]"),
    ("Table.remove.input", "object"),
    ("Table.remove.format", "TableReadFormat"),
    ("Table.replace.input", "object"),
    ("Table.replace.format", "TableReadFormat"),
    ("Table.update.input", "object"),
    ("Table.update.format", "TableReadFormat"),
    ("Table.describe.config", "ViewConfigUpdate"),
    ("Table.describe.kwargs", "ViewConfigUpdate"),
    ("Table.describe.return", "DescribeVerdict"),
    ("Table.metadata.return", "TableMetadata"),
    ("Table.schema.return", "dict[str, ColumnType]"),
    ("Table.validate_expressions.expression", "Expressions"),
    ("Table.validate_expressions.expressions", "Expressions"),
    ("Table.validate_expressions.return", "ExprValidationResult"),
    ("Table.view.config", "ViewConfigUpdate"),
    ("Table.view.kwargs", "ViewConfigUpdate"),
    ("View.column_paths.window", "ColumnWindow"),
    ("View.column_paths.return", "list[list[Scalar]]"),
    ("View.dimensions.return", "ViewDimensions"),
    ("View.expression_schema.return", "dict[str, ColumnType]"),
    ("View.get_config.return", "ViewConfig"),
    ("View.get_min_max.return", "tuple[Scalar, Scalar]"),
    ("View.schema.return", "dict[str, ColumnType]"),
    ("View.on_delete.callback", "Callable[[], object]"),
    ("View.on_delete.callback_py", "Callable[[], object]"),
    ("View.on_update.callback", "Callable[..., object]"),
    ("View.on_update.mode", "OnUpdateMode"),
    ("View.on_remove.callback", "Callable[..., object]"),
    ("View.*.window", "ViewWindow"),
    ("View.to_dataframe.return", "Any"),
    ("View.to_pandas.return", "Any"),
    ("View.to_polars.return", "Any"),
    ("View.to_columns.return", "dict[str, list[Any]]"),
    ("View.to_records.return", "list[dict[str, Any]]"),
    ("View.to_json.return", "list[dict[str, Any]]"),
    ("ProxySession.__init__.client", "Client | AsyncClient"),
    (
        "ProxySession.__init__.handle_request",
        "Callable[[bytes], object]",
    ),
    (
        "Server.__init__.on_poll_request",
        "Callable[[{Server}], object]",
    ),
    ("Server.__init__.metadata", "ServerMetadata"),
    ("Server.new_local_client.metadata", "ClientMetadata"),
    (
        "Server.new_session.response_cb",
        "Callable[[bytes], object]",
    ),
    ("Session.recv.return", "list[bytes]"),
    ("VirtualServer.__init__.handler", "object"),
    ("VirtualServer.__init__.metadata", "ServerMetadata"),
    ("VirtualDataSlice.*.val", "object"),
    (
        "GenericSQLVirtualServerModel.*.config",
        "Mapping[str, object]",
    ),
    ("GenericSQLVirtualServerModel.*.schema", "Mapping[str, str]"),
    (
        "GenericSQLVirtualServerModel.*.view_schema",
        "Mapping[str, str]",
    ),
    (
        "GenericSQLVirtualServerModel.*.viewport",
        "Mapping[str, object]",
    ),
    ("migrate.config", "Mapping[str, object]"),
    ("migrate.return", "dict[str, JsonValue]"),
    ("validate.config", "Mapping[str, object]"),
];

/// The registered exceptions, which have no `#[pyclass]`.
const EXCEPTIONS: &[&str] = &["PerspectiveError"];

const HEADER: &str = "\"\"\"The native Perspective module, generated by perspective-metadata from \
                      its PyO3 signatures. Do not edit this file manually.\"\"\"\n\nfrom \
                      collections.abc import Callable, Mapping\nfrom typing import Any, Unpack\n";

struct Class {
    ident: String,
    name: String,
    summary: String,
    methods: Vec<ImplItemFn>,
}

struct Generator<'a> {
    names: &'a PythonNames,
    classes: BTreeMap<String, String>,
    used: BTreeSet<&'static str>,
}

/// One entry of a `#[pyo3(signature = (...))]`.
struct Param {
    name: String,
    default: Option<String>,
    kwargs: bool,
}

/// A class or function being generated.
struct Scope<'a> {
    prefix: String,
    flavor: &'a str,
}

fn literal(expr: &Expr) -> Result<String, Box<dyn Error>> {
    match expr {
        Expr::Lit(ExprLit { lit, .. }) => match lit {
            Lit::Bool(x) => Ok(if x.value { "True" } else { "False" }.to_owned()),
            Lit::Int(x) => Ok(x.to_string()),
            Lit::Float(x) => Ok(x.to_string()),
            Lit::Str(x) => Ok(format!("{:?}", x.value())),
            _ => Err("unsupported default".into()),
        },
        Expr::Path(x) if x.path.is_ident("None") => Ok("None".to_owned()),
        _ => Err("unsupported default".into()),
    }
}

fn signature(attrs: &[Attribute]) -> Result<Option<Vec<Param>>, Box<dyn Error>> {
    let Some(attr) = attribute(attrs, "pyo3") else {
        return Ok(None);
    };

    let params = attr.parse_args_with(|input: ParseStream| {
        input.parse::<Ident>()?;
        input.parse::<Token![=]>()?;
        let content;
        parenthesized!(content in input);
        let mut params = vec![];
        while !content.is_empty() {
            let kwargs = content.peek(Token![*]);
            while content.peek(Token![*]) {
                content.parse::<Token![*]>()?;
            }

            let name = content.parse::<Ident>()?.to_string();
            let default = if content.peek(Token![=]) {
                content.parse::<Token![=]>()?;
                Some(content.parse::<Expr>()?)
            } else {
                None
            };

            params.push((name, default, kwargs));
            if !content.is_empty() {
                content.parse::<Token![,]>()?;
            }
        }

        Ok(params)
    })?;

    params
        .into_iter()
        .map(|(name, default, kwargs)| {
            Ok(Param {
                default: default.as_ref().map(literal).transpose()?,
                name,
                kwargs,
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

impl Generator<'_> {
    fn lookup(&mut self, scope: &Scope, method: &str, param: &str) -> Option<String> {
        let keys = if scope.prefix.is_empty() {
            vec![format!("{method}.{param}")]
        } else {
            vec![
                format!("{}.{method}.{param}", scope.prefix),
                format!("{}.*.{param}", scope.prefix),
            ]
        };

        let (key, ty) = keys
            .iter()
            .find_map(|key| TYPES.iter().find(|(x, _)| x == key))?;

        self.used.insert(key);
        Some(
            ty.replace("{Table}", &format!("{}Table", scope.flavor))
                .replace("{Server}", &format!("{}Server", scope.flavor)),
        )
    }

    fn direct(&self, class: &str, ty: &Type) -> Result<String, Box<dyn Error>> {
        if matches!(ty, Type::Tuple(x) if x.elems.is_empty()) {
            return Ok("None".to_owned());
        }

        if let Type::Reference(x) = ty
            && matches!(&*x.elem, Type::Slice(_))
        {
            return Ok("bytes".to_owned());
        }

        let name = type_name(ty).ok_or("is not a named type")?;
        let args = type_arguments(ty);
        Ok(match (name.as_str(), args.as_slice()) {
            ("String" | "str", _) => "str".to_owned(),
            ("bool", _) => "bool".to_owned(),
            ("f32" | "f64", _) => "float".to_owned(),
            ("u32" | "i32" | "u64" | "i64" | "usize", _) => "int".to_owned(),
            ("PyBytes" | "PyBackedBytes", _) => "bytes".to_owned(),
            ("Self", _) => class.to_owned(),
            ("Vec", [ty]) if type_name(ty).as_deref() == Some("u8") => "bytes".to_owned(),
            ("Vec", [ty]) => format!("list[{}]", self.direct(class, ty)?),
            ("Py" | "Bound", [ty]) => self.direct(class, ty)?,
            ("HashMap", [key, value]) => format!(
                "dict[{}, {}]",
                self.direct(class, key)?,
                self.direct(class, value)?
            ),
            (name, _) => match self.classes.get(name) {
                Some(name) => name.clone(),
                None => return Err(format!("`{name}` needs a `TYPES` entry").into()),
            },
        })
    }

    fn resolve(
        &mut self,
        scope: &Scope,
        class: &str,
        method: &str,
        param: &str,
        ty: &Type,
    ) -> Result<String, Box<dyn Error>> {
        let ty = unwrap(ty, "PyResult").unwrap_or(ty);
        let (ty, nullable) = match unwrap(ty, "Option") {
            Some(ty) => (ty, true),
            None => (ty, false),
        };

        let python = match self.lookup(scope, method, param) {
            Some(python) => python,
            None => self
                .direct(class, ty)
                .map_err(|e| format!("`{param}`: {e}"))?,
        };

        Ok(optional(&python, nullable))
    }

    /// A `def` without its docstring and body.
    fn function(
        &mut self,
        scope: &Scope,
        class: &str,
        name: &str,
        attrs: &[Attribute],
        sig: &Signature,
    ) -> Result<String, Box<dyn Error>> {
        let mut types = vec![];
        let mut receiver = false;
        for input in &sig.inputs {
            match input {
                FnArg::Receiver(_) => receiver = true,
                FnArg::Typed(input) => {
                    if type_name(&input.ty).as_deref() == Some("Python") {
                        continue;
                    }

                    let Pat::Ident(pat) = &*input.pat else {
                        return Err("a parameter is not an identifier".into());
                    };

                    types.push((pat.ident.to_string(), &*input.ty));
                },
            }
        }

        let params = signature(attrs)?.unwrap_or_else(|| {
            types
                .iter()
                .map(|(name, _)| Param {
                    name: name.clone(),
                    default: None,
                    kwargs: false,
                })
                .collect()
        });

        let is_static = attribute(attrs, "staticmethod").is_some();
        let mut out = vec![];
        if receiver || name == "__init__" {
            out.push("self".to_owned());
        }

        for param in params {
            let (_, ty) = types
                .iter()
                .find(|(x, _)| *x == param.name)
                .ok_or_else(|| format!("`{}` is not a parameter", param.name))?;

            let python = self.resolve(scope, class, name, &param.name, ty)?;
            out.push(if param.kwargs {
                let python = python.trim_end_matches(" | None");
                format!("**{}: Unpack[{python}]", param.name)
            } else if let Some(default) = param.default {
                format!("{}: {python} = {default}", param.name)
            } else {
                format!("{}: {python}", param.name)
            });
        }

        let returns = match &sig.output {
            _ if name == "__init__" => "None".to_owned(),
            ReturnType::Default => "None".to_owned(),
            ReturnType::Type(_, ty) => self.resolve(scope, class, name, "return", ty)?,
        };

        Ok(format!(
            "{}{}def {name}({}) -> {returns}:",
            if is_static { "@staticmethod\n    " } else { "" },
            if sig.asyncness.is_some() {
                "async "
            } else {
                ""
            },
            out.join(", "),
        ))
    }

    fn class(&mut self, class: &Class, errors: &mut Vec<String>) -> String {
        let base = class.ident.trim_start_matches("Py");
        let prefix = base.trim_start_matches("Async");
        let scope = Scope {
            prefix: prefix.to_owned(),
            flavor: if prefix == base { "" } else { "Async" },
        };

        let mut seen = BTreeMap::new();
        let mut out = format!("\n\nclass {}:\n", class.name);
        out.push_str(&docstring("    ", &class.summary));
        for item in &class.methods {
            let name = if attribute(&item.attrs, "new").is_some() {
                "__init__".to_owned()
            } else {
                item.sig.ident.to_string()
            };

            let def = match self.function(&scope, &class.name, &name, &item.attrs, &item.sig) {
                Ok(def) => def,
                Err(e) => {
                    errors.push(format!("`{}.{name}` {e}", class.name));
                    continue;
                },
            };

            match seen.get(&name) {
                Some(prior) if *prior == def => continue,
                Some(_) => errors.push(format!(
                    "`{}.{name}` has `#[cfg]` variants with different signatures",
                    class.name
                )),
                None => {},
            }

            let _ = write!(out, "\n    {def}");
            body(&mut out, "        ", &summary(&item.attrs));
            seen.insert(name, def);
        }

        out
    }
}

fn body(out: &mut String, indent: &str, summary: &str) {
    if summary.is_empty() {
        out.push_str(" ...\n");
    } else {
        out.push('\n');
        out.push_str(&docstring(indent, summary));
        let _ = writeln!(out, "{indent}...");
    }
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    let mut entries = fs::read_dir(dir)?
        .map(|x| Ok(x?.path()))
        .collect::<Result<Vec<_>, std::io::Error>>()?;

    entries.sort();
    for path in entries {
        if path.is_dir() {
            sources(&path, out)?;
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }

    Ok(())
}

/// What the `#[pymodule]` registers: class identifiers, exception names and
/// function identifiers, in order.
fn registered(items: &[Item]) -> Result<Vec<(&'static str, String)>, Box<dyn Error>> {
    let module = items
        .iter()
        .find_map(|x| match x {
            Item::Fn(x) if attribute(&x.attrs, "pymodule").is_some() => Some(x),
            _ => None,
        })
        .ok_or("no `#[pymodule]`")?;

    let mut out = vec![];
    for stmt in &module.block.stmts {
        let Stmt::Expr(Expr::Try(expr), _) = stmt else {
            continue;
        };

        let Expr::MethodCall(call) = &*expr.expr else {
            continue;
        };

        match (call.method.to_string().as_str(), call.args.first()) {
            ("add_class", _) => {
                let ty = match call.turbofish.as_ref().and_then(|x| x.args.first()) {
                    Some(syn::GenericArgument::Type(ty)) => type_name(ty),
                    _ => None,
                };

                out.push(("class", ty.ok_or("`add_class` without a type")?));
            },
            (
                "add",
                Some(Expr::Lit(ExprLit {
                    lit: Lit::Str(x), ..
                })),
            ) => {
                out.push(("exception", x.value()));
            },
            ("add_function", Some(Expr::Try(x))) => {
                let Expr::Macro(x) = &*x.expr else {
                    return Err("`add_function` without `wrap_pyfunction!`".into());
                };

                let path = x.mac.parse_body_with(|input: ParseStream| {
                    let path = input.parse::<syn::Path>()?;
                    input.parse::<Token![,]>()?;
                    input.parse::<Expr>()?;
                    Ok(path)
                })?;

                let ident = path.segments.last().ok_or("empty path")?.ident.to_string();
                out.push(("function", ident));
            },
            (method, _) => return Err(format!("unsupported registration `{method}`").into()),
        }
    }

    Ok(out)
}

/// The extension module's stub, failing on a type with neither a direct Python
/// form nor a [`TYPES`] entry, and on a stale entry.
pub fn generate(root: &Path, names: &PythonNames) -> Result<String, Box<dyn Error>> {
    let src = root.join("../perspective-python/src");
    let mut paths = vec![];
    sources(&src, &mut paths)?;
    let files = paths
        .iter()
        .map(|x| parse(x))
        .collect::<Result<Vec<_>, _>>()?;

    let items = files.iter().flat_map(|x| &x.items).collect::<Vec<_>>();
    let registered = registered(&parse(&src.join("lib.rs"))?.items)?;
    let mut classes = vec![];
    let mut errors = vec![];
    for (_, ident) in registered.iter().filter(|(kind, _)| *kind == "class") {
        let Some(item) = items.iter().find_map(|x| match x {
            Item::Struct(x) if x.ident == ident && attribute(&x.attrs, "pyclass").is_some() => {
                Some(x)
            },
            _ => None,
        }) else {
            errors.push(format!("`{ident}` is registered but has no `#[pyclass]`"));
            continue;
        };

        classes.push(Class {
            ident: ident.clone(),
            name: attribute_value(&item.attrs, "pyclass", "name")?.unwrap_or_else(|| ident.clone()),
            summary: summary(&item.attrs),
            methods: items
                .iter()
                .filter_map(|x| match x {
                    Item::Impl(x)
                        if attribute(&x.attrs, "pymethods").is_some()
                            && type_name(&x.self_ty).as_ref() == Some(ident) =>
                    {
                        Some(&x.items)
                    },
                    _ => None,
                })
                .flatten()
                .filter_map(|x| match x {
                    ImplItem::Fn(x) => Some(x.clone()),
                    _ => None,
                })
                .collect(),
        });
    }

    let mut generator = Generator {
        names,
        classes: classes
            .iter()
            .map(|x| (x.ident.clone(), x.name.clone()))
            .collect(),
        used: BTreeSet::new(),
    };

    let mut out = String::new();
    for class in &classes {
        out.push_str(&generator.class(class, &mut errors));
    }

    for (kind, ident) in &registered {
        match *kind {
            "exception" if EXCEPTIONS.contains(&ident.as_str()) => {
                let _ = write!(out, "\n\nclass {ident}(Exception): ...\n");
            },
            "exception" => errors.push(format!("`{ident}` is not in `EXCEPTIONS`")),
            "function" => {
                let Some(item) = items.iter().find_map(|x| match x {
                    Item::Fn(x) if x.sig.ident == ident => {
                        attribute(&x.attrs, "pyfunction").map(|_| x)
                    },
                    _ => None,
                }) else {
                    errors.push(format!(
                        "`{ident}` is registered but has no `#[pyfunction]`"
                    ));
                    continue;
                };

                let scope = Scope {
                    prefix: String::new(),
                    flavor: "",
                };

                match generator.function(&scope, "", ident, &item.attrs, &item.sig) {
                    Ok(def) => {
                        let _ = write!(out, "\n\n{def}");
                        body(&mut out, "    ", &summary(&item.attrs));
                    },
                    Err(e) => errors.push(format!("`{ident}` {e}")),
                }
            },
            _ => {},
        }
    }

    for (key, _) in TYPES.iter().filter(|(x, _)| !generator.used.contains(x)) {
        errors.push(format!("`{key}` is in `TYPES` but matches nothing"));
    }

    if !errors.is_empty() {
        return Err(format!(
            "could not generate `perspective.pyi`:\n{}",
            errors.join("\n")
        )
        .into());
    }

    let used = imports(&out, generator.names.keys());
    let imports = used
        .iter()
        .map(|x| x.as_str())
        .collect::<Vec<_>>()
        .join(",\n    ");

    Ok(format!(
        "{HEADER}\nfrom .types import (\n    {imports},\n)\n{out}"
    ))
}
