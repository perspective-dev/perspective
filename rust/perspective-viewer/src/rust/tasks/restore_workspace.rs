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
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use futures::channel::oneshot;
use futures::future::{LocalBoxFuture, join, join_all};
use web_sys::HtmlElement;
use yew::Callback;

use crate::components::viewer::PerspectiveViewerMsg;
use crate::config::*;
use crate::presentation::Presentation;
use crate::session::{MissingTable, OpenedTable, open_ahead};
use crate::tasks::*;
use crate::workspace::{PanelId, Workspace};
use crate::*;

/// The capabilities workspace save and restore need, constructible from both
/// the custom element and the root component.
#[derive(Clone)]
pub struct WorkspaceHost {
    pub elem: HtmlElement,
    pub presentation: Presentation,
    pub workspace: Workspace,
    pub dispatch: Callback<PerspectiveViewerMsg>,
}

impl PartialEq for WorkspaceHost {
    fn eq(&self, other: &Self) -> bool {
        self.elem == other.elem
    }
}

impl WorkspaceHost {
    /// The `<regular-layout>` element this host's panels are arranged in.
    pub fn layout_element(&self) -> Option<crate::js::RegularLayout> {
        use wasm_bindgen::JsCast;
        self.elem
            .shadow_root()?
            .query_selector(crate::js::RegularLayout::TAG_NAME)
            .ok()
            .flatten()
            .map(|el| el.unchecked_into())
    }
}

/// Re-stamp the global-filter overlay on every panel not in `restored` and
/// re-render those whose overlay changed, or if `force`, every visible one.
async fn rerender_retained_overlays(
    workspace: &Workspace,
    restored: &[PanelId],
    force: bool,
) -> ApiResult<()> {
    let retained = workspace
        .panels()
        .into_iter()
        .filter(|panel| !restored.contains(&panel.id))
        .collect::<Vec<_>>();

    let renders = retained.iter().map(async |panel| {
        let overlay = overlay_for(workspace, &panel.id);
        let is_unchanged = *panel.session.committed_overlay() == *overlay;
        broadcast_overlay(workspace, panel).await?;
        if force && is_unchanged && !panel.renderer.is_plugin_hidden() {
            panel.renderer.update().await.ignore_view_delete()?;
        }

        Ok(())
    });

    join_all(renders)
        .await
        .into_iter()
        .collect::<ApiResult<Vec<_>>>()?;

    Ok(())
}

/// The panels which `update` updates in place, already showing the `Table` it
/// gives them.
fn kept_panels(workspace: &Workspace, update: &WorkspaceConfigUpdate) -> BTreeSet<PanelId> {
    let OptionalUpdate::Update(panels) = &update.panels else {
        return BTreeSet::default();
    };

    let is_kept = |id: &PanelId, config: &ViewerConfigInitial| {
        let Some(panel) = workspace.panel(id) else {
            return false;
        };

        let state = panel.session.state();
        let bound = state.bound().map(|x| x.table.get_name());
        let client = workspace.registered_client(config.client.as_deref(), &config.table);
        bound.or(state.awaiting()) == Some(config.table.as_str())
            && client.is_none_or(|x| state.client().is_some_and(|y| y.get_name() == x))
            && state.lost().is_none()
            && panel.renderer.failure().is_none()
            && !workspace.is_staged(id)
            && !redefines_table(workspace, &update.derived_tables, &config.table)
    };

    panels
        .iter()
        .map(|(id, config)| (PanelId::from(id.as_str()), config))
        .filter(|(id, config)| is_kept(id, config))
        .map(|(id, _)| id)
        .collect()
}

/// Open the table of each panel `update` creates, except derived tables it may
/// redefine.
async fn open_tables(
    workspace: &Workspace,
    update: &WorkspaceConfigUpdate,
    kept: &BTreeSet<PanelId>,
) -> HashMap<String, OpenedTable> {
    let OptionalUpdate::Update(panels) = &update.panels else {
        return HashMap::default();
    };

    let keeps_derived = match &update.derived_tables {
        OptionalUpdate::Missing => true,
        OptionalUpdate::SetDefault => false,
        OptionalUpdate::Update(x) => *x == workspace.derived_configs(),
    };

    let opened = panels.iter().map(async |(id, config)| {
        if kept.contains(&PanelId::from(id.as_str())) {
            return None;
        }

        if !keeps_derived && workspace.is_derived(&config.table) {
            return None;
        }

        let (name, client) = (&config.table, config.client.as_deref());
        let client = workspace.resolve_client_for_table(name, client, None).await;
        let client = client.or_else(|| workspace.default_client())?;
        Some((id.clone(), open_ahead(&client, name).await?))
    });

    join_all(opened).await.into_iter().flatten().collect()
}

/// A `restore()` of a panel which a [`WaitingRestore`] will restore, whether it
/// forces an update, and where its result goes.
type PanelRestore = (
    PanelId,
    ViewerConfigUpdate,
    bool,
    oneshot::Sender<ApiResult<()>>,
);

/// A `restoreWorkspace()` call which has not had its turn, until its `update`
/// is taken.
pub struct WaitingRestore {
    update: RefCell<Option<WorkspaceConfigUpdate>>,

    /// The calls made since for the panels `update` creates, in call order.
    restores: RefCell<Vec<PanelRestore>>,
    options: (MissingTable, RestoreErrors),

    /// Whether this call, or one it replaced, updates every visible panel.
    force: bool,
}

impl WaitingRestore {
    /// Take the update of this call, whose panels a later one replaces, and
    /// resolve the calls which joined it.
    fn replace(&self) -> Option<WorkspaceConfigUpdate> {
        for (.., sender) in self.restores.take() {
            let _ = sender.send(Ok(()));
        }

        self.update.take()
    }

    /// The result of a later `restore()` of `panel`, if this call creates it.
    pub fn join(
        &self,
        options: (MissingTable, RestoreErrors),
        panel: &str,
        update: &ViewerConfigUpdate,
        force: bool,
    ) -> Option<LocalBoxFuture<'static, ApiResult<()>>> {
        let is_created = matches!(
            self.update.borrow().as_ref().map(|x| &x.panels),
            Some(OptionalUpdate::Update(panels)) if panels.contains_key(panel)
        );

        let is_config = update.table.is_missing() && update.settings.is_missing();
        if !is_created || !is_config || self.options != options {
            return None;
        }

        let (sender, result) = oneshot::channel();
        let restore = (PanelId::from(panel), update.clone(), force, sender);
        self.restores.borrow_mut().push(restore);
        let missing = format!("Panel \"{panel}\" was not created");
        Some(Box::pin(async move {
            result.await.unwrap_or_else(|_| Err(ApiError::new(missing)))
        }))
    }
}

/// Apply a [`WorkspaceConfigUpdate`] to `host` in its turn if it is valid,
/// replacing a `restoreWorkspace()` still waiting for one if it sets `panels`.
pub(crate) fn restore_workspace(
    host: &WorkspaceHost,
    update: WorkspaceConfigUpdate,
    missing: MissingTable,
    errors: RestoreErrors,
    mut force: bool,
) -> ApiResult<impl Future<Output = ApiResult<()>> + use<>> {
    let host = host.clone();
    let mut update = update.validate().map_err(ApiError::new)?;
    if !update.panels.is_missing()
        && let Some(waiting) = host.workspace.waiting_restore()
        && let Some(earlier) = waiting.replace()
    {
        update = update.replacing(earlier);
        force |= waiting.force;
    }

    let turn = host.workspace.turn(true);
    let restore = Rc::new(WaitingRestore {
        update: RefCell::new(Some(update)),
        restores: RefCell::default(),
        options: (missing, errors),
        force,
    });

    host.workspace.set_waiting_restore(restore.clone());
    Ok(async move {
        let _turn = turn.await;
        restore_workspace_step(&host, &restore, missing, errors).await
    })
}

/// The body of [`restore_workspace`], once it has its turn.
async fn restore_workspace_step(
    host: &WorkspaceHost,
    restore: &WaitingRestore,
    missing: MissingTable,
    errors: RestoreErrors,
) -> ApiResult<()> {
    let outgoing = host.workspace.panels();
    join_all(outgoing.iter().map(|x| x.session.settle_ops())).await;
    let Some(update) = restore.update.take() else {
        return Ok(());
    };

    let mut restores = restore.restores.take();
    let kept = kept_panels(&host.workspace, &update);
    let replaced = outgoing.iter().filter(|x| !kept.contains(&x.id));
    let busy = replaced.map(|x| x.session.begin_config_run());
    let busy = (!update.panels.is_missing()).then(|| busy.collect::<Vec<_>>());
    let tables = open_tables(&host.workspace, &update, &kept).await;
    let (contents, eject_tasks, derived_tables) = sync_update_panels(host, update, &kept, tables)?;
    drop(busy);

    // The outgoing panels' ejects must settle BEFORE the derived
    // pass: a stale derivation is undeletable (and so cannot be
    // redefined or pruned) while an ejecting panel still holds a
    // `View` on it. Their errors are surfaced LAST, after the
    // replacement set is in place.
    let ejected = join_all(eject_tasks)
        .await
        .into_iter()
        .collect::<ApiResult<Vec<_>>>();

    if let Some(derived_tables) = derived_tables.clone() {
        apply_derived_tables(&host.workspace, derived_tables).await?;
    }

    let restored = contents
        .iter()
        .map(|(id, ..)| id.clone())
        .collect::<Vec<_>>();

    let is_forced = restore.force;
    let contents = contents.into_iter();
    let results = join_all(contents.map(|(id, session, renderer, mode, config)| {
        let presentation = host.presentation.clone();
        let workspace = host.workspace.clone();
        let notify = host
            .dispatch
            .reform(|()| PerspectiveViewerMsg::LayoutChanged);
        let later = restores.extract_if(.., |(panel, ..)| *panel == id);
        let later = later.collect::<Vec<_>>();
        async move {
            let restore = |mode, config, force| {
                restore_panel(
                    &session,
                    &renderer,
                    &presentation,
                    &workspace,
                    mode,
                    config,
                    errors,
                    missing,
                    None,
                    force,
                )
            };

            let later = later.into_iter().map(async |(_, config, force, sender)| {
                let _ = sender.send(restore(RestoreMode::Existing, config, force).await);
            });

            let forced = is_forced && !renderer.is_plugin_hidden();
            let first = restore(mode, config, forced);
            let (result, _) = join(first, join_all(later)).await;

            if discard_rejected(&workspace, &id, &session, &result).await? {
                notify.emit(());
            }

            result?;
            Ok(())
        }
    }))
    .await;

    results.into_iter().collect::<ApiResult<Vec<_>>>()?;
    rerender_retained_overlays(&host.workspace, &restored, restore.force).await?;
    if let Some(derived_tables) = derived_tables {
        let keep = derived_tables.keys().cloned().collect();
        prune_derived(&host.workspace, &keep).await?;
    }

    ejected?;
    Ok(())
}
