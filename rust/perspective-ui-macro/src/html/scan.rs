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

use proc_macro2::{Delimiter, Group, Ident, Literal, Spacing, Span, TokenStream, TokenTree};
use quote::ToTokens;
use syn::parse::{ParseStream, Parser};
use syn::{Error, Expr, Lit, Pat, Result, Token};

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

const NO_CHILD_POSITION: &[&str] = &["textarea", "title", "style", "script"];

const RAW_TEXT: &[&str] = &["style", "script"];

const EVENTS: &[(&str, &[&str])] = &[
    ("MouseEvent", &[
        "click",
        "dblclick",
        "auxclick",
        "contextmenu",
        "mousedown",
        "mouseup",
        "mouseenter",
        "mouseleave",
        "mousemove",
        "mouseover",
        "mouseout",
    ]),
    ("PointerEvent", &[
        "pointerdown",
        "pointerup",
        "pointermove",
        "pointerenter",
        "pointerleave",
        "pointerover",
        "pointerout",
        "pointercancel",
        "gotpointercapture",
        "lostpointercapture",
    ]),
    ("KeyboardEvent", &["keydown", "keyup", "keypress"]),
    ("InputEvent", &["input", "beforeinput"]),
    ("FocusEvent", &["focus", "blur", "focusin", "focusout"]),
    ("WheelEvent", &["wheel"]),
    ("DragEvent", &[
        "drag",
        "dragstart",
        "dragend",
        "dragenter",
        "dragleave",
        "dragover",
        "drop",
    ]),
    ("TouchEvent", &[
        "touchstart",
        "touchend",
        "touchmove",
        "touchcancel",
    ]),
    ("AnimationEvent", &[
        "animationstart",
        "animationend",
        "animationiteration",
        "animationcancel",
    ]),
    ("TransitionEvent", &[
        "transitionstart",
        "transitionend",
        "transitionrun",
        "transitioncancel",
    ]),
    ("SubmitEvent", &["submit"]),
    ("Event", &[
        "abort",
        "beforetoggle",
        "cancel",
        "canplay",
        "canplaythrough",
        "change",
        "close",
        "copy",
        "cut",
        "durationchange",
        "emptied",
        "ended",
        "error",
        "fullscreenchange",
        "fullscreenerror",
        "invalid",
        "load",
        "loadeddata",
        "loadedmetadata",
        "loadstart",
        "paste",
        "pause",
        "play",
        "progress",
        "ratechange",
        "reset",
        "resize",
        "scroll",
        "scrollend",
        "seeked",
        "seeking",
        "select",
        "selectionchange",
        "selectstart",
        "slotchange",
        "stalled",
        "suspend",
        "timeupdate",
        "toggle",
        "volumechange",
        "waiting",
    ]),
];

fn event_type(event: &str) -> Option<&'static str> {
    EVENTS
        .iter()
        .find(|(_, names)| names.contains(&event))
        .map(|(ty, _)| *ty)
}

/// What a reactive position writes.
pub enum PartKind {
    Text,
    Attr(String),
    Prop(String),
    Class(String),
}

/// A position whose expression is evaluated again when a store it read
/// changes.
pub struct Part {
    pub kind: PartKind,
    pub index: u32,
    pub expr: TokenStream,
}

/// A position whose expression is evaluated once, when the template is
/// copied.
pub enum Once {
    Listen {
        index: u32,
        event: String,
        ty: &'static str,
        flags: u32,
        expr: TokenStream,
    },
    Ref {
        index: u32,
        expr: TokenStream,
    },
    Component {
        index: u32,
        path: TokenStream,
        span: Span,
        props: Vec<(Ident, TokenStream, bool)>,
        children: Option<Scanned>,
    },
    Insert {
        index: u32,
        expr: TokenStream,
    },
    Block {
        index: u32,
        block: Block,
    },
}

/// A position whose content is a template of its own, chosen or repeated
/// by an expression.
pub enum Block {
    If {
        condition: TokenStream,
        pattern: Option<TokenStream>,
        then: Scanned,
        otherwise: Option<Scanned>,
    },
    Match {
        span: Span,
        scrutinee: TokenStream,
        arms: Vec<Arm>,
    },
    For {
        pattern: TokenStream,
        items: TokenStream,
        body: Scanned,
    },
}

pub struct Arm {
    pub pattern: TokenStream,
    pub guard: Option<TokenStream>,
    pub body: Scanned,
}

/// A template as the scan leaves it: its HTML with marks, and its positions
/// in source order.
#[derive(Default)]
pub struct Scanned {
    pub html: String,
    pub marks: u32,
    pub parts: Vec<Part>,
    pub once: Vec<Once>,
    pub errors: Vec<Error>,
    first: Option<bool>,
    last: Option<bool>,
}

impl Scanned {
    /// Whether the first and the last top-level nodes are written in the
    /// template, as bits 1 and 2.
    pub fn edges(&self) -> u8 {
        (self.first == Some(true)) as u8 | ((self.last == Some(true)) as u8) << 1
    }

    fn of(block: Block) -> Self {
        Self {
            html: "<!>".to_owned(),
            marks: 1,
            once: vec![Once::Block { index: 0, block }],
            first: Some(false),
            last: Some(false),
            ..Self::default()
        }
    }
}

struct Name {
    text: String,
    span: Span,
    tokens: TokenStream,
}

impl Name {
    fn is_component(&self) -> bool {
        let last = self.text.rsplit("::").next().unwrap_or_default();
        self.text.contains("::")
            || (!self.text.contains(['-', ':'])
                && last.chars().next().is_some_and(char::is_uppercase))
    }
}

struct Open {
    name: String,
    span: Span,
}

struct Scan {
    tokens: Vec<TokenTree>,
    position: usize,
    stack: Vec<Open>,
    is_nested: bool,
    out: Scanned,
}

fn escape(text: &str, is_attribute: bool, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' if !is_attribute => out.push_str("&lt;"),
            '>' if !is_attribute => out.push_str("&gt;"),
            '"' if is_attribute => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

fn literal_text(literal: &Literal) -> Option<String> {
    match syn::parse2::<Lit>(literal.to_token_stream()).ok()? {
        Lit::Str(x) => Some(x.value()),
        Lit::Int(x) => Some(x.base10_digits().to_owned()),
        Lit::Float(x) => Some(x.base10_digits().to_owned()),
        Lit::Char(x) => Some(x.value().to_string()),
        _ => None,
    }
}

fn braces(input: ParseStream) -> Result<Group> {
    let span = input.span();
    match input.parse::<TokenTree>() {
        Ok(TokenTree::Group(x)) if x.delimiter() == Delimiter::Brace => Ok(x),
        _ => Err(Error::new(
            span,
            "expected `{` to open the content of this block",
        )),
    }
}

fn arms(input: ParseStream) -> Result<Vec<(Pat, Option<Expr>, Group)>> {
    let mut arms = Vec::new();
    while !input.is_empty() {
        let pattern = Pat::parse_multi_with_leading_vert(input)?;
        let guard = match input.parse::<Option<Token![if]>>()? {
            Some(_) => Some(input.parse::<Expr>()?),
            None => None,
        };

        input.parse::<Token![=>]>()?;
        let body = braces(input)?;
        input.parse::<Option<Token![,]>>()?;
        arms.push((pattern, guard, body));
    }

    Ok(arms)
}

fn single_ident(group: &Group) -> Option<Ident> {
    let mut tokens = group.stream().into_iter();
    match (tokens.next(), tokens.next()) {
        (Some(TokenTree::Ident(ident)), None) => Some(ident),
        _ => None,
    }
}

impl Scan {
    fn new(input: TokenStream) -> Self {
        Self {
            tokens: input.into_iter().collect(),
            position: 0,
            stack: Vec::new(),
            is_nested: false,
            out: Scanned::default(),
        }
    }

    fn peek(&self) -> Option<&TokenTree> {
        self.tokens.get(self.position)
    }

    fn next(&mut self) -> Option<TokenTree> {
        let token = self.tokens.get(self.position).cloned();
        self.position += 1;
        token
    }

    fn is_punct(&self, offset: usize, ch: char) -> bool {
        matches!(
            self.tokens.get(self.position + offset),
            Some(TokenTree::Punct(x)) if x.as_char() == ch
        )
    }

    fn eat(&mut self, ch: char) -> bool {
        let found = self.is_punct(0, ch);
        if found {
            self.position += 1;
        }

        found
    }

    fn error(&mut self, span: Span, message: &str) {
        self.out.errors.push(Error::new(span, message));
    }

    fn here(&self) -> Span {
        self.peek()
            .or(self.tokens.last())
            .map_or_else(Span::call_site, TokenTree::span)
    }

    fn mark(&mut self) -> u32 {
        self.out.marks += 1;
        self.out.marks - 1
    }

    fn is_ident(&self, name: &str) -> bool {
        matches!(self.peek(), Some(TokenTree::Ident(x)) if x == name)
    }

    /// Note a top-level node, which is in the template's HTML if
    /// `is_static`.
    fn edge(&mut self, is_static: bool) {
        if self.stack.iter().all(|x| x.name.is_empty()) {
            self.out.first.get_or_insert(is_static);
            self.out.last = Some(is_static);
        }
    }

    /// Mark a child position here, if the open element can hold one.
    fn child_position(&mut self, span: Span) -> Option<u32> {
        let parent = self.stack.last().map(|x| x.name.as_str());
        if parent.is_some_and(|x| NO_CHILD_POSITION.contains(&x)) {
            self.error(
                span,
                "this element holds text only: set `prop:textContent` or `prop:value` on it \
                 instead",
            );

            return None;
        }

        self.edge(false);
        self.out.html.push_str("<!>");
        Some(self.mark())
    }

    /// Run `parser` on the tokens from here on, and step over what it read.
    fn parse<T>(&mut self, parser: impl FnOnce(ParseStream) -> Result<T>) -> Option<T> {
        let rest = self.tokens[self.position..].iter().cloned();
        let parsed = (|input: ParseStream| {
            let value = parser(input)?;
            let left = input.parse::<TokenStream>()?.into_iter().count();
            Ok((value, left))
        })
        .parse2(rest.collect());

        match parsed {
            Ok((value, left)) => {
                self.position = self.tokens.len() - left;
                Some(value)
            },
            Err(error) => {
                self.out.errors.push(error);
                self.skip_block();
                None
            },
        }
    }

    /// Scan `stream` as a template of its own.
    fn template(&mut self, stream: TokenStream) -> Scanned {
        let mut scan = Scan::new(stream);
        scan.content();
        self.out.errors.append(&mut scan.out.errors);
        scan.out
    }

    fn skip_to_node(&mut self) {
        while let Some(token) = self.peek() {
            match token {
                TokenTree::Group(_) => break,
                TokenTree::Punct(x) if x.as_char() == '<' => break,
                _ => self.position += 1,
            }
        }
    }

    /// Step over the rest of a block which could not be read: up to its
    /// braces, or to the next tag.
    fn skip_block(&mut self) {
        while let Some(token) = self.peek() {
            match token {
                TokenTree::Punct(x) if x.as_char() == '<' => break,
                TokenTree::Group(x) if x.delimiter() == Delimiter::Brace => {
                    self.position += 1;
                    break;
                },
                _ => self.position += 1,
            }
        }
    }

    fn skip_to_tag_end(&mut self) {
        while let Some(token) = self.next() {
            if matches!(&token, TokenTree::Punct(x) if x.as_char() == '>') {
                break;
            }
        }
    }

    fn name(&mut self) -> Option<Name> {
        let Some(TokenTree::Ident(first)) = self.peek().cloned() else {
            return None;
        };

        self.position += 1;
        let mut name = Name {
            text: first.to_string(),
            span: first.span(),
            tokens: first.to_token_stream(),
        };

        loop {
            let is_path = self.is_punct(1, ':')
                && matches!(
                    self.peek(),
                    Some(TokenTree::Punct(x)) if x.as_char() == ':' && x.spacing() == Spacing::Joint
                );

            let separator = if is_path {
                "::"
            } else if self.is_punct(0, ':') {
                ":"
            } else if self.is_punct(0, '-') {
                "-"
            } else {
                break;
            };

            for _ in 0..separator.len() {
                name.tokens.extend(self.next());
            }

            let segment = match self.peek() {
                Some(TokenTree::Ident(x)) => x.to_string(),
                Some(TokenTree::Literal(x)) if separator == "-" => x.to_string(),
                _ => {
                    let span = self.here();
                    self.error(span, "expected a name after this separator");
                    break;
                },
            };

            name.tokens.extend(self.next());
            name.text.push_str(separator);
            name.text.push_str(&segment);
        }

        Some(name)
    }

    fn content(&mut self) {
        loop {
            let is_closing = self.is_punct(0, '<') && self.is_punct(1, '/');
            if self.is_nested && self.stack.is_empty() && is_closing {
                return;
            }

            let Some(token) = self.next() else {
                break;
            };

            match token {
                TokenTree::Punct(x) if x.as_char() == '<' => self.tag(x.span()),
                TokenTree::Literal(x) => self.text(&x),
                TokenTree::Group(x) if x.delimiter() == Delimiter::Brace => self.child(x),
                TokenTree::Ident(x) if x == "if" => {
                    let block = self.if_block();
                    self.block(x.span(), block);
                },
                TokenTree::Ident(x) if x == "match" => {
                    let block = self.match_block(x.span());
                    self.block(x.span(), block);
                },
                TokenTree::Ident(x) if x == "for" => {
                    let block = self.for_block();
                    self.block(x.span(), block);
                },
                other => {
                    self.error(
                        other.span(),
                        "expected a tag, a quoted string, a `{ … }` block, `if`, `match` or `for`",
                    );

                    self.skip_to_node();
                },
            }
        }

        for open in std::mem::take(&mut self.stack) {
            self.error(open.span, "this tag is never closed");
        }
    }

    fn block(&mut self, span: Span, block: Option<Block>) {
        if let Some(block) = block
            && let Some(index) = self.child_position(span)
        {
            self.out.once.push(Once::Block { index, block });
        }
    }

    fn if_block(&mut self) -> Option<Block> {
        let (condition, body) = self.parse(|input| {
            let condition = Expr::parse_without_eager_brace(input)?;
            Ok((condition, braces(input)?))
        })?;

        let then = self.template(body.stream());
        let otherwise = if self.is_ident("else") {
            self.position += 1;
            match self.next() {
                Some(TokenTree::Ident(x)) if x == "if" => self.if_block().map(Scanned::of),
                Some(TokenTree::Group(x)) if x.delimiter() == Delimiter::Brace => {
                    Some(self.template(x.stream()))
                },
                _ => {
                    self.position -= 1;
                    let span = self.here();
                    self.error(span, "expected `{` or `if` after `else`");
                    None
                },
            }
        } else {
            None
        };

        let (pattern, condition) = match condition {
            Expr::Let(x) => (Some(x.pat.to_token_stream()), x.expr.to_token_stream()),
            other => (None, other.to_token_stream()),
        };

        Some(Block::If {
            condition,
            pattern,
            then,
            otherwise,
        })
    }

    fn match_block(&mut self, span: Span) -> Option<Block> {
        let (scrutinee, body) = self.parse(|input| {
            let scrutinee = Expr::parse_without_eager_brace(input)?;
            Ok((scrutinee, braces(input)?))
        })?;

        let parsed = match arms.parse2(body.stream()) {
            Ok(parsed) => parsed,
            Err(error) => {
                self.out.errors.push(error);
                return None;
            },
        };

        let mut arms = Vec::new();
        for (pattern, guard, body) in parsed {
            arms.push(Arm {
                pattern: pattern.to_token_stream(),
                guard: guard.map(|x| x.to_token_stream()),
                body: self.template(body.stream()),
            });
        }

        Some(Block::Match {
            span,
            scrutinee: scrutinee.to_token_stream(),
            arms,
        })
    }

    fn for_block(&mut self) -> Option<Block> {
        let (pattern, items, body) = self.parse(|input| {
            let pattern = Pat::parse_single(input)?;
            input.parse::<Token![in]>()?;
            let items = Expr::parse_without_eager_brace(input)?;
            Ok((pattern, items, braces(input)?))
        })?;

        Some(Block::For {
            pattern: pattern.to_token_stream(),
            items: items.to_token_stream(),
            body: self.template(body.stream()),
        })
    }

    fn text(&mut self, literal: &Literal) {
        let Some(text) = literal_text(literal) else {
            self.error(literal.span(), "this literal cannot be template text");
            return;
        };

        let is_raw = self
            .stack
            .last()
            .is_some_and(|x| RAW_TEXT.contains(&x.name.as_str()));

        if !text.is_empty() {
            self.edge(true);
        }

        if is_raw {
            self.out.html.push_str(&text);
        } else {
            escape(&text, false, &mut self.out.html);
        }
    }

    fn child(&mut self, group: Group) {
        let tokens = group.stream().into_iter().collect::<Vec<_>>();
        let is_dot =
            |i: usize| matches!(tokens.get(i), Some(TokenTree::Punct(x)) if x.as_char() == '.');
        let is_view = is_dot(0) && is_dot(1);
        if is_view && tokens.len() == 2 {
            self.error(group.span(), "expected a view after `..`");
            return;
        }

        let Some(index) = self.child_position(group.span()) else {
            return;
        };

        if is_view {
            self.out.once.push(Once::Insert {
                index,
                expr: tokens[2..].iter().cloned().collect(),
            });
        } else {
            self.out.parts.push(Part {
                kind: PartKind::Text,
                index,
                expr: group.to_token_stream(),
            });
        }
    }

    fn tag(&mut self, span: Span) {
        if self.eat('/') {
            let name = self.name();
            if !self.eat('>') {
                let span = self.here();
                self.error(span, "expected `>` to end this closing tag");
                self.skip_to_tag_end();
            }

            self.close(name.as_ref().map_or("", |x| x.text.as_str()), span);
        } else if self.eat('>') {
            self.stack.push(Open {
                name: String::new(),
                span,
            });
        } else if let Some(name) = self.name() {
            if name.is_component() {
                self.component(name);
            } else {
                self.element(name);
            }
        } else {
            self.error(span, "expected a tag name after `<`");
            self.skip_to_node();
        }
    }

    fn close(&mut self, name: &str, span: Span) {
        match self.stack.pop() {
            Some(open) if open.name == name => {
                if !open.name.is_empty() {
                    self.out.html.push_str("</");
                    self.out.html.push_str(name);
                    self.out.html.push('>');
                }
            },
            Some(open) => {
                let message = format!("expected `</{}>` here", open.name);
                self.error(span, &message);
                self.stack.push(open);
            },
            None => self.error(span, "this closing tag has no opening tag"),
        }
    }

    /// Read to the end of an opening tag, giving each attribute and whether it
    /// is written `name?=` to `attribute`, and report whether the tag closed
    /// itself.
    fn attributes(
        &mut self,
        mut attribute: impl FnMut(&mut Self, Name, Option<TokenTree>, bool),
    ) -> bool {
        loop {
            match self.peek().cloned() {
                None => {
                    let span = self.here();
                    self.error(span, "this tag is not ended with `>`");
                    return false;
                },
                Some(TokenTree::Punct(x)) if x.as_char() == '>' => {
                    self.position += 1;
                    return false;
                },
                Some(TokenTree::Punct(x)) if x.as_char() == '/' => {
                    self.position += 1;
                    if !self.eat('>') {
                        self.error(x.span(), "expected `/>`");
                    }

                    return true;
                },
                Some(TokenTree::Group(x)) if x.delimiter() == Delimiter::Brace => {
                    self.position += 1;
                    match single_ident(&x) {
                        Some(ident) => {
                            let name = Name {
                                text: ident.to_string(),
                                span: ident.span(),
                                tokens: ident.to_token_stream(),
                            };

                            attribute(self, name, Some(TokenTree::Group(x)), false);
                        },
                        None => self.error(x.span(), "expected `name={ … }` or `{name}`"),
                    }
                },
                Some(TokenTree::Ident(_)) => {
                    let Some(name) = self.name() else {
                        continue;
                    };

                    let is_optional = self.eat('?');
                    let value = if self.eat('=') {
                        match self.next() {
                            Some(TokenTree::Punct(x)) => {
                                self.error(x.span(), "expected a literal or a `{ … }` block");
                                self.position -= 1;
                                continue;
                            },
                            Some(value) => Some(value),
                            None => {
                                self.error(name.span, "this attribute has no value");
                                continue;
                            },
                        }
                    } else {
                        None
                    };

                    attribute(self, name, value, is_optional);
                },
                Some(other) => {
                    self.position += 1;
                    self.error(other.span(), "expected an attribute name");
                },
            }
        }
    }

    fn element(&mut self, name: Name) {
        self.edge(true);
        self.out.html.push('<');
        self.out.html.push_str(&name.text);
        let mut index = None;
        let is_closed = self.attributes(|scan, attribute, value, is_optional| match value {
            _ if is_optional => scan.error(attribute.span, "`?=` sets a component's property"),
            None => {
                scan.out.html.push(' ');
                scan.out.html.push_str(&attribute.text);
            },
            Some(TokenTree::Literal(literal)) => match literal_text(&literal) {
                Some(text) => {
                    scan.out.html.push(' ');
                    scan.out.html.push_str(&attribute.text);
                    scan.out.html.push_str("=\"");
                    escape(&text, true, &mut scan.out.html);
                    scan.out.html.push('"');
                },
                None => scan.error(literal.span(), "this literal cannot be an attribute value"),
            },
            Some(value) => {
                let index = match index {
                    Some(index) => index,
                    None => *index.insert(scan.mark()),
                };

                scan.dynamic(attribute, index, value.to_token_stream());
            },
        });

        if let Some(index) = index {
            self.out.html.push_str(" $");
            self.one_class_writer(index, name.span);
        }

        self.out.html.push('>');
        if VOID.contains(&name.text.as_str()) {
            return;
        }

        if is_closed {
            self.out.html.push_str("</");
            self.out.html.push_str(&name.text);
            self.out.html.push('>');
        } else {
            self.stack.push(Open {
                name: name.text,
                span: name.span,
            });
        }
    }

    /// A computed `class` replaces the classes which `class:` toggles.
    fn one_class_writer(&mut self, index: u32, span: Span) {
        let here = self.out.parts.iter().filter(|x| x.index == index);
        let computed = here
            .clone()
            .any(|x| matches!(&x.kind, PartKind::Attr(name) if name == "class"));

        let toggled = here.clone().any(|x| matches!(x.kind, PartKind::Class(_)));

        if computed && toggled {
            self.error(
                span,
                "an element cannot have both `class={ … }` and `class:`",
            );
        }
    }

    fn dynamic(&mut self, name: Name, index: u32, expr: TokenStream) {
        let text = name.text.as_str();
        if text.contains(char::is_whitespace) {
            self.error(name.span, "expected a name without spaces");
        }

        if text == "ref" {
            self.out.once.push(Once::Ref { index, expr });
            return;
        }

        if let Some(event) = text.strip_prefix("on:") {
            self.out.once.push(Once::Listen {
                index,
                event: event.to_owned(),
                ty: "Event",
                flags: 0,
                expr,
            });

            return;
        }

        let mut segments = text.split(':');
        let event = segments.next().and_then(|x| x.strip_prefix("on"));
        if let Some((event, ty)) = event.and_then(|x| Some((x, event_type(x)?))) {
            let mut flags = 0;
            for modifier in segments {
                flags |= match modifier {
                    "capture" => 1,
                    "passive" => 2,
                    "once" => 8,
                    _ => {
                        self.error(name.span, "expected `capture`, `passive` or `once`");
                        0
                    },
                };
            }

            self.out.once.push(Once::Listen {
                index,
                event: event.to_owned(),
                ty,
                flags,
                expr,
            });

            return;
        }

        let kind = if let Some(class) = text.strip_prefix("class:") {
            PartKind::Class(class.to_owned())
        } else if let Some(prop) = text.strip_prefix("prop:") {
            PartKind::Prop(prop.to_owned())
        } else {
            PartKind::Attr(text.to_owned())
        };

        self.out.parts.push(Part { kind, index, expr });
    }

    fn component(&mut self, name: Name) {
        let mut props = Vec::new();
        let is_closed = self.attributes(|scan, attribute, value, is_optional| {
            let Ok(ident) = syn::parse2::<Ident>(attribute.tokens) else {
                scan.error(attribute.span, "a property name is one identifier");
                return;
            };

            match value {
                Some(value) => props.push((ident, value.to_token_stream(), is_optional)),
                None => scan.error(attribute.span, "this property has no value"),
            }
        });

        let children = if is_closed {
            None
        } else {
            self.children(&name)
        };

        if let Some(index) = self.child_position(name.span) {
            self.out.once.push(Once::Component {
                index,
                path: name.tokens,
                span: name.span,
                props,
                children,
            });
        }
    }

    /// Scan what is between a component's tags as a template of its own,
    /// which is `None` if there is nothing there.
    fn children(&mut self, name: &Name) -> Option<Scanned> {
        let out = std::mem::take(&mut self.out);
        let stack = std::mem::take(&mut self.stack);
        let is_nested = std::mem::replace(&mut self.is_nested, true);
        self.content();
        let mut children = std::mem::replace(&mut self.out, out);
        self.stack = stack;
        self.is_nested = is_nested;
        self.out.errors.append(&mut children.errors);
        if self.is_punct(0, '<') && self.is_punct(1, '/') {
            let span = self.here();
            self.position += 2;
            let close = self.name();
            if !self.eat('>') {
                let span = self.here();
                self.error(span, "expected `>` to end this closing tag");
                self.skip_to_tag_end();
            }

            if close.is_none_or(|x| x.text != name.text) {
                let message = format!("expected `</{}>` here", name.text);
                self.error(span, &message);
            }
        } else {
            self.error(name.span, "this tag is never closed");
        }

        let is_empty = children.html.is_empty() && children.marks == 0;
        (!is_empty).then_some(children)
    }
}

/// Read the tokens of one `html!` into its HTML and its positions.
pub fn scan(input: TokenStream) -> Scanned {
    let mut scan = Scan::new(input);
    scan.content();
    scan.out
}

#[cfg(test)]
mod tests {
    use quote::quote;

    use super::*;

    fn messages(scanned: &Scanned) -> Vec<String> {
        scanned.errors.iter().map(ToString::to_string).collect()
    }

    fn positions(scanned: &Scanned) -> Vec<String> {
        scanned
            .parts
            .iter()
            .map(|x| match &x.kind {
                PartKind::Text => format!("{}:text", x.index),
                PartKind::Attr(name) => format!("{}:attr:{name}", x.index),
                PartKind::Prop(name) => format!("{}:prop:{name}", x.index),
                PartKind::Class(name) => format!("{}:class:{name}", x.index),
            })
            .collect()
    }

    fn once(scanned: &Scanned) -> Vec<String> {
        scanned
            .once
            .iter()
            .map(|x| match x {
                Once::Insert { index, expr } => format!("{index}:view:{expr}"),
                Once::Block { index, block } => format!("{index}:{}", shape(block)),
                Once::Ref { index, .. } => format!("{index}:ref"),
                Once::Listen {
                    index,
                    event,
                    ty,
                    flags,
                    ..
                } => format!("{index}:{event}:{ty}:{flags}"),
                Once::Component {
                    index,
                    path,
                    props,
                    children,
                    ..
                } => {
                    let props = props
                        .iter()
                        .map(|x| format!("{}{}", x.0, if x.2 { "?" } else { "" }))
                        .collect::<Vec<_>>();
                    let children = children.as_ref().map(|x| format!(":{}", x.html));
                    format!(
                        "{index}:{}:{}{}",
                        path.to_string().replace(' ', ""),
                        props.join(","),
                        children.unwrap_or_default()
                    )
                },
            })
            .collect()
    }

    fn shape(block: &Block) -> String {
        match block {
            Block::If {
                condition,
                pattern,
                then,
                otherwise,
            } => {
                let pattern = pattern.as_ref().map(|x| format!("let {x} = "));
                let otherwise = otherwise.as_ref().map(|x| format!(" else [{}]", inner(x)));
                format!(
                    "if {}{condition} [{}]{}",
                    pattern.unwrap_or_default(),
                    inner(then),
                    otherwise.unwrap_or_default()
                )
            },
            Block::Match {
                scrutinee, arms, ..
            } => {
                let arms = arms.iter().map(|x| {
                    let guard = x.guard.as_ref().map(|x| format!(" if {x}"));
                    format!(
                        "{}{} [{}]",
                        x.pattern,
                        guard.unwrap_or_default(),
                        inner(&x.body)
                    )
                });

                format!("match {scrutinee} {}", arms.collect::<Vec<_>>().join(" "))
            },
            Block::For {
                pattern,
                items,
                body,
            } => format!("for {pattern} in {items} [{}]", inner(body)),
        }
    }

    fn inner(scanned: &Scanned) -> String {
        let blocks = scanned.once.iter().filter_map(|x| match x {
            Once::Block { block, .. } => Some(format!(" {{{}}}", shape(block))),
            _ => None,
        });

        format!("{}{}", scanned.html, blocks.collect::<String>())
    }

    #[test]
    fn static_markup_is_one_string() {
        let out = scan(quote! {
            <div class="a" hidden data-n=3>
                <br />
                <img src="x.png">
                <span />
                "1 < 2 & 3"
                <x-probe aria-label="say \"hi\""></x-probe>
            </div>
        });

        assert_eq!(
            out.html,
            "<div class=\"a\" hidden data-n=\"3\"><br><img src=\"x.png\"><span></span>1 &lt; 2 \
             &amp; 3<x-probe aria-label=\"say &quot;hi&quot;\"></x-probe></div>"
        );

        assert_eq!(out.marks, 0);
        assert!(messages(&out).is_empty());
    }

    #[test]
    fn text_inside_style_is_not_escaped() {
        let out = scan(quote! { <style>"a > b { color: red; }"</style> });
        assert_eq!(out.html, "<style>a > b { color: red; }</style>");
    }

    #[test]
    fn marks_are_numbered_in_document_order() {
        let out = scan(quote! {
            <div class:on={a} id="x">
                {b}
                <input prop:value={c} title={d} {hidden} />
                "text"
                {e}
            </div>
        });

        assert_eq!(out.html, "<div id=\"x\" $><!><input $>text<!></div>");
        assert_eq!(out.marks, 4);
        assert_eq!(positions(&out), [
            "0:class:on",
            "1:text",
            "2:prop:value",
            "2:attr:title",
            "2:attr:hidden",
            "3:text"
        ]);

        assert!(messages(&out).is_empty());
    }

    #[test]
    fn a_fragment_adds_no_markup() {
        let out = scan(quote! { <><p>"a"</p>{b}</> });
        assert_eq!(out.html, "<p>a</p><!>");
        assert!(messages(&out).is_empty());
    }

    #[test]
    fn handlers_and_refs_are_set_up_once() {
        let out = scan(quote! {
            <button
                ref={button}
                onclick={a}
                onpointerdown:capture:once={b}
                onwheel:passive={c}
                on:my-event={d}
                onfoo={e}
            />
        });

        assert_eq!(out.html, "<button $></button>");
        assert_eq!(once(&out), [
            "0:ref",
            "0:click:MouseEvent:0",
            "0:pointerdown:PointerEvent:9",
            "0:wheel:WheelEvent:2",
            "0:my-event:Event:0"
        ]);

        assert_eq!(positions(&out), ["0:attr:onfoo"]);
        assert!(messages(&out).is_empty());
    }

    #[test]
    fn a_component_takes_a_position() {
        let out = scan(quote! {
            <ul title={t}>
                <Badge text="a" count?={n} {note} />
                <widgets::Badge />
            </ul>
        });

        assert_eq!(out.html, "<ul $><!><!></ul>");
        assert_eq!(once(&out), [
            "1:Badge:text,count?,note",
            "2:widgets::Badge:"
        ]);
        assert!(messages(&out).is_empty());
    }

    #[test]
    fn a_block_is_a_position_with_templates_of_its_own() {
        let out = scan(quote! {
            <ul title={t}>
                if a() { <li>{b}</li> } else { "none" }
                for x in xs() { <li class:on={on(&x)} /> }
                <li />
            </ul>
        });

        assert_eq!(out.html, "<ul $><!><!><li></li></ul>");
        assert_eq!(out.marks, 3);
        assert_eq!(positions(&out), ["0:attr:title"]);
        assert_eq!(once(&out), [
            "1:if a () [<li><!></li>] else [none]",
            "2:for x in xs () [<li $></li>]",
        ]);

        assert!(messages(&out).is_empty());
    }

    #[test]
    fn if_reads_let_and_else_if() {
        let out = scan(quote! {
            if let Some(x) = a() { <p /> } else if b { <q /> } else { <r /> }
        });

        assert_eq!(out.html, "<!>");
        assert_eq!(once(&out), [
            "0:if let Some (x) = a () [<p></p>] else [<!> {if b [<q></q>] else [<r></r>]}]"
        ]);

        assert!(messages(&out).is_empty());
    }

    #[test]
    fn match_reads_arms_and_guards() {
        let out = scan(quote! {
            match tab() {
                Tab::A | Tab::B => { <a /> }
                Tab::C(n) if n > 1 => { <b>{n}</b> },
                _ => {}
            }
        });

        assert_eq!(once(&out), ["0:match tab () Tab :: A | Tab :: B \
                                 [<a></a>] Tab :: C (n) if n > 1 \
                                 [<b><!></b>] _ []"]);

        assert!(messages(&out).is_empty());
    }

    #[test]
    fn children_are_a_template_of_the_component() {
        let out = scan(quote! {
            <Panel title="t">
                <span>{a}</span>
                <Panel><b /></Panel>
            </Panel>
            <Panel></Panel>
            <p>{..children}</p>
        });

        assert_eq!(out.html, "<!><!><p><!></p>");
        assert_eq!(once(&out), [
            "0:Panel:title:<span><!></span><!>",
            "1:Panel:",
            "2:view:children",
        ]);

        assert!(positions(&out).is_empty());
        assert!(messages(&out).is_empty());
    }

    #[test]
    fn edges_say_which_ends_are_written_in_the_template() {
        let edges = |tokens| scan(tokens).edges();
        assert_eq!(edges(quote! { <li /> }), 3);
        assert_eq!(edges(quote! { <><dt /><dd>{a}</dd></> }), 3);
        assert_eq!(edges(quote! { "a" {b} }), 1);
        assert_eq!(edges(quote! { {a} <p /> }), 2);
        assert_eq!(edges(quote! { <Row /> }), 0);
        assert_eq!(edges(quote! { <p /> if a { <q /> } }), 1);
        assert_eq!(edges(quote! {}), 0);
    }

    #[test]
    fn a_malformed_block_is_an_error() {
        let header = scan(quote! { <div> for x xs() { <p /> } </div> });
        assert_eq!(messages(&header), ["expected `in`"]);
        assert_eq!(header.html, "<div></div>");
        let body = scan(quote! { if a "text" });
        assert_eq!(messages(&body), [
            "expected `{` to open the content of this block"
        ]);
        let arm = scan(quote! { match a { 1 => <p />, _ => {} } });
        assert_eq!(messages(&arm), [
            "expected `{` to open the content of this block"
        ]);
        let otherwise = scan(quote! { if a { } else <p /> });
        assert_eq!(messages(&otherwise), ["expected `{` or `if` after `else`"]);
        let close = scan(quote! { <Panel><p /></Other> });
        assert_eq!(messages(&close), ["expected `</Panel>` here"]);
        let open = scan(quote! { <Panel><p /> });
        assert_eq!(messages(&open), ["this tag is never closed"]);
        let view = scan(quote! { <style>{..a}</style> });
        assert_eq!(messages(&view).len(), 1);
    }

    #[test]
    fn a_computed_class_and_a_toggle_are_an_error() {
        let both = scan(quote! { <div class={a} class:on={b} /> });
        assert_eq!(messages(&both), [
            "an element cannot have both `class={ … }` and `class:`"
        ]);

        let literal = scan(quote! { <div class="x" class:on={b} /> });
        assert!(messages(&literal).is_empty());
        let apart = scan(quote! { <div class={a}><p class:on={b} /></div> });
        assert!(messages(&apart).is_empty());
    }

    #[test]
    fn malformed_markup_is_an_error() {
        let unclosed = scan(quote! { <div><p>"a"</div> });
        assert_eq!(messages(&unclosed), [
            "expected `</p>` here",
            "this tag is never closed",
            "this tag is never closed",
        ]);

        let stray = scan(quote! { </div> });
        assert_eq!(messages(&stray), ["this closing tag has no opening tag"]);
        let modifier = scan(quote! { <div onclick:sometimes={a} /> });
        assert_eq!(messages(&modifier), [
            "expected `capture`, `passive` or `once`"
        ]);
        let optional = scan(quote! { <div title?={a} /> });
        assert_eq!(messages(&optional), ["`?=` sets a component's property"]);
        let spaced = scan(quote! { <div data-"a b"={a} /> });
        assert_eq!(messages(&spaced), ["expected a name without spaces"]);
        let child = scan(quote! { <textarea>{a}</textarea> });
        assert_eq!(messages(&child).len(), 1);
        assert_eq!(child.marks, 0);
    }
}
