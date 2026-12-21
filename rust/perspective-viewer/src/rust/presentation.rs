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

mod column_locator;
mod props;
mod sheets;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::ops::Deref;
use std::rc::Rc;

use async_lock::Mutex;
use perspective_js::utils::*;
use wasm_bindgen::prelude::*;
use web_sys::*;
use yew::html::ImplicitClone;
use yew::prelude::*;

pub use self::column_locator::{
    ColumnLocator, ColumnSettingsTab, ColumnSettingsTarget, OpenColumnSettings,
};
pub use self::props::{
    DragDropProps, DragDropPropsStore, PresentationProps, PresentationPropsStore,
};
use crate::config::CommandLocation;
pub use crate::ui::{DragDropContainer, DragEndCallback};
use crate::ui::{
    DragTargetState, PointerDownCallback, clear_document_selection, closest_draggable,
};
use crate::utils::{CssKind, NamedValue, assign_palette_names, *};

/// The `DataTransfer` type written by every column drag, which iOS requires
/// before it will begin a drag session.
const COLUMN_DRAG_TYPE: &str = "application/x-perspective-column";

#[derive(Clone, Debug)]
struct DragFrom {
    column: String,
    effect: DragEffect,
}

#[derive(Debug)]
struct DragOver {
    target: DragTarget,
    index: usize,
}

#[derive(Debug, Default)]
enum DragState {
    #[default]
    NoDrag,
    DragInProgress(DragFrom),
    DragOverInProgress(DragFrom, DragOver),
}

impl DragState {
    const fn is_drag_in_progress(&self) -> bool {
        !matches!(self, Self::NoDrag)
    }
}

/// The theme of the element's own interface, as opposed to a panel's.
enum WorkspaceTheme {
    /// The first registered theme.
    Default,

    /// The host's authored `theme` attribute, not yet checked against the
    /// registry.
    Authored(String),

    /// A theme set through `restoreWorkspace()` or the theme menu.
    Chosen(String),
}

/// Actual presentations tate struct with some fields hidden.
pub struct PresentationHandle {
    viewer_elem: HtmlElement,

    /// The snapshot components read, written by the root component.
    store: perspective_ui::Store<PresentationProps>,

    /// The drag snapshot components read, written by the root component.
    dragdrop: perspective_ui::Store<DragDropProps>,

    /// The embedded LLM agent's shared model (runtime + chat transcript) —
    /// carried here so the settings sidebar can render the chat tab without
    /// threading a new prop chain from the element.
    #[cfg(feature = "llm-agent")]
    pub agent: crate::agent::AgentSlot,

    /// The available themes as detected in the browser environment or set
    /// explicitly when CORS prevents detection.
    themes: RefCell<Option<PtrEqRc<Vec<String>>>>,

    /// Single-flight guard for the stylesheet parse that populates
    /// [`Self::themes`] (and exclusion against `reset_available_themes`) —
    /// concurrent `get_available_themes` calls await one parse instead of
    /// racing their own.
    theme_init: Mutex<()>,

    workspace_theme: RefCell<WorkspaceTheme>,

    /// A workspace theme shown but not yet chosen.
    workspace_theme_preview: RefCell<Option<String>>,

    palette: RefCell<BTreeMap<String, String>>,
    is_settings_open: RefCell<bool>,
    open_column_settings: RefCell<OpenColumnSettings>,
    is_workspace: RefCell<Option<bool>>,

    collapsed_control_groups: RefCell<HashSet<String>>,

    /// Drag/drop in-progress state. Empty (`NoDrag`) when no user drag is
    /// active. Mutated by `notify_drag_*` / `notify_drop`; read by component
    /// CSS-class derivations (`is_dragover`, `get_drag_column`).
    drag_state: RefCell<DragState>,
    pub drop_received: PubSub<(String, DragTarget, DragEffect, usize)>,

    /// Injected callback from the root component fired after a drag begins
    /// (one frame later, to let the drag image latch). Replaces the former
    /// `dragstart_received: PubSub` field on `DragDrop`.
    pub on_dragstart: RefCell<Option<Callback<DragEffect>>>,

    /// Injected callback from the root component fired when the drag ends,
    /// regardless of drop outcome.
    pub on_dragend: RefCell<Option<Callback<()>>>,

    /// Host-level `dragend` listener closure, attached to `viewer_elem` to
    /// guarantee `dragend` fires even when virtual DOM updates remove the
    /// dragged element from the shadow tree.
    host_dragend: RefCell<Option<DragEndCallback>>,

    /// Host-level `pointerdown` listener that clears a stale page selection
    /// before it can turn a row drag into a browser selection drag.
    host_pointerdown: RefCell<Option<PointerDownCallback>>,

    source_dragend: RefCell<Option<(web_sys::EventTarget, DragEndCallback)>>,

    /// IntersectionObserver-based fallback for the drag image, kept alive for
    /// the duration of the drag.
    drag_target: RefCell<Option<DragTargetState>>,

    pub settings_open_changed: PubSub<(bool, bool)>,
    pub on_is_workspace_changed: RefCell<Option<Callback<bool>>>,
    pub settings_before_open_changed: PubSub<bool>,

    /// Fires with the workspace drawer's new open state.
    pub workspace_drawer_open_changed: PubSub<bool>,
    pub column_settings_open_changed: PubSub<(bool, Option<String>)>,
    pub theme_config_updated: PubSub<(PtrEqRc<Vec<String>>, Option<usize>)>,

    /// Fires when the restored palette changes.
    pub palette_changed: PubSub<()>,

    /// Fires when the chosen workspace theme changes, never for a preview.
    pub workspace_theme_changed: PubSub<()>,
    pub on_eject: PubSub<()>,
    pub statusbar_pointer_event: PubSub<PointerEvent>,

    /// The app's command schema function, as set by `setCommandSchema()`.
    command_schema: RefCell<Option<js_sys::Function>>,

    /// The surfaces the app's command schema is evaluated for.
    command_scopes: RefCell<Vec<CommandLocation>>,

    /// The `invalidate()` calls of the current task, run as one.
    invalidation: RefCell<Option<Invalidation>>,

    /// Fired with `(key, context)` when the user picks an app command.
    pub command_invoked: PubSub<(String, JsValue)>,
}

/// The coalesced `invalidate()` calls of one task.
#[derive(Debug, Default)]
pub struct Invalidation {
    pub all: bool,
    pub panels: Vec<String>,
    pub completions: Vec<Completion>,
}

/// State object responsible for the non-persistable/gui element state,
/// including Themes, panel open state and realtive size, title, etc.
#[derive(Clone)]
pub struct Presentation(Rc<PresentationHandle>);

impl PartialEq for Presentation {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Deref for Presentation {
    type Target = PresentationHandle;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl ImplicitClone for Presentation {}

impl Presentation {
    pub fn new(elem: &HtmlElement) -> Self {
        let theme = Self(Rc::new(PresentationHandle {
            viewer_elem: elem.clone(),
            store: Default::default(),
            dragdrop: Default::default(),
            #[cfg(feature = "llm-agent")]
            agent: Default::default(),
            themes: Default::default(),
            theme_init: Default::default(),
            workspace_theme: RefCell::new(match elem.get_attribute("theme") {
                Some(theme) => WorkspaceTheme::Authored(theme),
                None => WorkspaceTheme::Default,
            }),
            workspace_theme_preview: Default::default(),
            palette: Default::default(),
            is_workspace: Default::default(),
            settings_open_changed: Default::default(),
            settings_before_open_changed: Default::default(),
            workspace_drawer_open_changed: Default::default(),
            column_settings_open_changed: Default::default(),
            on_is_workspace_changed: Default::default(),
            is_settings_open: Default::default(),
            open_column_settings: Default::default(),
            collapsed_control_groups: Default::default(),
            theme_config_updated: PubSub::default(),
            palette_changed: PubSub::default(),
            workspace_theme_changed: PubSub::default(),
            on_eject: PubSub::default(),
            statusbar_pointer_event: PubSub::default(),
            drag_state: Default::default(),
            drop_received: Default::default(),
            on_dragstart: Default::default(),
            on_dragend: Default::default(),
            host_dragend: Default::default(),
            host_pointerdown: Default::default(),
            source_dragend: Default::default(),
            drag_target: Default::default(),
            command_schema: Default::default(),
            command_scopes: Default::default(),
            invalidation: Default::default(),
            command_invoked: Default::default(),
        }));

        theme.register_host_pointerdown();
        ApiFuture::spawn(theme.clone().init());
        theme
    }

    pub fn viewer_elem(&self) -> &HtmlElement {
        &self.viewer_elem
    }

    /// The snapshot of the element's presentation state which components read.
    pub fn store(&self) -> &perspective_ui::Store<PresentationProps> {
        &self.0.store
    }

    /// The snapshot of the drag in progress which components read.
    pub fn dragdrop(&self) -> &perspective_ui::Store<DragDropProps> {
        &self.0.dragdrop
    }

    /// The app's command schema function, when `location` is in its scopes.
    pub fn command_schema_for(&self, location: CommandLocation) -> Option<js_sys::Function> {
        if self.0.command_scopes.borrow().contains(&location) {
            self.0.command_schema.borrow().clone()
        } else {
            None
        }
    }

    /// Whether the app's command schema is evaluated for `location`.
    pub fn is_command_scope(&self, location: CommandLocation) -> bool {
        self.command_schema_for(location).is_some()
    }

    /// Replace the app's command schema function and scopes, or remove them
    /// with `None`, returning whether either changed.
    pub fn set_command_schema(
        &self,
        schema: Option<js_sys::Function>,
        scopes: Vec<CommandLocation>,
    ) -> bool {
        let same_schema = match (&*self.0.command_schema.borrow(), &schema) {
            (None, None) => true,
            (Some(a), Some(b)) => AsRef::<JsValue>::as_ref(a) == AsRef::<JsValue>::as_ref(b),
            _ => false,
        };

        let changed = !same_schema || *self.0.command_scopes.borrow() != scopes;
        *self.0.command_schema.borrow_mut() = schema;
        *self.0.command_scopes.borrow_mut() = scopes;
        changed
    }

    /// Add an `invalidate()` call to the current task's batch, returning
    /// `true` when it opened the batch.
    pub fn queue_invalidation(&self, panel: Option<String>, completion: Completion) -> bool {
        let mut pending = self.0.invalidation.borrow_mut();
        let first = pending.is_none();
        let batch = pending.get_or_insert_with(Default::default);
        match panel {
            Some(panel) => batch.panels.push(panel),
            None => batch.all = true,
        }

        batch.completions.push(completion);
        first
    }

    /// Take the current task's `invalidate()` batch.
    pub fn take_invalidations(&self) -> Option<Invalidation> {
        self.0.invalidation.borrow_mut().take()
    }

    pub fn is_visible(&self) -> bool {
        self.viewer_elem
            .offset_parent()
            .map(|x| !x.is_null())
            .unwrap_or(false)
    }

    pub fn is_active(&self, elem: &Option<Element>) -> bool {
        elem.is_some() && &self.viewer_elem.shadow_root().unwrap().active_element() == elem
    }

    pub fn reset_attached(&self) {
        *self.0.is_workspace.borrow_mut() = None;
        if let Some(cb) = self.on_is_workspace_changed.borrow().as_ref() {
            cb.emit(self.get_is_workspace());
        }
    }

    pub fn get_is_workspace(&self) -> bool {
        if self.is_workspace.borrow().is_none() {
            if !self.viewer_elem.is_connected() {
                return false;
            }

            let is_workspace = self
                .viewer_elem
                .parent_element()
                .map(|x| x.tag_name() == "PERSPECTIVE-WORKSPACE")
                .unwrap_or_default();

            *self.is_workspace.borrow_mut() = Some(is_workspace);
        }

        self.is_workspace.borrow().unwrap()
    }

    pub fn set_settings_attribute(&self, opt: bool) {
        let _ = self
            .viewer_elem
            .toggle_attribute_with_force("settings", opt);

        crate::utils::stamp_plugin_host_state_all(&self.viewer_elem);
    }

    pub fn is_settings_open(&self) -> bool {
        *self.is_settings_open.borrow()
    }

    pub fn set_settings_before_open(&self, open: bool) {
        if *self.is_settings_open.borrow() != open {
            *self.is_settings_open.borrow_mut() = open;
            self.set_settings_attribute(open);
            self.settings_before_open_changed.emit(open);
        }
    }

    /// See [`PresentationHandle::settings_open_changed`] for `announce`.
    pub fn set_settings_open(&self, open: bool, announce: bool) {
        self.settings_open_changed.emit((open, announce));
    }

    /// Sets the currently opened column settings. Emits an internal event on
    /// change. Passing None is a shorthand for setting all fields to
    /// None.
    /// The workspace palette as last restored (canonical values).
    pub fn palette(&self) -> BTreeMap<String, String> {
        self.0.palette.borrow().clone()
    }

    /// Replace the host palette: every previously-applied `--psp-user--*`
    /// inline property is removed, then `palette` is applied.
    pub fn set_palette(&self, palette: BTreeMap<String, String>) -> ApiResult<()> {
        if *self.0.palette.borrow() == palette {
            return Ok(());
        }

        let style = self.0.viewer_elem.style();
        for name in self.0.palette.borrow().keys() {
            style.remove_property(name)?;
        }

        for (name, value) in &palette {
            style.set_property(name, value)?;
        }

        *self.0.palette.borrow_mut() = palette;
        self.palette_changed.emit(());
        Ok(())
    }

    /// Pin `literal` into the restored palette, named by the same rules
    /// as the derived set and applied to the host.
    pub fn pin_style(&self, kind: CssKind, literal: &str) -> ApiResult<()> {
        let Ok(value) = kind.canonicalize(literal) else {
            return Ok(());
        };

        let current = self.palette();
        let host = self.host_named_values(kind);
        let set = assign_palette_names(&current, &host, &[(kind, value)], &|name| {
            self.resolve_css_var(name).is_some()
        });

        let style = self.0.viewer_elem.style();
        for (name, value) in &set {
            if !current.contains_key(name) {
                style.set_property(name, value)?;
            }
        }

        let changed = current != set;
        *self.0.palette.borrow_mut() = set;
        if changed {
            self.palette_changed.emit(());
        }

        Ok(())
    }

    /// The host's computed value for custom property `name` (inline
    /// palette, then theme/page stylesheets), or `None` if undefined.
    pub fn resolve_css_var(&self, name: &str) -> Option<String> {
        read_custom_property(&self.0.viewer_elem, name)
    }

    /// Theme/page-authored named values of `kind` on the host, canonical,
    /// discovered by the contiguous-numbering walk `--psp-user--<kind>-1`,
    /// `-2`, … up to the first undefined name.
    pub fn host_named_values(&self, kind: CssKind) -> Vec<NamedValue> {
        let mut out = vec![];
        for n in 1.. {
            let name = format!("{}{n}", kind.var_prefix());
            let Some(raw) = self.resolve_css_var(&name) else {
                break;
            };

            if let Ok(value) = kind.canonicalize(&raw) {
                out.push(NamedValue { name, value });
            }
        }

        out
    }

    pub fn set_open_column_settings(&self, settings: Option<OpenColumnSettings>) {
        let settings = settings.unwrap_or_default();
        if *(self.open_column_settings.borrow()) != settings {
            settings.clone_into(&mut *self.open_column_settings.borrow_mut());
            self.column_settings_open_changed
                .emit((true, settings.name()));
        }
    }

    /// Gets a clone of the current OpenColumnSettings.
    pub fn get_open_column_settings(&self) -> OpenColumnSettings {
        self.open_column_settings.borrow().deref().clone()
    }

    pub fn is_control_group_collapsed(&self, key: &str) -> bool {
        self.collapsed_control_groups.borrow().contains(key)
    }

    pub fn set_control_group_collapsed(&self, key: &str, collapsed: bool) {
        if collapsed {
            self.collapsed_control_groups
                .borrow_mut()
                .insert(key.to_owned());
        } else {
            self.collapsed_control_groups.borrow_mut().remove(key);
        }
    }

    async fn init(self) -> ApiResult<()> {
        let available = self.get_available_themes().await?;
        let unknown = matches!(
            &*self.0.workspace_theme.borrow(),
            WorkspaceTheme::Authored(name) if !available.contains(name)
        );

        if unknown {
            *self.0.workspace_theme.borrow_mut() = WorkspaceTheme::Default;
        }

        self.stamp_workspace_theme()
    }

    /// Get the available theme names from the browser environment by parsing
    /// readable stylesheets once, memoized until the state is flushed by
    /// `reset()`.
    pub async fn get_available_themes(&self) -> ApiResult<PtrEqRc<Vec<String>>> {
        let _guard = self.0.theme_init.lock().await;
        if self.0.themes.borrow().is_none() {
            await_dom_loaded().await?;
            let names = sheets::get_theme_names(&self.0.viewer_elem);
            let mut slot = self.0.themes.borrow_mut();
            if slot.as_ref().is_none_or(|x| **x != names) {
                *slot = Some(names.into());
            }
        }

        Ok(self.0.themes.borrow().clone().unwrap())
    }

    /// Reset the state.  `styleSheets` will be re-parsed next time
    /// `get_themes()` is called if the `themes` argument is `None`, and an
    /// explicit `themes` list is held until the next reset.
    ///
    /// # Returns
    /// A `bool` indicating whether the internal state changed.
    pub async fn reset_available_themes(&self, themes: Option<Vec<String>>) -> bool {
        fn as_set(x: Option<&[String]>) -> HashSet<&'_ String> {
            x.map(|x| x.iter().collect::<HashSet<_>>())
                .unwrap_or_default()
        }

        let _guard = self.0.theme_init.lock().await;
        let current = self.0.themes.borrow();
        let changed = as_set(current.as_ref().map(|x| x.as_slice())) != as_set(themes.as_deref());
        drop(current);
        *self.0.themes.borrow_mut() = themes.map(PtrEqRc::new);
        changed
    }

    /// The workspace theme as explicitly set, which `saveWorkspace()` records.
    pub fn workspace_theme(&self) -> Option<String> {
        match &*self.0.workspace_theme.borrow() {
            WorkspaceTheme::Default => None,
            WorkspaceTheme::Authored(theme) | WorkspaceTheme::Chosen(theme) => Some(theme.clone()),
        }
    }

    /// The workspace theme in effect, which is `None` only until the registry
    /// first parses with no theme set.
    pub fn workspace_theme_name_sync(&self) -> Option<String> {
        self.workspace_theme()
            .or_else(|| self.0.themes.borrow().as_ref()?.first().cloned())
    }

    /// The theme the host shows, which a panel with no theme of its own also
    /// shows: the preview, else the workspace theme in effect.
    pub fn shown_workspace_theme(&self) -> Option<String> {
        self.0
            .workspace_theme_preview
            .borrow()
            .clone()
            .or_else(|| self.workspace_theme_name_sync())
    }

    /// The first registered theme, or `None` if no themes exist.
    pub async fn get_default_theme_name(&self) -> Option<String> {
        self.get_available_themes().await.ok()?.first().cloned()
    }

    /// Write the host's `theme` attribute from [`Self::shown_workspace_theme`].
    fn stamp_workspace_theme(&self) -> ApiResult<()> {
        stamp_page_color_scheme(&self.0.viewer_elem);
        match self.shown_workspace_theme() {
            Some(theme) if self.0.viewer_elem.get_attribute("theme").as_ref() != Some(&theme) => {
                Ok(self.0.viewer_elem.set_attribute("theme", &theme)?)
            },
            Some(_) => Ok(()),
            None => Ok(self.0.viewer_elem.remove_attribute("theme")?),
        }
    }

    /// Set the workspace theme, or `None` for the first registered theme,
    /// stamping the host synchronously.
    ///
    /// # Returns
    /// Whether the workspace theme changed.
    pub fn set_workspace_theme(&self, theme: Option<String>) -> ApiResult<bool> {
        let changed = self.workspace_theme() != theme;
        *self.0.workspace_theme.borrow_mut() = match theme {
            Some(theme) => WorkspaceTheme::Chosen(theme),
            None => WorkspaceTheme::Default,
        };

        self.0.workspace_theme_preview.borrow_mut().take();
        self.stamp_workspace_theme()?;
        if changed {
            self.workspace_theme_changed.emit(());
        }

        Ok(changed)
    }

    /// Show `theme` on the host without choosing it, or `None` to show the
    /// workspace theme again.
    pub fn preview_workspace_theme(&self, theme: Option<String>) -> ApiResult<()> {
        *self.0.workspace_theme_preview.borrow_mut() = theme;
        self.stamp_workspace_theme()
    }

    /// Forget the cached answer to whether a `<perspective-workspace>` hosts
    /// this element.
    pub fn forget_is_workspace(&self) {
        *self.0.is_workspace.borrow_mut() = None;
    }

    /// Adopt `themes` as the available set, keeping the workspace theme unless
    /// it has left the set.
    ///
    /// @param themes the new set, or `None` to re-parse the document.
    ///
    /// # Returns
    /// The workspace theme in effect after the change.
    pub async fn reset_themes(&self, themes: Option<Vec<String>>) -> ApiResult<Option<String>> {
        self.reset_available_themes(themes).await;
        let available = self.get_available_themes().await?;
        let unknown = matches!(
            &*self.0.workspace_theme.borrow(),
            WorkspaceTheme::Authored(name) | WorkspaceTheme::Chosen(name)
                if !available.contains(name)
        );

        if unknown {
            *self.0.workspace_theme.borrow_mut() = WorkspaceTheme::Default;
        }

        self.stamp_workspace_theme()?;
        if unknown {
            self.workspace_theme_changed.emit(());
        }

        Ok(self.workspace_theme_name_sync())
    }

    /// Publish the `theme_config_updated` snapshot — the available themes
    /// and the workspace theme's position in them.
    pub async fn publish_theme_config(&self) -> ApiResult<()> {
        let themes = self.get_available_themes().await?;
        self.stamp_workspace_theme()?;
        let index = self
            .workspace_theme_name_sync()
            .and_then(|active| themes.iter().position(|x| *x == active));

        self.theme_config_updated.emit((themes, index));
        Ok(())
    }

    /// Snapshot the drag state as a [`DragDropProps`] value for threading
    /// through the component tree without PubSub subscriptions.
    pub fn drag_drop_props(&self) -> DragDropProps {
        DragDropProps {
            column: self.get_drag_column(),
        }
    }

    /// Get the column name currently being drag/dropped.
    pub fn get_drag_column(&self) -> Option<String> {
        match *self.drag_state.borrow() {
            DragState::DragInProgress(DragFrom { ref column, .. })
            | DragState::DragOverInProgress(DragFrom { ref column, .. }, _) => Some(column.clone()),
            _ => None,
        }
    }

    pub fn get_drag_target(&self) -> Option<DragTarget> {
        match *self.drag_state.borrow() {
            DragState::DragInProgress(DragFrom {
                effect: DragEffect::Move(target),
                ..
            })
            | DragState::DragOverInProgress(
                DragFrom {
                    effect: DragEffect::Move(target),
                    ..
                },
                _,
            ) => Some(target),
            _ => None,
        }
    }

    /// Whether the drag in progress copies its column out of `origin`.
    pub fn is_drag_copy_from(&self, origin: DragTarget) -> bool {
        match *self.drag_state.borrow() {
            DragState::DragInProgress(DragFrom { effect, .. })
            | DragState::DragOverInProgress(DragFrom { effect, .. }, _) => {
                effect == DragEffect::Copy(Some(origin))
            },
            _ => false,
        }
    }

    /// Make the drag in progress a copy while Shift is held and a move while
    /// it is not.
    fn sync_drag_effect(&self, event: &DragEvent) {
        let mut state = self.drag_state.borrow_mut();
        let from = match &mut *state {
            DragState::DragInProgress(from) | DragState::DragOverInProgress(from, _) => from,
            DragState::NoDrag => return,
        };

        let origin = match from.effect {
            DragEffect::Copy(origin) => origin,
            DragEffect::Move(origin) => Some(origin),
        };

        if let Some(origin) = origin {
            from.effect = DragEffect::from_drag(event, origin);
        }
    }

    /// Accept a `dragover`, with the copy cursor when the drag in progress
    /// copies its column.
    pub fn notify_drag_over(&self, event: &DragEvent) {
        event.prevent_default();
        self.sync_drag_effect(event);
        let is_copy = matches!(
            *self.drag_state.borrow(),
            DragState::DragInProgress(DragFrom {
                effect: DragEffect::Copy(Some(_)),
                ..
            }) | DragState::DragOverInProgress(
                DragFrom {
                    effect: DragEffect::Copy(Some(_)),
                    ..
                },
                _
            )
        );

        if is_copy && let Some(dt) = event.data_transfer() {
            dt.set_drop_effect("copy");
        }
    }

    /// Claim a `dragstart` for the column drag machinery, returning `false`
    /// (cancelling the native drag) when it did not originate on a
    /// `draggable="true"` row or installation failed.
    pub fn set_drag_image(&self, event: &DragEvent) -> bool {
        match self.try_set_drag_image(event) {
            Ok(true) => true,
            Ok(false) => {
                event.prevent_default();
                if let Err(e) = clear_document_selection() {
                    web_sys::console::warn_1(&e.into());
                }

                false
            },
            Err(e) => {
                event.prevent_default();
                web_sys::console::warn_1(&e.into());
                false
            },
        }
    }

    fn try_set_drag_image(&self, event: &DragEvent) -> ApiResult<bool> {
        event.stop_propagation();
        let Some(original) = closest_draggable(event) else {
            return Ok(false);
        };

        let is_row_drag = event
            .target()
            .and_then(|target| target.dyn_into::<Node>().ok())
            .map(|target| original.is_same_node(Some(&target)))
            .unwrap_or(false);

        if !is_row_drag {
            return Ok(false);
        }

        self.register_source_dragend(event)?;
        if let Some(dt) = event.data_transfer() {
            dt.set_drop_effect("move");
            let _ = dt.set_data(COLUMN_DRAG_TYPE, "column");
        }

        let elem: HtmlElement = original
            .children()
            .get_with_index(0)
            .into_apierror()?
            .clone_node_with_deep(true)?
            .unchecked_into();

        elem.class_list().toggle("snap-drag-image")?;
        original.append_child(&elem)?;
        event.data_transfer().into_apierror()?.set_drag_image(
            &elem,
            event.offset_x() as i32,
            event.offset_y() as i32,
        );

        *self.drag_target.borrow_mut() = Some(DragTargetState::new(
            self.viewer_elem.clone(),
            original.clone(),
        ));

        // Drag image does not register correctly unless we wait.
        ApiFuture::spawn(async move {
            request_animation_frame().await;
            original.remove_child(&elem)?;
            Ok(())
        });

        Ok(true)
    }

    /// Is the drag/drop state currently in `action`?
    pub fn is_dragover(&self, drag_target: DragTarget) -> Option<(usize, String)> {
        match *self.drag_state.borrow() {
            DragState::DragOverInProgress(
                DragFrom { ref column, .. },
                DragOver { target, index },
            ) if target == drag_target => Some((index, column.clone())),
            _ => None,
        }
    }

    pub fn notify_drop(&self, event: &DragEvent) {
        event.prevent_default();
        event.stop_propagation();
        self.sync_drag_effect(event);
        let action = match &*self.drag_state.borrow() {
            DragState::DragOverInProgress(
                DragFrom { column, effect },
                DragOver { target, index },
            ) => Some((column.to_string(), *target, *effect, *index)),
            _ => None,
        };

        self.reset_drag_state();
        if let Some(action) = action {
            self.drop_received.emit(action);
        }

        self.emit_drag_end();
    }

    /// Start the drag/drop action with the name of the column being dragged.
    pub fn notify_drag_start(&self, column: String, effect: DragEffect) {
        *self.drag_state.borrow_mut() = DragState::DragInProgress(DragFrom { column, effect });
        self.register_host_dragend();
        let emit = self.on_dragstart.borrow().clone();
        ApiFuture::spawn(async move {
            request_animation_frame().await;
            if let Some(cb) = emit {
                cb.emit(effect);
            }

            Ok(())
        });
    }

    /// End the drag/drop action by resetting the state to default.
    pub fn notify_drag_end(&self) {
        if self.drag_state.borrow().is_drag_in_progress() {
            self.end_drag();
        }
    }

    fn end_drag(&self) {
        self.reset_drag_state();
        self.emit_drag_end();
    }

    fn reset_drag_state(&self) {
        self.drag_target.borrow_mut().take();
        *self.drag_state.borrow_mut() = DragState::NoDrag;
    }

    /// Notify the root one microtask late, so a drop's config edit (itself
    /// notified through a microtask) lands in the same render batch.
    fn emit_drag_end(&self) {
        let emit = self.on_dragend.borrow().clone();
        ApiFuture::spawn(async move {
            if let Some(cb) = emit {
                cb.emit(());
            }

            Ok(())
        });
    }

    /// Register a `dragend` listener on the host `<perspective-viewer>`
    /// element so that drag-end cleanup fires even when Yew re-renders
    /// remove the original dragged element from the shadow DOM.  The host
    /// element is outside the virtual DOM and therefore stable.
    fn register_source_dragend(&self, event: &DragEvent) -> ApiResult<()> {
        let target = event.target().into_apierror()?;
        if let Some((prev_target, prev)) = self.source_dragend.borrow_mut().take() {
            let _ = prev_target
                .remove_event_listener_with_callback("dragend", prev.as_ref().unchecked_ref());
        }

        let this = self.clone();
        let closure = Closure::wrap(Box::new(move |_event: DragEvent| {
            this.notify_drag_end();
        }) as Box<dyn FnMut(DragEvent)>);

        target.add_event_listener_with_callback("dragend", closure.as_ref().unchecked_ref())?;
        *self.source_dragend.borrow_mut() = Some((target, closure));
        Ok(())
    }

    fn register_host_pointerdown(&self) {
        let closure = Closure::wrap(Box::new(move |event: PointerEvent| {
            if closest_draggable(&event).is_some()
                && let Err(e) = clear_document_selection()
            {
                web_sys::console::warn_1(&e.into());
            }
        }) as Box<dyn FnMut(PointerEvent)>);

        self.viewer_elem
            .add_event_listener_with_callback("pointerdown", closure.as_ref().unchecked_ref())
            .unwrap();

        *self.host_pointerdown.borrow_mut() = Some(closure);
    }

    fn register_host_dragend(&self) {
        if let Some(prev) = self.host_dragend.borrow_mut().take() {
            let _ = self
                .viewer_elem
                .remove_event_listener_with_callback("dragend", prev.as_ref().unchecked_ref());
        }

        let this = self.clone();
        let closure = Closure::wrap(Box::new(move |_event: DragEvent| {
            this.notify_drag_end();
        }) as Box<dyn FnMut(DragEvent)>);

        self.viewer_elem
            .add_event_listener_with_callback("dragend", closure.as_ref().unchecked_ref())
            .unwrap();

        *self.host_dragend.borrow_mut() = Some(closure);
    }

    /// Leave the `action` zone.
    pub fn notify_drag_leave(&self, drag_target: DragTarget) {
        let reset = match *self.drag_state.borrow() {
            DragState::DragOverInProgress(
                DragFrom { ref column, effect },
                DragOver { target, .. },
            ) if target == drag_target => Some((column.clone(), effect)),
            _ => None,
        };

        if let Some((column, effect)) = reset {
            self.notify_drag_start(column, effect);
        }
    }

    /// Enter the `action` zone at `index`, which must be <= the number of
    /// children in the container.
    pub fn notify_drag_enter(&self, target: DragTarget, index: usize) -> bool {
        let mut drag_state = self.drag_state.borrow_mut();
        let should_render = match &*drag_state {
            DragState::DragOverInProgress(_, drag_to) => {
                drag_to.target != target || drag_to.index != index
            },
            _ => true,
        };

        *drag_state = match &*drag_state {
            DragState::DragOverInProgress(drag_from, _) | DragState::DragInProgress(drag_from) => {
                DragState::DragOverInProgress(drag_from.clone(), DragOver { target, index })
            },
            _ => DragState::NoDrag,
        };

        should_render
    }

    /// Snapshot the current presentation state as a [`PresentationProps`]
    /// value suitable for passing as a Yew prop.  Called by the root component
    /// whenever a presentation-related PubSub event fires.
    ///
    /// `available_themes` must be provided by the caller because theme
    /// detection is async and therefore not available synchronously here.
    pub fn to_props(&self, available_themes: PtrEqRc<Vec<String>>) -> PresentationProps {
        let own_theme = self
            .workspace_theme()
            .filter(|name| available_themes.contains(name));

        let is_workspace_theme_set = own_theme.is_some();
        let workspace_theme = own_theme.or_else(|| available_themes.first().cloned());
        PresentationProps {
            is_settings_open: self.is_settings_open(),
            available_themes,
            workspace_theme,
            is_workspace_theme_set,
            open_column_settings: self.get_open_column_settings(),
            is_workspace: self.get_is_workspace(),
        }
    }
}
