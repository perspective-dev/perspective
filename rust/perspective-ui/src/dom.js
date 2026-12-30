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

const TEXT = 0;
const ATTR = 1;
const PROP = 2;
const CLASS = 3;
const LIVE = 4;

const CAPTURE = 1;
const PASSIVE = 2;
const NOT_PASSIVE = 4;
const ONCE = 8;

const FIRST_IS_STATIC = 1;
const LAST_IS_STATIC = 2;

const COMMENT_NODE = 8;
const ELEMENT_NODE = 1;

/** Elements, text and comments, `NodeFilter.SHOW_*`. */
const SHOW = 1 | 4 | 128;

/** `false` also in a worker, which loads this module but has no `Element`. */
const CAN_MOVE =
    typeof Element !== "undefined" && "moveBefore" in Element.prototype;

const listeners = [];

let dispatch;

/** Set the function every listener calls, with its id and the event. */
export function set_dispatch(f) {
    dispatch = f;
}

/** Parse a template to `[content, marks, names]`, for `instantiate`. */
export function prepare(html, count, names) {
    const template = document.createElement("template");
    template.innerHTML = html;
    const walker = document.createTreeWalker(template.content, SHOW);
    const marks = [];
    const anchors = [];
    for (let index = 0, node; (node = walker.nextNode()); index++) {
        if (node.nodeType === COMMENT_NODE) {
            marks.push(index);
            anchors.push(node);
        } else if (node.nodeType === ELEMENT_NODE && node.hasAttribute("$")) {
            node.removeAttribute("$");
            marks.push(index);
        }
    }

    for (const anchor of anchors) {
        anchor.replaceWith(document.createTextNode(""));
    }

    if (marks.length !== count) {
        throw new Error(
            `Template has ${marks.length} marks, expected ${count}: ${html}`,
        );
    }

    return [template.content, marks, names.split(" ")];
}

/** Copy a template to `nodes`, which is `[names, root, ...marked nodes]`. */
export function instantiate([content, marks, names], registry) {
    const root = document.importNode(
        content,
        registry ? { customElementRegistry: registry } : true,
    );

    const walker = document.createTreeWalker(root, SHOW);
    const nodes = [names, root];
    for (
        let index = 0, mark = 0, node;
        mark < marks.length && (node = walker.nextNode());
        index++
    ) {
        if (index === marks[mark]) {
            nodes.push(node);
            mark++;
        }
    }

    return nodes;
}

/** The marked node `k`, or the root if `k` is -1. */
export function node(nodes, k) {
    return nodes[k + 2];
}

/** Replace the marked node `k` with `child`. */
export function insert(nodes, k, child) {
    node(nodes, k).replaceWith(child);
}

/** Show `value` at the marked node `k`. */
export function write(nodes, k, kind, name, value) {
    const target = node(nodes, k);
    const key = nodes[0][name];
    switch (kind) {
        case TEXT:
            target.data = value ?? "";
            break;
        case ATTR:
            if (value == null || value === false) {
                target.removeAttribute(key);
            } else {
                target.setAttribute(key, value === true ? "" : value);
            }
            break;
        case PROP:
            target[key] = value;
            break;
        case CLASS:
            target.classList.toggle(key, !!value);
            break;
        case LIVE:
            if (String(target[key]) !== String(value)) {
                target[key] = value;
            }
            break;
    }
}

export function fragment() {
    return document.createDocumentFragment();
}

/** The node itself, or the first node of an extent. */
function first_of(before) {
    return Array.isArray(before) ? before[0] : before;
}

/** Call `f` for each node of an extent, which may move or remove it. */
function for_each_node([first, last], f) {
    for (let node = first; node;) {
        const next = node === last ? null : node.nextSibling;
        f(node);
        node = next;
    }
}

/**
 * Insert `view` before a node or an extent, or at the end of `parent` if
 * `before` is null, and return its extent `[first, last]`.
 */
export function place(
    view,
    edges,
    before,
    parent = first_of(before).parentNode,
) {
    if (!(edges & FIRST_IS_STATIC)) view.prepend(document.createTextNode(""));
    if (!(edges & LAST_IS_STATIC)) view.append(document.createTextNode(""));
    const extent = [view.firstChild, view.lastChild];
    parent.insertBefore(view, first_of(before));
    return extent;
}

/** Remove the nodes of `extent`. */
export function clear(extent) {
    for_each_node(extent, (node) => node.remove());
}

/** Move the nodes of `extent` before a node or another extent. */
export function move_before(extent, before) {
    before = first_of(before);
    const parent = before.parentNode;
    for_each_node(extent, (node) => {
        if (CAN_MOVE) {
            try {
                parent.moveBefore(node, before);
                return;
            } catch {}
        }

        parent.insertBefore(node, before);
    });
}

/** Listen on `target`, under an `id` which `dispatch` and `unlisten` take. */
export function listen_on(target, name, id, flags) {
    const handler = (event) => dispatch(id, event);
    const capture = !!(flags & CAPTURE);
    const options = { capture, once: !!(flags & ONCE) };
    if (flags & PASSIVE) options.passive = true;
    if (flags & NOT_PASSIVE) options.passive = false;
    target.addEventListener(name, handler, options);
    listeners[id] = [target, name, handler, capture];
}

/** `listen_on` for the marked node `k`. */
export function listen(nodes, k, name, id, flags) {
    listen_on(node(nodes, k), nodes[0][name], id, flags);
}

export function unlisten(id) {
    const [target, name, handler, capture] = listeners[id];
    listeners[id] = undefined;
    target.removeEventListener(name, handler, capture);
}

/** The scoped element registry of `target`, if it has one. */
export function registry_of(target) {
    return target.customElementRegistry;
}

export function sheet(css) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    return sheet;
}

/** Add `sheet` to the document or shadow root of `node`, once. */
export function adopt(node, sheet) {
    const sheets = node.getRootNode().adoptedStyleSheets;
    if (sheets && !sheets.includes(sheet)) sheets.push(sheet);
}

/** A popover element with an empty shadow root, not yet in the page. */
export function portal(tag, registry, sheet) {
    const host = document.createElement(tag);
    host.setAttribute("popover", "manual");
    const root = host.attachShadow({
        mode: "open",
        customElementRegistry: registry ?? undefined,
    });

    root.adoptedStyleSheets.push(sheet);
    return host;
}
