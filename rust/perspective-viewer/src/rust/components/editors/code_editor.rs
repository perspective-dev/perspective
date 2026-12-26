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

mod function_dropdown;
mod highlight;
mod suggestion;

use std::ops::Range;
use std::rc::Rc;

use perspective_client::ExprValidationError;
use perspective_client::config::CompletionItemSuggestion;
use wasm_bindgen::JsCast;
use web_sys::*;
use yew::prelude::*;

use self::highlight::highlight;
use self::suggestion::SuggestionEdit;
use crate::components::editors::code_editor::function_dropdown::{
    FunctionDropDownElement, FunctionDropDownPortal,
};
use crate::exprtk::{Cursor, tokenize};
use crate::ui::MirroredTextarea;
use crate::utils::*;

#[derive(Properties, PartialEq)]
pub struct CodeEditorProps {
    pub expr: Rc<String>,
    pub oninput: Callback<Rc<String>>,
    pub onsave: Callback<()>,
    pub disabled: bool,

    #[prop_or_default]
    pub autofocus: bool,

    #[prop_or_default]
    pub wordwrap: bool,

    #[prop_or_default]
    pub autosuggest: bool,

    #[prop_or_default]
    pub select_all: Subscriber<()>,

    #[prop_or_default]
    pub error: Option<ExprValidationError>,

    #[prop_or_default]
    pub contained: bool,
}

/// A syntax-highlighted text editor component.
#[function_component(CodeEditor)]
pub fn code_editor(props: &CodeEditorProps) -> Html {
    let select_all = use_state_eq(|| false);
    let caret_position = use_state_eq(|| 0_u32);
    let scroll_offset = use_state_eq(|| (0., 0.));
    let textarea_ref = use_node_ref();
    let content_ref = use_node_ref();
    let lineno_ref = use_node_ref();
    let filter_dropdown = use_memo((), |_| FunctionDropDownElement::default());
    let mut cursor = Cursor::new(&props.error);
    let terms = tokenize(&props.expr)
        .into_iter()
        .map(|token| highlight(&mut cursor, token, *caret_position))
        .collect::<Html>();

    let onkeydown = use_callback(
        KeyDownDeps {
            caret_position: caret_position.setter(),
            onsave: props.onsave.clone(),
            oninput: props.oninput.clone(),
            suggestions: (*filter_dropdown).clone(),
        },
        on_keydown,
    );

    let on_select = use_callback(
        (
            textarea_ref.clone(),
            caret_position.setter(),
            props.oninput.clone(),
        ),
        |value: CompletionItemSuggestion, (textarea_ref, caret_position, oninput)| {
            if let Some(elem) = textarea_ref.cast::<web_sys::HtmlTextAreaElement>() {
                insert_suggestion(&elem, &value, oninput);
            }

            caret_position.set(0);
        },
    );

    let oninput = use_callback(props.oninput.clone(), |event, deps| {
        on_input_callback(event, deps)
    });

    let onscroll = use_callback((scroll_offset.setter(), textarea_ref.clone()), |_, deps| {
        on_scroll(&deps.0, &deps.1)
    });

    let autofocus = props.autofocus;
    use_effect_with((props.expr.clone(), textarea_ref.clone()), {
        move |(expr, textarea_ref)| {
            let Some(elem) = textarea_ref.cast::<web_sys::HtmlTextAreaElement>() else {
                return;
            };

            if autofocus {
                let _ = elem.focus();
            }

            if **expr != elem.value() {
                elem.set_value(&format!("{expr}"));
                elem.set_scroll_top(0.);
                elem.set_scroll_left(0.);
                let _ = elem.set_caret_position(0);
            }
        }
    });

    // select_all.set(props.select_all);
    use_effect_with((select_all.setter(), props.select_all.clone()), {
        move |(select_all, props_select_all)| {
            clone!(select_all);
            let sub = props_select_all.add_listener(move |()| select_all.set(true));
            move || drop(sub)
        }
    });

    // select_all.set(props.select_all);
    use_effect_with((select_all, textarea_ref.clone()), {
        move |(select_all, textarea_ref)| {
            if **select_all && let Some(elem) = textarea_ref.cast::<web_sys::HtmlTextAreaElement>()
            {
                let _ = elem.focus();
                let _ = elem.select_all();
            }

            select_all.set(false);
        }
    });

    // ????
    let autofocus = props.autofocus;
    use_effect_with((props.error.clone(), textarea_ref.clone()), {
        move |(_, textarea_ref)| {
            if autofocus && let Some(elem) = textarea_ref.cast::<web_sys::HtmlTextAreaElement>() {
                let _ = elem.focus();
            }
        }
    });

    // Sync scrolling between textarea and formatted HTML
    use_effect_with(
        (scroll_offset, content_ref.clone(), lineno_ref.clone()),
        |deps| scroll_sync(&deps.0, &deps.1, &deps.2),
    );

    let portal_dropdown = filter_dropdown.clone();

    // Blur if this element is not in the tree
    use_effect_with(filter_dropdown.clone(), |filter_dropdown| {
        clone!(filter_dropdown);
        move || {
            let _ = filter_dropdown.hide();
        }
    });

    // Show autocomplete
    use_effect_with(
        (
            props.autosuggest,
            filter_dropdown,
            cursor.auto.clone(),
            cursor.noderef.clone(),
        ),
        |deps| {
            if deps.0 {
                autocomplete(&deps.1, &deps.2, &deps.3)
            }
        },
    );

    let error_line = props.error.as_ref().map(|x| x.line);
    let line_numbers = cursor
        .map_rows(|x| html!(
            <span
                class={if Some(x) == error_line {"line_number error_highlight"} else {"line_number"}}
            >
                { x + 1 }
            </span>
        ))
        .collect::<Html>();

    let mut outer_class = classes!("scrollable");
    let mut inner_class = classes!("editor-inner", "scrollable");

    if props.wordwrap {
        outer_class.push("wordwrap");
        inner_class.push("wordwrap");
    };

    if props.contained {
        outer_class.push("contained")
    }

    clone!(props.disabled);
    html! {
        <>
            <div id="editor" class={outer_class}>
                <div id="line_numbers" ref={lineno_ref}>{ line_numbers }</div>
                <MirroredTextarea
                    id="textarea_editable"
                    mirror_id="content"
                    class={inner_class}
                    mirror={terms}
                    {textarea_ref}
                    mirror_ref={content_ref}
                    {disabled}
                    {oninput}
                    {onscroll}
                    {onkeydown}
                >
                    <div id="editor-height-sizer" />
                </MirroredTextarea>
            </div>
            <FunctionDropDownPortal element={(*portal_dropdown).clone()} {on_select} />
        </>
    }
}

/// Capture the input (for re-parse) and caret position whenever the input
/// text changes.
fn on_input_callback(
    event: InputEvent,
    // position: &UseStateSetter<u32>,
    oninput: &Callback<Rc<String>>,
) {
    let elem = event
        .target()
        .unwrap()
        .unchecked_into::<web_sys::HtmlTextAreaElement>();

    oninput.emit(elem.value().into());
    // position.set(elem.get_caret_position().unwrap_or_default());
}

#[derive(PartialEq)]
struct KeyDownDeps {
    /// Where suggestions are offered, or `0` for nowhere until the next key.
    caret_position: UseStateSetter<u32>,
    onsave: Callback<()>,
    oninput: Callback<Rc<String>>,
    suggestions: FunctionDropDownElement,
}

fn insert_suggestion(
    elem: &web_sys::HtmlTextAreaElement,
    value: &CompletionItemSuggestion,
    oninput: &Callback<Rc<String>>,
) -> bool {
    let edit = elem
        .get_caret_position()
        .and_then(|caret| SuggestionEdit::new(&elem.value(), caret, value));

    edit.is_some_and(|edit| replace_text(elem, edit.range, &edit.text, edit.selection, oninput))
}

fn replace_text(
    elem: &web_sys::HtmlTextAreaElement,
    range: Range<u32>,
    text: &str,
    selection: Range<u32>,
    oninput: &Callback<Rc<String>>,
) -> bool {
    let replaced = elem.set_range_text_with_start_and_end(text, range.start, range.end);
    if replaced.is_err() {
        return false;
    }

    let _ = elem.focus();
    let _ = elem.set_selection_range(selection.start, selection.end);
    oninput.emit(elem.value().into());
    true
}

fn on_suggestion_keydown(
    event: &KeyboardEvent,
    elem: &web_sys::HtmlTextAreaElement,
    deps: &KeyDownDeps,
) -> bool {
    let has_modifier = event.shift_key() || event.ctrl_key() || event.alt_key() || event.meta_key();

    if has_modifier || event.is_composing() {
        return false;
    }

    let Some(selected) = deps.suggestions.selected() else {
        return false;
    };

    match event.key().as_str() {
        "ArrowDown" => deps.suggestions.item_down(),
        "ArrowUp" => deps.suggestions.item_up(),
        "Enter" if insert_suggestion(elem, &selected, &deps.oninput) => deps.caret_position.set(0),
        "Escape" => deps.caret_position.set(0),
        _ => return false,
    }

    event.prevent_default();
    true
}

/// Overide for special non-character commands e.g. shift+enter
fn on_keydown(event: KeyboardEvent, deps: &KeyDownDeps) {
    let elem = event
        .target()
        .unwrap()
        .unchecked_into::<web_sys::HtmlTextAreaElement>();

    if on_suggestion_keydown(&event, &elem, deps) {
        return;
    }

    deps.caret_position
        .set(elem.get_caret_position().unwrap_or_default());
    if event.shift_key() && event.key_code() == 13 {
        event.prevent_default();
        deps.onsave.emit(())
    }

    // handle the tab key press
    if event.key() == "Tab" {
        event.prevent_default();
        let start = elem.selection_start().ok().flatten().unwrap_or_default();
        let end = elem.selection_end().ok().flatten().unwrap_or(start);
        let caret = start + 1;
        replace_text(&elem, start..end, "\t", caret..caret, &deps.oninput);
    }
}

/// Scrolling callback
fn on_scroll(scroll: &UseStateSetter<(f64, f64)>, editable: &NodeRef) {
    if let Some(div) = editable.cast::<HtmlElement>() {
        scroll.set((div.scroll_top(), div.scroll_left()));
    }
}

/// Scrolling sync
fn scroll_sync(scroll: &UseStateHandle<(f64, f64)>, div: &NodeRef, lineno: &NodeRef) {
    if let Some(div) = div.cast::<HtmlElement>() {
        div.set_scroll_top(scroll.0);
        div.set_scroll_left(scroll.1);
    }

    if let Some(div) = lineno.cast::<HtmlElement>() {
        div.set_scroll_top(scroll.0);
    }
}

/// Autocomplete
/// TODO this should use a portal
fn autocomplete(
    filter_dropdown: &Rc<FunctionDropDownElement>,
    token: &Option<String>,
    target: &NodeRef,
) {
    let elem = target
        .cast::<HtmlElement>()
        .filter(|elem| elem.is_connected());

    let _ = match (token, elem) {
        (Some(x), Some(elem)) => filter_dropdown.autocomplete(x.clone(), elem),
        _ => filter_dropdown.hide(),
    };
}
