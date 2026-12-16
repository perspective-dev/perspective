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

use std::ops::Range;

use perspective_client::config::CompletionItemSuggestion;

use crate::exprtk::{Token, tokenize, utf16_len};

/// The replacement which applies a suggestion to the editor's text, in the
/// UTF-16 units of a `<textarea>` selection.
#[derive(Debug, PartialEq)]
pub struct SuggestionEdit {
    pub range: Range<u32>,
    pub text: String,
    pub selection: Range<u32>,
}

impl SuggestionEdit {
    /// Complete the symbol at `caret` with `value`, or `None` when there is no
    /// such symbol or it needs no change.
    pub fn new(expr: &str, caret: u32, value: &CompletionItemSuggestion) -> Option<Self> {
        let (range, symbol, rest) = symbol_at(expr, caret)?;
        if !value
            .label
            .to_lowercase()
            .starts_with(&symbol.to_lowercase())
        {
            return None;
        }

        let is_call = value.insert_text[value.label.len()..].starts_with('(');
        let snippet = if is_call && rest.starts_with('(') {
            value.label
        } else {
            value.insert_text
        };

        let (text, placeholder) = expand_snippet(snippet);
        if text == symbol {
            return None;
        }

        let end = utf16_len(&text);
        let selection = placeholder.unwrap_or(end..end);
        Some(Self {
            selection: range.start + selection.start..range.start + selection.end,
            range,
            text,
        })
    }
}

/// The symbol which `caret` is inside or at the end of, and the text after it.
fn symbol_at(expr: &str, caret: u32) -> Option<(Range<u32>, &str, &str)> {
    let mut start = 0;
    let mut bytes = 0;
    for token in tokenize(expr) {
        let content = token.content();
        let end = start + utf16_len(content);
        bytes += content.len();
        if caret > start && caret <= end {
            return matches!(token, Token::Symbol(_))
                .then(|| (start..end, content, &expr[bytes..]));
        }

        start = end;
    }

    None
}

/// Replace each `${n:placeholder}` in `snippet` with its placeholder, returning
/// where the first one is.
fn expand_snippet(snippet: &str) -> (String, Option<Range<u32>>) {
    let mut text = String::with_capacity(snippet.len());
    let mut first = None;
    let mut rest = snippet;
    while let Some((before, after)) = rest.split_once("${") {
        let Some((body, tail)) = after.split_once('}') else {
            break;
        };

        text.push_str(before);
        let start = utf16_len(&text);
        text.push_str(body.split_once(':').map_or("", |(_, x)| x));
        first.get_or_insert(start..utf16_len(&text));
        rest = tail;
    }

    text.push_str(rest);
    (text, first)
}
