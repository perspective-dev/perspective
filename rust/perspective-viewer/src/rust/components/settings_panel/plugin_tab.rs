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

//! Plugin-scoped settings tab. Mirrors `style_tab` but operates on the
//! active plugin's `save()`/`restore()` token rather than a per-column
//! config map. The schema comes from `plugin.plugin_config_schema()`;
//! field updates are dispatched through `tasks::send_plugin_config`.

use std::rc::Rc;

use perspective_ui::{Dyn, Scope, View, component, html, untracked};

use super::Engines;
use crate::components::column_settings_sidebar::style_tab::{Control, Env, Node, Nodes};
use crate::components::style_fields::CssValue;
use crate::config::{Alignment, ControlSpec, FontToggle};
use crate::presentation::Presentation;
use crate::queries::get_plugin_config_schema;
use crate::renderer::RendererPropsStore;
use crate::session::SessionPropsStore;
use crate::tasks::send_plugin_config;

/// The controls of the plugin's schema and what `raw_config` holds for them.
fn nodes(
    specs: &[ControlSpec],
    raw_config: &serde_json::Map<String, serde_json::Value>,
) -> Vec<Node> {
    specs
        .iter()
        .filter_map(|spec| match spec {
            ControlSpec::Group { key, fields } => {
                let children = nodes(fields, raw_config);
                (!children.is_empty()).then(|| Node::Group {
                    id: format!("group::{key}"),
                    key: key.clone(),
                    children,
                })
            },
            leaf => {
                let keys: Vec<String> = leaf
                    .serialized_keys()
                    .into_iter()
                    .map(|s| s.to_string())
                    .collect();

                let control = control(leaf, raw_config)?;
                Some(Node::Field {
                    id: format!("{}::{}", keys.join("+"), control.shape(None)),
                    keys,
                    control: Box::new(control),
                })
            },
        })
        .collect::<Vec<_>>()
}

fn control(
    spec: &ControlSpec,
    raw_config: &serde_json::Map<String, serde_json::Value>,
) -> Option<Control> {
    match spec.clone() {
        ControlSpec::Enum {
            key,
            variants,
            default,
        } => {
            let current = raw_config
                .get(&key)
                .and_then(|v| v.as_str().map(|s| s.to_string()));

            let disabled = key == "edit_mode" && raw_config.contains_key("edit_mode_locked");
            Some(Control::Enum {
                key,
                variants,
                default,
                current,
                disabled,
            })
        },
        ControlSpec::Font {
            key,
            default,
            size,
            bold,
            italic,
        } => {
            let current = raw_config
                .get(&key)
                .and_then(|v| v.as_str().map(|s| s.to_string()));

            let toggle = |t: &FontToggle| raw_config.get(&t.key).and_then(|v| v.as_bool());
            let size_current = size
                .as_ref()
                .and_then(|s| raw_config.get(&s.key))
                .and_then(|v| v.as_f64());

            let bold_current = bold.as_ref().and_then(toggle);
            let italic_current = italic.as_ref().and_then(toggle);
            Some(Control::Font {
                key,
                default,
                current,
                size,
                size_current,
                bold,
                bold_current,
                italic,
                italic_current,
            })
        },
        ControlSpec::Alignment {
            key,
            default,
            corners,
        } => {
            let current = raw_config
                .get(&key)
                .and_then(|v| v.as_str())
                .and_then(Alignment::parse);

            Some(Control::Alignment {
                key,
                default,
                corners,
                current,
            })
        },
        ControlSpec::Bool { key, default } => {
            let current = raw_config.get(&key).and_then(|v| v.as_bool());
            Some(Control::Bool {
                key,
                default,
                current,
            })
        },
        ControlSpec::Color { key, default } => {
            let current = raw_config
                .get(&key)
                .and_then(|v| v.as_str().map(|s| s.to_string()));

            Some(Control::Color {
                key,
                default,
                value: CssValue {
                    current,
                    named: Rc::default(),
                    restored: Rc::default(),
                },
            })
        },
        ControlSpec::Number {
            key,
            default,
            min,
            max,
            step,
            include,
            ..
        } => {
            let current = raw_config.get(&key).and_then(|v| v.as_f64());
            Some(Control::Number {
                key,
                default,
                current,
                min,
                max,
                step,
                include: include.unwrap_or_default(),
            })
        },
        ControlSpec::Group { .. }
        | ControlSpec::AggregateDepth
        | ControlSpec::NumberSeriesStyle { .. }
        | ControlSpec::DatetimeFormat { .. }
        | ControlSpec::NumberFormat { .. }
        | ControlSpec::String { .. }
        | ControlSpec::Palette { .. }
        | ControlSpec::GradientStops { .. } => None,
    }
}

#[component]
pub fn PluginTab(engines: Dyn<Engines>, presentation: Presentation) -> View {
    let scope = Scope::current();
    let model = scope.memo({
        let engines = engines.clone();
        move || {
            let Engines { session, renderer } = engines.get();
            let view_config = session.store().config();
            let plugin_config = renderer.store().plugin_config();
            renderer.store().config_defaults();
            renderer.store().theme_capture();
            let is_broadcast = renderer.store().is_broadcast();
            let schema =
                match get_plugin_config_schema(&renderer, &view_config, Some(&plugin_config)) {
                    Ok(schema) => schema.fields,
                    Err(error) => {
                        tracing::error!("{}", error);
                        vec![]
                    },
                };

            let raw_config = if is_broadcast {
                renderer.plugin_config_materialized(&view_config)
            } else {
                (*plugin_config).clone()
            };

            Rc::new(nodes(&schema, &raw_config))
        }
    });

    let env = Env {
        ty: Dyn::constant(None),
        on_change: Rc::new(move |update| {
            let Engines { session, renderer } = untracked(|| engines.get());
            send_plugin_config(&session, &renderer, update);
        }),
        on_pin: Rc::new(|_, _| {}),
        on_group_toggle: Rc::new({
            let presentation = presentation.clone();
            move |key: String, open| presentation.set_control_group_collapsed(&key, !open)
        }),
        presentation,
    };

    html! {
        <div id="plugin-tab" class="sidebar_column scrollable">
            <div id="plugin-config-container" class="tab-section">
                <Nodes nodes={move || model.get()} env={env} />
            </div>
        </div>
    }
}
