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

//! Copy/export side effects: render the current `View` to one of the
//! supported [`ExportMethod`] formats and return a [`Blob`] / [`JsValue`].

use std::collections::HashSet;
use std::future::Future;

use base64::prelude::*;
use futures::join;
use itertools::Itertools;
use perspective_client::{ViewWindow, clone};
use perspective_js::utils::*;
use wasm_bindgen::{JsCast, JsValue};

use crate::config::{EncodeConfig, ExportMethod};
use crate::js::{JsPerspectiveViewerPlugin, copy_to_clipboard};
use crate::presentation::Presentation;
use crate::queries::{export_app, get_viewer_config};
use crate::renderer::Renderer;
use crate::session::Session;
use crate::utils::*;
use crate::workspace::Workspace;

fn tag_name_to_package(plugin: &JsPerspectiveViewerPlugin) -> String {
    let tag_name = plugin.unchecked_ref::<web_sys::HtmlElement>().tag_name();
    let tag_parts = tag_name.split('-').take(3).map(|x| x.to_lowercase());
    Itertools::intersperse(tag_parts, "-".to_owned()).collect::<String>()
}

/// Render the current view as a self-contained HTML document (Arrow data +
/// JSON layout embedded as base64 + JSON, with `<script type=module>` imports
/// for the active plugins).
pub async fn html_as_jsvalue(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
) -> ApiResult<JsValue> {
    let view_config = get_viewer_config(session, renderer, presentation, workspace);
    let plugins = renderer
        .get_all_plugins()
        .iter()
        .map(tag_name_to_package)
        .collect::<HashSet<String>>()
        .into_iter()
        .collect::<Vec<_>>();

    let (arrow, config) = join!(
        crate::queries::arrow_as_vec(session, true, None),
        view_config
    );
    let arrow = arrow?;
    let mut config = config?;
    config.settings = false;
    config.panel.client = None;
    let js_config = serde_json::to_string(&config)?;
    let html = export_app::render(&BASE64_STANDARD.encode(arrow), &js_config, &plugins);
    Ok(js_sys::JsString::from(html.trim()).into())
}

/// Render the current view as a `.png` `Blob` via the active plugin's
/// `render` method (typically only available for chart plugins). Chart
/// plugins implement `render` as a full internal `draw` + snapshot, so the
/// call must hold the renderer's draw lock like any other draw (see
/// [`crate::js::plugin`]) or it would interleave with a concurrent
/// `table_updated` redraw.
pub async fn png_as_jsvalue(session: &Session, renderer: &Renderer) -> ApiResult<web_sys::Blob> {
    renderer
        .clone()
        .render_task(|_guard| async move {
            let plugin = renderer.ensure_plugin_selected()?;
            let view: perspective_client::View = session
                .get_view()
                .ok_or(ApiError::from(ApiErrorType::NoTableError))?;

            plugin.render(view.into(), None).await
        })
        .await
}

/// Render the current view as a `.txt` `Blob` via the active plugin's
/// `render` method (typically used for the datagrid). Locked for the same
/// reason as [`png_as_jsvalue`].
pub async fn txt_as_jsvalue(
    session: &Session,
    renderer: &Renderer,
    viewport: Option<ViewWindow>,
) -> ApiResult<web_sys::Blob> {
    renderer
        .clone()
        .render_task(|_guard| async move {
            let plugin = renderer.ensure_plugin_selected()?;
            let view: perspective_client::View = session
                .get_view()
                .ok_or(ApiError::from(ApiErrorType::NoTableError))?;

            plugin.render(view.into(), viewport.map(|x| x.into())).await
        })
        .await
}

/// The `window` (or a default one) with Arrow IPC body compression `codec`.
fn compressed(window: Option<ViewWindow>, codec: &str) -> Option<ViewWindow> {
    let mut window = window.unwrap_or_default();
    window.compression = Some(codec.to_owned());
    Some(window)
}

/// Starts copying `method`'s export to the clipboard using the selection as of
/// this call, so it must be called synchronously from within a user gesture.
pub fn copy_method_to_clipboard(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
    method: ExportMethod,
) -> impl Future<Output = ApiResult<()>> + 'static {
    let copied = (!method.is_selected() || renderer.get_selection().is_some()).then(|| {
        copy_to_clipboard(
            export_method_to_blob(session, renderer, presentation, workspace, method),
            method.mimetype(renderer.is_chart()),
        )
    });

    async move {
        copied
            .ok_or_else(|| ApiError::new("Nothing is selected"))?
            .await
    }
}

/// Generate a result `Blob` for all types of [`ExportMethod`], using the
/// selection as of this call.
pub fn export_method_to_blob(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
    method: ExportMethod,
) -> impl Future<Output = ApiResult<web_sys::Blob>> + 'static {
    let viewport = renderer.get_selection();
    clone!(session, renderer, presentation, workspace);
    async move {
        export_selection_to_blob(
            &session,
            &renderer,
            &presentation,
            &workspace,
            method,
            viewport,
        )
        .await
    }
}

async fn export_selection_to_blob(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
    method: ExportMethod,
    viewport: Option<ViewWindow>,
) -> ApiResult<web_sys::Blob> {
    match method {
        ExportMethod::Csv => crate::queries::csv_as_jsvalue(session, false, None)
            .await?
            .as_blob(),
        ExportMethod::CsvSelected => crate::queries::csv_as_jsvalue(session, false, viewport)
            .await?
            .as_blob(),
        ExportMethod::CsvAll => crate::queries::csv_as_jsvalue(session, true, None)
            .await?
            .as_blob(),
        ExportMethod::Json => crate::queries::json_as_jsvalue(session, false, None)
            .await?
            .as_blob(),
        ExportMethod::JsonSelected => crate::queries::json_as_jsvalue(session, false, viewport)
            .await?
            .as_blob(),
        ExportMethod::JsonAll => crate::queries::json_as_jsvalue(session, true, None)
            .await?
            .as_blob(),
        ExportMethod::Ndjson => crate::queries::ndjson_as_jsvalue(session, false, None)
            .await?
            .as_blob(),
        ExportMethod::NdjsonSelected => crate::queries::ndjson_as_jsvalue(session, false, viewport)
            .await?
            .as_blob(),
        ExportMethod::NdjsonAll => crate::queries::ndjson_as_jsvalue(session, true, None)
            .await?
            .as_blob(),
        ExportMethod::Arrow => crate::queries::arrow_as_jsvalue(session, false, None)
            .await?
            .as_blob(),
        ExportMethod::ArrowSelected => crate::queries::arrow_as_jsvalue(session, false, viewport)
            .await?
            .as_blob(),
        ExportMethod::ArrowAll => crate::queries::arrow_as_jsvalue(session, true, None)
            .await?
            .as_blob(),
        ExportMethod::ArrowLz4 => {
            crate::queries::arrow_as_jsvalue(session, false, compressed(None, "lz4"))
                .await?
                .as_blob()
        },
        ExportMethod::ArrowLz4Selected => {
            crate::queries::arrow_as_jsvalue(session, false, compressed(viewport, "lz4"))
                .await?
                .as_blob()
        },
        ExportMethod::ArrowLz4All => {
            crate::queries::arrow_as_jsvalue(session, true, compressed(None, "lz4"))
                .await?
                .as_blob()
        },
        ExportMethod::ArrowZstd => {
            crate::queries::arrow_as_jsvalue(session, false, compressed(None, "zstd"))
                .await?
                .as_blob()
        },
        ExportMethod::ArrowZstdSelected => {
            crate::queries::arrow_as_jsvalue(session, false, compressed(viewport, "zstd"))
                .await?
                .as_blob()
        },
        ExportMethod::ArrowZstdAll => {
            crate::queries::arrow_as_jsvalue(session, true, compressed(None, "zstd"))
                .await?
                .as_blob()
        },
        ExportMethod::Html => html_as_jsvalue(session, renderer, presentation, workspace)
            .await?
            .as_blob(),
        ExportMethod::Plugin if renderer.is_chart() => png_as_jsvalue(session, renderer).await,
        ExportMethod::Plugin => txt_as_jsvalue(session, renderer, viewport).await,
        ExportMethod::JsonConfig => js_sys::JSON::stringify(
            &workspace
                .inline_viewer_config(
                    get_viewer_config(session, renderer, presentation, workspace).await?,
                )
                .encode()?,
        )?
        .as_blob(),
    }
}

/// Generate a result `JsValue` for all types of [`ExportMethod`].
pub async fn export_method_to_jsvalue(
    session: &Session,
    renderer: &Renderer,
    presentation: &Presentation,
    workspace: &Workspace,
    method: ExportMethod,
) -> ApiResult<JsValue> {
    let viewport = renderer.get_selection();

    Ok(match method {
        ExportMethod::Csv => crate::queries::csv_as_jsvalue(session, false, None)
            .await?
            .into(),
        ExportMethod::CsvSelected => crate::queries::csv_as_jsvalue(session, false, viewport)
            .await?
            .into(),
        ExportMethod::CsvAll => crate::queries::csv_as_jsvalue(session, true, None)
            .await?
            .into(),
        ExportMethod::Json => crate::queries::json_as_jsvalue(session, false, None)
            .await?
            .into(),
        ExportMethod::JsonSelected => crate::queries::json_as_jsvalue(session, false, viewport)
            .await?
            .into(),
        ExportMethod::JsonAll => crate::queries::json_as_jsvalue(session, true, None)
            .await?
            .into(),
        ExportMethod::Ndjson => crate::queries::ndjson_as_jsvalue(session, false, None)
            .await?
            .into(),
        ExportMethod::NdjsonSelected => crate::queries::ndjson_as_jsvalue(session, false, viewport)
            .await?
            .into(),
        ExportMethod::NdjsonAll => crate::queries::ndjson_as_jsvalue(session, true, None)
            .await?
            .into(),
        ExportMethod::Arrow => crate::queries::arrow_as_jsvalue(session, false, None)
            .await?
            .into(),
        ExportMethod::ArrowSelected => crate::queries::arrow_as_jsvalue(session, false, viewport)
            .await?
            .into(),
        ExportMethod::ArrowAll => crate::queries::arrow_as_jsvalue(session, true, None)
            .await?
            .into(),
        ExportMethod::ArrowLz4 => {
            crate::queries::arrow_as_jsvalue(session, false, compressed(None, "lz4"))
                .await?
                .into()
        },
        ExportMethod::ArrowLz4Selected => {
            crate::queries::arrow_as_jsvalue(session, false, compressed(viewport, "lz4"))
                .await?
                .into()
        },
        ExportMethod::ArrowLz4All => {
            crate::queries::arrow_as_jsvalue(session, true, compressed(None, "lz4"))
                .await?
                .into()
        },
        ExportMethod::ArrowZstd => {
            crate::queries::arrow_as_jsvalue(session, false, compressed(None, "zstd"))
                .await?
                .into()
        },
        ExportMethod::ArrowZstdSelected => {
            crate::queries::arrow_as_jsvalue(session, false, compressed(viewport, "zstd"))
                .await?
                .into()
        },
        ExportMethod::ArrowZstdAll => {
            crate::queries::arrow_as_jsvalue(session, true, compressed(None, "zstd"))
                .await?
                .into()
        },
        ExportMethod::Html => html_as_jsvalue(session, renderer, presentation, workspace).await?,
        ExportMethod::Plugin if renderer.is_chart() => {
            png_as_jsvalue(session, renderer).await?.into()
        },
        ExportMethod::Plugin => txt_as_jsvalue(session, renderer, viewport).await?.into(),
        ExportMethod::JsonConfig => workspace
            .inline_viewer_config(
                get_viewer_config(session, renderer, presentation, workspace).await?,
            )
            .encode()?,
    })
}
