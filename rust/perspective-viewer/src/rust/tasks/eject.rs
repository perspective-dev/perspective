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

use futures::future::join_all;
use perspective_client::clone;
use perspective_js::utils::{ApiError, ApiResult};

use crate::ApiFuture;
use crate::root::Root;
use crate::session::{ResetOptions, TableIntermediateState};
use crate::workspace::Workspace;

/// Tear down the entire viewer: dispose EVERY panel's engines (emit
/// `table_unloaded`, destroy the renderer under its own draw lock, eject the
/// session), then drop the root once. Fans out over all panels — not just
/// the seed — so panels added via `addPanel` or `restoreWorkspace` don't
/// leak their `View`/`Table` + plugin when the element is deleted or ejected.
pub fn delete_all(workspace: &Workspace, root: &Root) -> ApiFuture<()> {
    clone!(workspace, root);
    let turn = workspace.turn(true);
    ApiFuture::new(async move {
        let _turn = turn.await;

        // A staged-but-unapplied `restoreWorkspace` layout tree must not
        // outlive the panels it names.
        workspace.take_pending_layout();
        let panels = workspace
            .take_all_closing()
            .into_iter()
            .chain(
                workspace
                    .panel_ids()
                    .into_iter()
                    .filter_map(|id| workspace.panel(&id)),
            )
            .collect::<Vec<_>>();

        // Each panel owns its own `Renderer`/draw lock, so dispose them
        // concurrently. `renderer.delete()` must hold the draw lock (it runs
        // `plugin.delete()` synchronously), hence the per-panel `with_lock`.
        // BEST-EFFORT teardown: attempt EVERY panel and ALWAYS destroy the
        // root, then report the first error. Aborting on the first
        // failed panel (the previous behavior) leaked the root and every
        // remaining panel's `View`/plugin.
        let results = join_all(panels.iter().map(|panel| {
            clone!(panel.session, panel.renderer);
            session.published(|| session.table_unloaded.emit(false));
            let was_errored = session.is_errored();
            renderer.clone().with_lock(async move {
                renderer.delete()?;
                let reset = session
                    .reset(ResetOptions {
                        config: true,
                        expressions: true,
                        table: Some(TableIntermediateState::Ejected),
                        ..ResetOptions::default()
                    })
                    .await;

                match reset {
                    Err(_) if was_errored => Ok(()),
                    other => other,
                }
            })
        }))
        .await;

        // Drop the root once, after every panel's teardown was
        // attempted — UNCONDITIONALLY, before error propagation, so a failed
        // panel can't leak it.
        let root_result = root
            .borrow_mut()
            .take()
            .ok_or_else(|| ApiError::from("Already deleted"))
            .map(drop);

        results.into_iter().collect::<ApiResult<Vec<_>>>()?;
        root_result?;
        Ok(())
    })
}
