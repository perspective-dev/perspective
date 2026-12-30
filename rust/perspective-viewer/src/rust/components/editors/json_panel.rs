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

//! A JSON editor over a [`JsonSource`], with apply, reset, copy, paste and an
//! indentation toggle.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use perspective_client::ExprValidationError;
use perspective_js::utils::{ApiFuture, ApiResult, JsValueSerdeExt};
use perspective_ui::{Dyn, NodeRef, Scope, State, View, after_commit, component, html, untracked};
use wasm_bindgen::prelude::*;

use super::code_editor::CodeEditor;
use crate::config::*;
use crate::js::{MimeType, copy_to_clipboard, paste_from_clipboard};
use crate::presentation::*;
use crate::renderer::*;
use crate::session::*;
use crate::tasks::WorkspaceHost;
use crate::utils::*;
use crate::workspace::Workspace;

/// The config a [`JsonPanel`] reads and applies.
#[derive(Clone)]
pub enum JsonSource {
    Viewer {
        presentation: Presentation,
        renderer: Renderer,
        session: Session,
        workspace: Workspace,
    },
    Workspace(WorkspaceHost),
}

impl PartialEq for JsonSource {
    fn eq(&self, rhs: &Self) -> bool {
        match (self, rhs) {
            (
                Self::Viewer {
                    renderer, session, ..
                },
                Self::Viewer {
                    renderer: rhs_renderer,
                    session: rhs_session,
                    ..
                },
            ) => renderer == rhs_renderer && session == rhs_session,
            (Self::Workspace(host), Self::Workspace(rhs)) => host.workspace == rhs.workspace,
            _ => false,
        }
    }
}

/// The listeners that keep a [`JsonPanel`]'s text current, dropped together.
pub struct JsonSubscriptions {
    _fixed: Vec<Subscription>,
    _panels: Rc<RefCell<Vec<Subscription>>>,
}

fn subscribe_panels(workspace: &Workspace, cb: &Callback<()>) -> Vec<Subscription> {
    workspace
        .panels()
        .into_iter()
        .flat_map(|panel| {
            [
                panel.session.view_config_changed.add_notify_listener(cb),
                panel.session.title_changed.add_notify_listener(cb),
                panel.renderer.style_changed.add_notify_listener(cb),
                panel.renderer.reset_changed.add_notify_listener(cb),
            ]
        })
        .collect()
}

fn stringify_value(json: &JsValue, formatted: bool) -> ApiResult<String> {
    let js_string = if formatted {
        js_sys::JSON::stringify_with_replacer_and_space(json, &JsValue::NULL, &2.into())?
    } else {
        js_sys::JSON::stringify(json)?
    };

    Ok(js_string.as_string().unwrap())
}

fn stringify<T: serde::Serialize>(config: &T, formatted: bool) -> ApiResult<String> {
    stringify_value(&JsValue::from_serde_ext(config)?, formatted)
}

/// `source` re-indented (or compacted) to match `formatted`, or `None` when it
/// does not parse.
pub(crate) fn reformat(source: &str, formatted: bool) -> Option<String> {
    let json = js_sys::JSON::parse(source).ok()?;
    stringify_value(&json, formatted).ok()
}

fn parse<T: for<'a> serde::Deserialize<'a>>(source: &str) -> Result<T, (String, (u32, u32))> {
    serde_json::from_str(source).map_err(|err| {
        let position = (err.line() as u32 - 1, err.column() as u32 - 1);
        (err.to_string(), position)
    })
}

fn locate_error(source: &str, message: String) -> (String, (u32, u32)) {
    let position = if message.starts_with("Unknown table") {
        locate_key(source, "table")
    } else {
        (0, 0)
    };

    (message, position)
}

/// The 0-based `(line, column)` of the first `"key"` in `text`, or `(0, 0)`
/// when absent.
pub(crate) fn locate_key(text: &str, key: &str) -> (u32, u32) {
    let needle = format!("\"{key}\"");
    text.lines()
        .enumerate()
        .find_map(|(line, content)| {
            content
                .find(&needle)
                .map(|column| (line as u32, column as u32))
        })
        .unwrap_or((0, 0))
}

impl JsonSource {
    pub(crate) async fn read(&self, formatted: bool) -> ApiResult<String> {
        match self {
            Self::Viewer {
                presentation,
                renderer,
                session,
                workspace,
            } => {
                let config = workspace.inline_viewer_config(
                    crate::queries::get_viewer_config(session, renderer, presentation, workspace)
                        .await?,
                );

                stringify(&config, formatted)
            },
            Self::Workspace(host) => stringify(
                &crate::queries::get_workspace_config(host, false).await?,
                formatted,
            ),
        }
    }

    /// Validate and apply `source`, treating an un-hosted `table` as a
    /// validation error rather than a pending bind.
    pub(crate) async fn apply(&self, source: &str) -> Result<(), (String, (u32, u32))> {
        let result = match self {
            Self::Viewer {
                presentation,
                renderer,
                session,
                workspace,
            } => {
                let config: ViewerConfigUpdate = parse(source)?;
                crate::tasks::restore_panel(
                    session,
                    renderer,
                    presentation,
                    workspace,
                    crate::tasks::RestoreMode::Existing,
                    config,
                    crate::tasks::RestoreErrors::Suppress,
                    MissingTable::Error,
                    None,
                    false,
                )
                .await
            },
            Self::Workspace(host) => {
                let config: WorkspaceConfigUpdate = parse(source)?;
                let restore = crate::tasks::restore_workspace(
                    host,
                    config,
                    MissingTable::Error,
                    crate::tasks::RestoreErrors::Suppress,
                    false,
                );

                async { restore?.await }.await
            },
        };

        result.map_err(|e| locate_error(source, format!("{e}")))
    }

    pub(crate) fn subscribe(&self, cb: Callback<()>) -> JsonSubscriptions {
        match self {
            Self::Viewer {
                presentation,
                renderer,
                session,
                ..
            } => JsonSubscriptions {
                _fixed: vec![
                    renderer.style_changed.add_notify_listener(&cb),
                    renderer.reset_changed.add_notify_listener(&cb),
                    session.view_config_changed.add_notify_listener(&cb),
                    session.title_changed.add_notify_listener(&cb),
                    presentation.theme_config_updated.add_notify_listener(&cb),
                ],
                _panels: Default::default(),
            },
            Self::Workspace(host) => {
                let workspace = &host.workspace;
                let panels = Rc::new(RefCell::new(subscribe_panels(workspace, &cb)));
                let on_layout = workspace.layout_changed().add_listener({
                    clone!(workspace, panels, cb);
                    move |_| {
                        let subs = subscribe_panels(&workspace, &cb);
                        *panels.borrow_mut() = subs;
                        cb.emit(());
                    }
                });

                JsonSubscriptions {
                    _fixed: vec![
                        on_layout,
                        workspace.active_changed().add_notify_listener(&cb),
                        workspace.filters_changed().add_notify_listener(&cb),
                        workspace.bindings_changed().add_notify_listener(&cb),
                        workspace.hosted_tables_changed().add_notify_listener(&cb),
                        host.presentation
                            .theme_config_updated
                            .add_notify_listener(&cb),
                    ],
                    _panels: panels,
                }
            },
        }
    }
}

/// The editor's text, and what is known about it.
#[derive(Clone)]
struct Editor {
    source: Dyn<JsonSource>,
    text: State<Rc<String>>,
    error: State<Option<ExprValidationError>>,
    modified: State<bool>,

    /// Whether the editor holds text the panel has not successfully applied,
    /// read synchronously by the config-change listeners and again when a read
    /// lands, so neither a failed apply's own `view_config_changed` nor an
    /// in-flight config read discards it.
    dirty: Rc<Cell<bool>>,

    /// Whether the editor shows indented JSON, read by every config read.
    formatted: State<bool>,
}

impl Editor {
    /// Read the source's config into the editor, unless the editor has
    /// unapplied text by the time the read lands.
    fn read(&self) {
        let this = self.clone();
        ApiFuture::spawn(async move {
            let formatted = untracked(|| this.formatted.value());
            let source = untracked(|| this.source.get());
            let text = source.read(formatted).await?;
            if !this.dirty.get() {
                this.text.set(Rc::new(text));
            }

            Ok(())
        });
    }

    fn reset(&self) {
        self.dirty.set(false);
        self.read();
        self.error.set(None);
        self.modified.set(false);
    }

    fn save(&self) {
        let this = self.clone();
        let source = untracked(|| self.text.value());
        let target = untracked(|| self.source.get());
        ApiFuture::spawn(async move {
            match target.apply(&source).await {
                Ok(()) => {
                    this.dirty.set(false);
                    this.error.set(None);
                    this.modified.set(false);
                    this.read();
                },
                Err((message, (line, column))) => {
                    this.dirty.set(true);
                    this.modified.set(true);
                    this.error.set(Some(ExprValidationError {
                        error_message: message,
                        line,
                        column,
                    }));
                },
            }

            Ok(())
        });
    }

    fn edit(&self, text: Rc<String>) {
        self.dirty.set(true);
        self.modified.set(true);
        self.text.set(text);
    }

    fn paste(&self) {
        let this = self.clone();
        ApiFuture::spawn(async move {
            if let Some(x) = paste_from_clipboard().await {
                this.error.set(None);
                this.edit(Rc::new(x));
                this.save();
            }

            Ok(())
        });
    }

    fn toggle_formatted(&self) {
        let next = !untracked(|| self.formatted.value());
        self.formatted.set(next);
        let text = untracked(|| self.text.value());
        if let Some(text) = reformat(&text, next) {
            self.text.set(Rc::new(text));
        }
    }
}

fn copy_text(text: &str) {
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("text/plain");
    let blob_parts = js_sys::Array::of1(&JsValue::from(text));
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&blob_parts, &options);
    ApiFuture::spawn(copy_to_clipboard(
        async move { Ok(blob?) },
        MimeType::TextPlain,
    ));
}

#[component]
pub fn JsonPanel(
    id: &'static str,
    source: Dyn<JsonSource>,
    initial_width: Option<Dyn<f64>>,
    on_auto_width: Option<Rc<dyn Fn(f64)>>,
) -> View {
    let initial_width = initial_width.unwrap_or_default();

    let scope = Scope::current();
    let editor = Editor {
        source,
        text: scope.state(Rc::new(String::new())),
        error: scope.state(None),
        modified: scope.state(false),
        dirty: Rc::default(),
        formatted: scope.state(false),
    };

    let select_all: Rc<PubSub<()>> = Rc::default();
    let sizer = NodeRef::default();
    let subs: Rc<RefCell<Option<JsonSubscriptions>>> = Rc::default();
    scope.effect({
        let editor = editor.clone();
        let subs = subs.clone();
        let is_built = Cell::new(false);
        move || {
            let next = editor.source.get().subscribe(Callback::from({
                let editor = editor.clone();
                move |()| {
                    if !editor.dirty.get() {
                        editor.error.set(None);
                        editor.read();
                        editor.modified.set(false);
                    }
                }
            }));

            *subs.borrow_mut() = Some(next);
            if is_built.replace(true) {
                let editor = editor.clone();
                after_commit(move || editor.reset());
            } else {
                editor.read();
            }
        }
    });

    scope.on_cleanup(move || drop(subs.borrow_mut().take()));

    let view = {
        let editor = editor.clone();
        let sizer = sizer.clone();
        html! {
            <div id={format!("{id}-overflow")}>
                <div id={id} ref={sizer} class={"sidebar_column"}>
                    <div id={format!("{id}-controls")} class={"sidebar-controls"}>
                        <button
                            id={format!("{id}-apply")}
                            onclick={
                                let editor = editor.clone();
                                move |_| editor.save()
                            }
                            disabled={(!editor.modified.value()).then_some("disabled")}
                        />
                        <button
                            id={format!("{id}-reset")}
                            onclick={
                                let editor = editor.clone();
                                move |_| editor.reset()
                            }
                            disabled={(!editor.modified.value()).then_some("disabled")}
                        />
                        <button
                            id={format!("{id}-copy")}
                            onclick={
                                let editor = editor.clone();
                                let select_all = select_all.clone();
                                move |_| {
                                    select_all.emit(());
                                    copy_text(&untracked(|| editor.text.value()));
                                }
                            }
                        />
                        <button
                            id={format!("{id}-paste")}
                            onclick={
                                let editor = editor.clone();
                                move |_| editor.paste()
                            }
                        />
                        <button
                            id={format!("{id}-formatted")}
                            aria-pressed={editor.formatted.value().to_string()}
                            onclick={
                                let editor = editor.clone();
                                move |_| editor.toggle_formatted()
                            }
                        />
                    </div>
                    <div id={format!("{id}-editor")}>
                        <CodeEditor
                            expr={
                                let text = editor.text.clone();
                                move || text.value()
                            }
                            contained={true}
                            wordwrap={
                                let formatted = editor.formatted.clone();
                                move || !formatted.value()
                            }
                            oninput={
                                let editor = editor.clone();
                                Rc::new(move |text| editor.edit(text))
                            }
                            onsave={
                                let editor = editor.clone();
                                Rc::new(move || editor.save())
                            }
                            select_all={select_all.subscriber()}
                            error={
                                let error = editor.error.clone();
                                move || error.value()
                            }
                        />
                        if editor.error.value().is_some() {
                            <div id={format!("{id}-error")} class={"error"}>
                                { editor.error.value().map(|x| x.error_message) }
                            </div>
                        }
                    </div>
                    <div
                        style={format!("width:{}px", initial_width.get())}
                        class={"scroll-panel-auto-width"}
                    />
                </div>
            </div>
        }
    };

    scope.effect(move || {
        editor.text.value();
        let sizer = sizer.clone();
        let on_auto_width = on_auto_width.clone();
        after_commit(move || {
            if let Some(elem) = sizer.cast::<web_sys::HtmlElement>()
                && let Some(on_auto_width) = on_auto_width
            {
                on_auto_width(elem.get_bounding_client_rect().width());
            }
        });
    });

    view
}
