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

//! The expression editor of the Attributes tab, which validates as it is
//! typed.

use std::cell::Cell;
use std::rc::Rc;

use perspective_client::ExprValidationError;
use perspective_ui::{Dyn, Scope, View, after_commit, component, html, untracked};

use crate::components::editors::code_editor::CodeEditor;
use crate::session::Session;
use crate::tasks::{ExprValidation, validate_expression};
use crate::ui::reducer::reducer;
use crate::utils::Callback;

pub enum ExpressionEditorMsg {
    SetExpr(Rc<String>),
    ValidateComplete(ExprValidation),
}

#[derive(Clone, perspective_ui::Store)]
struct Model {
    expr: Rc<String>,
    error: Option<ExprValidationError>,
}

#[component]
pub fn ExpressionEditor(
    on_save: Rc<dyn Fn()>,
    on_validate: Rc<dyn Fn(bool)>,
    on_input: Rc<dyn Fn(Rc<String>)>,
    alias: Dyn<Option<String>>,
    disabled: Dyn<bool>,

    initial_expr: Dyn<Rc<String>>,
    reset_count: Dyn<u8>,
    session: Dyn<Session>,
) -> View {
    let scope = Scope::current();

    let start = Model {
        expr: untracked(|| initial_expr.get()),
        error: None,
    };

    let request = Cell::new(0u64);
    let (model, link) = reducer(&scope, start, {
        let alias = alias.clone();
        move |model: &Model, msg, link| match msg {
            ExpressionEditorMsg::SetExpr(val) => {
                on_input(val.clone());
                request.set(request.get() + 1);
                let callback = Callback::from({
                    let link = link.clone();
                    move |result| link.send(ExpressionEditorMsg::ValidateComplete(result))
                });

                validate_expression(
                    &untracked(|| session.get()),
                    callback,
                    request.get(),
                    (*val).clone(),
                );

                Model {
                    expr: if *model.expr == *val {
                        model.expr.clone()
                    } else {
                        val
                    },
                    error: model.error.clone(),
                }
            },
            ExpressionEditorMsg::ValidateComplete(result) => {
                if result.req_id != request.get() {
                    return model.clone();
                }

                let is_valid = result.error.is_none();
                if is_valid {
                    let session = untracked(|| session.get());
                    let _: Option<()> = try {
                        let alias = untracked(|| alias.get())?;
                        session
                            .store()
                            .peek()
                            .metadata
                            .get_expression_by_alias(&alias)?;

                        session
                            .metadata_mut()
                            .set_edit_by_alias(&alias, model.expr.to_string());
                    };
                }

                on_validate(is_valid);
                Model {
                    expr: model.expr.clone(),
                    error: result.error,
                }
            },
        }
    });

    link.send(ExpressionEditorMsg::SetExpr(model.peek().expr.clone()));
    scope.effect({
        let link = link.clone();
        let seen = std::cell::RefCell::new(None);
        move || {
            let next = (alias.get(), reset_count.get(), initial_expr.get());
            if seen.borrow().as_ref() != Some(&next) {
                let is_built = seen.replace(Some(next.clone())).is_some();
                if is_built {
                    let link = link.clone();
                    after_commit(move || link.send(ExpressionEditorMsg::SetExpr(next.2)));
                }
            }
        }
    });

    let set_expr: Rc<dyn Fn(Rc<String>)> =
        Rc::new(move |value| link.send(ExpressionEditorMsg::SetExpr(value)));

    let shown = disabled.clone();
    let text = model.clone();
    let message = model.clone();
    let error = model;
    html! {
        <label class="item_title">"Expression"</label>
        <div id="editor-container" class={shown.get().then_some("disabled")}>
            <CodeEditor
                autofocus={true}
                expr={move || text.expr()}
                autosuggest={true}
                error={move || error.error()}
                disabled={disabled}
                oninput={set_expr.clone()}
                onsave={on_save.clone()}
            />
            <div id="psp-expression-editor-meta">
                <div class="error">
                    { message.error().map(|x| x.error_message).unwrap_or_default() }
                </div>
            </div>
        </div>
    }
}
