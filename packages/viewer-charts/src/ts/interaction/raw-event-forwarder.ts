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

import type { InteractionEvent } from "../transport/protocol.ts";
import { wheelDelta } from "./zoom-router.ts";

const DOUBLE_TAP_MS = 400;
const DOUBLE_TAP_PX = 24;

interface Contact {
    x: number;
    y: number;
}

interface Tap extends Contact {
    time: number;
}

function pinchSpan([a, b]: Contact[]): number {
    return Math.hypot(a.x - b.x, a.y - b.y);
}

/**
 * Captures wheel / pointer events on the GL canvas, normalizes coords
 * to canvas-relative CSS pixels, and emits semantic
 * {@link InteractionEvent}s to the Renderer over its transport. The
 * Renderer owns the `ZoomController`s and runs the actual hit-test +
 * apply logic — see `applyWheel` / `applyPan` in `zoom-router.ts`.
 *
 * Pointer capture is set on `pointerdown` and released on `pointerup`
 * so drags continue to deliver `pointermove` events when the cursor
 * leaves the canvas. Two touches pinch, which is forwarded as `"wheel"`.
 */
export class RawEventForwarder {
    private _element: HTMLElement | null = null;
    private _emit: ((e: InteractionEvent) => void) | null = null;
    private _contacts: Map<number, Contact> = new Map();
    private _isPinched = false;
    private _isTouch = false;
    private _lastTap: Tap | null = null;

    private _onWheel: ((e: WheelEvent) => void) | null = null;
    private _onPointerDown: ((e: PointerEvent) => void) | null = null;
    private _onPointerMove: ((e: PointerEvent) => void) | null = null;
    private _onPointerUp: ((e: PointerEvent) => void) | null = null;
    private _onPointerLeave: (() => void) | null = null;
    private _onClick: ((e: MouseEvent) => void) | null = null;
    private _onDblClick: ((e: MouseEvent) => void) | null = null;

    attach(element: HTMLElement, emit: (e: InteractionEvent) => void): void {
        this.detach();
        this._element = element;
        this._emit = emit;

        this._onWheel = (e: WheelEvent) => {
            const rect = element.getBoundingClientRect();
            const mx = e.clientX - rect.left;
            const my = e.clientY - rect.top;

            // `preventDefault` is fired unconditionally so the page
            // does not scroll while the chart is hovered — the worker
            // may still no-op if the cursor is outside any facet's
            // plot rect.
            e.preventDefault();
            emit({ type: "wheel", mx, my, deltaY: e.deltaY });
        };

        this._onPointerDown = (e: PointerEvent) => {
            // Only forward primary-button pointerdowns. Right/middle clicks must
            // reach the panel's `contextmenu` handler — capturing the pointer
            // here would otherwise swallow the right-click.
            if (e.button !== 0) {
                return;
            }

            const rect = element.getBoundingClientRect();
            const mx = e.clientX - rect.left;
            const my = e.clientY - rect.top;
            element.setPointerCapture(e.pointerId);
            this._isTouch = e.pointerType === "touch";
            if (this._isTouch) {
                this._contacts.set(e.pointerId, { x: mx, y: my });
            }

            if (this._contacts.size < 2) {
                emit({ type: "pointerdown", mx, my, pointerId: e.pointerId });
            } else if (!this._isPinched) {
                this._isPinched = true;
                emit({ type: "pointerup" });
            }
        };

        this._onPointerMove = (e: PointerEvent) => {
            const rect = element.getBoundingClientRect();
            const mx = e.clientX - rect.left;
            const my = e.clientY - rect.top;
            if (this._isPinched) {
                this._pinch(e.pointerId, { x: mx, y: my });
            } else {
                emit({ type: "pointermove", mx, my });
            }
        };

        this._onPointerUp = (e: PointerEvent) => {
            this._contacts.delete(e.pointerId);
            if (element.hasPointerCapture(e.pointerId)) {
                element.releasePointerCapture(e.pointerId);
            }

            if (!this._isPinched) {
                emit({ type: "pointerup" });
            } else if (this._contacts.size === 0) {
                this._isPinched = false;
            }
        };

        // Pointerleave gives the renderer a single signal that the
        // cursor truly exited the canvas — used for tooltip dismissal.
        // Hover + drag both ride the `pointermove` stream above, so no
        // parallel `mousemove` channel exists.
        this._onPointerLeave = () => {
            emit({ type: "pointerleave" });
        };

        this._onClick = (e: MouseEvent) => {
            const rect = element.getBoundingClientRect();
            const mx = e.clientX - rect.left;
            const my = e.clientY - rect.top;
            emit({ type: "click", mx, my });
            if (this._isTouch && this._isDoubleTap(mx, my, e.timeStamp)) {
                emit({ type: "dblclick", mx, my });
            }
        };

        this._onDblClick = (e: MouseEvent) => {
            if (this._isTouch) {
                return;
            }

            const rect = element.getBoundingClientRect();
            emit({
                type: "dblclick",
                mx: e.clientX - rect.left,
                my: e.clientY - rect.top,
            });
        };

        element.addEventListener("wheel", this._onWheel, { passive: false });
        element.addEventListener("pointerdown", this._onPointerDown);
        element.addEventListener("pointermove", this._onPointerMove);
        element.addEventListener("pointerup", this._onPointerUp);
        element.addEventListener("pointercancel", this._onPointerUp);
        element.addEventListener("pointerleave", this._onPointerLeave);
        element.addEventListener("click", this._onClick);
        element.addEventListener("dblclick", this._onDblClick);
    }

    private _pinch(pointerId: number, next: Contact): void {
        const contact = this._contacts.get(pointerId);
        if (!contact) {
            return;
        }

        const contacts = [...this._contacts.values()];
        const before = contacts.length === 2 ? pinchSpan(contacts) : 0;
        contact.x = next.x;
        contact.y = next.y;
        const after = contacts.length === 2 ? pinchSpan(contacts) : 0;
        if (before > 0 && after > 0) {
            this._emit?.({
                type: "wheel",
                mx: (contacts[0].x + contacts[1].x) / 2,
                my: (contacts[0].y + contacts[1].y) / 2,
                deltaY: wheelDelta(after / before),
            });
        }
    }

    /**
     * Whether a tap completes a double tap, which iOS does not report as a
     * `dblclick` where `touch-action` is set.
     */
    private _isDoubleTap(x: number, y: number, time: number): boolean {
        const last = this._lastTap;
        const isDouble =
            last !== null &&
            time - last.time <= DOUBLE_TAP_MS &&
            Math.hypot(x - last.x, y - last.y) <= DOUBLE_TAP_PX;

        this._lastTap = isDouble ? null : { x, y, time };
        return isDouble;
    }

    detach(): void {
        if (this._element) {
            if (this._onWheel) {
                this._element.removeEventListener("wheel", this._onWheel);
            }

            if (this._onPointerDown) {
                this._element.removeEventListener(
                    "pointerdown",
                    this._onPointerDown,
                );
            }

            if (this._onPointerMove) {
                this._element.removeEventListener(
                    "pointermove",
                    this._onPointerMove,
                );
            }

            if (this._onPointerUp) {
                this._element.removeEventListener(
                    "pointerup",
                    this._onPointerUp,
                );
                this._element.removeEventListener(
                    "pointercancel",
                    this._onPointerUp,
                );
            }

            if (this._onPointerLeave) {
                this._element.removeEventListener(
                    "pointerleave",
                    this._onPointerLeave,
                );
            }

            if (this._onClick) {
                this._element.removeEventListener("click", this._onClick);
            }

            if (this._onDblClick) {
                this._element.removeEventListener("dblclick", this._onDblClick);
            }
        }

        this._element = null;
        this._emit = null;
        this._contacts.clear();
        this._isPinched = false;
        this._lastTap = null;
        this._onPointerLeave = null;
        this._onClick = null;
        this._onDblClick = null;
    }
}
