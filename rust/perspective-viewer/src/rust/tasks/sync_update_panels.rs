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

use std::collections::{BTreeSet, HashMap};

use wasm_bindgen::prelude::*;

use crate::components::viewer::PerspectiveViewerMsg;
use crate::config::*;
use crate::js::LayoutExt;
use crate::renderer::*;
use crate::session::{Disposal, OpenedTable, Session};
use crate::tasks::*;
use crate::workspace::PanelId;
use crate::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "ViewerConfigUpdate")]
    pub type JsViewerConfigUpdate;

    #[wasm_bindgen(typescript_type = "WorkspaceConfigUpdate")]
    pub type JsWorkspaceConfigUpdate;
}

pub type SyncUpdatePanelsResult = (
    Vec<(PanelId, Session, Renderer, RestoreMode, ViewerConfigUpdate)>,
    std::vec::Vec<perspective_js::utils::ApiFuture<()>>,
    Option<std::collections::BTreeMap<String, crate::config::DerivedTableConfig>>,
);

/// Whether the element's panels are already arranged as `layout`.
fn is_shown(this: &WorkspaceHost, layout: &Layout) -> bool {
    this.workspace.pending_layout().is_none()
        && this
            .layout_element()
            .and_then(|x| x.save().into_serde_ext::<Layout>().ok())
            .is_some_and(|shown| shown.is_same(layout))
}

/// Synchronously apply a `WorkspaceConfigUpdate` to the element's models
/// field-wise, replacing every panel not `kept` only when `panels` is present,
/// and return the panels to restore, the fresh ones bound to their opened
/// `tables`, plus the eject tasks.
pub fn sync_update_panels(
    this: &WorkspaceHost,
    update: WorkspaceConfigUpdate,
    kept: &BTreeSet<PanelId>,
    mut tables: HashMap<String, OpenedTable>,
) -> ApiResult<SyncUpdatePanelsResult> {
    let WorkspaceConfigUpdate {
        version,
        active,
        theme,
        layout,
        panels,
        derived_tables,
        global_filters,
        masters,
        palette,
        unknown: UnknownKeys,
    } = update;

    if let OptionalUpdate::SetDefault = version {
        tracing::warn!("`version` is `null`, ignoring it");
    }

    let layout = match layout {
        OptionalUpdate::Missing => None,
        OptionalUpdate::SetDefault => Some(WorkspaceLayout::Empty {}),
        OptionalUpdate::Update(layout) => Some(layout),
    }
    .map(Layout::from);

    let panels = match panels {
        OptionalUpdate::Missing => None,
        OptionalUpdate::SetDefault => Some(Default::default()),
        OptionalUpdate::Update(panels) => Some(panels),
    };

    let derived_tables = match derived_tables {
        OptionalUpdate::Missing => None,
        OptionalUpdate::SetDefault => Some(Default::default()),
        OptionalUpdate::Update(derived_tables) => Some(derived_tables),
    };

    let palette = match palette {
        OptionalUpdate::Missing => None,
        OptionalUpdate::SetDefault => Some(Default::default()),
        OptionalUpdate::Update(palette) => Some(palette),
    };

    let old_ids = this.workspace.panel_ids();
    let replace = panels.is_some();
    let mut unplaced = Vec::new();
    if let (Some(layout), None) = (&layout, &panels) {
        let ids = old_ids.iter().map(|id| id.as_str().to_owned());
        unplaced = layout
            .validate(&ids.collect::<Vec<_>>())
            .map_err(|e| ApiError::from(JsValue::from_str(&e)))?;

        for id in &unplaced {
            tracing::warn!("`layout` does not place panel \"{id}\", dropping it");
        }
    }

    let theme_changed = match theme {
        OptionalUpdate::Missing => false,
        OptionalUpdate::SetDefault => this.presentation.set_workspace_theme(None)?,
        OptionalUpdate::Update(theme) => this.presentation.set_workspace_theme(Some(theme))?,
    };

    if theme_changed {
        restyle_followers(&this.workspace);
        let presentation = this.presentation.clone();
        perspective_js::utils::ApiFuture::spawn(async move {
            presentation.publish_theme_config().await
        });
    }

    // Phase 1 — models only, NO renders and NO draws
    let mut id_map: HashMap<String, String> = Default::default();
    let mut contents = Vec::new();
    let mut eject_tasks = Vec::new();
    match panels {
        // `panels` entries are `ViewerConfigInitial`s — `table` required by
        // TYPE (a placed panel without a binding would be permanently blank),
        // and no per-panel `settings` exists (element-level; carried by the
        // top-level `active` field). An EMPTY `panels` map restores to the
        // zero-panel empty stage — the former table-less fallback panel was
        // exactly the blank-panel state this type exists to preclude.
        Some(panels) => {
            // Eject the outgoing set FIRST so each saved id is free to be
            // reused — panels keep their SAVED ids (`saveWorkspace` writes
            // them back; `active`/`masters` and user configs address panels
            // by these names across the round-trip).
            for old in old_ids.iter().filter(|id| !kept.contains(id)) {
                if let Some(panel) = this.workspace.remove_panel(old) {
                    panel.renderer.retire_slot();
                    eject_tasks.push(eject_panel(panel, Disposal::Resolve));
                }
            }

            for (saved_id, config) in panels {
                let id = PanelId::from(saved_id.as_str());
                if kept.contains(&id)
                    && let Some(panel) = this.workspace.panel(&id)
                {
                    let config = config.into_replacement();
                    id_map.insert(saved_id.clone(), saved_id);
                    contents.push((
                        id,
                        panel.session,
                        panel.renderer,
                        RestoreMode::Replace,
                        config,
                    ));

                    continue;
                }

                let (fresh, session, renderer, config) = create_panel_model(
                    &this.elem,
                    &this.presentation,
                    &this.workspace,
                    Some(id),
                    config.into(),
                    None,
                    Placement::Placed,
                );

                if let Some(table) = tables.remove(&saved_id) {
                    session.bind_ahead(table);
                }

                id_map.insert(saved_id, fresh.as_str().to_owned());
                contents.push((fresh, session, renderer, RestoreMode::Fresh, config));
            }
        },
        None => {
            for id in &old_ids {
                if !unplaced.iter().any(|x| x == id.as_str()) {
                    id_map.insert(id.as_str().to_owned(), id.as_str().to_owned());
                } else if let Some(panel) = this.workspace.remove_panel(id) {
                    panel.renderer.retire_slot();
                    eject_tasks.push(eject_panel(panel, Disposal::Resolve));
                }
            }
        },
    }

    if let Some(palette) = palette {
        this.presentation.set_palette(palette)?;
    }

    // Phase 2 — stage the remapped layout tree on the Workspace
    let layout_staged = layout.is_some();
    let layout = layout.map(|x| x.remap(&|name| id_map.get(name).cloned()));
    let creates = contents.iter().any(|x| x.3 == RestoreMode::Fresh);
    if let Some(layout) = layout.filter(|x| creates || !is_shown(this, x)) {
        this.workspace.set_pending_layout(layout);
        if !replace {
            this.workspace.layout_staged().emit(());
        }
    }

    // Phase 3 — the single visible commit
    let active_target = match &active {
        OptionalUpdate::Update(saved) => {
            let target = id_map.get(saved).cloned();
            if target.is_none() {
                tracing::warn!("`active` names unknown panel \"{saved}\"");
            }

            target
        },
        _ => None,
    };

    let commit_target = if replace {
        active_target
            .clone()
            .or_else(|| this.workspace.active_id().map(|id| id.as_str().to_owned()))
            .or_else(|| contents.first().map(|(id, ..)| id.as_str().to_owned()))
    } else if layout_staged || active_target.is_some() {
        active_target
            .clone()
            .or_else(|| this.workspace.active_id().map(|id| id.as_str().to_owned()))
            .or_else(|| {
                this.workspace
                    .panel_ids()
                    .first()
                    .map(|id| id.as_str().to_owned())
            })
    } else {
        None
    };

    if let Some(target) = commit_target {
        this.dispatch
            .emit(PerspectiveViewerMsg::CommitWorkspaceRestore(target));
    }

    let settings = if replace {
        Some(active_target.is_some())
    } else {
        match active {
            OptionalUpdate::Update(_) => active_target.as_ref().map(|_| true),
            OptionalUpdate::SetDefault => Some(false),
            OptionalUpdate::Missing => None,
        }
    };

    if let Some(open) = settings {
        // Silent (`announce: false`): each restored panel's own view-config
        // commit dispatch announces the config, settings field included.
        this.dispatch.emit(PerspectiveViewerMsg::ToggleSettingsInit(
            Some(SettingsUpdate::Update(open)),
            false,
            None,
        ));
    }

    let masters = match masters {
        OptionalUpdate::Missing => None,
        OptionalUpdate::SetDefault => Some(Vec::new()),
        OptionalUpdate::Update(masters) => Some(
            masters
                .into_iter()
                .filter_map(|saved| match id_map.get(&saved) {
                    Some(fresh) => Some(PanelId::from(fresh.as_str())),
                    None => {
                        tracing::warn!("`masters` names unknown panel \"{saved}\"");
                        None
                    },
                })
                .collect::<Vec<_>>(),
        ),
    };

    if let Some(masters) = masters {
        let before = this.workspace.masters();
        this.workspace.set_masters(masters);
        let after = this.workspace.masters();
        for id in old_ids.iter().filter(|id| !replace || kept.contains(id)) {
            let is_master = after.contains(id);
            if before.contains(id) != is_master
                && let Some(panel) = this.workspace.panel(id)
            {
                redeliver_plugin_config(&panel.session, &panel.renderer);
                if !is_master {
                    this.workspace.clear_contribution(id);
                }
            }
        }
    }

    let deselected = match global_filters {
        OptionalUpdate::Missing => Vec::new(),
        OptionalUpdate::SetDefault => this.workspace.set_global_filters(Vec::new()),
        OptionalUpdate::Update(filters) => this.workspace.set_global_filters(filters),
    };

    clear_master_selections(&this.workspace, deselected);

    Ok((contents, eject_tasks, derived_tables))
}
