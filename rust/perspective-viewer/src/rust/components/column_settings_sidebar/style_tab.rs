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

//! The column settings drawer's Style tab, built from the active plugin's
//! `column_config_schema`.

mod datetime_column_style;
mod number_series_style;
mod number_string_format;

use std::rc::Rc;

use perspective_client::config::ColumnType;
use perspective_ui::{Dyn, Scope, State, View, after_commit, component, html, untracked};

use self::datetime_column_style::DatetimeColumnStyle;
use self::number_series_style::NumberSeriesStyle;
use self::number_string_format::CustomNumberFormat;
use crate::components::style_fields::*;
use crate::config::*;
use crate::presentation::Presentation;
use crate::queries::{fetch_column_abs_max, get_column_config_schema, named_values};
use crate::renderer::{Renderer, RendererPropsStore};
use crate::session::{Session, SessionPropsStore};
use crate::tasks::send_column_config;
use crate::ui::form::NumberField;
use crate::ui::widgets::ControlGroup;
use crate::utils::CssKind;
use crate::workspace::Workspace;

/// The column the tab styles.
#[derive(Clone, Default, PartialEq)]
pub struct StyleTarget {
    pub ty: Option<ColumnType>,
    pub column_name: String,
    pub group_by_depth: u32,
}

/// A control of a config schema, with the value it shows.
#[derive(Clone, PartialEq)]
pub enum Control {
    AggregateDepth {
        value: u32,
        max: u32,
    },
    Series(NumberSeriesStyleConfig),
    Datetime {
        stored: DatetimeFormat,
        inherited: DatetimeFormat,
    },
    NumberFormat {
        restored: CustomNumberFormatConfig,
        defaults: NumberFormatDefaults,
    },
    Enum {
        key: String,
        variants: Vec<EnumVariant>,
        default: String,
        current: Option<String>,

        /// Show only the current variant, by its label, and accept no input.
        disabled: bool,
    },
    Font {
        key: String,
        default: String,
        current: Option<String>,
        size: Option<FontSize>,
        size_current: Option<f64>,
        bold: Option<FontToggle>,
        bold_current: Option<bool>,
        italic: Option<FontToggle>,
        italic_current: Option<bool>,
    },
    Alignment {
        key: String,
        default: Option<Alignment>,
        corners: bool,
        current: Option<Alignment>,
    },
    Bool {
        key: String,
        default: bool,
        current: Option<bool>,
    },
    Color {
        key: String,
        default: String,
        value: CssValue,
    },
    Palette {
        key: String,
        default: String,
        max: Option<usize>,
        value: CssValue,
    },
    Gradient {
        key: String,
        default: String,
        discrete: bool,
        value: CssValue,
    },
    Number {
        key: String,
        default: f64,
        current: Option<f64>,
        min: Option<f64>,
        max: Option<f64>,
        step: Option<f64>,
        include: bool,
    },
}

#[derive(Clone, PartialEq)]
pub enum Node {
    Group {
        /// Unique among its siblings, for as long as its DOM is to be kept.
        id: String,
        key: String,
        children: Vec<Node>,
    },
    Field {
        id: String,
        keys: Vec<String>,
        control: Box<Control>,
    },
}

impl Control {
    /// The parts of the control which its view reads once, so that a control
    /// which differs in them is drawn again.
    pub fn shape(&self, ty: Option<ColumnType>) -> String {
        match self {
            Control::Datetime { .. } => format!("datetime-{ty:?}"),
            Control::NumberFormat { .. } => format!("number-{ty:?}"),
            Control::Alignment {
                default, corners, ..
            } => format!("alignment-{corners}-{default:?}"),
            Control::Gradient {
                default, discrete, ..
            } => format!("gradient-{discrete}-{default}"),
            Control::Number {
                default, include, ..
            } => format!("number-{default}-{include}"),
            Control::Enum {
                default, disabled, ..
            } => format!("{default}-{disabled}"),
            Control::Color { default, .. } | Control::Palette { default, .. } => default.clone(),
            Control::Bool { default, .. } => default.to_string(),
            Control::Font {
                default,
                size,
                bold,
                italic,
                ..
            } => format!("{default}-{size:?}-{bold:?}-{italic:?}"),
            _ => String::new(),
        }
    }
}

impl Node {
    fn id(&self) -> &str {
        match self {
            Self::Group { id, .. } | Self::Field { id, .. } => id,
        }
    }
}

#[derive(Clone)]
struct Tab {
    target: Dyn<StyleTarget>,
    presentation: Presentation,
    renderer: Dyn<Renderer>,
    session: Dyn<Session>,
    workspace: Workspace,
    model: State<Rc<Vec<Node>>>,
}

impl Tab {
    /// Read the schema and the column's config again.
    fn refresh(&self) {
        self.model.set(self.read());
    }

    /// The controls the schema gives for the column's config.
    fn read(&self) -> Rc<Vec<Node>> {
        let target = self.target.get();
        let engine = self.session.get();
        let renderer = self.renderer.get();
        let session = engine.store();
        session.metadata();
        session.column_stats();
        renderer.store().config_defaults();
        renderer.store().theme_capture();
        let view_config = session.config();
        let raw = renderer.get_columns_config(&target.column_name);
        let schema = get_column_config_schema(
            &renderer,
            &view_config,
            &engine,
            &target.column_name,
            raw.as_ref(),
        );

        let nodes = match schema {
            Ok(schema) => self.nodes(schema.fields, &target, &raw),
            Err(error) => {
                tracing::error!("{}", error);
                vec![]
            },
        };

        Rc::new(nodes)
    }

    fn nodes(
        &self,
        specs: Vec<ControlSpec>,
        target: &StyleTarget,
        raw: &Option<serde_json::Map<String, serde_json::Value>>,
    ) -> Vec<Node> {
        specs
            .into_iter()
            .filter_map(|spec| match spec {
                ControlSpec::Group { key, fields } => {
                    let children = self.nodes(fields, target, raw);
                    (!children.is_empty()).then(|| Node::Group {
                        id: format!("{}::group::{}", target.column_name, key),
                        key,
                        children,
                    })
                },
                spec => {
                    let keys: Vec<String> = spec
                        .serialized_keys()
                        .into_iter()
                        .map(|s| s.to_string())
                        .collect();

                    let control = self.control(spec, target, raw)?;
                    let shape = control.shape(target.ty);
                    Some(Node::Field {
                        id: format!("{}::{}::{shape}", target.column_name, keys.join("+")),
                        keys,
                        control: Box::new(control),
                    })
                },
            })
            .collect()
    }

    fn control(
        &self,
        spec: ControlSpec,
        target: &StyleTarget,
        raw: &Option<serde_json::Map<String, serde_json::Value>>,
    ) -> Option<Control> {
        let get = |key: &str| raw.as_ref().and_then(|m| m.get(key));
        let string = |key: &str| get(key).and_then(|v| v.as_str().map(|s| s.to_string()));
        let css = |key: &str, kind: CssKind| CssValue {
            current: string(key),
            named: Rc::new(named_values(&self.workspace, &self.presentation, kind)),
            restored: Rc::new(self.presentation.palette()),
        };

        Some(match spec {
            ControlSpec::AggregateDepth => Control::AggregateDepth {
                value: (get("aggregate_depth").and_then(|v| v.as_u64()).unwrap_or(0) as u32)
                    .min(target.group_by_depth),
                max: target.group_by_depth,
            },
            ControlSpec::NumberSeriesStyle { .. } => {
                Control::Series(deser_sub(raw).unwrap_or_default())
            },
            ControlSpec::DatetimeFormat { default } => {
                let config: Option<DatetimeColumnStyleConfig> = deser_sub(raw);
                let with_time = target.ty.unwrap() == ColumnType::Datetime;
                Control::Datetime {
                    stored: config.and_then(|x| x.date_format).unwrap_or_default(),
                    inherited: DatetimeFormat::base(with_time)
                        .overlay(&default.unwrap_or_default()),
                }
            },
            ControlSpec::NumberFormat { default } => Control::NumberFormat {
                restored: get("number_format")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default(),
                defaults: NumberFormatDefaults::resolve(
                    default.as_ref(),
                    target.ty.unwrap() == ColumnType::Float,
                ),
            },
            ControlSpec::Enum {
                key,
                variants,
                default,
            } => Control::Enum {
                current: string(&key),
                key,
                variants,
                default,
                disabled: false,
            },
            ControlSpec::Font {
                key,
                default,
                size,
                bold,
                italic,
            } => {
                let toggle = |t: &FontToggle| get(&t.key).and_then(|v| v.as_bool());
                Control::Font {
                    current: string(&key),
                    size_current: size
                        .as_ref()
                        .and_then(|s| get(&s.key))
                        .and_then(|v| v.as_f64()),
                    bold_current: bold.as_ref().and_then(toggle),
                    italic_current: italic.as_ref().and_then(toggle),
                    key,
                    default,
                    size,
                    bold,
                    italic,
                }
            },
            ControlSpec::Alignment {
                key,
                default,
                corners,
            } => Control::Alignment {
                current: get(&key)
                    .and_then(|v| v.as_str())
                    .and_then(Alignment::parse),
                key,
                default,
                corners,
            },
            ControlSpec::Bool { key, default } => Control::Bool {
                current: get(&key).and_then(|v| v.as_bool()),
                key,
                default,
            },
            ControlSpec::Color { key, default } => Control::Color {
                value: css(&key, CssKind::Color),
                key,
                default,
            },
            ControlSpec::Palette { key, default, max } => Control::Palette {
                value: css(&key, CssKind::Palette),
                key,
                default,
                max,
            },
            ControlSpec::GradientStops {
                key,
                default,
                discrete,
            } => Control::Gradient {
                value: css(&key, CssKind::Gradient),
                key,
                default,
                discrete,
            },
            ControlSpec::Number {
                key,
                default,
                min,
                max,
                step,
                include,
                ..
            } => Control::Number {
                current: get(&key).and_then(|v| v.as_f64()),
                key,
                default,
                min,
                max,
                step,
                include: include.unwrap_or_default(),
            },
            ControlSpec::String { .. } | ControlSpec::Group { .. } => return None,
        })
    }
}

fn deser_sub<T: serde::de::DeserializeOwned>(
    raw: &Option<serde_json::Map<String, serde_json::Value>>,
) -> Option<T> {
    raw.as_ref()
        .and_then(|m| serde_json::from_value::<T>(serde_json::Value::Object(m.clone())).ok())
}

/// What the controls of a schema share.
#[derive(Clone)]
pub struct Env {
    pub presentation: Presentation,

    /// The type of the column the controls style, if they style a column.
    pub ty: Dyn<Option<ColumnType>>,
    pub on_change: OnChange,
    pub on_pin: OnPin,
    pub on_group_toggle: Rc<dyn Fn(String, bool)>,
}

#[component]
pub fn StyleTab(
    target: Dyn<StyleTarget>,
    presentation: Presentation,
    renderer: Dyn<Renderer>,
    session: Dyn<Session>,
    workspace: Workspace,
) -> View {
    let scope = Scope::current();

    let tab = Tab {
        target: target.clone(),
        presentation,
        renderer,
        session,
        workspace,
        model: scope.state(Rc::default()),
    };

    scope.effect({
        let tab = tab.clone();
        let is_built = std::cell::Cell::new(false);
        move || {
            let nodes = tab.read();
            if is_built.replace(true) {
                let model = tab.model.clone();
                after_commit(move || model.set(nodes));
            } else {
                tab.model.set(nodes);
            }
        }
    });

    scope.effect({
        let tab = tab.clone();
        let fetched = std::cell::RefCell::new(None);
        move || {
            let column = target.get().column_name;
            let session = tab.session.get();
            let next = (column.clone(), session.store().config());
            if fetched.borrow().as_ref() != Some(&next) {
                *fetched.borrow_mut() = Some(next);
                untracked(|| fetch_column_abs_max(&session, column));
            }
        }
    });

    let env = Env {
        on_change: Rc::new({
            let tab = tab.clone();
            move |update| {
                let column = untracked(|| tab.target.get().column_name);
                send_column_config(&tab.session.get(), &tab.renderer.get(), &column, update);
                untracked(|| tab.refresh());
            }
        }),
        on_pin: Rc::new({
            let tab = tab.clone();
            move |kind, literal: String| {
                if let Err(error) = tab.presentation.pin_style(kind, &literal) {
                    tracing::warn!("Failed to pin named {kind:?}: {error:?}");
                }

                untracked(|| tab.refresh());
            }
        }),
        on_group_toggle: Rc::new({
            let presentation = tab.presentation.clone();
            move |key: String, open| presentation.set_control_group_collapsed(&key, !open)
        }),
        presentation: tab.presentation.clone(),
        ty: {
            let target = tab.target.clone();
            Dyn::new(move || target.get().ty)
        },
    };

    let model = tab.model;
    let nodes = Dyn::new(move || model.value());
    html! {
        <div id="style-tab">
            <div id="column-style-container" class="tab-section">
                <Nodes nodes={nodes} env={env} />
            </div>
        </div>
    }
}

fn find<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
    nodes.iter().find(|x| x.id() == id)
}

/// The controls of `nodes`, each of which keeps its elements while its id is
/// among them.
#[component]
pub fn Nodes(nodes: Dyn<Rc<Vec<Node>>>, env: Env) -> View {
    let ids = {
        let nodes = nodes.clone();
        move || {
            nodes
                .get()
                .iter()
                .map(|x| x.id().to_owned())
                .collect::<Vec<_>>()
        }
    };

    html! {
        for id in ids() {
            {..node_view(id, &nodes, &env)}
        }
    }
}

fn node_view(id: String, nodes: &Dyn<Rc<Vec<Node>>>, env: &Env) -> View {
    let initial = untracked(|| find(&nodes.get(), &id).cloned());
    match initial {
        Some(Node::Group { key, .. }) => {
            let nodes = nodes.clone();
            let children = Dyn::new(move || {
                Rc::new(match find(&nodes.get(), &id) {
                    Some(Node::Group { children, .. }) => children.clone(),
                    _ => vec![],
                })
            });

            let open = !env.presentation.is_control_group_collapsed(&key);
            let env = env.clone();
            html! {
                <ControlGroup
                    group_key={key}
                    open={open}
                    on_toggle={env.on_group_toggle.clone()}
                >
                    <Nodes nodes={children.clone()} env={env.clone()} />
                </ControlGroup>
            }
        },
        Some(Node::Field { keys, control, .. }) => {
            let control = *control;
            let nodes = nodes.clone();
            let current = {
                let control = control.clone();
                let shown = Scope::current().memo(move || match find(&nodes.get(), &id) {
                    Some(Node::Field { control, .. }) => (**control).clone(),
                    _ => control.clone(),
                });

                Dyn::new(move || shown.get())
            };

            let field = field_view(control, current, keys, env);
            html! { <fieldset class="style-control">{..field}</fieldset> }
        },
        None => View::default(),
    }
}

/// The part of the current [`Control`] which `f` picks.
fn pick<T: Default + 'static>(
    control: &Dyn<Control>,
    f: impl Fn(Control) -> Option<T> + 'static,
) -> Dyn<T> {
    let control = control.clone();
    Dyn::new(move || f(control.get()).unwrap_or_default())
}

macro_rules! pick {
    ($control:expr, $pattern:pat => $value:expr) => {
        pick($control, |x| match x {
            $pattern => Some($value),
            _ => None,
        })
    };
}

fn field_view(initial: Control, control: Dyn<Control>, keys: Vec<String>, env: &Env) -> View {
    let on_change = env.on_change.clone();
    let on_pin = env.on_pin.clone();
    let c = &control;
    match initial {
        Control::AggregateDepth { .. } => {
            let value = pick!(c, Control::AggregateDepth { value, .. } => Some(value as f64));
            let max = pick!(c, Control::AggregateDepth { max, .. } => Some(max as f64));
            let on_depth: Rc<dyn Fn(Option<f64>)> = Rc::new(move |x: Option<f64>| {
                let depth = x.unwrap_or_default() as u32;
                let mut value = serde_json::Map::new();
                if depth > 0 {
                    value.insert("aggregate_depth".to_owned(), serde_json::json!(depth));
                }

                on_change(ColumnConfigFieldUpdate {
                    keys: keys.clone(),
                    value,
                })
            });

            html! {
                <NumberField
                    label={"aggregate-depth".to_owned()}
                    on_change={on_depth.clone()}
                    min={|| Some(0.)}
                    max={max}
                    default={|| 0.0}
                    current={value}
                />
            }
        },
        Control::Series(_) => {
            let config = pick!(c, Control::Series(x) => x);
            html! {
                <NumberSeriesStyle
                    config={config}
                    on_change={on_change.clone()}
                    keys={keys}
                />
            }
        },
        Control::Datetime { .. } => {
            let with_time = env.ty.get() == Some(ColumnType::Datetime);
            let stored = pick!(c, Control::Datetime { stored, .. } => stored);
            let inherited = pick!(c, Control::Datetime { inherited, .. } => inherited);
            html! {
                <DatetimeColumnStyle
                    enable_time_config={with_time}
                    stored={stored}
                    inherited={inherited}
                    on_change={on_change.clone()}
                    keys={keys}
                />
            }
        },
        Control::NumberFormat { defaults, .. } => {
            let is_float = untracked(|| env.ty.get()) == Some(ColumnType::Float);
            let restored = pick!(c, Control::NumberFormat { restored, .. } => restored);
            let current = control.clone();
            let initial = defaults;
            let defaults = Dyn::new(move || match current.get() {
                Control::NumberFormat { defaults, .. } => defaults,
                _ => initial.clone(),
            });

            html! {
                <CustomNumberFormat
                    restored={restored}
                    defaults={defaults}
                    is_float={is_float}
                    on_change={on_change.clone()}
                    keys={keys}
                />
            }
        },
        Control::Enum {
            key,
            default,
            disabled,
            ..
        } => {
            let variants = pick!(c, Control::Enum { variants, .. } => variants);
            let current = pick!(c, Control::Enum { current, .. } => current);
            html! {
                <EnumField
                    field_key={key}
                    variants={variants}
                    default={default}
                    current={current}
                    disabled={disabled}
                    on_change={on_change.clone()}
                />
            }
        },
        Control::Font {
            key,
            default,
            size,
            bold,
            italic,
            ..
        } => {
            let current = pick!(c, Control::Font { current, .. } => current);
            let size_current = pick!(c, Control::Font { size_current, .. } => size_current);
            let bold_current = pick!(c, Control::Font { bold_current, .. } => bold_current);
            let italic_current = pick!(c, Control::Font { italic_current, .. } => italic_current);
            html! {
                <FontField
                    field_key={key}
                    default={default}
                    current={current}
                    size?={size}
                    size_current={size_current}
                    bold?={bold}
                    bold_current={bold_current}
                    italic?={italic}
                    italic_current={italic_current}
                    on_change={on_change.clone()}
                />
            }
        },
        Control::Alignment {
            key,
            default,
            corners,
            ..
        } => {
            let current = pick!(c, Control::Alignment { current, .. } => current);
            html! {
                <AlignmentField
                    field_key={key}
                    default?={default}
                    corners={corners}
                    current={current}
                    on_change={on_change.clone()}
                />
            }
        },
        Control::Bool { key, default, .. } => {
            let current = pick!(c, Control::Bool { current, .. } => current);
            html! {
                <BoolField
                    field_key={key}
                    default={default}
                    current={current}
                    on_change={on_change.clone()}
                />
            }
        },
        Control::Color { key, default, .. } => {
            let value = pick!(c, Control::Color { value, .. } => value);
            html! {
                <ColorField
                    field_key={key}
                    default={default}
                    value={value}
                    on_pin={on_pin.clone()}
                    on_change={on_change.clone()}
                />
            }
        },
        Control::Palette { key, default, .. } => {
            let value = pick!(c, Control::Palette { value, .. } => value);
            let max = pick!(c, Control::Palette { max, .. } => max);
            html! {
                <PaletteField
                    field_key={key}
                    default={default}
                    max={max}
                    value={value}
                    on_pin={on_pin.clone()}
                    on_change={on_change.clone()}
                />
            }
        },
        Control::Gradient {
            key,
            default,
            discrete,
            ..
        } => {
            let value = pick!(c, Control::Gradient { value, .. } => value);
            html! {
                <GradientStopsField
                    field_key={key}
                    default={default}
                    discrete={discrete}
                    value={value}
                    on_pin={on_pin.clone()}
                    on_change={on_change.clone()}
                />
            }
        },
        Control::Number {
            key,
            default,
            include,
            ..
        } => {
            let current = pick!(c, Control::Number { current, .. } => current);
            let min = pick!(c, Control::Number { min, .. } => min);
            let max = pick!(c, Control::Number { max, .. } => max);
            let step = pick!(c, Control::Number { step, .. } => step);
            html! {
                <NumberFieldPrimitive
                    field_key={key}
                    default={default}
                    current={current}
                    min={min}
                    max={max}
                    step={step}
                    include={include}
                    on_change={on_change.clone()}
                />
            }
        },
    }
}
