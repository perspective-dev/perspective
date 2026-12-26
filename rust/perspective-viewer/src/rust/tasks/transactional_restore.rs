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

//! A restore as a TRANSACTION: [`prepare`] makes every check that can fail —
//! and waits on every round trip — without writing anything; [`commit`] then
//! replaces the panel's state in ONE swap and cannot fail.

use std::rc::Rc;

use perspective_client::config::ViewConfigUpdate;
use perspective_js::utils::*;

use super::pipeline::{Committed, RunCommit, RunOrigin, RunSpec, locked_run, run_locked};
use crate::config::{OptionalUpdate, SettingsUpdate, ViewerConfigUpdate, ViewerViewConfigUpdate};
use crate::presentation::Presentation;
use crate::renderer::{
    PluginRef, PreparedRenderer, Renderer, RendererState, ValidatedColumnsConfig,
    ValidatedPluginConfig, replace_bucket,
};
use crate::session::{
    BindPlan, BindingEffects, OverlayClause, PanelState, PreparedView, Session, ViewDefaults,
};

/// A restore that has passed every check and only awaits [`commit`].
pub(crate) struct Prepared {
    state: PreparedState,
    effects: Effects,
}

/// Restores which will commit together, and the state they leave a panel in.
pub(crate) struct Draft {
    pub panel: Rc<PanelState>,
    renderer: Rc<RendererState>,
    pub steps: Vec<Prepared>,
}

impl Draft {
    /// A panel's committed state.
    pub fn new(session: &Session, renderer: &Renderer) -> Self {
        Self {
            panel: session.state(),
            renderer: renderer.state(),
            steps: vec![],
        }
    }

    /// Whether any of these restores replaces the panel's table binding.
    pub fn rebinds(&self) -> bool {
        self.steps.iter().any(|step| step.state.view.rebinds())
    }

    /// Follow these restores with one prepared from this draft.
    pub fn push(&mut self, prepared: Prepared) {
        let ((view, title), renderer) = prepared.state.clone().split();
        self.panel = Rc::new(Session::apply_view(&self.panel, view, title));
        self.renderer = Rc::new(Renderer::apply(&self.renderer, renderer).0);
        self.steps.push(prepared);
    }
}

/// The panel state a [`Prepared`] restore commits.
#[derive(Clone)]
struct PreparedState {
    view: PreparedView,

    /// The plugin selection to commit, when the restore ends on a plugin other
    /// than the one selected (or selects the first).
    plugin: Option<PluginRef>,

    /// The name of the plugin the restore ends on — whose bucket the validated
    /// bucket updates belong to.
    target_name: String,
    plugin_config: ValidatedPluginConfig,
    columns_config: ValidatedColumnsConfig,
    theme: Option<Option<String>>,
    title: Option<Option<String>>,
}

/// What a restore does to the ELEMENT rather than the panel — applied once the
/// restore can no longer be rejected, as part of rendering it.
pub(crate) struct Effects {
    settings: SettingsUpdate,
}

/// Every fallible and asynchronous part of a restore of what `draft` leaves,
/// which `replaces` its plugin and column settings or merges into them.
pub(crate) async fn prepare(
    session: &Session,
    renderer: &Renderer,
    draft: &Draft,
    plan: BindPlan,
    overlay: Option<Rc<Vec<OverlayClause>>>,
    update: ViewerConfigUpdate,
    replaces: bool,
) -> ApiResult<Prepared> {
    let ViewerConfigUpdate {
        plugin,
        plugin_config,
        columns_config,
        settings,
        theme,
        title,
        view_config,
        ..
    } = update;

    renderer.check_plugin_update(&plugin)?;
    let named = renderer.resolve_plugin_update(&draft.renderer, &plugin);
    let (target, swap_idx) = renderer.resolve_target(&draft.renderer, &plugin)?;
    let rebinds = !matches!(plan, BindPlan::Keep);
    let defaults = match &named {
        Some((_, metadata)) => ViewDefaults::Swap(metadata),
        None if rebinds && matches!(plugin, OptionalUpdate::Update(_)) => {
            ViewDefaults::Swap(&target.static_config)
        },
        None => ViewDefaults::Rollup(&target.static_config),
    };
    let view = session
        .prepare_view(&draft.panel, plan, view_config, defaults, overlay)
        .await?;
    let name = &target.static_config.name;
    let merged_into = if replaces {
        Rc::new(draft.renderer.with_bucket(name, Default::default()))
    } else {
        draft.renderer.clone()
    };

    let (mut plugin_config, mut columns_config) = renderer.prepare_buckets(
        &merged_into,
        &target,
        session,
        draft.panel.bound().map(|bound| &*bound.metadata),
        view.config(),
        view.view_schema(),
        rebinds || draft.rebinds(),
        plugin_config,
        columns_config,
    )?;

    if replaces {
        let bucket = draft.renderer.bucket(name);
        replace_bucket(bucket, &mut plugin_config, &mut columns_config);
    }

    let panel_theme = match &theme {
        OptionalUpdate::Update(theme) => Some(Some(theme.clone())),
        OptionalUpdate::SetDefault => Some(None),
        OptionalUpdate::Missing => None,
    };

    let title = match title {
        OptionalUpdate::Update(title) => Some(Some(title).filter(|x| !x.is_empty())),
        OptionalUpdate::SetDefault => Some(None),
        OptionalUpdate::Missing => None,
    };

    Ok(Prepared {
        state: PreparedState {
            view,
            plugin: swap_idx.map(|idx| renderer.plugin_ref(idx)).transpose()?,
            target_name: target.static_config.name.clone(),
            plugin_config,
            columns_config,
            theme: panel_theme,
            title,
        },
        effects: Effects { settings },
    })
}

/// A UI edit as the transaction it is: the view-config `update` — and the
/// plugin swap `plugin_idx`, when the control made one — validated against what
/// the ops AHEAD of it left committed, including the server's `describe`.
pub(crate) async fn prepare_edit(
    session: &Session,
    renderer: &Renderer,
    update: ViewConfigUpdate,
    plugin_idx: Option<usize>,
) -> ApiResult<Prepared> {
    let selected = renderer.committed_plugin_idx();
    let (target, swap_idx) = match plugin_idx.filter(|idx| Some(*idx) != selected) {
        Some(idx) => (renderer.target_at(idx)?, Some(idx)),
        None => renderer.resolve_target(&renderer.state(), &OptionalUpdate::Missing)?,
    };

    let view = session
        .prepare_view(
            &session.state(),
            BindPlan::Keep,
            update.into(),
            ViewDefaults::AsGiven,
            None,
        )
        .await?
        .projected();

    edit_of(renderer, view, &target.static_config.name, swap_idx)
}

/// A new global-filter overlay as the transaction it is: the committed config
/// re-described with the clauses this panel's table honors.
pub(crate) async fn prepare_overlay(
    session: &Session,
    renderer: &Renderer,
    overlay: Rc<Vec<OverlayClause>>,
) -> ApiResult<Prepared> {
    let (target, swap_idx) =
        renderer.resolve_target(&renderer.state(), &OptionalUpdate::Missing)?;
    let view = session
        .prepare_view(
            &session.state(),
            BindPlan::Keep,
            ViewerViewConfigUpdate::default(),
            ViewDefaults::AsGiven,
            Some(overlay),
        )
        .await?;

    edit_of(renderer, view, &target.static_config.name, swap_idx)
}

fn edit_of(
    renderer: &Renderer,
    view: PreparedView,
    target_name: &str,
    swap_idx: Option<usize>,
) -> ApiResult<Prepared> {
    Ok(Prepared {
        state: PreparedState {
            view,
            plugin: swap_idx.map(|idx| renderer.plugin_ref(idx)).transpose()?,
            target_name: target_name.to_owned(),
            plugin_config: ValidatedPluginConfig::Missing,
            columns_config: ValidatedColumnsConfig::Missing,
            theme: None,
            title: None,
        },
        effects: Effects {
            settings: OptionalUpdate::Missing,
        },
    })
}

/// Commit a [`prepare_edit`] NOW, in the op's step — so the write is the
/// drain's, and the render that follows may be detached.
pub(crate) fn commit_edit(session: &Session, renderer: &Renderer, prepared: Prepared) -> Committed {
    let (committed, binding) = commit(session, renderer, vec![prepared.state]);
    debug_assert!(!binding.rebound());
    binding.forget();
    committed
}

/// Commit and render a [`Prepared`] restore under a draw lock the caller
/// ALREADY holds (`load()`, which holds it across its payload's arrival).
pub(crate) async fn commit_and_render_locked(
    guard: crate::utils::RenderGuard,
    session: &Session,
    renderer: &Renderer,
    Prepared { state, .. }: Prepared,
) -> ApiResult<()> {
    let commit = {
        let (session, renderer) = (session.clone(), renderer.clone());
        Box::new(move || commit(&session, &renderer, vec![state]))
    };

    run_locked(guard, session.clone(), renderer.clone(), RunSpec {
        origin: RunOrigin::Public { force: true },
        commit: RunCommit::Deferred(commit),
        presentation: None,
    })
    .await
}

impl PreparedState {
    /// Each engine's part of this state.
    fn split(self) -> ((PreparedView, Option<Option<String>>), PreparedRenderer) {
        let renderer = PreparedRenderer {
            plugin: self.plugin,
            target_name: self.target_name,
            plugin_config: self.plugin_config,
            columns_config: self.columns_config,
            theme: self.theme,
        };

        ((self.view, self.title), renderer)
    }
}

/// Commit [`Prepared`] restores, in order, to both engines, with no `await`
/// between.
fn commit(
    session: &Session,
    renderer: &Renderer,
    prepared: Vec<PreparedState>,
) -> (Committed, BindingEffects) {
    let selected = renderer.committed_plugin_idx();
    let (views, renderers) = prepared.into_iter().map(PreparedState::split).unzip();
    let binding = session.commit_views(views);
    let changed = renderer.commit(renderers);
    let committed = Committed {
        activate: renderer.committed_plugin_idx() != selected,
        plugin_config_changed: changed.plugin_config,
        columns_config_changed: changed.columns_config,
    };

    (committed, binding)
}

/// A restore that leaves the table binding alone, for the host's own re-renders
/// (a reset, an auto-pause resume): to be called only from a running op's step.
pub(crate) async fn restore_in_place(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    origin: RunOrigin,
    update: ViewerConfigUpdate,
) -> ApiResult<()> {
    let draft = Draft::new(session, renderer);
    let prepared = prepare(
        session,
        renderer,
        &draft,
        BindPlan::Keep,
        None,
        update,
        false,
    )
    .await?;
    commit_and_render(session, renderer, presentation, origin, vec![prepared])
        .await
        .result
}

/// Whether a restore that failed had ALREADY committed — what tells a rejection
/// (the panel is as it was) from a failure to render valid state.
pub(crate) struct Outcome {
    pub committed: bool,
    pub result: ApiResult<()>,
}

/// Commit [`Prepared`] restores and render once: element-level effects, then
/// the locked run, whose first act is the commit — under the draw lock, so no
/// render of the outgoing state can bind a `View` over the incoming table.
pub(crate) async fn commit_and_render(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    origin: RunOrigin,
    prepared: Vec<Prepared>,
) -> Outcome {
    let mut settings = SettingsUpdate::Missing;
    let mut states = Vec::with_capacity(prepared.len());
    for Prepared { state, effects } in prepared {
        settings.merge(effects.settings);
        states.push(state);
    }

    let did_commit = std::rc::Rc::new(std::cell::Cell::new(false));
    let result = render(session, renderer, presentation, origin, settings, {
        let (session, renderer, did_commit) =
            (session.clone(), renderer.clone(), did_commit.clone());
        Box::new(move || {
            did_commit.set(true);
            commit(&session, &renderer, states)
        })
    })
    .await;

    Outcome {
        committed: did_commit.get(),
        result,
    }
}

#[allow(clippy::too_many_arguments)]
async fn render(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    origin: RunOrigin,
    settings: SettingsUpdate,
    commit: Box<dyn FnOnce() -> (Committed, BindingEffects)>,
) -> ApiResult<()> {
    if let OptionalUpdate::Update(x) = settings {
        presentation.set_settings_attribute(x);
        presentation.set_settings_before_open(x);
    }

    locked_run(session, renderer, RunSpec {
        origin,
        commit: RunCommit::Deferred(commit),
        presentation: Some(presentation.clone()),
    })
    .await?;

    if renderer.needs_restyle() {
        renderer.restyle_all().await?;
    }

    presentation.publish_theme_config().await?;
    Ok(())
}
