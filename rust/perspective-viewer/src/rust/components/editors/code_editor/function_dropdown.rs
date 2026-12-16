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

use std::cell::RefCell;
use std::rc::Rc;

use perspective_client::config::{COMPLETIONS, CompletionItemSuggestion};
use perspective_js::utils::ApiResult;
use web_sys::*;
use yew::html::ImplicitClone;
use yew::prelude::*;

use crate::components::style::StyleSurface;
use crate::ui::PortalModal;
use crate::utils::*;

#[derive(Default)]
struct FunctionDropDownState {
    values: Vec<CompletionItemSuggestion>,
    selected: usize,
    target: Option<HtmlElement>,
}

#[derive(Clone, Default)]
pub struct FunctionDropDownElement {
    state: Rc<RefCell<FunctionDropDownState>>,
    notify: Rc<PubSub<()>>,
}

impl PartialEq for FunctionDropDownElement {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
    }
}

impl ImplicitClone for FunctionDropDownElement {}

impl FunctionDropDownElement {
    pub fn autocomplete(&self, input: String, target: HtmlElement) -> ApiResult<()> {
        let values = filter_values(&input);
        if values.is_empty() {
            self.hide()?;
        } else {
            let mut s = self.state.borrow_mut();
            if s.target.is_none() || s.values != values {
                s.selected = 0;
            }

            s.values = values;
            s.target = Some(target);
            drop(s);
            self.notify.emit(());
        }

        Ok(())
    }

    /// The highlighted suggestion, if the list is open.
    pub fn selected(&self) -> Option<CompletionItemSuggestion> {
        let state = self.state.borrow();
        state.target.as_ref()?;
        state.values.get(state.selected).copied()
    }

    pub fn item_down(&self) {
        self.step(1);
    }

    pub fn item_up(&self) {
        self.step(-1);
    }

    fn step(&self, delta: isize) {
        let mut state = self.state.borrow_mut();
        let len = state.values.len() as isize;
        if len > 0 {
            state.selected = (state.selected as isize + delta).rem_euclid(len) as usize;
        }

        drop(state);
        self.notify.emit(());
    }

    pub fn hide(&self) -> ApiResult<()> {
        self.state.borrow_mut().target = None;
        self.notify.emit(());
        Ok(())
    }
}

#[derive(Properties, PartialEq)]
pub struct FunctionDropDownPortalProps {
    pub element: FunctionDropDownElement,
    pub on_select: Callback<CompletionItemSuggestion>,
}

pub struct FunctionDropDownPortal {
    _sub: Subscription,
}

impl Component for FunctionDropDownPortal {
    type Message = ();
    type Properties = FunctionDropDownPortalProps;

    fn create(ctx: &Context<Self>) -> Self {
        let link = ctx.link().clone();
        let sub = ctx
            .props()
            .element
            .notify
            .add_listener(move |()| link.send_message(()));
        Self { _sub: sub }
    }

    fn update(&mut self, _ctx: &Context<Self>, _msg: ()) -> bool {
        true
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let state = ctx.props().element.state.borrow();
        let target = state.target.clone();
        let on_close = {
            let element = ctx.props().element.clone();
            Callback::from(move |()| {
                let _ = element.hide();
            })
        };

        if target.is_some() {
            let values = state.values.clone();
            let selected = state.selected;
            let on_select = ctx.props().on_select.clone();
            drop(state);

            html! {
                <PortalModal
                    tag_name="perspective-dropdown"
                    sheet={StyleSurface::FunctionDropdown.sheet()}
                    {target}
                    own_focus=false
                    {on_close}
                >
                    <FunctionDropDownView {values} {selected} {on_select} />
                </PortalModal>
            }
        } else {
            html! {}
        }
    }
}

#[derive(Properties, PartialEq)]
struct FunctionDropDownViewProps {
    values: Vec<CompletionItemSuggestion>,
    selected: usize,
    on_select: Callback<CompletionItemSuggestion>,
}

#[function_component]
fn FunctionDropDownView(props: &FunctionDropDownViewProps) -> Html {
    let body = html! {
        if !props.values.is_empty() {
            { for props.values
                    .iter()
                    .enumerate()
                    .map(|(idx, value)| {
                        let click = props.on_select.reform({
                            let value = *value;
                            move |event: MouseEvent| {
                                event.prevent_default();
                                value
                            }
                        });

                        html! {
                            if idx == props.selected {
                                <div onmousedown={click} class="selected">
                                    <span style="font-weight:500">{ value.label }</span>
                                    <br/>
                                    <span style="padding-left:12px">{ value.documentation }</span>
                                </div>
                            } else {
                                <div onmousedown={click}>
                                    <span style="font-weight:500">{ value.label }</span>
                                    <br/>
                                    <span style="padding-left:12px">{ value.documentation }</span>
                                </div>
                            }
                        }
                    }) }
        }
    };

    html! { <>{ body }</> }
}

fn filter_values(input: &str) -> Vec<CompletionItemSuggestion> {
    let input = input.to_lowercase();
    COMPLETIONS
        .iter()
        .filter(|x| x.label.to_lowercase().starts_with(&input))
        .cloned()
        .collect::<Vec<_>>()
}
