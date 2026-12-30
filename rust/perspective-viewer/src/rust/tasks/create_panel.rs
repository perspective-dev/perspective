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

use web_sys::HtmlElement;

use crate::config::*;
use crate::custom_events::wire_panel_events;
use crate::presentation::*;
use crate::queries::get_current_column_locator;
use crate::renderer::*;
use crate::session::{Disposal, MissingTable, ResetOptions, Session};
use crate::tasks::*;
use crate::utils::*;
use crate::workspace::{Panel, PanelId, PanelPhase, Workspace};
use crate::*;

/// Build the full set of subscriptions a [`Panel`] owns for its lifetime: its
/// redraw subscription plus its custom-event fanout ([`wire_panel_events`]).
/// Shared by the seed (element constructor) and every [`create_panel_model`]
/// panel, so all panels wire identically and every panel — not just the seed —
/// dispatches its own `perspective-*` events (see C6).
pub(crate) fn wire_panel_subs(
    elem: &HtmlElement,
    presentation: &Presentation,
    workspace: &Workspace,
    session: &Session,
    renderer: &Renderer,
) -> Vec<Subscription> {
    let mut subs = vec![
        wire_panel_render_sub(session, renderer),
        super::wire_config_defaults_sub(session, renderer),
    ];
    subs.extend(wire_panel_events(
        elem,
        session,
        renderer,
        presentation,
        workspace,
    ));
    subs.extend(wire_panel_status_subs(workspace, session, renderer));
    subs.push(wire_panel_drawn_sub(
        presentation,
        workspace,
        session,
        renderer,
    ));
    subs
}

/// Close the column settings when a full draw of the active panel leaves the
/// column they are open on with nothing to show.
fn wire_panel_drawn_sub(
    presentation: &Presentation,
    workspace: &Workspace,
    session: &Session,
    renderer: &Renderer,
) -> Subscription {
    renderer.drawn.add_listener({
        clone!(presentation, workspace, session, renderer);
        move |()| {
            if workspace.active_renderer().as_ref() != Some(&renderer) {
                return;
            }

            let open = presentation.get_open_column_settings();
            let is_shown = get_current_column_locator(
                &open,
                &renderer,
                &session.get_view_config(),
                &session.metadata(),
            )
            .is_some();

            if open.target.is_some() && !is_shown {
                presentation.set_open_column_settings(None);
            }
        }
    })
}

/// Have `workspace` write its store when a panel's title or status changes.
fn wire_panel_status_subs(
    workspace: &Workspace,
    session: &Session,
    renderer: &Renderer,
) -> [Subscription; 8] {
    let publish = Callback::from({
        clone!(workspace);
        move |()| workspace.publish()
    });

    [
        session.title_changed.add_notify_listener(&publish),
        session.table_loaded.add_notify_listener(&publish),
        session.table_unloaded.add_notify_listener(&publish),
        session.table_errored.add_notify_listener(&publish),
        session.commit_reconciled.add_notify_listener(&publish),
        session.table_cells_changed.add_notify_listener(&publish),
        session.config_runs.changed().add_notify_listener(&publish),
        renderer.failure_changed.add_notify_listener(&publish),
    ]
}

/// Wire a panel's data-refresh subscription: when its [`Session`]'s table emits
/// an update, redraw its [`Renderer`]. The returned [`Subscription`] must be
/// owned for the panel's lifetime (see [`Panel`]).
///
/// Hidden panels (an unslotted tab-stack panel, a `display: none` host)
/// don't redraw — a full charts dispatch per update is a fetch + render
/// nobody can see. The dropped update is recorded on the [`Renderer`]
/// instead, and the activation nudge (`tasks::pipeline::activation_render`)
/// consumes the marker to catch the panel up with ONE `plugin.update`.
fn wire_panel_render_sub(session: &Session, renderer: &Renderer) -> Subscription {
    session.table_updated.add_listener({
        clone!(renderer, session);
        move |_| {
            if renderer.is_plugin_hidden() {
                renderer.set_data_stale();
                return;
            }

            clone!(renderer, session);
            ApiFuture::spawn(async move {
                renderer
                    .update_lazy(async move { Ok(session.get_view_with_dimensions()) })
                    .await
                    .ignore_view_delete()
                    .map(|_| ())
            })
        }
    })
}

/// Create a new independent panel (own `Session` + `Renderer` + id) and
/// restore `config` into it. Shared by `addPanel` and `restore`'s
/// create-if-missing upsert. `id` is the panel's id — provided when
/// restoring into a specific named slot, or `None` to generate a fresh
/// one. `theme` is stripped (element-level, not per-panel) and `client` —
/// or the element's default client when `None` — is bound so the config's
/// `table` resolves against it.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn create_panel(
    elem: &HtmlElement,
    presentation: &Presentation,
    workspace: &Workspace,
    notify: &Callback<()>,
    id: Option<PanelId>,
    config: ViewerConfigInitial,
    client: Option<perspective_client::Client>,
    missing: MissingTable,
) -> ApiResult<PanelId> {
    let mut config = config;
    if config.client.is_none() {
        config.client = client.as_ref().map(|x| x.get_name().to_owned());
    }

    let (id, session, renderer, update) = create_panel_model(
        elem,
        presentation,
        workspace,
        id,
        config.into(),
        client,
        Placement::Staged,
    );

    notify.emit(());

    ApiFuture::spawn({
        clone!(workspace, id, notify);
        async move {
            set_timeout(STAGING_DEADLINE_MS).await?;
            if workspace.promote(&id) {
                notify.emit(());
            }

            Ok(())
        }
    });

    // A fresh panel is never the active one, so it needs no `root` for the
    // (active-only) settings-sidebar sequencing.
    let result = restore_panel(
        &session,
        &renderer,
        presentation,
        workspace,
        RestoreMode::Fresh,
        update,
        crate::tasks::RestoreErrors::Publish,
        missing,
        None,
        false,
    )
    .await;

    let discarded = discard_rejected(workspace, &id, &session, &result).await?;
    if discarded || workspace.promote(&id) {
        notify.emit(());
    }

    result?;
    Ok(id)
}

/// Remove the panel a rejected CREATING restore was for.
pub(crate) async fn discard_rejected(
    workspace: &Workspace,
    id: &PanelId,
    session: &Session,
    result: &ApiResult<()>,
) -> ApiResult<bool> {
    if result.is_ok() || session.has_committed_table() || session.pending_table().is_some() {
        return Ok(false);
    }

    match workspace.remove_panel(id) {
        Some(panel) => {
            eject_panel(panel, Disposal::Resolve).await?;
            Ok(true)
        },
        None => Ok(false),
    }
}

/// Where [`create_panel_model`] registers the new panel model.
pub(crate) enum Placement {
    /// Into the placed panel set at [`PanelPhase::Placed`] — a live, visible
    /// panel from the start (`restoreWorkspace` mounts panels directly at
    /// their saved layout positions).
    Placed,

    /// Into the placed panel set at [`PanelPhase::Staging`] — withheld from
    /// the layout while its first draw completes in the hidden staging
    /// wrapper, then promoted ([`Workspace::promote`]) by restore completion
    /// or the [`STAGING_DEADLINE_MS`] deadline, whichever wins.
    Staged,

    /// Into the reservation slot ([`Workspace::reserve_panel`]) — a pending
    /// `load()`'s first panel, held out of the placed set until it is
    /// placed ([`place_reserved`]) or discarded.
    Reserved,
}

/// The synchronous *model* half of [`create_panel`]: build and register a new
/// panel's engine handles (own `Session` + `Renderer` + id) in the
/// [`Workspace`] (per `placement`), apply-and-strip the element-level config
/// fields (`settings`/`theme`), and bind `client` (falling back to the default
/// client). `id` is the panel's id, or `None` to generate a fresh one.
pub(crate) fn create_panel_model(
    elem: &HtmlElement,
    presentation: &Presentation,
    workspace: &Workspace,
    id: Option<PanelId>,
    mut update: ViewerConfigUpdate,
    client: Option<perspective_client::Client>,
    placement: Placement,
) -> (PanelId, Session, Renderer, ViewerConfigUpdate) {
    let session = Session::new();
    let renderer = Renderer::new(elem);
    let id = id.unwrap_or_else(|| {
        let mut table = match &update.table {
            OptionalUpdate::Update(table) => Some(table),
            _ => None,
        };

        while let Some(TableRef::Derived(derived)) = table {
            table = Some(&derived.table);
        }

        workspace.generate_id(match table {
            Some(TableRef::Name(name)) => Some(name.as_str()),
            _ => None,
        })
    });
    renderer.set_slot_name(id.as_str());
    session.publish();
    renderer.publish();
    let subs = wire_panel_subs(elem, presentation, workspace, &session, &renderer);
    let panel = Panel::new(id.clone(), session.clone(), renderer.clone(), subs);
    match placement {
        Placement::Placed => workspace.insert_panel(panel, PanelPhase::Placed),
        Placement::Staged => workspace.insert_panel(panel, PanelPhase::Staging),
        Placement::Reserved => workspace.reserve_panel(panel),
    }

    update.settings = OptionalUpdate::Missing;
    renderer.set_workspace_theme_source({
        let presentation = presentation.clone();
        move || presentation.shown_workspace_theme()
    });

    renderer.commit_theme(match &update.theme {
        OptionalUpdate::Update(theme) => Some(theme.clone()),
        _ => None,
    });

    update.theme = OptionalUpdate::Missing;
    if let Some(client) = client.or_else(|| workspace.default_client()) {
        if let Err(error) = workspace.register_client(client.clone()) {
            tracing::error!("{}", error);
        }

        session.set_client(client);
    }

    if let Some((idx, _)) = renderer.resolve_plugin_update(&renderer.state(), &update.plugin) {
        let _ = renderer.commit_plugin(Some(idx));
        let _ = renderer.mount_active_plugin();
    }

    (id, session, renderer, update)
}

/// Move the panel a `load()` reserved into the placed set, and notify the root.
pub(crate) fn place_reserved(workspace: &Workspace, notify: &Callback<()>) {
    if let Some(panel) = workspace.take_reserved() {
        workspace.insert_panel(panel, PanelPhase::Placed);
        notify.emit(());
    }
}

/// Tear down a [`Panel`] already removed from the [`Workspace`]: dispose its
/// renderer (slot-scoped plugin + light-DOM cleanup) and eject its table.
/// Shared by the root's `on_close_panel` handler and `restoreWorkspace`'s
/// batch replacement of the pre-existing panel set.
pub(crate) fn eject_panel(panel: Panel, disposal: Disposal) -> ApiFuture<()> {
    panel.session.dispose(disposal);
    ApiFuture::new(async move {
        panel.renderer.dispose().await?;
        let was_errored = panel.session.is_errored();
        let reset = panel.session.reset(ResetOptions {
            config: true,
            expressions: true,
            table: Some(session::TableIntermediateState::Ejected),
            ..ResetOptions::default()
        });

        match reset.await.ignore_view_delete() {
            Err(_) if was_errored => Ok(()),
            Err(e) => Err(e),
            Ok(_) => Ok(()),
        }
    })
}
