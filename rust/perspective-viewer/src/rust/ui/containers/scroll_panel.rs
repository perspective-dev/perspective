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

//! A list which draws only the rows in view, from the size each row is said
//! to have.

use std::ops::Range;
use std::rc::Rc;

use perspective_ui::{Dyn, NodeRef, Scope, View, after_commit, batch, component, html, untracked};
use web_sys::{DragEvent, Element, Event};

use crate::utils::*;

/// A row of a [`ScrollPanel`], by the key its builder is given.
#[derive(Clone, PartialEq)]
pub struct ScrollItem {
    pub key: String,
    pub size_hint: f64,
}

pub enum ScrollPanelMsg {
    CalculateWindowContent,
    UpdateViewportDimensions,
    ResetAutoWidth,
}

#[derive(Clone, PartialEq)]
struct ContentWindow {
    scroll_top: f64,
    start_y: f64,
    visible_range: Range<usize>,
}

#[derive(Clone, PartialEq, perspective_ui::Store)]
struct Model {
    viewport_height: f64,
    viewport_width: f64,
    content_window: Option<ContentWindow>,
}

fn total_height(items: &[ScrollItem]) -> f64 {
    items
        .iter()
        .map(|x| x.size_hint)
        .reduce(|x, y| x + y)
        .unwrap_or_default()
}

fn calculate_window_content(
    viewport: &Element,
    items: &[ScrollItem],
    viewport_height: f64,
) -> ContentWindow {
    let scroll_top = viewport.scroll_top();
    let mut start_node = 0;
    let mut start_y = 0_f64;
    let mut offset = 0_f64;
    let end_node = items
        .iter()
        .enumerate()
        .find_or_last(|(i, x)| {
            if offset + x.size_hint < scroll_top {
                start_node = *i + 1;
                start_y = offset + x.size_hint;
            }

            offset += x.size_hint;
            offset > scroll_top + viewport_height
        })
        .map(|x| x.0)
        .unwrap_or_default();

    ContentWindow {
        scroll_top,
        start_y,
        visible_range: start_node..items.len().min(end_node + 2),
    }
}

type OnDrag = Option<Rc<dyn Fn(DragEvent)>>;

fn forward(callback: &OnDrag) -> impl Fn(DragEvent) + 'static {
    let callback = callback.clone();
    move |event: DragEvent| {
        if let Some(callback) = &callback {
            callback(event)
        }
    }
}

/// A scrolling list of `items`, each drawn by `row` from its key while it is
/// in view.
#[component]
pub fn ScrollPanel(
    items: Dyn<Rc<Vec<ScrollItem>>>,
    row: Rc<dyn Fn(String) -> View>,
    viewport_ref: Option<NodeRef>,
    initial_width: Option<f64>,
    class: Option<Dyn<String>>,
    id: Option<&'static str>,
    dragenter: Option<OnDrag>,
    dragover: Option<OnDrag>,
    dragleave: Option<OnDrag>,
    ondrop: Option<OnDrag>,
    on_resize: Option<Rc<PubSub<()>>>,
    on_auto_width: Option<Rc<dyn Fn(f64)>>,
    on_dimensions_reset: Option<Rc<PubSub<()>>>,
    omit_autosize_div: Option<bool>,
) -> View {
    let initial_width = initial_width.unwrap_or_default();
    let class = class.unwrap_or_default();
    let id = id.unwrap_or_default();
    let dragenter = dragenter.unwrap_or_default();
    let dragover = dragover.unwrap_or_default();
    let dragleave = dragleave.unwrap_or_default();
    let ondrop = ondrop.unwrap_or_default();
    let omit_autosize_div = omit_autosize_div.unwrap_or_default();

    let scope = Scope::current();
    let viewport = viewport_ref.unwrap_or_default();
    let start = Model {
        viewport_height: 0f64,
        viewport_width: initial_width,
        content_window: None,
    };

    let (model, link) = scope.reducer(start, {
        let viewport = viewport.clone();
        let items = items.clone();
        move |model: &Model, msg, _| {
            let Some(elem) = viewport.cast::<Element>() else {
                return model.clone();
            };

            let window = |viewport_height: f64| {
                let items = untracked(|| items.get());
                Some(calculate_window_content(&elem, &items, viewport_height))
            };

            match msg {
                ScrollPanelMsg::ResetAutoWidth => Model {
                    viewport_width: 0.0,
                    content_window: window(model.viewport_height),
                    ..model.clone()
                },
                ScrollPanelMsg::UpdateViewportDimensions => {
                    let rect = elem.get_bounding_client_rect();
                    let scroll_offset = if omit_autosize_div { 0.0 } else { 6.0 };
                    let viewport_width = model.viewport_width.max(rect.width() - scroll_offset);
                    if let Some(on_auto_width) = on_auto_width.clone() {
                        after_commit(move || on_auto_width(viewport_width));
                    }

                    Model {
                        viewport_height: rect.height() - 8.0,
                        viewport_width,
                        content_window: model.content_window.clone(),
                    }
                },
                ScrollPanelMsg::CalculateWindowContent => Model {
                    content_window: window(model.viewport_height),
                    ..model.clone()
                },
            }
        }
    });

    let measure: Rc<dyn Fn()> = Rc::new({
        let link = link.clone();
        move || {
            batch(|| {
                link.send(ScrollPanelMsg::UpdateViewportDimensions);
                link.send(ScrollPanelMsg::CalculateWindowContent);
            })
        }
    });

    let reset_sub = on_dimensions_reset.as_ref().map(|pubsub| {
        let link = link.clone();
        pubsub.add_listener(move |_| {
            batch(|| {
                link.send(ScrollPanelMsg::ResetAutoWidth);
                link.send(ScrollPanelMsg::CalculateWindowContent);
            })
        })
    });

    let resize_sub = on_resize.as_ref().map(|pubsub| {
        let measure = measure.clone();
        pubsub.add_listener(move |_| measure())
    });

    scope.on_cleanup(move || std::mem::drop((reset_sub, resize_sub)));
    scope.effect({
        let items = items.clone();
        let model = model.clone();
        let measure = measure.clone();
        move || {
            items.get();
            model.viewport_height();
            model.viewport_width();
            model.content_window();
            let measure = measure.clone();
            after_commit(move || {
                measure();
                after_commit(move || measure());
            });
        }
    });

    let onscroll = move |_: Event| measure();
    let shown = scope.memo({
        let items = items.clone();
        let model = model.clone();
        move || {
            let items = items.get();
            model
                .content_window()
                .map(|cw| {
                    items[cw.visible_range.start.min(items.len())
                        ..cw.visible_range.end.min(items.len())]
                        .iter()
                        .map(|x| x.key.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        }
    });

    let content_style = Dyn::new(move || format!("height:{}px", total_height(&items.get())));
    let window_style = {
        let model = model.clone();
        move || {
            model.content_window().map(|cw| {
                format!(
                    "position:sticky;top:0;transform:translateY({}px);",
                    cw.start_y - cw.scroll_top
                )
            })
        }
    };

    let width_style = move || format!("width:{}px", model.viewport_width().max(0.0));
    let has_rows = {
        let shown = shown.clone();
        move || !shown.get().is_empty()
    };

    let empty_style = content_style.clone();
    html! {
        <div
            ref={viewport}
            id={id}
            onscroll={onscroll}
            ondragover={forward(&dragover)}
            ondragenter={forward(&dragenter)}
            ondragleave={forward(&dragleave)}
            ondrop={forward(&ondrop)}
            class={class.get()}
        >
            if has_rows() {
                <div style={window_style()} class={"scroll-panel-container"}>
                    for key in shown.get() {
                        {..row(key)}
                    }
                    if !omit_autosize_div {
                        <div style={width_style()} class={"scroll-panel-auto-width"} />
                    }
                </div>
                <div style={content_style.get()} class={"scroll-panel-content"} />
            } else {
                <div style={empty_style.get()} />
            }
        </div>
    }
}
