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

use std::rc::Rc;

use perspective_js::utils::ApiFuture;
use wasm_bindgen::JsCast;
use web_sys::*;
use yew::prelude::*;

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

#[derive(Properties, PartialEq)]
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

    /// Fired with the pick for a target.
    pub on_select: Callback<(ThemeTarget, ThemeChoice)>,

    /// Fired with the choice hovered for a target, or `None` when none is.
    pub on_preview: Callback<(ThemeTarget, Option<ThemeChoice>)>,
}

pub enum ThemeMenuMsg {
    Target(ThemeTarget),

    /// The pointer is over a choice, or has left the list.
    Hover(Option<ThemeChoice>),

    /// The pointer has rested on a choice for [`PREVIEW_DWELL_MS`].
    Dwelled(Rc<ThemeChoice>),
}

/// The status bar's theme menu: a target switch above the themes the target
/// can take, with its own theme pinned first as the row that clears it.
pub struct ThemeMenu {
    target: ThemeTarget,
    root_ref: NodeRef,
    items_ref: NodeRef,

    /// The widest this menu has rendered, which it never shrinks below.
    width: f64,

    /// The choice this menu is previewing.
    previewed: Option<ThemeChoice>,

    /// The hovered choice waiting out its dwell.
    dwelling: Option<Rc<ThemeChoice>>,

    /// Whether hovers preview at all.
    previews: bool,
}

impl ThemeMenu {
    /// Raise the menu's minimum width to its rendered width.
    fn ratchet_width(&mut self) {
        let Some(root) = self.root_ref.cast::<HtmlElement>() else {
            return;
        };

        let width = root.get_bounding_client_rect().width();
        if width > self.width {
            self.width = width;
            let _ = root
                .style()
                .set_property("min-width", &format!("{width}px"));
        }
    }
}

impl Component for ThemeMenu {
    type Message = ThemeMenuMsg;
    type Properties = ThemeMenuProps;

    fn create(ctx: &Context<Self>) -> Self {
        let target = if ctx.props().has_panel {
            ThemeTarget::Panel
        } else {
            ThemeTarget::Workspace
        };

        Self {
            target,
            root_ref: NodeRef::default(),
            items_ref: NodeRef::default(),
            width: 0.0,
            previewed: None,
            dwelling: None,
            previews: !prefers_reduced_motion(),
        }
    }

    fn update(&mut self, ctx: &Context<Self>, msg: Self::Message) -> bool {
        match msg {
            ThemeMenuMsg::Target(target) => {
                self.ratchet_width();
                self.dwelling = None;
                self.previewed = None;
                ctx.props().on_preview.emit((self.target, None));
                self.target = target;
                true
            },
            ThemeMenuMsg::Hover(_) if !self.previews => false,
            ThemeMenuMsg::Hover(None) => {
                self.dwelling = None;
                if self.previewed.take().is_some() {
                    ctx.props().on_preview.emit((self.target, None));
                }

                false
            },
            ThemeMenuMsg::Hover(hover) if hover == self.previewed => {
                self.dwelling = None;
                false
            },
            ThemeMenuMsg::Hover(Some(choice)) => {
                if self.dwelling.as_deref() != Some(&choice) {
                    let dwelling = Rc::new(choice);
                    self.dwelling = Some(dwelling.clone());
                    let link = ctx.link().clone();
                    ApiFuture::spawn(async move {
                        set_timeout(PREVIEW_DWELL_MS).await?;
                        link.send_message(ThemeMenuMsg::Dwelled(dwelling));
                        Ok(())
                    });
                }

                false
            },
            ThemeMenuMsg::Dwelled(dwelled) => {
                if self
                    .dwelling
                    .take_if(|dwelling| Rc::ptr_eq(dwelling, &dwelled))
                    .is_some()
                {
                    self.previewed = Some((*dwelled).clone());
                    ctx.props()
                        .on_preview
                        .emit((self.target, self.previewed.clone()));
                }

                false
            },
        }
    }

    fn rendered(&mut self, _ctx: &Context<Self>, _first_render: bool) {
        self.ratchet_width();
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let has_panel = ctx.props().has_panel;
        let target = self.target;
        let (pinned, fallback) = match target {
            ThemeTarget::Panel => (
                ctx.props().panel_theme.clone(),
                ctx.props().shown_workspace_theme.clone(),
            ),
            ThemeTarget::Workspace => (
                ctx.props().workspace_theme.clone(),
                ctx.props().themes.first().cloned(),
            ),
        };

        let switch = |to: ThemeTarget, label: &'static str, enabled: bool| {
            let onmousedown = ctx.link().batch_callback(move |event: MouseEvent| {
                event.prevent_default();
                enabled.then_some(ThemeMenuMsg::Target(to))
            });

            let class = classes!(
                "theme-menu-target",
                (target == to).then_some("selected"),
                (!enabled).then_some("disabled")
            );

            html! { <span {class} data-label={label} {onmousedown} /> }
        };

        let onmouseout = {
            let items = self.items_ref.clone();
            ctx.link().batch_callback(move |event: MouseEvent| {
                let related = event
                    .related_target()
                    .and_then(|target| target.dyn_into::<Node>().ok());

                let stays = items
                    .cast::<Node>()
                    .zip(related)
                    .is_some_and(|(items, node)| items.contains(Some(&node)));

                (!stays).then_some(ThemeMenuMsg::Hover(None))
            })
        };

        let rest =
            ctx.props().themes.iter().filter(|theme| {
                pinned.as_ref() != Some(*theme) && fallback.as_ref() != Some(*theme)
            });

        let items = pinned.iter().chain(rest).map(|theme| {
            let is_pinned = pinned.as_ref() == Some(theme);
            let choice = if is_pinned {
                ThemeChoice::Clear
            } else {
                ThemeChoice::Named(theme.clone())
            };

            let onmousedown = ctx.props().on_select.reform({
                let choice = choice.clone();
                move |event: MouseEvent| {
                    event.prevent_default();
                    (target, choice.clone())
                }
            });

            let onmouseover = ctx
                .link()
                .callback(move |_: MouseEvent| ThemeMenuMsg::Hover(Some(choice.clone())));

            let class = classes!(
                "dropdown-menu-item",
                "theme-menu-item",
                is_pinned.then_some("pinned")
            );

            html! {
                <span key={theme.clone()} {class} {onmousedown} {onmouseover}>
                    <span class="dropdown-menu-label">{ theme.clone() }</span>
                </span>
            }
        });

        html! {
            <div ref={&self.root_ref} class="theme-menu">
                <div class="theme-menu-targets">
                    { switch(ThemeTarget::Panel, "theme-panel", has_panel) }
                    { switch(ThemeTarget::Workspace, "theme-interface", true) }
                </div>
                <div
                    ref={&self.items_ref}
                    class="dropdown-group-container theme-menu-items"
                    {onmouseout}
                >
                    { for items }
                </div>
            </div>
        }
    }
}
