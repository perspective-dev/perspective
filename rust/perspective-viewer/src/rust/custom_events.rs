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

//! Wire engine PubSub fanout to JavaScript `CustomEvent` dispatch. Split into
//! [`wire_element_events`] (element-level, `Presentation`-driven, wired once)
//! and [`wire_panel_events`] (one panel's `Session`/`Renderer`, wired per
//! panel and owned by the `Panel`). Every `perspective-*` `CustomEvent`
//! originates from a PubSub fire; per-panel events dispatch on the originating
//! panel's plugin so `event.target` identifies the panel.

use perspective_client::{ViewWindow, clone};
use perspective_js::json;
use perspective_js::utils::{ApiResult, JsValueSerdeExt};
use wasm_bindgen::prelude::*;
use web_sys::*;

use crate::config::PerspectiveCommandEventDetail;
use crate::js::JsPerspectiveViewerPlugin;
use crate::presentation::Presentation;
use crate::queries::get_viewer_config;
use crate::renderer::{ColumnConfigMap, Renderer};
use crate::session::Session;
use crate::utils::{AddListener, Subscription};
use crate::workspace::Workspace;

/// Dispatch a JS `CustomEvent` named `perspective-{name}` on `elem`.
fn dispatch_event<T: Into<JsValue>>(elem: &HtmlElement, name: &str, event: T) -> ApiResult<()> {
    let event_init = web_sys::CustomEventInit::new();
    event_init.set_detail(&event.into());
    let event = web_sys::CustomEvent::new_with_event_init_dict(
        format!("perspective-{}", name).as_str(),
        &event_init,
    )?;

    elem.dispatch_event(&event)?;
    Ok(())
}

/// The event target for a panel's events: the panel's own plugin element (so
/// `event.target`/`composedPath()` carries its `slot=<panel-id>`, identifying
/// the originating panel), falling back to the host when no plugin is drawn.
/// Events dispatched here bubble to the host, so element-level listeners still
/// fire.
fn panel_target(elem: &HtmlElement, renderer: &Renderer) -> EventTarget {
    renderer
        .active_plugin()
        .filter(|plugin| elem.contains(Some(plugin.unchecked_ref::<web_sys::Node>())))
        .map(|plugin| plugin.unchecked_into::<EventTarget>())
        .unwrap_or_else(|| elem.clone().unchecked_into())
}

/// Dispatch a `perspective-{name}` `CustomEvent` for a single panel — on the
/// panel's plugin (see [`panel_target`]), bubbling + composed so it reaches the
/// host. The originating panel is identifiable from `event.target`; `detail`
/// shapes are otherwise unchanged from the single-panel case.
fn dispatch_panel_event(
    elem: &HtmlElement,
    renderer: &Renderer,
    name: &str,
    detail: &JsValue,
) -> ApiResult<()> {
    let event_init = web_sys::CustomEventInit::new();
    event_init.set_detail(detail);
    event_init.set_bubbles(true);
    event_init.set_composed(true);
    let event = web_sys::CustomEvent::new_with_event_init_dict(
        format!("perspective-{}", name).as_str(),
        &event_init,
    )?;

    panel_target(elem, renderer).dispatch_event(&event)?;
    Ok(())
}

/// Annotate an object `detail` with its originating panel id (`detail.panel`),
/// for the events whose detail is a plain JSON object (`select`,
/// `column-style-change`). Additive — existing single-panel listeners reading
/// the prior fields are unaffected; skipped when `detail` isn't an object (e.g.
/// a null selection) or the panel has no slot.
fn annotate_panel(detail: &JsValue, renderer: &Renderer) {
    if detail.is_object()
        && let Some(id) = renderer.slot_name()
    {
        let _ = js_sys::Reflect::set(detail, &JsValue::from_str("panel"), &JsValue::from_str(&id));
    }
}

/// Dispatch `perspective-command` on `elem` for the app command `key` picked
/// against `context`.
fn dispatch_command(elem: &HtmlElement, key: &str, context: &JsValue) -> ApiResult<()> {
    let detail = JsValue::from_serde_ext(&PerspectiveCommandEventDetail {
        key: key.to_owned(),
        context: context.clone().into(),
    })?;

    let event_init = web_sys::CustomEventInit::new();
    event_init.set_detail(&detail);
    event_init.set_bubbles(true);
    event_init.set_composed(true);
    let event = web_sys::CustomEvent::new_with_event_init_dict("perspective-command", &event_init)?;

    elem.dispatch_event(&event)?;
    Ok(())
}

fn dispatch_column_settings_open_changed(
    workspace: &Workspace,
    elem: &HtmlElement,
    open: bool,
    column_name: Option<String>,
) {
    let event_init = web_sys::CustomEventInit::new();
    event_init.set_detail(&JsValue::from(
        json!({"open": open, "column_name": column_name}),
    ));
    // Bubble so the event still reaches the host (and any public listeners)
    // even though it's dispatched on a panel's plugin below it.
    event_init.set_bubbles(true);
    let event = web_sys::CustomEvent::new_with_event_init_dict(
        "perspective-toggle-column-settings",
        &event_init,
    )
    .unwrap();

    // Dispatch on the ACTIVE panel's plugin, not the shared host. The merged
    // viewer hosts every panel's plugin under one element, and each datagrid
    // listens for this event on itself — so dispatching on the host (which the
    // event bubbles to) would highlight EVERY datagrid. The column settings
    // apply to the active panel, so scope the highlight to its plugin; fall
    // back to the host if none is drawn.
    let target: web_sys::EventTarget = workspace
        .active_id()
        .and_then(|id| workspace.panel(&id))
        .and_then(|panel| panel.renderer.active_plugin())
        .map(|plugin| plugin.unchecked_into())
        .unwrap_or_else(|| elem.clone().unchecked_into());

    target.dispatch_event(&event).unwrap();
}

fn dispatch_plugin_changed(
    elem: &HtmlElement,
    renderer: &Renderer,
    plugin: &JsPerspectiveViewerPlugin,
) {
    // Detail is the plugin element itself (identity is via `event.target`, the
    // panel's plugin — see `panel_target`).
    let _ = dispatch_panel_event(elem, renderer, "plugin-update", plugin.as_ref());
}

/// Per-panel deduplicated config-change dispatcher, which dispatches
/// `perspective-panel-update` and then its deprecated alias
/// `perspective-config-update` on the panel's plugin with one shared detail.
fn dispatch_panel_update(
    elem: &HtmlElement,
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
) {
    if session.get_table().is_none() && session.pending_table().is_none() {
        return;
    }

    clone!(session, renderer, presentation, workspace);
    let elem = elem.clone();
    let tracker = session.clone();
    tracker.track_dispatch(async move {
        let viewer_config = workspace.inline_viewer_config(
            renderer
                .clone()
                .with_lock(async {
                    get_viewer_config(&session, &renderer, &presentation, &workspace).await
                })
                .await?,
        );

        if viewer_config.view_config != Default::default()
            && Some(&viewer_config) != session.last_dispatched_config.borrow().as_deref()
        {
            let viewer_config = std::rc::Rc::new(viewer_config);
            *session.last_dispatched_config.borrow_mut() = Some(viewer_config.clone());
            let memo = std::cell::RefCell::new(None);
            let get_config = Closure::<dyn Fn() -> Result<JsValue, JsValue>>::new(move || {
                let mut memo = memo.borrow_mut();
                if memo.is_none() {
                    *memo = Some(JsValue::from_serde_ext(&*viewer_config).map_err(JsValue::from)?);
                }

                Ok(memo.as_ref().unwrap().clone())
            });

            let detail = js_sys::Object::new();
            js_sys::Reflect::set(
                &detail,
                &JsValue::from_str("getConfig"),
                get_config.as_ref(),
            )?;
            let event_init = web_sys::CustomEventInit::new();
            event_init.set_detail(&detail);
            event_init.set_bubbles(true);
            event_init.set_composed(true);
            let target = panel_target(&elem, &renderer);
            for name in ["perspective-panel-update", "perspective-config-update"] {
                let event = web_sys::CustomEvent::new_with_event_init_dict(name, &event_init)?;
                target.dispatch_event(&event)?;
            }

            drop(get_config);
            workspace.mark_workspace();
        }

        Ok(())
    });
}

/// Wire the ELEMENT-level PubSub channels (`Presentation`-driven, not tied to
/// any one panel) to the `perspective-*` `CustomEvent` set on `elem`. Wired
/// ONCE for the element's lifetime. The config-update-bearing events
/// (theme/settings) emit for the **active** panel, resolved from `workspace`
/// at fire time. The returned `Vec<Subscription>` must outlive the element.
pub fn wire_element_events(
    elem: &HtmlElement,
    presentation: &Presentation,
    workspace: &Workspace,
) -> Vec<Subscription> {
    let theme_sub = presentation.theme_config_updated.add_listener({
        clone!(elem, presentation, workspace);
        move |_| {
            if let Some(panel) = workspace.active_panel() {
                dispatch_panel_update(
                    &elem,
                    &panel.session,
                    &panel.renderer,
                    &presentation,
                    &workspace,
                );
            }
        }
    });

    let settings_sub = presentation.settings_open_changed.add_listener({
        clone!(elem, presentation, workspace);
        move |(open, announce): (bool, bool)| {
            // A silent toggle (`restore`/`restoreWorkspace`) is announced
            // by its own view-config commit dispatch — emitting here too
            // would double-fire `perspective-panel-update`, the first
            // carrying the intermediate config (see
            // `PresentationHandle::settings_open_changed`).
            if !announce {
                return;
            }

            dispatch_event(&elem, "toggle-settings", open).unwrap();
            if let Some(panel) = workspace.active_panel() {
                dispatch_panel_update(
                    &elem,
                    &panel.session,
                    &panel.renderer,
                    &presentation,
                    &workspace,
                );
            }
        }
    });

    let before_settings_sub = presentation.settings_before_open_changed.add_listener({
        clone!(elem);
        move |open: bool| {
            dispatch_event(&elem, "toggle-settings-before", open).unwrap();
        }
    });

    let workspace_drawer_sub = presentation.workspace_drawer_open_changed.add_listener({
        clone!(elem);
        move |open: bool| {
            dispatch_event(&elem, "toggle-workspace-settings", open).unwrap();
        }
    });

    let column_settings_sub = presentation.column_settings_open_changed.add_listener({
        clone!(elem, workspace);
        move |(open, column_name)| {
            dispatch_column_settings_open_changed(&workspace, &elem, open, column_name);
            // column_settings is ethereal; do not change the config
        }
    });

    let statusbar_ptr_sub = presentation.statusbar_pointer_event.add_listener({
        clone!(elem);
        move |event: PointerEvent| {
            dispatch_event(&elem, &format!("statusbar-{}", event.type_()), &event).unwrap();
        }
    });

    // The element-level global (cross-) filter set changed — masters'
    // selections, chip × / "Clear", role toggles, restore. `detail` is the
    // flattened `Vec<Filter>`; deliberately NOT `perspective-panel-update`
    // (these filters are invisible to every panel's config by design).
    let global_filters_sub = workspace.filters_changed().add_listener({
        clone!(elem, workspace);
        move |_: ()| {
            let filters =
                JsValue::from_serde_ext(&workspace.global_filters()).expect("serializable filters");
            dispatch_event(&elem, "global-filter-update", filters).unwrap();
        }
    });

    let palette_sub = presentation.palette_changed.add_listener({
        clone!(workspace);
        move |_: ()| workspace.mark_workspace()
    });

    let workspace_theme_sub = presentation.workspace_theme_changed.add_listener({
        clone!(workspace);
        move |_: ()| workspace.mark_workspace()
    });

    let workspace_sub = workspace.workspace_changed().add_listener({
        clone!(elem);
        move |_: ()| {
            dispatch_event(&elem, "workspace-update", JsValue::NULL).unwrap();
        }
    });

    let layout_sub = workspace.layout_changed().add_listener({
        clone!(elem);
        move |panels: Vec<crate::workspace::PanelId>| {
            let ids = panels
                .iter()
                .map(|id| JsValue::from_str(id.as_str()))
                .collect::<js_sys::Array>();

            let detail = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("panels"), &ids);
            dispatch_event(&elem, "layout-update", JsValue::from(detail)).unwrap();
        }
    });

    let active_panel_sub = workspace.active_changed().add_listener({
        clone!(elem);
        move |active: Option<crate::workspace::PanelId>| {
            let panel = active
                .map(|id| JsValue::from_str(id.as_str()))
                .unwrap_or(JsValue::NULL);

            let detail = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&detail, &JsValue::from_str("panel"), &panel);
            dispatch_event(&elem, "active-panel-update", JsValue::from(detail)).unwrap();
        }
    });

    let command_sub = presentation.command_invoked.add_listener({
        clone!(elem);
        move |(key, context): (String, JsValue)| {
            if let Err(err) = dispatch_command(&elem, &key, &context) {
                tracing::error!("Failed to dispatch `perspective-command`: {err}");
            }
        }
    });

    vec![
        command_sub,
        layout_sub,
        active_panel_sub,
        theme_sub,
        before_settings_sub,
        settings_sub,
        column_settings_sub,
        workspace_drawer_sub,
        statusbar_ptr_sub,
        global_filters_sub,
        palette_sub,
        workspace_theme_sub,
        workspace_sub,
    ]
}

/// Wire ONE panel's `session`/`renderer` PubSub channels to the
/// `perspective-*` `CustomEvent` set, dispatched on that panel's plugin (so
/// `event.target` identifies the panel — see [`dispatch_panel_event`]). Called
/// per panel at creation; the returned subscriptions are owned by the `Panel`
/// and drop when it is removed, so every panel (seed, `addPanel`, restored)
/// fires its own events and non-active panels are no longer silent.
///
/// Needs no `Workspace`: each handler acts on its own `session`/`renderer`, and
/// the panel id for annotation is read from `renderer.slot_name()` at fire
/// time.
pub fn wire_panel_events(
    elem: &HtmlElement,
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
) -> Vec<Subscription> {
    let plugin_sub = renderer.plugin_changed.add_listener({
        clone!(elem, session, renderer, presentation, workspace);
        move |plugin| {
            dispatch_plugin_changed(&elem, &renderer, &plugin);
            dispatch_panel_update(&elem, &session, &renderer, &presentation, &workspace);
        }
    });

    // `commit_reconciled` (NOT `view_created`): the panel-update event must
    // fire for every reconciled commit — including SKIP/REUSE/paused binds
    // that construct no `View` — or `flush()` has nothing to join (the
    // paused-`load()` case). The dispatcher dedups, so REBUILD's pairing
    // with `view_created` can't double-fire it.
    let view_sub = session.commit_reconciled.add_listener({
        clone!(elem, session, renderer, presentation, workspace);
        move |_| dispatch_panel_update(&elem, &session, &renderer, &presentation, &workspace)
    });

    let title_sub = session.title_changed.add_listener({
        clone!(elem, session, renderer, presentation, workspace);
        move |_| dispatch_panel_update(&elem, &session, &renderer, &presentation, &workspace)
    });

    let unload_sub = session.table_unloaded.add_listener({
        clone!(elem, renderer);
        move |x: bool| {
            let name = if !x {
                "table-delete-before"
            } else {
                "table-delete"
            };
            let _ = dispatch_panel_event(&elem, &renderer, name, &JsValue::UNDEFINED);
        }
    });

    let select_sub = renderer.selection_changed.add_listener({
        clone!(elem, session, renderer, presentation, workspace);
        move |window: Option<ViewWindow>| {
            let detail = JsValue::from_serde_ext(&window).unwrap();
            annotate_panel(&detail, &renderer);
            let _ = dispatch_panel_event(&elem, &renderer, "select", &detail);
            dispatch_panel_update(&elem, &session, &renderer, &presentation, &workspace);
        }
    });

    let column_style_sub = renderer.column_style_changed.add_listener({
        clone!(elem, session, renderer, presentation, workspace);
        move |cfg: ColumnConfigMap| {
            let detail = JsValue::from_serde_ext(&cfg).unwrap();
            annotate_panel(&detail, &renderer);
            let _ = dispatch_panel_event(&elem, &renderer, "column-style-change", &detail);
            dispatch_panel_update(&elem, &session, &renderer, &presentation, &workspace);
        }
    });

    let status_click_sub = session.status_indicator_clicked.add_listener({
        clone!(elem, renderer);
        move |_| {
            let _ = dispatch_panel_event(
                &elem,
                &renderer,
                "status-indicator-click",
                &JsValue::UNDEFINED,
            );
        }
    });

    vec![
        plugin_sub,
        view_sub,
        title_sub,
        unload_sub,
        select_sub,
        column_style_sub,
        status_click_sub,
    ]
}
