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

import { STYLE_DESCRIPTIONS } from "../tool_definitions.mjs";
import { quoted, requirePanel } from "./helpers.mjs";

const CORNERS = ["top-left", "top-right", "bottom-left", "bottom-right"];

const CELLS = [
    "top-left",
    "top",
    "top-right",
    "left",
    "center",
    "right",
    "bottom-left",
    "bottom",
    "bottom-right",
];

const described = (type, key, spec) => ({
    type,
    description: STYLE_DESCRIPTIONS[key],
    default: spec?.default,
});

const bounded = (node, { min, max }) => ({
    ...node,
    minimum: min ?? undefined,
    maximum: max ?? undefined,
});

/** The JSON Schema properties of one style control. */
function controlEntries(spec) {
    const { kind, key } = spec;
    switch (kind) {
        case "Enum":
            return {
                [key]: {
                    type: "string",
                    enum: spec.variants.map((x) => x.value),
                    default: spec.default,
                },
            };
        case "Bool":
            return { [key]: { type: "boolean", default: spec.default } };
        case "Number":
            return {
                [key]: bounded(
                    {
                        type: "number",
                        default: spec.default_stat ? undefined : spec.default,
                    },
                    spec,
                ),
            };
        case "String":
            return { [key]: { type: "string", default: spec.default } };
        case "Font": {
            const { size, bold, italic } = spec;
            return {
                [key]: described("string", "font", spec),
                ...(size && {
                    [size.key]: bounded(
                        described("number", "font_size", size),
                        size,
                    ),
                }),
                ...(bold && { [bold.key]: described("boolean", "bold", bold) }),
                ...(italic && {
                    [italic.key]: described("boolean", "italic", italic),
                }),
            };
        }
        case "Alignment":
            return {
                [key]: {
                    ...described(
                        "string",
                        spec.corners ? "alignment_corners" : "alignment",
                        spec,
                    ),
                    enum: spec.corners ? CORNERS : CELLS,
                },
            };
        case "Color":
            return { [key]: described("string", "color", spec) };
        case "Palette": {
            const node = described("string", "palette", spec);
            if (spec.max != null) {
                node.description += ` (at most ${spec.max} colors)`;
            }

            return { [key]: node };
        }
        case "GradientStops":
            return {
                [key]: described(
                    "string",
                    spec.discrete ? "gradient_discrete" : "gradient",
                    spec,
                ),
            };
        case "DatetimeFormat":
            return { date_format: described(undefined, "date_format") };
        case "NumberSeriesStyle":
            return {
                chart_type: described("string", "chart_type"),
                stack: described(undefined, "stack"),
            };
        case "NumberFormat":
            return { number_format: described("object", "number_format") };
        case "AggregateDepth":
            return {
                aggregate_depth: described("integer", "aggregate_depth"),
            };
        case "Group":
            return Object.assign({}, ...spec.fields.map(controlEntries));
        default:
            return {};
    }
}

/** The page's defaults in `slots` for `plugin` and `type`, which the plugin's own hooks omit. */
const pageDefaults = (slots, plugin, type) =>
    Object.fromEntries(
        slots
            .filter((x) => (x.plugin ?? plugin) === plugin)
            .filter((x) => (x.type ?? type) === type)
            .flatMap((x) => Object.entries(x.defaults))
            .filter(([, value]) => value === null || typeof value !== "object"),
    );

/** The JSON Schema of the controls `hook` returns, or `null` without any. */
function schemaObject(hook, defaults) {
    let fields;
    try {
        fields = hook().fields;
    } catch {
        return null;
    }

    const properties = Object.assign({}, ...fields.map(controlEntries));
    for (const [key, value] of Object.entries(defaults)) {
        if (properties[key]) {
            properties[key].default = value;
        }
    }

    return { type: "object", properties };
}

/** The plugin element drawing `panel`, or the active panel's when omitted. */
const pluginOf = (viewer, panel, name) =>
    [...viewer.children].find(
        (x) => x.slot === panel && x.get_static_config?.().name === name,
    ) ?? viewer.getPlugin(name);

export default async function ({ column, panel }, { viewer }) {
    requirePanel(viewer, panel);
    const saved = await viewer.save({ panel });
    const view_config = await viewer.getViewConfig({ panel });
    const plugin = pluginOf(viewer, panel, saved.plugin);
    const { getPluginConfigDefaults, getColumnConfigDefaults } =
        viewer.constructor;

    const defaults = pageDefaults(getPluginConfigDefaults(), saved.plugin);
    const plugin_config = saved.plugin_config ?? {};
    const result = {
        plugin: saved.plugin,
        plugin_config: schemaObject(
            () =>
                plugin.plugin_config_schema(view_config, {
                    ...defaults,
                    ...plugin_config,
                }),
            defaults,
        ),
    };

    if (column != null) {
        const view = await viewer.getView({ panel, mode: "live" });
        const type = (await view.schema())[column];
        const index = view_config.columns.indexOf(column);
        if (!type || index === -1) {
            const active = view_config.columns.filter((x) => x !== null);
            throw new Error(
                `Unknown or inactive column \`${column}\` - active columns: ${quoted(active)}`,
            );
        }

        const defaults = pageDefaults(
            getColumnConfigDefaults(),
            saved.plugin,
            type,
        );

        result.column = column;
        result.column_config = schemaObject(
            () =>
                plugin.column_config_schema(
                    type,
                    plugin.get_static_config().config_column_names?.[index],
                    column,
                    { ...defaults, ...saved.columns_config?.[column] },
                    view_config,
                    plugin_config,
                    "column",
                ),
            defaults,
        );
    }

    if (!result.plugin_config && !result.column_config) {
        result.note =
            "The active plugin declares no style schema; `plugin_config` " +
            "and `columns_config` keys pass through unvalidated.";
    }

    return result;
}
