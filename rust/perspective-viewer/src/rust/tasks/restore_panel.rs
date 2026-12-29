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

use futures::future::LocalBoxFuture;
use perspective_client::clone;
use perspective_client::utils::PerspectiveResultExt;

use crate::config::*;
use crate::presentation::Presentation;
use crate::renderer::Renderer;
use crate::session::{
    BindPlan, MissingTable, OpCtx, OpKind, PanelState, RestoreCall, RestoreIntent, Session,
    probe_table,
};
use crate::tasks::transactional_restore::{Draft, Outcome, commit_and_render, prepare};
use crate::tasks::*;
use crate::workspace::{PanelId, Workspace};
use crate::*;

/// How a [`restore_panel`] call reached the pipeline — the only genuine forks
/// between updating a live panel and materializing a freshly-created one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RestoreMode {
    Existing,

    /// A live panel, whose plugin and column settings are replaced.
    Replace,
    Fresh,
}

/// Where the error of a restore that COMMITTED and then failed to render goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RestoreErrors {
    // Raise errors in the UI.
    Publish,

    // Report only in the API.
    Suppress,
}

/// The client to bind and the opened `Table`, or `None` when pending.
type Probed = (
    perspective_client::Client,
    Option<perspective_client::Table>,
);

/// Resolve and probe the client hosting `name` without touching the
/// session's own binding.
async fn probe(
    panel: &PanelState,
    workspace: &Workspace,
    name: &str,
    client: Option<&str>,
    missing: MissingTable,
) -> ApiResult<Probed> {
    let current = panel.client();
    let resolved = workspace
        .resolve_client_for_table(name, client, current.as_ref())
        .await;

    let client = resolved.or(current).into_apierror()?;
    let table = probe_table(&client, name, missing).await?;
    Ok((client, table))
}

/// What a restore naming `table` does to the panel's binding.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rebind {
    /// A caller's restore: a table that REPLACES what the panel showed (or
    /// recovers an errored panel) starts from a default config.
    Replace,

    /// The table lifecycle completing a pending bind: the committed config is
    /// the intent the bind exists to honor.
    Complete,
}

/// Decide the [`BindPlan`] of a restore of `panel`, whose last draw may have
/// `failed`, probing the incoming table — without touching the session's own
/// binding.
#[allow(clippy::too_many_arguments)]
async fn plan_binding(
    ctx: &OpCtx,
    panel: &PanelState,
    failed: bool,
    workspace: &Workspace,
    table: &TableUpdate,
    client: Option<&str>,
    fresh: bool,
    rebind: Rebind,
    missing: MissingTable,
) -> ApiResult<Option<BindPlan>> {
    let OptionalUpdate::Update(table) = table else {
        return Ok(Some(BindPlan::Keep));
    };

    let name = table.name().map_err(ApiError::new)?;
    let client = workspace.registered_client(client, name);
    let same = panel.bound().is_some_and(|x| x.table.get_name() == name)
        && client
            .as_deref()
            .is_none_or(|client| panel.client().is_some_and(|x| x.get_name() == client));

    if !fresh && same && panel.lost().is_none() && !failed {
        return Ok(Some(BindPlan::Keep));
    }

    let (client, table) = probe(panel, workspace, name, client.as_deref(), missing).await?;
    if !fresh && ctx.is_superseded() {
        return Ok(None);
    }

    if table.is_none() && rebind == Rebind::Complete && panel.awaiting() == Some(name) {
        return Ok(None);
    }

    let reset = !fresh && rebind != Rebind::Complete;
    Ok(Some(match table {
        Some(table) => BindPlan::Bind {
            table: Box::new(table),
            reset,
        },
        None => BindPlan::Pend {
            client,
            name: name.to_owned(),
            reset,
        },
    }))
}

/// Applies a restore's element-level `settings` ahead of its panel's config.
pub(crate) type SettingsToggle =
    Box<dyn FnOnce(SettingsUpdate) -> LocalBoxFuture<'static, ApiResult<()>>>;

/// Apply a [`ViewerConfigUpdate`] to a single panel and re-draw — the one
/// pipeline shared by `restorePanel` (an existing panel), `restoreWorkspace`,
/// and `addPanel` — updating the plugin when nothing changed only if `force`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn restore_panel(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
    mode: RestoreMode,
    update: ViewerConfigUpdate,
    errors: RestoreErrors,
    missing: MissingTable,
    toggle: Option<SettingsToggle>,
    force: bool,
) -> ApiResult<()> {
    let mut call = RestoreCall::from(update);
    call.force = force;
    call.replaces = mode == RestoreMode::Replace;
    let call = Rc::new(call);
    let intent = Rc::new(RestoreIntent {
        calls: RefCell::new(vec![call.clone()]),
        options: (missing, errors, toggle.is_some()),
    });

    let kind = OpKind::Restore {
        update: Some(intent.clone()),
    };

    let ticket = session.submit(kind, {
        clone!(session, renderer, presentation, workspace);
        move |ctx| {
            Box::pin(async move {
                let calls = intent.calls.take();
                if let Some(toggle) = toggle {
                    let mut settings = SettingsUpdate::Missing;
                    for call in &calls {
                        settings.merge(std::mem::take(&mut call.update.borrow_mut().settings));
                    }

                    if !settings.is_missing() {
                        toggle(settings).await?;
                    }
                }

                let force = renderer.failure().is_some() || calls.iter().any(|x| x.force);
                restore_panel_step(
                    &ctx,
                    &session,
                    &renderer,
                    &presentation,
                    &workspace,
                    mode,
                    Rebind::Replace,
                    RunOrigin::Public { force },
                    &calls,
                    errors,
                    missing,
                )
                .await?;

                Ok(None)
            })
        }
    });

    let result = ticket.settle().await;
    call.result()?;
    result
}

/// Follow `draft` with one more restore, returning `false` when a later
/// `load()` or a table still missing makes the whole op pointless.
#[allow(clippy::too_many_arguments)]
async fn prepare_call(
    ctx: &OpCtx,
    session: &Session,
    renderer: &Renderer,
    workspace: &Workspace,
    draft: &mut Draft,
    fresh: bool,
    rebind: Rebind,
    call: &RestoreCall,
    missing: MissingTable,
) -> ApiResult<bool> {
    let mut update = call.update.take();
    crate::tasks::resolve_table_ref(workspace, &mut update, missing).await?;

    // A derived definition parked in the pending registry is a known-future
    // table, never an unknown name — bind as PEND whatever the caller's
    // missing-table mode.
    let missing = match &update.table {
        OptionalUpdate::Update(table)
            if table
                .name()
                .is_ok_and(|name| workspace.is_derived_pending(name)) =>
        {
            MissingTable::Pend
        },
        _ => missing,
    };

    renderer.check_plugin_update(&update.plugin)?;
    let Some(plan) = plan_binding(
        ctx,
        &draft.panel,
        draft.steps.is_empty() && renderer.failure().is_some(),
        workspace,
        &update.table,
        update.client.as_deref(),
        fresh,
        rebind,
        missing,
    )
    .await?
    else {
        return Ok(false);
    };

    if !fresh {
        tracing::info!("Restoring {update}");
    }

    let overlay = renderer
        .slot_name()
        .map(|id| overlay_for(workspace, &PanelId::from(id)));

    draft.push(
        prepare(
            session,
            renderer,
            draft,
            plan,
            overlay,
            update,
            call.replaces,
        )
        .await?,
    );
    Ok(true)
}

/// The body of [`restore_panel`], to be called only from a running op's step:
/// reject each of `calls` which is invalid after those before it, then commit
/// and draw the rest together.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn restore_panel_step(
    ctx: &OpCtx,
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
    mode: RestoreMode,
    rebind: Rebind,
    origin: RunOrigin,
    calls: &[Rc<RestoreCall>],
    errors: RestoreErrors,
    missing: MissingTable,
) -> ApiResult<()> {
    let fresh = matches!(mode, RestoreMode::Fresh);
    let mut draft = Draft::new(session, renderer);
    for (idx, call) in calls.iter().enumerate() {
        let creates = fresh && idx == 0;
        let prepared = prepare_call(
            ctx, session, renderer, workspace, &mut draft, creates, rebind, call, missing,
        );

        match prepared.await {
            Ok(true) => {},
            Ok(false) => return Ok(()),
            Err(error) if creates => {
                calls.iter().for_each(|call| call.reject(error.clone()));
                return Ok(());
            },
            Err(error) => call.reject(error),
        }
    }

    if draft.steps.is_empty() {
        return Ok(());
    }

    let rebound = draft.rebinds();
    let Outcome { committed, result } =
        commit_and_render(session, renderer, presentation, origin, draft.steps).await;

    if let Err(e) = &result
        && committed
        && matches!(errors, RestoreErrors::Publish)
    {
        let _ = renderer.fail(e.clone());
    }

    result?;
    if rebound {
        workspace.published(|| workspace.bindings_changed().emit(()));
    }

    if fresh {
        renderer.resize().await.unwrap_or_log();
    }

    Ok(())
}
