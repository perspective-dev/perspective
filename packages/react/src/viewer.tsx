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

import * as React from "react";
import type * as psp from "@perspective-dev/client";
import type * as pspViewer from "@perspective-dev/viewer";
import { usePspListener } from "./utils.tsx";

function PerspectiveViewerImpl(props: PerspectiveViewerProps) {
    const [viewer, setViewer] =
        React.useState<pspViewer.HTMLPerspectiveViewerElement | null>(null);

    React.useEffect(() => {
        return () => {
            viewer?.delete();
        };
    }, [viewer]);

    React.useEffect(() => {
        if (!viewer) {
            return;
        }

        if (props.client) {
            viewer.load(props.client);
        } else {
            viewer.eject();
        }
    }, [viewer, props.client]);

    React.useEffect(() => {
        if (viewer && props.client && props.config) {
            viewer.restoreWorkspace(props.config, { wait_for_table: true });
        }
    }, [viewer, props.client, JSON.stringify(props.config)]);

    React.useEffect(() => {
        viewer
            ?.setCommandSchema(props.commandSchema ?? null, {
                scopes: props.commandScopes,
            })
            .catch((e: unknown) => console.error(e));
    }, [viewer, props.commandSchema, JSON.stringify(props.commandScopes)]);

    usePspListener(viewer, "perspective-click", props.onClick);
    usePspListener(viewer, "perspective-select", props.onSelect);
    usePspListener(viewer, "perspective-command", props.onCommand);
    usePspListener(
        viewer,
        "perspective-panel-update",
        props.onPanelUpdate,
        (e) => e.detail.getConfig(),
    );

    usePspListener(
        viewer,
        "perspective-panel-update",
        props.onConfigUpdate,
        (e) => e.detail.getConfig(),
    );

    usePspListener(
        viewer,
        "perspective-workspace-update",
        props.onWorkspaceUpdate,
        (e) => e.currentTarget as pspViewer.HTMLPerspectiveViewerElement,
    );

    return (
        <perspective-viewer
            ref={setViewer}
            id={props.id}
            className={props.className}
            hidden={props.hidden}
            slot={props.slot}
            style={props.style}
            tabIndex={props.tabIndex}
            title={props.title}
        />
    );
}

/**
 * Props for the {@link PerspectiveViewer} component.
 */
export interface PerspectiveViewerProps {
    /**
     * The `Client` (e.g. from `perspective.worker()` or a WebSocket connection
     * to a remote server) whose tables the viewer can display, forwarded to
     * the element's `load()` method whenever its identity changes. When
     * `undefined`, the viewer is unloaded with `eject()`.
     */
    client?: psp.Client | Promise<psp.Client>;

    /**
     * The viewer's panels, layout and global filters, forwarded to the
     * element's `restoreWorkspace()` method whenever it (or
     * {@link PerspectiveViewerProps.client}) changes. Configs are compared
     * structurally, so passing a fresh-but-equal object literal on each render
     * does not re-apply.
     */
    config?: pspViewer.WorkspaceConfigUpdate;

    /**
     * Called with a panel's complete configuration whenever it changes (the
     * element's `"perspective-panel-update"` Custom Event).
     */
    onPanelUpdate?: (config: pspViewer.ViewerConfigUpdate) => void;

    /**
     * @deprecated Use {@link PerspectiveViewerProps.onPanelUpdate}, which is
     * called with the same configuration.
     */
    onConfigUpdate?: (config: pspViewer.ViewerConfigUpdate) => void;

    /**
     * Called with the element after any change its `saveWorkspace()` method
     * reflects (the element's `"perspective-workspace-update"` Custom Event).
     * Use this to persist the user's changes.
     */
    onWorkspaceUpdate?: (
        viewer: pspViewer.HTMLPerspectiveViewerElement,
    ) => void;

    /**
     * Called when the user clicks a datapoint (the element's
     * `"perspective-click"` Custom Event), with the clicked row's data and a
     * filter config which would select it.
     */
    onClick?: (data: pspViewer.PerspectiveClickEventDetail) => void;

    /**
     * Called when the user selects or deselects a datapoint or row (the
     * element's `"perspective-select"` Custom Event).
     */
    onSelect?: (data: pspViewer.PerspectiveSelectEventDetail) => void;

    /**
     * Declares the viewer's custom commands, forwarded to the element's
     * `setCommandSchema()` method whenever its identity changes.
     */
    commandSchema?: pspViewer.PerspectiveCommandSchema;

    /**
     * The surfaces {@link PerspectiveViewerProps.commandSchema} is evaluated
     * for, `["context-menu"]` when omitted.
     */
    commandScopes?: pspViewer.CommandLocation[];

    /**
     * Called when the user picks a command declared by
     * {@link PerspectiveViewerProps.commandSchema} (the element's
     * `"perspective-command"` Custom Event), with its `key` and context.
     */
    onCommand?: (data: pspViewer.PerspectiveCommandEventDetail) => void;

    // Applicable props from `React.HTMLAttributes`, which we cannot extend
    // directly because Perspective changes the signature of `onClick`.

    /** Forwarded to the element's `class` attribute. */
    className?: string | undefined;

    /** Forwarded to the element's `hidden` attribute. */
    hidden?: boolean | undefined;

    /** Forwarded to the element's `id` attribute. */
    id?: string | undefined;

    /** Forwarded to the element's `slot` attribute. */
    slot?: string | undefined;

    /** Forwarded to the element's inline `style`. */
    style?: React.CSSProperties | undefined;

    /** Forwarded to the element's `tabindex` attribute. */
    tabIndex?: number | undefined;

    /** Forwarded to the element's `title` attribute. */
    title?: string | undefined;
}

/**
 * A declarative React wrapper for the `<perspective-viewer>` Custom Element.
 *
 * `<PerspectiveViewer>` manages the element's imperative lifecycle: it
 * forwards {@link PerspectiveViewerProps.client} to `load()` and
 * {@link PerspectiveViewerProps.config} to `restoreWorkspace()` when they
 * change, subscribes the `on*` callback props to the element's Custom Events,
 * and `delete()`s the viewer (freeing its WebAssembly resources) on unmount.
 * Tables and clients are created outside the component and are yours to
 * manage.
 *
 * The component is memoized, so re-rendering a parent with unchanged props
 * does not touch the viewer.
 *
 * @example
 * ```tsx
 * const WORKER = await perspective.worker();
 * const RESPONSE = await fetch("superstore.lz4.arrow");
 * await WORKER.table(await RESPONSE.arrayBuffer(), { name: "superstore" });
 *
 * const App: React.FC = () => (
 *     <PerspectiveViewer
 *         client={WORKER}
 *         config={{
 *             panels: {
 *                 sales: {
 *                     table: "superstore",
 *                     group_by: ["State"],
 *                     plugin: "Y Bar",
 *                 },
 *             },
 *         }}
 *     />
 * );
 * ```
 */
export const PerspectiveViewer: React.FC<PerspectiveViewerProps> = React.memo(
    PerspectiveViewerImpl,
);
