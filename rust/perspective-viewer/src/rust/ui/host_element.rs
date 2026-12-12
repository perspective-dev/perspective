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

use web_sys::Element;
use yew::prelude::*;

#[derive(Properties, PartialEq)]
pub struct HostElementProps {
    /// The element to mount.
    pub element: Element,

    /// The attributes kept in sync on `element`.
    #[prop_or_default]
    pub attributes: Vec<(&'static str, String)>,

    #[prop_or_default]
    pub children: Html,
}

/// Mounts an element created outside the virtual DOM and renders `children`
/// into it.
pub struct HostElement;

fn sync_attributes(
    element: &Element,
    old: &[(&'static str, String)],
    new: &[(&'static str, String)],
) {
    for (name, _) in old {
        if !new.iter().any(|(x, _)| x == name) {
            let _ = element.remove_attribute(name);
        }
    }

    for (name, value) in new {
        if element.get_attribute(name).as_ref() != Some(value) {
            let _ = element.set_attribute(name, value);
        }
    }
}

impl Component for HostElement {
    type Message = ();
    type Properties = HostElementProps;

    fn create(ctx: &Context<Self>) -> Self {
        sync_attributes(&ctx.props().element, &[], &ctx.props().attributes);
        Self
    }

    fn changed(&mut self, ctx: &Context<Self>, old: &Self::Properties) -> bool {
        let old_attributes: &[_] = if old.element == ctx.props().element {
            &old.attributes
        } else {
            &[]
        };

        sync_attributes(
            &ctx.props().element,
            old_attributes,
            &ctx.props().attributes,
        );
        true
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let element = ctx.props().element.clone();
        html! {
            <>
                { Html::VRef(element.clone().into()) }
                { create_portal(ctx.props().children.clone(), element) }
            </>
        }
    }
}
