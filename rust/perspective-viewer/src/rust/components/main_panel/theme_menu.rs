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

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use perspective_js::utils::ApiFuture;
use perspective_ui::{Dyn, NodeRef, Scope, Value, View, after_commit, component, html, untracked};
use wasm_bindgen::JsCast;
use web_sys::*;

use crate::global;
use crate::utils::{PtrEqRc, set_timeout};

/// How long the pointer rests on a row before its theme is previewed, which
/// keeps a preview and its revert under the WCAG 2.3.1 rate of three flashes
/// a second.
const PREVIEW_DWELL_MS: i32 = 350;

/// Whether the user asks for reduced motion, under which a hover previews
/// nothing.
fn prefers_reduced_motion() -> bool {
    global::window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
}

/// What a theme pick applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeTarget {
    Panel,
    Workspace,
}

/// A pick from the theme menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    Named(String),

    /// The target's own theme is cleared: a panel follows the workspace theme,
    /// the workspace takes the first registered theme.
    Clear,
}

/// The themes the menu offers and the ones in effect.
#[derive(Clone, PartialEq)]
pub struct ThemeMenuProps {
    pub themes: PtrEqRc<Vec<String>>,

    /// Whether there is an active panel to theme.
    pub has_panel: bool,

    /// The active panel's own theme, or `None` when it follows the workspace
    /// theme.
    pub panel_theme: Option<String>,

    /// The workspace theme as explicitly set, or `None` for the default.
    pub workspace_theme: Option<String>,

    /// The workspace theme in effect, which a panel with no theme shows.
    pub shown_workspace_theme: Option<String>,
}

pub enum ThemeMenuMsg {
    Target(ThemeTarget),

    /// The pointer is over a choice, or has left the list.
    Hover(Option<ThemeChoice>),

    /// The pointer has rested on a choice for [`PREVIEW_DWELL_MS`].
    Dwelled(Rc<ThemeChoice>),
}

/// What the menu does not show: the preview and the hover waiting to be one.
#[derive(Default)]
struct Hovering {
    /// The choice this menu is previewing.
    previewed: Option<ThemeChoice>,

    /// The hovered choice waiting out its dwell.
    dwelling: Option<Rc<ThemeChoice>>,
}

/// The status bar's theme menu: a target switch above the themes the target
/// can take, with its own theme pinned first as the row that clears it.
#[component]
pub fn ThemeMenu(
    props: Dyn<ThemeMenuProps>,
    on_select: Rc<dyn Fn(ThemeTarget, ThemeChoice)>,
    on_preview: Rc<dyn Fn(ThemeTarget, Option<ThemeChoice>)>,
) -> View {
    let scope = Scope::current();
    let root_ref = NodeRef::default();
    let items_ref = NodeRef::default();
    let width = Rc::new(Cell::new(0.0));
    let ratchet_width: Rc<dyn Fn()> = Rc::new({
        let root_ref = root_ref.clone();
        move || {
            let Some(root) = root_ref.cast::<HtmlElement>() else {
                return;
            };

            let next = root.get_bounding_client_rect().width();
            if next > width.get() {
                width.set(next);
                let _ = root.style().set_property("min-width", &format!("{next}px"));
            }
        }
    });

    let start = if untracked(|| props.get().has_panel) {
        ThemeTarget::Panel
    } else {
        ThemeTarget::Workspace
    };

    let previews = !prefers_reduced_motion();
    let hovering: RefCell<Hovering> = RefCell::default();
    let (target, link) = crate::ui::reducer::reducer(&scope, Value(start), {
        let ratchet_width = ratchet_width.clone();
        move |target: &Value<ThemeTarget>, msg, link| {
            let mut hovering = hovering.borrow_mut();
            match msg {
                ThemeMenuMsg::Target(next) => {
                    ratchet_width();
                    hovering.dwelling = None;
                    hovering.previewed = None;
                    on_preview(target.0, None);
                    return Value(next);
                },
                ThemeMenuMsg::Hover(_) if !previews => {},
                ThemeMenuMsg::Hover(None) => {
                    hovering.dwelling = None;
                    if hovering.previewed.take().is_some() {
                        on_preview(target.0, None);
                    }
                },
                ThemeMenuMsg::Hover(hover) if hover == hovering.previewed => {
                    hovering.dwelling = None;
                },
                ThemeMenuMsg::Hover(Some(choice)) => {
                    if hovering.dwelling.as_deref() != Some(&choice) {
                        let dwelling = Rc::new(choice);
                        hovering.dwelling = Some(dwelling.clone());
                        let link = link.clone();
                        ApiFuture::spawn(async move {
                            set_timeout(PREVIEW_DWELL_MS).await?;
                            link.send(ThemeMenuMsg::Dwelled(dwelling));
                            Ok(())
                        });
                    }
                },
                ThemeMenuMsg::Dwelled(dwelled) => {
                    if hovering
                        .dwelling
                        .take_if(|dwelling| Rc::ptr_eq(dwelling, &dwelled))
                        .is_some()
                    {
                        hovering.previewed = Some((*dwelled).clone());
                        on_preview(target.0, hovering.previewed.clone());
                    }
                },
            }

            target.clone()
        }
    });

    scope.effect({
        let props = props.clone();
        let target = target.clone();
        move || {
            props.get();
            target.value();
            let ratchet_width = ratchet_width.clone();
            after_commit(move || ratchet_width());
        }
    });

    let switch = |to: ThemeTarget, label: &'static str| {
        let onmousedown = {
            let link = link.clone();
            let props = props.clone();
            move |event: MouseEvent| {
                event.prevent_default();
                let enabled = to == ThemeTarget::Workspace || untracked(|| props.get().has_panel);
                if enabled {
                    link.send(ThemeMenuMsg::Target(to));
                }
            }
        };

        let class = {
            let target = target.clone();
            let props = props.clone();
            move || {
                let mut class = "theme-menu-target".to_owned();
                if target.value() == to {
                    class.push_str(" selected");
                }

                if to == ThemeTarget::Panel && !props.get().has_panel {
                    class.push_str(" disabled");
                }

                class
            }
        };

        html! { <span data-label={label} onmousedown={onmousedown} class={class()} /> }
    };

    let onmouseout = {
        let items = items_ref.clone();
        let link = link.clone();
        move |event: MouseEvent| {
            let related = event
                .related_target()
                .and_then(|target| target.dyn_into::<Node>().ok());

            let stays = items
                .cast::<Node>()
                .zip(related)
                .is_some_and(|(items, node)| items.contains(Some(&node)));

            if !stays {
                link.send(ThemeMenuMsg::Hover(None));
            }
        }
    };

    let items = {
        let props = props.clone();
        let target = target.clone();
        move || {
            let props = props.get();
            let target = target.value();
            let (pinned, fallback) = match target {
                ThemeTarget::Panel => (
                    props.panel_theme.clone(),
                    props.shown_workspace_theme.clone(),
                ),
                ThemeTarget::Workspace => {
                    (props.workspace_theme.clone(), props.themes.first().cloned())
                },
            };

            let rest = props.themes.iter().filter(|theme| {
                pinned.as_ref() != Some(*theme) && fallback.as_ref() != Some(*theme)
            });

            pinned
                .iter()
                .chain(rest)
                .map(|theme| {
                    (
                        target == ThemeTarget::Panel,
                        theme.clone(),
                        pinned.as_ref() == Some(theme),
                    )
                })
                .collect::<Vec<_>>()
        }
    };

    let item_link = link.clone();
    let item_view = move |is_panel: bool, theme: String, is_pinned: bool| {
        let target = if is_panel {
            ThemeTarget::Panel
        } else {
            ThemeTarget::Workspace
        };

        let choice = if is_pinned {
            ThemeChoice::Clear
        } else {
            ThemeChoice::Named(theme.clone())
        };

        let onmousedown = {
            let on_select = on_select.clone();
            let choice = choice.clone();
            move |event: MouseEvent| {
                event.prevent_default();
                on_select(target, choice.clone());
            }
        };

        let onmouseover = {
            let link = item_link.clone();
            move |_: MouseEvent| link.send(ThemeMenuMsg::Hover(Some(choice.clone())))
        };

        let class = if is_pinned {
            "dropdown-menu-item theme-menu-item pinned"
        } else {
            "dropdown-menu-item theme-menu-item"
        };

        html! {
            <span onmousedown={onmousedown} onmouseover={onmouseover} class={class}>
                <span class="dropdown-menu-label">{ theme.clone() }</span>
            </span>
        }
    };

    html! {
        <div ref={root_ref} class="theme-menu">
            <div class="theme-menu-targets">
                {..switch(ThemeTarget::Panel, "theme-panel")}
                {..switch(ThemeTarget::Workspace, "theme-interface")}
            </div>
            <div
                ref={items_ref}
                onmouseout={onmouseout}
                class="dropdown-group-container theme-menu-items"
            >
                for (is_panel, theme, is_pinned) in items() {
                    {..item_view(is_panel, theme, is_pinned)}
                }
            </div>
        </div>
    }
}
