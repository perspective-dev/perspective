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

//! The form of a window column, whose column slots are drop targets.

mod draft;

use std::collections::HashSet;
use std::rc::Rc;

use perspective_client::config::{WindowSortDir, WindowSpec};
use perspective_ui::{Dispatch, Dyn, Scope, Store, View, after_commit, component, html, untracked};
use wasm_bindgen::JsCast;
use web_sys::{HtmlInputElement, InputEvent, MouseEvent};

use self::draft::{WindowDraft, frame_label, frame_name, op_spec};
use crate::components::columns::column_dropdown::{ColumnDropDownElement, InPlaceColumn};
use crate::components::columns::column_views::{
    ColumnDropDownPortal, ColumnRow, PivotColumn, drag_end, drag_start, icon_name,
};
use crate::components::columns::dragdrop_list::{DragDropList, DragListEvent};
use crate::components::columns::type_icon::TypeIconType;
use crate::presentation::Presentation;
use crate::session::{Session, SessionMetadataRc, SessionPropsStore};
use crate::ui::form::{Select, SelectEntry};
use crate::ui::reducer::reducer;
use crate::ui::widgets::IntlLabel;
use crate::utils::{AddListener, DragEffect, DragTarget};

#[derive(Clone, Debug)]
pub enum WindowEditorMsg {
    SetOp(String),
    ClearSource,
    ClearOrderBy,
    ToggleOrderDir,
    RemovePartition(usize),
    SetFrameType(String),

    /// Number-field messages carry the input's `value_as_number` (`NaN` for
    /// empty or unparseable text); the handlers clamp to each field's
    /// domain, resetting to the default `1` on invalid input.
    SetFrameRows(f64),
    SetFrameRange(f64),
    SetOffset(f64),
    SetAlpha(f64),

    /// A completed drop concerning this editor: a staged target to fill,
    /// and/or the staged origin slot (`DragEffect::Move` from a slot pill)
    /// to clear.
    Drop(String, DragTarget, Option<DragTarget>),
    New(DragTarget, InPlaceColumn),
    DragEnter(DragTarget, usize),
    DragLeave(DragTarget),

    /// The saved spec changed, or the owner discarded the draft.
    Reset(Option<WindowSpec>),
}

/// Routes each staged slot's [`DragDropList`] events into the editor's draft.
impl From<DragListEvent> for WindowEditorMsg {
    fn from(event: DragListEvent) -> Self {
        match event {
            DragListEvent::DragEnter(target, index) => Self::DragEnter(target, index),
            DragListEvent::DragLeave(target) => Self::DragLeave(target),
            DragListEvent::Close(DragTarget::WindowSource, _) => Self::ClearSource,
            DragListEvent::Close(DragTarget::WindowOrderBy, _) => Self::ClearOrderBy,
            DragListEvent::Close(_, index) => Self::RemovePartition(index),
            DragListEvent::Create(target, column) => Self::New(target, column),
        }
    }
}

/// The column a drag is over in each slot.
#[derive(Clone, Default, PartialEq)]
struct Drag {
    source: Option<(usize, String)>,
    order_by: Option<(usize, String)>,
    partition_by: Option<(usize, String)>,
}

#[derive(Clone, perspective_ui::Store)]
struct Model {
    draft: WindowDraft,
    error: Option<String>,
    drag: Drag,
}

/// What the editor's messages are handled with.
struct Update {
    on_change: Rc<dyn Fn(Option<WindowSpec>)>,
    presentation: Presentation,
    session: Dyn<Session>,
}

impl Update {
    fn metadata(&self) -> SessionMetadataRc {
        untracked(|| self.session.get())
            .store()
            .peek()
            .metadata
            .clone()
    }

    fn drag(&self) -> Drag {
        Drag {
            source: self.presentation.is_dragover(DragTarget::WindowSource),
            order_by: self.presentation.is_dragover(DragTarget::WindowOrderBy),
            partition_by: self.presentation.is_dragover(DragTarget::WindowPartitionBy),
        }
    }

    fn update(
        &self,
        model: &Model,
        msg: WindowEditorMsg,
        link: &Dispatch<WindowEditorMsg>,
    ) -> Model {
        let metadata = self.metadata();
        let mut draft = model.draft.clone();
        match msg {
            WindowEditorMsg::DragEnter(target, index) => {
                self.presentation.notify_drag_enter(target, index);
                return Model {
                    drag: self.drag(),
                    ..model.clone()
                };
            },
            WindowEditorMsg::DragLeave(target) => {
                self.presentation.notify_drag_leave(target);
                return Model {
                    drag: self.drag(),
                    ..model.clone()
                };
            },
            WindowEditorMsg::New(target, InPlaceColumn::Column(column)) => {
                link.send(WindowEditorMsg::Drop(column, target, None));
                return model.clone();
            },
            WindowEditorMsg::New(_, InPlaceColumn::Expression(_)) => return model.clone(),
            WindowEditorMsg::Drop(column, target, origin) => {
                match origin {
                    Some(DragTarget::WindowSource) => draft.source = String::default(),
                    Some(DragTarget::WindowOrderBy) => draft.order_by = String::default(),
                    Some(DragTarget::WindowPartitionBy) => {
                        draft.partition_by.retain(|x| x != &column)
                    },
                    _ => {},
                }

                let is_table_column = metadata
                    .get_table_columns()
                    .into_iter()
                    .flatten()
                    .any(|x| *x == column);

                match target {
                    _ if target.is_staged() && !is_table_column => {},
                    DragTarget::WindowSource => {
                        draft.source = column;
                        let available = metadata
                            .get_column_table_type(&draft.source)
                            .and_then(|ty| {
                                metadata.get_features().map(|x| x.get_window_aggregates(ty))
                            })
                            .unwrap_or_default();

                        if !available.iter().any(|x| x.name == draft.op)
                            && let Some(first) = available.first()
                        {
                            draft.op = first.name.clone();
                        }
                    },
                    DragTarget::WindowOrderBy => draft.order_by = column,
                    DragTarget::WindowPartitionBy
                        if !column.is_empty() && !draft.partition_by.contains(&column) =>
                    {
                        draft.partition_by.push(column);
                    },
                    _ => {},
                }
            },
            WindowEditorMsg::SetOp(op) => {
                draft.op = op;
                if let Some(declared) = op_spec(&metadata, &draft.source, &draft.op)
                    && !declared.frames.is_empty()
                    && !declared
                        .frames
                        .iter()
                        .any(|x| x == frame_name(&draft.frame_type))
                    && let Some(first) = declared.frames.first()
                {
                    draft.frame_type = frame_label(first).to_string();
                }
            },
            WindowEditorMsg::ClearSource => draft.source = String::default(),
            WindowEditorMsg::ClearOrderBy => draft.order_by = String::default(),
            WindowEditorMsg::ToggleOrderDir => draft.order_desc = !draft.order_desc,
            WindowEditorMsg::RemovePartition(index) => {
                if index < draft.partition_by.len() {
                    draft.partition_by.remove(index);
                }
            },
            WindowEditorMsg::SetFrameType(x) => draft.frame_type = x,
            WindowEditorMsg::SetFrameRows(x) => {
                draft.frame_rows = if x.is_finite() && x >= 0.0 {
                    x as u32
                } else {
                    1
                };
            },
            WindowEditorMsg::SetFrameRange(x) => {
                draft.frame_range = if x.is_finite() && x > 0.0 { x } else { 1.0 };
            },
            WindowEditorMsg::SetOffset(x) => {
                draft.offset = if x.is_finite() && x >= 0.0 {
                    x as u32
                } else {
                    1
                };
            },
            WindowEditorMsg::SetAlpha(x) => {
                draft.alpha = if x.is_finite() && x > 0.0 && x <= 1.0 {
                    x
                } else {
                    1.0
                };
            },
            WindowEditorMsg::Reset(initial) => {
                draft = initial
                    .as_ref()
                    .map(WindowDraft::from_spec)
                    .unwrap_or_else(WindowDraft::new_default);
            },
        }

        let error = match draft.validate(&metadata) {
            Ok(spec) => {
                (self.on_change)(Some(spec));
                None
            },
            Err(message) => {
                (self.on_change)(None);
                Some(message)
            },
        };

        Model {
            draft,
            error,
            drag: self.drag(),
        }
    }
}

/// The editor's model, and where its messages are sent.
#[derive(Clone)]
struct Editor {
    model: Store<Model>,
    link: Dispatch<WindowEditorMsg>,
    presentation: Presentation,
    session: Dyn<Session>,
}

impl Editor {
    fn metadata(&self) -> SessionMetadataRc {
        self.session.get().store().metadata()
    }

    /// The columns which are expressions or windows, which slots reject.
    fn non_table(&self) -> HashSet<String> {
        let metadata = self.metadata();
        metadata
            .get_expression_columns()
            .chain(metadata.get_window_columns())
            .cloned()
            .collect()
    }

    fn exclude(
        &self,
        used: impl Fn(&WindowDraft) -> Vec<String> + 'static,
    ) -> Dyn<HashSet<String>> {
        let editor = self.clone();
        Dyn::new(move || {
            used(&editor.model.draft())
                .into_iter()
                .chain(editor.non_table())
                .collect()
        })
    }

    fn invalid(&self, slot: fn(&Drag) -> &Option<(usize, String)>) -> Dyn<bool> {
        let editor = self.clone();
        Dyn::new(move || {
            slot(&editor.model.drag())
                .as_ref()
                .is_some_and(|(_, column)| editor.non_table().contains(column))
        })
    }

    fn column_icon(&self, column: String) -> Dyn<String> {
        let editor = self.clone();
        Dyn::new(move || {
            icon_name(
                editor
                    .metadata()
                    .get_column_table_type(&column)
                    .map_or(TypeIconType::Untyped, TypeIconType::Type),
            )
        })
    }

    fn declared(&self) -> Option<perspective_client::proto::WindowAggregateArgs> {
        let draft = self.model.draft();
        op_spec(&self.metadata(), &draft.source, &draft.op)
    }

    /// The window aggregates the server declares for the source column.
    fn ops(&self) -> Vec<String> {
        let draft = self.model.draft();
        let metadata = self.metadata();
        metadata
            .get_column_table_type(&draft.source)
            .and_then(|ty| metadata.get_features().map(|x| x.get_window_aggregates(ty)))
            .unwrap_or_default()
            .into_iter()
            .map(|x| x.name)
            .collect()
    }
}

fn entries(values: Vec<String>) -> Rc<Vec<SelectEntry>> {
    Rc::new(values.into_iter().map(SelectEntry::Option).collect())
}

/// The source slot's pill, which holds the only window `op` control.
fn source_pill(editor: &Editor, column: String) -> View {
    let ops = editor.clone();
    let selected = editor.model.clone();
    let set = editor.clone();
    let on_select: Rc<dyn Fn(usize)> = Rc::new(move |index| {
        if let Some(op) = untracked(|| set.ops().get(index).cloned()) {
            set.link.send(WindowEditorMsg::SetOp(op));
        }
    });

    let aggregate: Rc<dyn Fn() -> View> = Rc::new(move || {
        let ops = ops.clone();
        let selected = selected.clone();
        html! {
            <div class="aggregate-selector-wrapper">
                <Select
                    wrapper_class="aggregate-selector"
                    entries={move || entries(ops.ops())}
                    selected={move || selected.draft().op}
                    on_select={on_select.clone()}
                />
            </div>
        }
    });

    slot_pill(
        editor,
        column,
        DragTarget::WindowSource,
        Some(aggregate),
        None,
    )
}

/// The order slot's pill, whose sort direction toggle edits the draft only.
fn order_pill(editor: &Editor, column: String) -> View {
    let toggle = editor.clone();
    let trailing: Rc<dyn Fn() -> View> = Rc::new(move || {
        let shown = toggle.model.clone();
        let toggle = toggle.clone();
        html! {
            <span
                onmousedown={
                    move |event: MouseEvent| {
                        if event.button() == 0 {
                            toggle.link.send(WindowEditorMsg::ToggleOrderDir);
                        }
                    }
                }
                class={format!(
                    "sort-icon {}",
                    if shown.draft().order_desc {
                        WindowSortDir::Desc
                    } else {
                        WindowSortDir::Asc
                    }
                )}
            />
        }
    });

    slot_pill(
        editor,
        column,
        DragTarget::WindowOrderBy,
        None,
        Some(trailing),
    )
}

/// A filled slot: a drag origin whose move clears the slot.
fn slot_pill(
    editor: &Editor,
    column: String,
    action: DragTarget,
    aggregate: Option<Rc<dyn Fn() -> View>>,
    trailing: Option<Rc<dyn Fn() -> View>>,
) -> View {
    let start: Rc<dyn Fn(web_sys::DragEvent)> =
        Rc::new(drag_start(&editor.presentation, column.clone(), action));

    let end: Rc<dyn Fn(web_sys::DragEvent)> = Rc::new(drag_end(&editor.presentation));
    let icon = editor.column_icon(column.clone());
    html! {
        <div class="column-selector-column">
            <ColumnRow
                name={column}
                col_type={icon}
                aggregate?={aggregate.clone()}
                trailing?={trailing.clone()}
                wrapper_class={|| "column-selector-column-title".to_owned()}
                on_drag_start={start.clone()}
                on_drag_end={end.clone()}
            />
        </div>
    }
}

fn filled(value: String) -> Vec<String> {
    if value.is_empty() {
        vec![]
    } else {
        vec![value]
    }
}

/// A number input, whose handler receives `NaN` for empty or garbage text,
/// and which shows the value held once the handler has run.
fn number_input(
    value: Dyn<String>,
    step: Option<&'static str>,
    max: Option<&'static str>,
    apply: impl Fn(f64) + 'static,
) -> View {
    let apply = Rc::new(apply);
    let held = value.clone();
    html! {
        <input
            type="number"
            step={step}
            min={"0"}
            max={max}
            prop:value={value.get()}
            oninput={
                move |event: InputEvent| {
                    let input = event
                        .target()
                        .and_then(|t| t.dyn_into::<HtmlInputElement>().ok());

                    apply(
                        input
                            .as_ref()
                            .map(|x| x.value_as_number())
                            .unwrap_or(f64::NAN),
                    );

                    if let Some(input) = input {
                        let held = untracked(|| held.get());
                        if input.value() != held {
                            input.set_value(&held);
                        }
                    }
                }
            }
            class={"parameter"}
        />
    }
}

#[component]
pub fn WindowEditor(
    initial: Dyn<Option<WindowSpec>>,

    on_change: Rc<dyn Fn(Option<WindowSpec>)>,
    reset_count: Dyn<u8>,
    presentation: Presentation,
    session: Dyn<Session>,
) -> View {
    let scope = Scope::current();

    let update = Update {
        on_change,
        presentation: presentation.clone(),
        session: session.clone(),
    };

    let start = Model {
        draft: WindowDraft::new_default(),
        error: None,
        drag: Drag::default(),
    };

    let (model, link) = reducer(&scope, start, move |model: &Model, msg, link| {
        update.update(model, msg, link)
    });

    link.send(WindowEditorMsg::Reset(untracked(|| initial.get())));
    let editor = Editor {
        model,
        link: link.clone(),
        presentation: presentation.clone(),
        session: session.clone(),
    };

    let sub = presentation.drop_received.add_listener({
        let link = link.clone();
        move |(column, target, effect, _index): (String, DragTarget, DragEffect, usize)| {
            let staged_origin = match effect {
                DragEffect::Move(origin) if origin.is_staged() => Some(origin),
                _ => None,
            };

            if target.is_staged() || staged_origin.is_some() {
                link.send(WindowEditorMsg::Drop(column, target, staged_origin));
            }
        }
    });

    scope.on_cleanup(move || drop(sub));
    scope.effect({
        let link = link.clone();
        let seen = std::cell::RefCell::new(None);
        move || {
            let next = (initial.get(), reset_count.get());
            if seen.borrow().as_ref() != Some(&next) {
                let is_built = seen.replace(Some(next.clone())).is_some();
                if is_built {
                    let link = link.clone();
                    after_commit(move || link.send(WindowEditorMsg::Reset(next.0)));
                }
            }
        }
    });

    let column_dropdown = ColumnDropDownElement::new(untracked(|| session.get()));
    let on_event: Rc<dyn Fn(DragListEvent)> = Rc::new(move |event| link.send(event.into()));

    let metadata = Dyn::new({
        let editor = editor.clone();
        move || editor.metadata()
    });

    let source_row: Rc<dyn Fn(usize, String) -> View> = Rc::new({
        let editor = editor.clone();
        move |_, column| source_pill(&editor, column)
    });

    let order_row: Rc<dyn Fn(usize, String) -> View> = Rc::new({
        let editor = editor.clone();
        move |_, column| order_pill(&editor, column)
    });

    let partition_row: Rc<dyn Fn(usize, String) -> View> = Rc::new({
        let presentation = presentation.clone();
        move |_, column: String| {
            html! {
                <PivotColumn
                    column={column}
                    action={DragTarget::WindowPartitionBy}
                    presentation={presentation.clone()}
                    metadata={metadata.clone()}
                />
            }
        }
    });

    let source_items = editor.model.clone();
    let order_items = editor.model.clone();
    let partition_items = editor.model.clone();
    let source_drag = editor.model.clone();
    let order_drag = editor.model.clone();
    let partition_drag = editor.model.clone();
    let source_exclude = editor.exclude(|x| vec![x.source.clone()]);
    let order_exclude = editor.exclude(|x| vec![x.order_by.clone()]);
    let partition_exclude = editor.exclude(|x| x.partition_by.clone());
    let source_invalid = editor.invalid(|x| &x.source);
    let order_invalid = editor.invalid(|x| &x.order_by);
    let partition_invalid = editor.invalid(|x| &x.partition_by);

    html! {
        <div id="window-editor-slots">
            <DragDropList
                name="window-source"
                target={DragTarget::WindowSource}
                presentation={presentation.clone()}
                column_dropdown={column_dropdown.clone()}
                exclude={source_exclude}
                items={move || filled(source_items.draft().source)}
                row={source_row.clone()}
                on_event={on_event.clone()}
                is_dragover={move || source_drag.drag().source}
                is_invalid={source_invalid}
                single_slot={true}
            />
            <DragDropList
                name="window-order-by"
                target={DragTarget::WindowOrderBy}
                presentation={presentation.clone()}
                column_dropdown={column_dropdown.clone()}
                exclude={order_exclude}
                items={move || filled(order_items.draft().order_by)}
                row={order_row.clone()}
                on_event={on_event.clone()}
                is_dragover={move || order_drag.drag().order_by}
                is_invalid={order_invalid}
                single_slot={true}
            />
            <DragDropList
                name="window-partition-by"
                target={DragTarget::WindowPartitionBy}
                presentation={presentation}
                column_dropdown={column_dropdown.clone()}
                exclude={partition_exclude}
                items={move || partition_items.draft().partition_by}
                row={partition_row.clone()}
                on_event={on_event.clone()}
                is_dragover={move || partition_drag.drag().partition_by}
                is_invalid={partition_invalid}
            />
        </div>
        {..parameters(&editor)}
        <ColumnDropDownPortal element={column_dropdown} />
    }
}

/// The frame, offset and alpha controls the op declares.
fn parameters(editor: &Editor) -> View {
    let show_frame = {
        let editor = editor.clone();
        move || editor.declared().is_some_and(|x| !x.frames.is_empty())
    };

    let show_offset = {
        let editor = editor.clone();
        move || editor.declared().is_some_and(|x| x.offset)
    };

    let show_alpha = {
        let editor = editor.clone();
        move || editor.declared().is_some_and(|x| x.alpha)
    };

    let error = editor.model.clone();
    let shown_error = editor.model.clone();
    let editor = editor.clone();
    html! {
        <div id="window-editor-container">
            if show_frame() {
                {..frame_controls(&editor)}
            }
            if show_offset() {
                <div class="column-style-label">
                    <IntlLabel name={"window-offset".to_owned()} class="indent" />
                </div>
                <div class="row">
                    {..{
                        let shown = editor.model.clone();
                        let set = editor.clone();
                        number_input(
                            Dyn::new(move || shown.draft().offset.to_string()),
                            None,
                            None,
                            move |x| set.link.send(WindowEditorMsg::SetOffset(x)),
                        )
                    }}
                </div>
            }
            if show_alpha() {
                <div class="column-style-label">
                    <IntlLabel name={"window-alpha".to_owned()} class="indent" />
                </div>
                <div class="row">
                    {..{
                        let shown = editor.model.clone();
                        let set = editor.clone();
                        number_input(
                            Dyn::new(move || shown.draft().alpha.to_string()),
                            Some("0.05"),
                            Some("1"),
                            move |x| set.link.send(WindowEditorMsg::SetAlpha(x)),
                        )
                    }}
                </div>
            }
            if error.error().is_some() {
                <div class="row window-editor-error">{ shown_error.error() }</div>
            }
        </div>
    }
}

fn frame_controls(editor: &Editor) -> View {
    let frames = {
        let editor = editor.clone();
        Rc::new(move || {
            editor
                .declared()
                .map(|x| x.frames)
                .unwrap_or_default()
                .iter()
                .map(|x| frame_label(x).to_string())
                .collect::<Vec<_>>()
        })
    };

    let options = frames.clone();
    let on_select: Rc<dyn Fn(usize)> = Rc::new({
        let editor = editor.clone();
        move |index| {
            if let Some(frame) = untracked(|| frames().get(index).cloned()) {
                editor.link.send(WindowEditorMsg::SetFrameType(frame));
            }
        }
    });

    let selected = editor.model.clone();
    let kind = editor.model.clone();
    let editor = editor.clone();
    html! {
        <div class="column-style-label">
            <IntlLabel name={"window-frame".to_owned()} />
        </div>
        <div class="row">
            <Select
                id={"window-frame-type"}
                entries={move || entries(options())}
                selected={move || selected.draft().frame_type}
                on_select={on_select.clone()}
            />
        </div>
        if kind.draft().frame_type == "Rows" {
            <div class="row">
                {..{
                    let shown = editor.model.clone();
                    let set = editor.clone();
                    number_input(
                        Dyn::new(move || shown.draft().frame_rows.to_string()),
                        None,
                        None,
                        move |x| set.link.send(WindowEditorMsg::SetFrameRows(x)),
                    )
                }}
            </div>
        }
        if kind.draft().frame_type == "Range" {
            <div class="row">
                {..{
                    let shown = editor.model.clone();
                    let set = editor.clone();
                    number_input(
                        Dyn::new(move || shown.draft().frame_range.to_string()),
                        None,
                        None,
                        move |x| set.link.send(WindowEditorMsg::SetFrameRange(x)),
                    )
                }}
            </div>
        }
    }
}
