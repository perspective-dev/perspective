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

//! A syntax-highlighted text editor.

mod function_dropdown;
pub mod suggestion;

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use perspective_client::ExprValidationError;
use perspective_client::config::CompletionItemSuggestion;
use perspective_js::utils::global;
use perspective_ui::{Dyn, NodeRef, Scope, View, after_commit, component, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, Event, HtmlElement, HtmlTextAreaElement, InputEvent, KeyboardEvent, Node};

use self::function_dropdown::{FunctionDropDown, FunctionDropDownModal};
use self::suggestion::SuggestionEdit;
use crate::exprtk::{Cursor, Token, tokenize};
use crate::ui::form::mirrored_textarea::MirroredTextarea;
use crate::utils::*;

/// One token of the highlighted text, as it is shown.
#[derive(Clone, PartialEq)]
struct Piece {
    class: Option<&'static str>,
    text: String,
    is_error: bool,
    is_auto: bool,
}

impl Piece {
    fn build(&self) -> Element {
        let document = global::document();
        let element = |name: &str| document.create_element(name).unwrap();
        let Some(class) = self.class else {
            return element("br");
        };

        let inner = element("span");
        inner.set_class_name(class);
        inner.set_text_content(Some(&self.text));
        if !self.is_error && !self.is_auto {
            return inner;
        }

        let outer = element("span");
        if self.is_error {
            outer.set_class_name("error_highlight");
        }

        let _ = outer.append_child(&inner);
        outer
    }
}

struct Highlighted {
    pieces: Vec<Piece>,

    /// The token being typed, and which piece shows it.
    auto: Option<(String, usize)>,
}

fn highlight(expr: &str, error: &Option<ExprValidationError>, caret: u32) -> Highlighted {
    let mut cursor = Cursor::new(error);
    let mut pieces = Vec::new();
    let mut anchor = None;
    let mut auto = None;
    for token in tokenize(expr) {
        cursor.txt = token.content();
        let is_break = matches!(token, Token::Break(_));
        let is_auto = cursor.is_autocomplete(caret) && !is_break;
        let is_error = cursor.is_error() && !is_break;
        if is_auto {
            anchor = Some(pieces.len());
        }

        pieces.push(Piece {
            class: (!is_break).then(|| token.class_name()),
            text: token.content().to_owned(),
            is_error,
            is_auto,
        });

        if cursor.is_autocomplete(caret) && matches!(token, Token::Symbol(_)) {
            auto = Some(token.content().to_owned());
        }

        if is_break {
            cursor.increment_line();
        } else {
            cursor.increment_column(token.content());
        }
    }

    Highlighted {
        pieces,
        auto: auto.zip(anchor),
    }
}

/// The pieces a mirror shows, each with its element.
#[derive(Default)]
struct Shown(Vec<(Piece, Element)>);

impl Shown {
    /// Show `next` in `mirror`, replacing only the pieces which differ.
    fn patch(&mut self, mirror: &Element, next: Vec<Piece>) {
        if mirror.last_child().is_none() {
            let _ = mirror.append_child(&global::document().create_text_node(" "));
        }

        let old = &self.0;
        let limit = old.len().min(next.len());
        let head = (0..limit).take_while(|i| old[*i].0 == next[*i]).count();
        let tail = (0..limit - head)
            .take_while(|i| old[old.len() - 1 - i].0 == next[next.len() - 1 - i])
            .count();

        let before: Option<Node> = match tail {
            0 => mirror.last_child(),
            _ => Some(old[old.len() - tail].1.clone().into()),
        };

        for (_, element) in &old[head..old.len() - tail] {
            element.remove();
        }

        let added = next[head..next.len() - tail]
            .iter()
            .map(|piece| {
                let element = piece.build();
                let _ = mirror.insert_before(&element, before.as_ref());
                (piece.clone(), element)
            })
            .collect::<Vec<_>>();

        let kept = self.0.split_off(self.0.len() - tail);
        self.0.truncate(head);
        self.0.extend(added);
        self.0.extend(kept);
    }
}

fn line_count(expr: &str) -> u32 {
    tokenize(expr)
        .iter()
        .filter(|x| matches!(x, Token::Break(_)))
        .count() as u32
        + 1
}

fn insert_suggestion(
    elem: &HtmlTextAreaElement,
    value: &CompletionItemSuggestion,
    oninput: &Rc<dyn Fn(Rc<String>)>,
) -> bool {
    let edit = elem
        .get_caret_position()
        .and_then(|caret| SuggestionEdit::new(&elem.value(), caret, value));

    edit.is_some_and(|edit| replace_text(elem, edit.range, &edit.text, edit.selection, oninput))
}

fn replace_text(
    elem: &HtmlTextAreaElement,
    range: Range<u32>,
    text: &str,
    selection: Range<u32>,
    oninput: &Rc<dyn Fn(Rc<String>)>,
) -> bool {
    let replaced = elem.set_range_text_with_start_and_end(text, range.start, range.end);
    if replaced.is_err() {
        return false;
    }

    let _ = elem.focus();
    let _ = elem.set_selection_range(selection.start, selection.end);
    oninput(elem.value().into());
    true
}

fn event_textarea(event: &Event) -> Option<HtmlTextAreaElement> {
    event
        .target()
        .and_then(|x| x.dyn_into::<HtmlTextAreaElement>().ok())
}

#[component]
pub fn CodeEditor(
    expr: Dyn<Rc<String>>,
    oninput: Rc<dyn Fn(Rc<String>)>,
    onsave: Rc<dyn Fn()>,
    disabled: Option<Dyn<bool>>,
    autofocus: Option<bool>,
    wordwrap: Option<Dyn<bool>>,
    autosuggest: Option<bool>,
    select_all: Option<Subscriber<()>>,
    error: Option<Dyn<Option<ExprValidationError>>>,
    contained: Option<bool>,
) -> View {
    let disabled = disabled.unwrap_or_default();
    let autofocus = autofocus.unwrap_or_default();
    let wordwrap = wordwrap.unwrap_or_default();
    let autosuggest = autosuggest.unwrap_or_default();
    let select_all = select_all.unwrap_or_default();
    let error = error.unwrap_or_default();
    let contained = contained.unwrap_or_default();

    let scope = Scope::current();

    let caret = scope.state(0u32);
    let scroll = scope.state((0.0f64, 0.0f64));
    let textarea = NodeRef::default();
    let content = NodeRef::default();
    let lineno = NodeRef::default();
    let dropdown = FunctionDropDown::default();
    let on_keydown: Rc<dyn Fn(KeyboardEvent)> = Rc::new({
        let caret = caret.clone();
        let dropdown = dropdown.clone();
        let oninput = oninput.clone();
        move |event: KeyboardEvent| {
            let Some(elem) = event_textarea(&event) else {
                return;
            };

            let has_modifier =
                event.shift_key() || event.ctrl_key() || event.alt_key() || event.meta_key();

            if !has_modifier
                && !event.is_composing()
                && let Some(selected) = dropdown.selected()
            {
                let handled = match event.key().as_str() {
                    "ArrowDown" => {
                        dropdown.item_down();
                        true
                    },
                    "ArrowUp" => {
                        dropdown.item_up();
                        true
                    },
                    "Enter" if insert_suggestion(&elem, &selected, &oninput) => {
                        caret.set(0);
                        true
                    },
                    "Escape" => {
                        caret.set(0);
                        true
                    },
                    _ => false,
                };

                if handled {
                    event.prevent_default();
                    return;
                }
            }

            caret.set(elem.get_caret_position().unwrap_or_default());
            if event.shift_key() && event.key_code() == 13 {
                event.prevent_default();
                onsave()
            }

            if event.key() == "Tab" {
                event.prevent_default();
                let start = elem.selection_start().ok().flatten().unwrap_or_default();
                let end = elem.selection_end().ok().flatten().unwrap_or(start);
                let next = start + 1;
                replace_text(&elem, start..end, "\t", next..next, &oninput);
            }
        }
    });

    let on_select: Rc<dyn Fn(CompletionItemSuggestion)> = Rc::new({
        let textarea = textarea.clone();
        let caret = caret.clone();
        let oninput = oninput.clone();
        move |value| {
            if let Some(elem) = textarea.cast::<HtmlTextAreaElement>() {
                insert_suggestion(&elem, &value, &oninput);
            }

            caret.set(0);
        }
    });

    let on_input: Rc<dyn Fn(InputEvent)> = Rc::new(move |event: InputEvent| {
        if let Some(elem) = event_textarea(&event) {
            oninput(elem.value().into());
        }
    });

    let on_scroll: Rc<dyn Fn(Event)> = Rc::new({
        let textarea = textarea.clone();
        let scroll = scroll.clone();
        move |_: Event| {
            if let Some(div) = textarea.cast::<HtmlElement>() {
                scroll.set((div.scroll_top(), div.scroll_left()));
            }
        }
    });

    let view = {
        let expr = expr.clone();
        let rows = expr;
        let error = error.clone();
        let textarea = textarea.clone();
        let content = content.clone();
        let lineno = lineno.clone();
        let dropdown = dropdown.clone();
        let wordwrap_outer = wordwrap.clone();
        html! {
            <div
                id="editor"
                class={
                    let mut class = "scrollable".to_owned();
                    if wordwrap_outer.get() {
                        class.push_str(" wordwrap");
                    }

                    if contained {
                        class.push_str(" contained");
                    }

                    class
                }
            >
                <div id="line_numbers" ref={lineno}>
                    for row in 0..line_count(&rows.get()) {
                        <span
                            class={
                                if error.get().is_some_and(|x| x.line == row) {
                                    "line_number error_highlight"
                                } else {
                                    "line_number"
                                }
                            }
                        >{ row + 1 }</span>
                    }
                </div>
                <MirroredTextarea
                    id="textarea_editable"
                    mirror_id={"content"}
                    class={
                        move || {
                            if wordwrap.get() {
                                "editor-inner scrollable wordwrap".to_owned()
                            } else {
                                "editor-inner scrollable".to_owned()
                            }
                        }
                    }
                    textarea_ref={textarea}
                    mirror_ref={content}
                    disabled={disabled}
                    oninput={on_input.clone()}
                    onscroll={on_scroll.clone()}
                    onkeydown={on_keydown.clone()}
                >
                    <div id="editor-height-sizer" />
                </MirroredTextarea>
            </div>
            <FunctionDropDownModal element={dropdown} on_select={on_select.clone()} />
        }
    };

    scope.effect({
        let expr = expr.clone();
        let textarea = textarea.clone();
        move || {
            let expr = expr.get();
            let textarea = textarea.clone();
            after_commit(move || {
                let Some(elem) = textarea.cast::<HtmlTextAreaElement>() else {
                    return;
                };

                if autofocus {
                    let _ = elem.focus();
                }

                if *expr != elem.value() {
                    elem.set_value(&expr);
                    elem.set_scroll_top(0.);
                    elem.set_scroll_left(0.);
                    let _ = elem.set_caret_position(0);
                }
            });
        }
    });

    let sub = select_all.add_listener({
        let textarea = textarea.clone();
        move |()| {
            if let Some(elem) = textarea.cast::<HtmlTextAreaElement>() {
                let _ = elem.focus();
                elem.select();
            }
        }
    });

    scope.on_cleanup(move || drop(sub));

    scope.effect({
        let error = error.clone();
        move || {
            error.get();
            let textarea = textarea.clone();
            after_commit(move || {
                if autofocus && let Some(elem) = textarea.cast::<HtmlTextAreaElement>() {
                    let _ = elem.focus();
                }
            });
        }
    });

    let shown: Rc<RefCell<Shown>> = Rc::default();
    let anchor: Rc<RefCell<Option<(String, Element)>>> = Rc::default();
    let suggest: Rc<dyn Fn()> = Rc::new({
        let anchor = anchor.clone();
        move || {
            if autosuggest {
                match anchor.borrow().clone() {
                    Some((token, elem)) if elem.is_connected() => {
                        dropdown.autocomplete(&token, elem.unchecked_into())
                    },
                    _ => dropdown.hide(),
                }
            }
        }
    });

    let scrolled: Rc<dyn Fn()> = Rc::new({
        let content = content.clone();
        let scroll = scroll.clone();
        move || {
            let (top, left) = scroll.value();
            if let Some(div) = content.cast::<HtmlElement>() {
                div.set_scroll_top(top);
                div.set_scroll_left(left);
            }

            if let Some(div) = lineno.cast::<HtmlElement>() {
                div.set_scroll_top(top);
            }
        }
    });

    scope.effect({
        let scrolled = scrolled.clone();
        let suggest = suggest.clone();
        move || {
            let text = expr.get();
            let error = error.get();
            let position = caret.value();
            let content = content.clone();
            let shown = shown.clone();
            let anchor = anchor.clone();
            let scrolled = scrolled.clone();
            let suggest = suggest.clone();
            after_commit(move || {
                let Some(mirror) = content.cast::<Element>() else {
                    return;
                };

                let highlighted = highlight(&text, &error, position);
                let mut shown = shown.borrow_mut();
                shown.patch(&mirror, highlighted.pieces);
                *anchor.borrow_mut() = highlighted
                    .auto
                    .map(|(token, index)| (token, shown.0[index].1.clone()));

                scrolled();
                suggest();
            });
        }
    });

    scope.effect(move || {
        scroll.value();
        let scrolled = scrolled.clone();
        let suggest = suggest.clone();
        after_commit(move || {
            scrolled();
            suggest();
        });
    });

    view
}
