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

import FRAME_HTML from "./sandbox/frame.html";
import HARNESS_JS from "./sandbox/harness.worker.js";
import { messageOf } from "./helpers.mjs";

const START_TIMEOUT_MS = 30_000;

const START_TIMEOUT_MAX_MS = 120_000;

const LOG_CAPACITY = 20;

const LOG_ENTRY_CHARS = 400;

const QUEUE_CAPACITY = 64;

const FORMATS = {
    rows: "json",
    columns: "columns",
    csv: "csv",
    arrow: "arrow",
};

const TOP_LEVEL_RETURN = [
    "Illegal return statement",
    "return not in function",
    "Return statements are only valid inside functions",
];

const RETURN_HINT =
    "`source` is an ES module, not a function body, so it cannot `return`. " +
    "Remove the `return` and pass the rows to `psp.emit(rows)` instead; " +
    "top-level `await` works without a wrapper function.";

const REPLACED_NOTE =
    "The table is displayed by a panel, so its contents were replaced in " +
    "place and it keeps its original schema. Remove the panels that display " +
    "it (or choose a new `name`) to change its columns.";

/** One module running in a sandboxed iframe and worker, feeding one hosted table. */
class ScriptJob {
    status = "running";
    started = false;
    emits = 0;
    dropped = 0;
    log = [];
    queue = [];
    draining = false;
    replaced_in_place = false;

    constructor(client, options, table) {
        this.name = options.name;
        this.client = client;
        this.options = options;
        this.table = table;
        this.first = new Promise((resolve) => {
            this.resolveFirst = resolve;
        });
    }

    start(source) {
        const { port1, port2 } = new MessageChannel();
        this.port = port1;
        this.port.onmessage = ({ data }) => this.receive(data);
        this.frame = document.createElement("iframe");
        this.frame.setAttribute("sandbox", "allow-scripts");
        this.frame.setAttribute("srcdoc", FRAME_HTML);
        this.frame.setAttribute("aria-hidden", "true");
        this.frame.setAttribute("data-perspective-agent-script", this.name);
        this.frame.setAttribute("style", "display:none");
        this.frame.onload = () => {
            this.frame.onload = null;
            this.frame.contentWindow.postMessage(
                { t: "start", harness: HARNESS_JS, source },
                "*",
                [port2],
            );
        };

        document.body.appendChild(this.frame);
    }

    /** Tears down the sandbox, and any timers or sockets it holds. */
    stop() {
        this.port.onmessage = null;
        this.port.close();
        this.frame.remove();
        this.queue.length = 0;
        this.status = "stopped";
        this.resolveFirst("The script was stopped before it emitted any rows");
    }

    /** Deletes the table, which fails while a panel displays it. */
    async dropTable() {
        const table = this.table;
        if (!table) {
            return;
        }

        try {
            await table.delete();
        } catch (error) {
            this.table = await this.client.open_table(this.name);
            throw error;
        }

        this.table = undefined;
    }

    /** The model-facing description of this script and its table. */
    async summary() {
        const [schema, rows] = await Promise.all([
            this.table?.schema().catch(() => null),
            this.table?.size().catch(() => null),
        ]);

        return {
            name: this.name,
            status: this.status,
            schema: schema ?? null,
            rows: rows ?? null,
            emits: this.emits,
            log: this.log,
            last_error: this.last_error,
            dropped_batches: this.dropped || undefined,
            note: this.replaced_in_place ? REPLACED_NOTE : undefined,
        };
    }

    receive(message) {
        if (this.queue.length >= QUEUE_CAPACITY) {
            const idx = this.queue.findIndex((x) => x.t === "emit");
            if (idx >= 0) {
                this.queue.splice(idx, 1);
                this.dropped += 1;
            }
        }

        this.queue.push(message);
        this.drain();
    }

    async drain() {
        if (this.draining) {
            return;
        }

        this.draining = true;
        while (this.queue.length > 0) {
            await this.apply(this.queue.shift());
        }

        this.draining = false;
    }

    async apply(message) {
        if (message.t === "started") {
            this.started = true;
        } else if (message.t === "finished") {
            if (this.status === "running") {
                this.status = "finished";
            }
        } else if (message.t === "log") {
            this.pushLog(message.text);
        } else if (message.t === "error") {
            this.fail(message.message);
        } else if (message.t === "emit") {
            try {
                await this.ingest(message);
                this.emits += 1;
                this.resolveFirst();
            } catch (error) {
                this.fail(`\`psp.emit()\` was rejected: ${messageOf(error)}`);
            }
        }
    }

    pushLog(text) {
        const chars = [...text];
        if (this.log.length === LOG_CAPACITY) {
            this.log.shift();
        }

        this.log.push(
            chars.length > LOG_ENTRY_CHARS
                ? `${chars.slice(0, LOG_ENTRY_CHARS).join("")}…`
                : text,
        );
    }

    fail(message) {
        this.pushLog(`error: ${message}`);
        this.last_error = message;
        this.resolveFirst(message);
    }

    async ingest({ kind, data, replace }) {
        const format = FORMATS[kind];
        if (this.table && this.emits > 0) {
            await (replace
                ? this.table.replace(data, { format })
                : this.table.update(data, { format }));

            return;
        }

        if (this.table) {
            try {
                await this.dropTable();
            } catch {
                await this.table.replace(data, { format });
                this.replaced_in_place = true;
                return;
            }
        }

        this.table = await this.client.table(data, {
            ...this.options,
            format,
        });
    }
}

const describeTimeout = (job, timeout) => {
    if (job.status === "finished") {
        return (
            `No rows were emitted within ${timeout}ms and the module ` +
            "finished evaluating without calling `psp.emit()` - a script " +
            "with no timers or sockets will emit nothing more"
        );
    }

    if (job.started) {
        return (
            `No rows were emitted within ${timeout}ms - call \`psp.emit()\` ` +
            "with the first batch as soon as it is available, or raise " +
            "`start_timeout_ms`"
        );
    }

    return (
        "The script sandbox did not start - the host page's " +
        "Content-Security-Policy may forbid sandboxed iframes or `blob:` " +
        "workers"
    );
};

function describeFailure(message, log) {
    const hint = TOP_LEVEL_RETURN.some((x) => message.includes(x))
        ? ` - ${RETURN_HINT}`
        : "";

    const lines =
        log.length > 0 ? `\nScript log (oldest first):\n${log.join("\n")}` : "";

    return `${message}${hint}${lines}`;
}

/** The first emit's failure message, or nothing when it loaded within `timeout`. */
async function firstEmit(job, timeout) {
    let timer;
    const deadline = new Promise((resolve) => {
        timer = setTimeout(
            () => resolve(describeTimeout(job, timeout)),
            timeout,
        );
    });

    try {
        return await Promise.race([job.first, deadline]);
    } finally {
        clearTimeout(timer);
    }
}

/** The viewer's scripts by table name, all stopped when it is deleted. */
function scriptsOf(state, closed) {
    if (!state.scripts) {
        const scripts = new Map();
        state.scripts = scripts;
        closed.addEventListener("abort", () =>
            scripts.forEach((job) => job.stop()),
        );
    }

    return state.scripts;
}

export default async function (args, { viewer, state, closed }) {
    const name = args.name.trim();
    if (!name) {
        throw new Error("`name` must not be empty");
    }

    const scripts = scriptsOf(state, closed);
    const client = await viewer.getClient();
    const previous = scripts.get(name);
    if (previous) {
        scripts.delete(name);
        previous.stop();
    } else if ((await client.get_hosted_table_names()).includes(name)) {
        throw new Error(
            `A table named \`${name}\` already exists and was not created ` +
                "by `run_script` - choose another `name`",
        );
    }

    const { index, limit } = args.table ?? {};
    const options = { name };
    if (index != null) {
        options.index = index;
    }

    if (limit != null) {
        options.limit = limit;
    }

    const job = new ScriptJob(client, options, previous?.table);
    job.start(args.source);
    scripts.set(name, job);
    const timeout = Math.min(
        args.start_timeout_ms ?? START_TIMEOUT_MS,
        START_TIMEOUT_MAX_MS,
    );

    const failure = await firstEmit(job, timeout);
    if (failure !== undefined) {
        job.stop();
        if (!job.table) {
            scripts.delete(name);
        }

        throw new Error(describeFailure(failure, job.log));
    }

    return await job.summary();
}
