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

import type { RegularTableElement } from "regular-table/components";
import type { DatagridPluginElement } from "../types.ts";
import { is_drag_select_mode } from "./select_region.ts";

const RESIZE_TOLERANCE_PX = 3;

interface Point {
    clientX: number;
    clientY: number;
}

interface TouchResize {
    pointer_id: number;
    handle: HTMLElement;
    start: Point;
    is_started: boolean;
}

function dispatch_mouse(
    target: EventTarget,
    type: string,
    { clientX, clientY }: Point,
): void {
    target.dispatchEvent(
        new MouseEvent(type, {
            bubbles: true,
            cancelable: true,
            button: 0,
            clientX,
            clientY,
        }),
    );
}

/**
 * Replay a touch drag of a column's resize handle as the mouse drag
 * `regular-table` resizes by.
 */
function add_touch_resize(table: RegularTableElement): void {
    let resize: TouchResize | undefined;

    table.addEventListener("pointerdown", (event: PointerEvent) => {
        const handle = event.target as HTMLElement;
        if (
            event.pointerType !== "touch" ||
            !event.isPrimary ||
            !handle.classList.contains("rt-column-resize")
        ) {
            return;
        }

        table.setPointerCapture(event.pointerId);
        resize = {
            pointer_id: event.pointerId,
            handle,
            start: { clientX: event.clientX, clientY: event.clientY },
            is_started: false,
        };
    });

    table.addEventListener("pointermove", (event: PointerEvent) => {
        if (resize?.pointer_id !== event.pointerId) {
            return;
        }

        if (!resize.is_started) {
            const distance = Math.abs(event.clientX - resize.start.clientX);
            if (distance <= RESIZE_TOLERANCE_PX) {
                return;
            }

            resize.is_started = true;
            dispatch_mouse(resize.handle, "mousedown", resize.start);
        }

        dispatch_mouse(document, "mousemove", event);
    });

    const on_end = (event: PointerEvent) => {
        if (resize?.pointer_id !== event.pointerId) {
            return;
        }

        const { is_started } = resize;
        resize = undefined;
        if (is_started) {
            dispatch_mouse(document, "mouseup", event);
        }
    };

    table.addEventListener("pointerup", on_end);
    table.addEventListener("pointercancel", on_end);
    table.addEventListener("lostpointercapture", on_end);
}

/**
 * Select by a touch which is held, then dragged, listening to `touchmove` only
 * while this can select because a non-passive listener delays every scroll.
 */
function add_touch_select(
    datagrid: DatagridPluginElement,
    table: RegularTableElement,
): void {
    let is_touching = false;
    let is_listening = false;
    let cell: HTMLElement | undefined;

    const body_cell = (target: Element | null): HTMLElement | undefined => {
        const td = target?.closest<HTMLElement>("td");
        return td && table.getMeta(td)?.type === "body" ? td : undefined;
    };

    const on_touchmove = (event: TouchEvent) => {
        if (!cell) {
            return;
        }

        event.preventDefault();
        const touch = event.touches[0];
        const root = table.getRootNode() as Document | ShadowRoot;
        const next = body_cell(
            root.elementFromPoint(touch.clientX, touch.clientY),
        );

        if (next && next !== cell) {
            cell = next;
            dispatch_mouse(cell, "mouseover", touch);
        }
    };

    const on_end = (event: TouchEvent) => {
        is_touching = false;
        if (cell) {
            const target = cell;
            cell = undefined;
            dispatch_mouse(target, "mouseup", event.changedTouches[0]);
        }
    };

    table.addEventListener(
        "touchstart",
        (event: TouchEvent) => {
            is_touching = event.touches.length === 1;
        },
        { passive: true },
    );

    table.addEventListener("touchend", on_end);
    table.addEventListener("touchcancel", on_end);
    table.addEventListener("contextmenu", (event: MouseEvent) => {
        if (!is_touching || !is_drag_select_mode(datagrid.model!._edit_mode)) {
            return;
        }

        const target = body_cell(event.target as Element);
        if (target) {
            event.preventDefault();
            event.stopPropagation();
            cell = target;
            dispatch_mouse(cell, "mousedown", event);
        }
    });

    table.addStyleListener(() => {
        const is_selectable = is_drag_select_mode(datagrid.model!._edit_mode);
        if (is_selectable === is_listening) {
            return;
        }

        is_listening = is_selectable;
        if (is_listening) {
            table.addEventListener("touchmove", on_touchmove, {
                passive: false,
            });
        } else {
            table.removeEventListener("touchmove", on_touchmove);
        }
    });
}

/**
 * Add the touch equivalents of `table`'s mouse drags.
 */
export function add_touch_gestures(
    datagrid: DatagridPluginElement,
    table: RegularTableElement,
): void {
    add_touch_resize(table);
    add_touch_select(datagrid, table);
}
