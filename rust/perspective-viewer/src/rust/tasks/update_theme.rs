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

//! Theme reset / set task.

use futures::future::join_all;
use perspective_client::clone;
use perspective_js::utils::*;

use crate::presentation::Presentation;
use crate::renderer::{Renderer, StagedEdit};
use crate::session::{EditDelta, OpKind, Session};
use crate::workspace::Workspace;

/// Stage `theme` as this panel's own theme, where `None` follows the workspace
/// theme, and commit it in the session's queue.
pub fn submit_theme(session: &Session, renderer: &Renderer, theme: Option<String>) {
    let staged = renderer.stage(StagedEdit::Theme(theme.clone()));
    let kind = OpKind::Edit {
        delta: EditDelta::Renderer,
        swaps_plugin: false,
    };

    let _ticket = session.submit(kind, {
        clone!(renderer);
        move |_ctx| {
            Box::pin(async move {
                renderer.commit_theme(theme);
                drop(staged);
                Ok(None)
            })
        }
    });
}

/// [`submit_theme`] plus a synchronous stamp of the theme the panel now shows.
pub fn submit_theme_stamped(session: &Session, renderer: &Renderer, theme: Option<String>) {
    submit_theme(session, renderer, theme);
    renderer.stamp_theme(None);
}

/// Set a panel's own theme, or `None` to make it follow the workspace theme,
/// stamping synchronously and restyling whatever is then stale.
pub fn update_theme(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
    theme: Option<String>,
) {
    submit_theme_stamped(session, renderer, theme);
    let presentation = presentation.clone();
    let workspace = workspace.clone();
    ApiFuture::spawn(async move {
        let panels = workspace.panels();
        join_all(panels.iter().map(|panel| async move {
            if panel.renderer.needs_restyle() {
                panel.renderer.restyle_all().await?;
            }

            ApiResult::<()>::Ok(())
        }))
        .await
        .into_iter()
        .collect::<ApiResult<Vec<_>>>()?;

        presentation.publish_theme_config().await?;
        Ok(())
    });
}

/// Re-stamp and restyle every panel that follows the workspace theme.
pub fn restyle_followers(workspace: &Workspace) {
    for panel in workspace.panels() {
        if panel.renderer.theme().is_none() {
            panel.renderer.stamp_theme(None);
            let renderer = panel.renderer.clone();
            ApiFuture::spawn(async move {
                renderer.restyle_stale().await.ignore_view_delete()?;
                Ok(())
            });
        }
    }
}

/// Set the workspace theme, which styles the element's own interface and the
/// panels that follow it.
pub fn update_workspace_theme(
    presentation: &Presentation,
    workspace: &Workspace,
    theme: Option<String>,
) -> ApiResult<()> {
    if presentation.set_workspace_theme(theme)? {
        restyle_followers(workspace);
        let presentation = presentation.clone();
        ApiFuture::spawn(async move { presentation.publish_theme_config().await });
    }

    Ok(())
}
