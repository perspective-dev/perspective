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

//! An RFC 6570 URL template, limited to the expressions a request tool needs.

use serde_json::{Map, Value};

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// A parsed URL template whose scheme, host and port are literal.
pub struct UrlTemplate(Vec<Part>);

enum Part {
    Literal(String),
    Expression(Operator, Vec<Variable>),
}

#[derive(Clone, Copy, PartialEq)]
enum Operator {
    Simple,
    Path,
    Query,
    Continuation,
}

struct Variable {
    name: String,
    explode: bool,
}

impl UrlTemplate {
    /// Parse `template`, rejecting unsupported expressions and any template
    /// whose origin is not literal.
    pub fn parse(template: &str) -> Result<Self, String> {
        if template.contains('\\') {
            return Err("`url` must not contain `\\`".to_owned());
        }

        let mut parts = vec![];
        let mut rest = template;
        while let Some(start) = rest.find(['{', '}']) {
            if rest[start..].starts_with('}') {
                return Err("`url` has an unmatched `}`".to_owned());
            }

            let end = rest[start..]
                .find('}')
                .map(|x| start + x)
                .ok_or_else(|| "`url` has an unclosed `{`".to_owned())?;

            if start > 0 {
                parts.push(Part::Literal(rest[..start].to_owned()));
            }

            parts.push(parse_expression(&rest[start + 1..end])?);
            rest = &rest[end + 1..];
        }

        if !rest.is_empty() {
            parts.push(Part::Literal(rest.to_owned()));
        }

        check_origin(&parts)?;
        Ok(Self(parts))
    }

    /// The names of the template's variables, in order of appearance.
    pub fn variables(&self) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .flat_map(|part| match part {
                Part::Literal(_) => [].iter(),
                Part::Expression(_, variables) => variables.iter(),
            })
            .map(|x| x.name.as_str())
    }

    /// Expand the template with `args`, failing on a missing required
    /// variable or a value that is not a scalar or a list of scalars.
    pub fn expand(&self, args: &Map<String, Value>) -> Result<String, String> {
        let mut url = String::new();
        for part in &self.0 {
            match part {
                Part::Literal(text) => url.push_str(text),
                Part::Expression(operator, variables) => {
                    expand_expression(&mut url, *operator, variables, args)?
                },
            }
        }

        Ok(url)
    }
}

fn parse_expression(body: &str) -> Result<Part, String> {
    let unsupported = || {
        format!(
            "unsupported `url` expression `{{{body}}}` - expressions are `{{a,b}}`, `{{/a,b}}`, \
             `{{?a,b}}` or `{{&a,b}}`, and a name may end in `*`"
        )
    };

    let (operator, list) = match body.as_bytes().first() {
        Some(b'/') => (Operator::Path, &body[1..]),
        Some(b'?') => (Operator::Query, &body[1..]),
        Some(b'&') => (Operator::Continuation, &body[1..]),
        _ => (Operator::Simple, body),
    };

    list.split(',')
        .map(|spec| {
            let (name, explode) = match spec.strip_suffix('*') {
                Some(name) => (name, true),
                None => (spec, false),
            };

            let legal =
                !name.is_empty() && name.chars().all(|x| x.is_ascii_alphanumeric() || x == '_');

            legal
                .then(|| Variable {
                    name: name.to_owned(),
                    explode,
                })
                .ok_or_else(unsupported)
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|variables| Part::Expression(operator, variables))
}

fn check_origin(parts: &[Part]) -> Result<(), String> {
    let prefix = match parts.first() {
        Some(Part::Literal(text)) => text.as_str(),
        _ => "",
    };

    if prefix.starts_with('/') && !prefix.starts_with("//") {
        return Ok(());
    }

    let next = parts.get(usize::from(!prefix.is_empty()));
    let lower = prefix.to_ascii_lowercase();
    let authority = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));

    let literal = authority.is_some_and(|rest| {
        let end = rest.find(['/', '?', '#']);
        let host = &rest[..end.unwrap_or(rest.len())];
        !host.is_empty()
            && !host.contains('@')
            && (end.is_some()
                || matches!(
                    next,
                    None | Some(Part::Expression(Operator::Path | Operator::Query, _))
                ))
    });

    if literal {
        Ok(())
    } else {
        Err(
            "`url` must start with `http://` or `https://` and a literal host, or with a single \
             `/`"
            .to_owned(),
        )
    }
}

fn expand_expression(
    url: &mut String,
    operator: Operator,
    variables: &[Variable],
    args: &Map<String, Value>,
) -> Result<(), String> {
    let (first, separator) = match operator {
        Operator::Simple => ("", ","),
        Operator::Path => ("/", "/"),
        Operator::Query => ("?", "&"),
        Operator::Continuation => ("&", "&"),
    };

    let named = matches!(operator, Operator::Query | Operator::Continuation);
    let mut lead = first;
    for variable in variables {
        let values = match args.get(&variable.name) {
            None | Some(Value::Null) => vec![],
            Some(value) => scalars(&variable.name, value)?,
        };

        if values.is_empty() {
            if operator == Operator::Simple {
                return Err(format!("Missing argument `{}`", variable.name));
            }

            continue;
        }

        url.push_str(lead);
        lead = separator;
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                url.push_str(if variable.explode { separator } else { "," });
            }

            if named && (index == 0 || variable.explode) {
                url.push_str(&variable.name);
                url.push('=');
            }

            encode(value, url);
        }
    }

    Ok(())
}

fn scalars(name: &str, value: &Value) -> Result<Vec<String>, String> {
    let scalar = |value: &Value| match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    };

    match value {
        Value::Array(items) => items.iter().map(scalar).collect(),
        value => scalar(value).map(|x| vec![x]),
    }
    .ok_or_else(|| {
        format!("Argument `{name}` must be a string, number, boolean or an array of those")
    })
}

fn encode(value: &str, url: &mut String) {
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            url.push(char::from(byte));
        } else {
            url.push('%');
            url.push(char::from(HEX[usize::from(byte >> 4)]));
            url.push(char::from(HEX[usize::from(byte & 0xF)]));
        }
    }
}
