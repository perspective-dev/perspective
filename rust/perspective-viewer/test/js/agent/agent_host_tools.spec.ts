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

import { test, expect, openWorkspaceTab } from "../helpers.ts";

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });

    await page.evaluate(async () => {
        await document.querySelector("perspective-viewer").restore({
            plugin: "Debug",
            settings: true,
        });

        window["__MAKE_ENGINE__"] = (script) => ({
            chat: {
                completions: {
                    create: async (request) => {
                        (window["__REQUESTS__"] ??= []).push(
                            JSON.parse(JSON.stringify(request)),
                        );

                        const step = script.shift();
                        if (!step) {
                            throw new Error("Fake engine script exhausted");
                        }

                        const message = step.tool
                            ? {
                                  role: "assistant",
                                  content: "",
                                  tool_calls: [
                                      {
                                          id: `call_${script.length}`,
                                          type: "function",
                                          function: {
                                              name: step.tool,
                                              arguments: JSON.stringify(
                                                  step.args ?? {},
                                              ),
                                          },
                                      },
                                  ],
                              }
                            : { role: "assistant", content: step.text };

                        return {
                            id: `chatcmpl-${script.length}`,
                            object: "chat.completion",
                            created: 0,
                            model: "fake-model",
                            choices: [
                                {
                                    index: 0,
                                    message,
                                    finish_reason: step.tool
                                        ? "tool_calls"
                                        : "stop",
                                },
                            ],
                        };
                    },
                },
            },
        });

        window["__CALLS__"] = [];
        window["__TOOLS__"] = {
            lookup: {
                entitlement: "app",
                description: "Look up a customer by id. Returns name and tier.",
                parameters: {
                    type: "object",
                    properties: {
                        id: { type: "string", description: "Customer id" },
                    },
                    required: ["id"],
                },
                execute: async (args, context) => {
                    window["__CALLS__"].push({
                        args,
                        plain: Object.getPrototypeOf(args) === Object.prototype,
                        signal:
                            context.signal instanceof AbortSignal &&
                            !context.signal.aborted,
                        viewer:
                            context.viewer ===
                            document.querySelector("perspective-viewer"),
                    });

                    return { id: args.id, name: "Ada", tier: "gold" };
                },
            },
            flaky: {
                entitlement: "app",
                description: "Fails on its first call.",
                execute: (args) => {
                    window["__CALLS__"].push({ args });
                    if (window["__CALLS__"].length === 1) {
                        throw new Error("bad id");
                    }

                    return "ok";
                },
            },
            stuck: {
                description: "Never settles.",
                execute: (_args, { signal }) => {
                    signal.addEventListener("abort", () => {
                        window["__ABORTED__"] = true;
                    });

                    return new Promise(() => {});
                },
            },
            reset: {
                description: "Resets the agent.",
                execute: async (_args, { viewer }) => {
                    await viewer.agentReset();
                    window["__RESET_DONE__"] = true;
                    return "reset";
                },
            },
        };
    });
});

async function configure(page, script, tools) {
    await page.evaluate(
        async ({ script, tools }) => {
            await document.querySelector("perspective-viewer").agentConfig({
                name: "webllm",
                model: "fake-model",
                engine: window["__MAKE_ENGINE__"](script),
                docs: {
                    tools: Object.fromEntries(
                        tools.map((x) => [x, window["__TOOLS__"][x]]),
                    ),
                },
            });
        },
        { script, tools },
    );
}

async function configureTools(page, script, tools, extra = {}) {
    await page.evaluate(
        async ({ script, tools, extra }) => {
            await document.querySelector("perspective-viewer").agentConfig({
                name: "webllm",
                model: "fake-model",
                engine: window["__MAKE_ENGINE__"](script),
                docs: { tools },
                ...extra,
            });
        },
        { script, tools, extra },
    );
}

function collectWarnings(page) {
    const warnings = [];
    page.on("console", (msg) => {
        if (msg.type() === "warning" && msg.text().includes("`docs`")) {
            warnings.push(msg.text());
        }
    });

    return warnings;
}

const SKIPPED = "Skipped an agent tool in `docs`: ";

async function prompt(page, text) {
    return await page.evaluate(async (text) => {
        try {
            return {
                answer: await document
                    .querySelector("perspective-viewer")
                    .agentPrompt(text),
            };
        } catch (e) {
            return { error: e.message ?? `${e}` };
        }
    }, text);
}

test.describe("llm-agent host tools", () => {
    test("a registered tool is advertised, called and answered", async ({
        page,
    }) => {
        await configure(
            page,
            [{ tool: "lookup", args: { id: "7" } }, { text: "Ada is gold." }],
            ["lookup"],
        );

        await page.evaluate(() => {
            window["__EVENTS__"] = [];
            document
                .querySelector("perspective-viewer")
                .addEventListener("perspective-agent-tool", (e) =>
                    window["__EVENTS__"].push(JSON.parse(e.detail)),
                );
        });

        expect(await prompt(page, "Who is customer 7?")).toEqual({
            answer: "Ada is gold.",
        });

        const { requests, calls, events } = await page.evaluate(() => ({
            requests: window["__REQUESTS__"],
            calls: window["__CALLS__"],
            events: window["__EVENTS__"],
        }));

        expect(requests[0].tools.at(-1)).toEqual({
            type: "function",
            function: {
                name: "lookup",
                description: "Look up a customer by id. Returns name and tier.",
                parameters: {
                    type: "object",
                    properties: {
                        id: { type: "string", description: "Customer id" },
                    },
                    required: ["id"],
                },
            },
        });

        expect(calls).toEqual([
            { args: { id: "7" }, plain: true, signal: true, viewer: true },
        ]);

        const result = requests[1].messages.at(-1);
        expect(result.role).toEqual("tool");
        expect(JSON.parse(result.content)).toEqual({
            id: "7",
            name: "Ada",
            tier: "gold",
        });

        expect(events).toEqual([{ name: "lookup", args: { id: "7" } }]);
    });

    test("a tool's error is returned to the model", async ({ page }) => {
        await configure(
            page,
            [
                { tool: "flaky", args: { id: "x" } },
                { tool: "flaky", args: { id: "y" } },
                { text: "Done." },
            ],
            ["flaky"],
        );

        await openWorkspaceTab(page, "chat");
        expect(await prompt(page, "Try the flaky tool")).toEqual({
            answer: "Done.",
        });

        const requests = await page.evaluate(() => window["__REQUESTS__"]);
        expect(JSON.parse(requests[1].messages.at(-1).content)).toEqual({
            error: "bad id",
        });

        expect(JSON.parse(requests[2].messages.at(-1).content)).toEqual("ok");

        const chips = page.locator(
            "perspective-viewer #chat_log .chat-tool-chip",
        );
        await expect(chips).toHaveCount(2);
        await expect(chips.nth(0)).toHaveClass(/chat-tool-chip-error/);
        await expect(chips.nth(1)).not.toHaveClass(/chat-tool-chip-error/);
    });

    test("agentConfig() skips invalid tools with a warning", async ({
        page,
    }) => {
        const warnings = collectWarnings(page);
        const names = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            const execute = () => null;
            await viewer.agentConfig({
                name: "webllm",
                engine: window["__MAKE_ENGINE__"]([{ text: "ok" }]),
                docs: {
                    tools: {
                        "has space": { description: "x", execute },
                        no_kind: { description: "x" },
                        no_description: { execute },
                        bad_parameters: {
                            description: "x",
                            execute,
                            parameters: { type: "string" },
                        },
                        bad_entitlement: {
                            description: "x",
                            execute,
                            entitlement: 4,
                        },
                        bad_execute: { description: "x", execute: 4 },
                        valid: { description: "x", execute },
                    },
                },
            });

            await viewer.agentPrompt("hello");
            return window["__REQUESTS__"][0].tools.map((x) => x.function.name);
        });

        expect(names).toEqual(["valid"]);
        expect(warnings).toEqual(
            [
                "Invalid tool name `has space` - names are 1-64 letters, digits, `_` or `-`",
                "Tool `no_kind` must have exactly one of `execute` or `request`",
                "Tool `no_description`: `description` must be a string",
                'Tool `bad_parameters`: `parameters` must be a JSON Schema object with `"type": "object"`',
                "Tool `bad_entitlement`: `entitlement` must be a string",
                "Tool `bad_execute`: `execute` must be a function or the source of a module that exports one",
            ].map((x) => `${SKIPPED}${x}`),
        );
    });

    test("agentConfig() rejects docs which are not a bundle", async ({
        page,
    }) => {
        const errors = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            const errors = [];
            for (const docs of [[{ text: "x" }], { tools: [] }]) {
                try {
                    await viewer.agentConfig({
                        name: "webllm",
                        engine: window["__MAKE_ENGINE__"]([]),
                        docs,
                    });

                    errors.push(null);
                } catch (e) {
                    errors.push(e.message ?? `${e}`);
                }
            }

            return errors;
        });

        expect(errors).toEqual([
            "Failed to load `docs`: `docs` must be an object, not an array - pass entries as its `chunks`, beside the `tools` of the packaged bundle",
            "Failed to load `docs`: `tools` must be an object keyed by tool name",
        ]);
    });

    test("arguments are checked against `parameters`", async ({ page }) => {
        await configure(
            page,
            [
                { tool: "lookup", args: {} },
                { tool: "lookup", args: { id: 7 } },
                { text: "Done." },
            ],
            ["lookup"],
        );

        await prompt(page, "Who is customer 7?");
        expect(await toolResults(page)).toEqual([
            { error: "Missing argument `id`" },
            { error: "Argument `id` must be of type string, not `7`" },
        ]);

        expect(await page.evaluate(() => window["__CALLS__"])).toEqual([]);
    });

    test("a string `execute` is imported as a module and shares `state`", async ({
        page,
    }) => {
        const tools = {
            count: {
                description: "Counts its calls.",
                execute: `const next = (state) => (state.count = (state.count ?? 0) + 1);
export default async ({ by }, { state, docs, closed }) => ({
    by,
    count: next(state),
    docs: Object.keys(docs),
    closed: closed.aborted,
});`,
            },
            broken: {
                description: "Exports nothing.",
                execute: "const x = 1;",
            },
        };

        const call = { tool: "count", args: { by: 1 } };
        await configureTools(
            page,
            [call, call, { tool: "broken" }, { text: "Done." }],
            tools,
        );

        await prompt(page, "Count");
        const result = { by: 1, docs: ["tools"], closed: false };
        expect(await toolResults(page)).toEqual([
            { ...result, count: 1 },
            { ...result, count: 2 },
            { error: "The tool's code does not export a function" },
        ]);

        await page.evaluate(() => {
            window["__REQUESTS__"] = [];
        });

        await configureTools(page, [call, { text: "Done." }], tools);
        await prompt(page, "Count again");
        expect(await toolResults(page)).toEqual([{ ...result, count: 3 }]);
    });

    test("an opt-in tool's entitlement is granted only by name", async ({
        page,
    }) => {
        const warnings = collectWarnings(page);
        const tool = { description: "x", execute: "export default () => 1;" };
        const tools = {
            open: { ...tool, entitlement: "safe" },
            risky: { ...tool, entitlement: "danger", opt_in: true },
            always: tool,
        };

        const offered = async (extra) => {
            await configureTools(page, [{ text: "ok" }], tools, extra);
            await prompt(page, "hello");
            return await page.evaluate(() =>
                window["__REQUESTS__"].at(-1).tools.map((x) => x.function.name),
            );
        };

        expect(await offered({})).toEqual(["open", "always"]);
        expect(await offered({ entitlements: ["danger"] })).toEqual([
            "risky",
            "always",
        ]);

        expect(warnings).toEqual([]);
        expect(await offered({ entitlements: ["safe", "typo"] })).toEqual([
            "open",
            "always",
        ]);

        expect(warnings).toEqual([
            "`agentConfig()` was given entitlements which no tool in `docs` names: typo - available entitlements: safe, danger",
        ]);
    });

    test("stop aborts a pending tool call", async ({ page }) => {
        await configure(page, [{ tool: "stuck" }], ["stuck"]);
        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("Run the stuck tool");
        await input.press("Enter");

        const log = page.locator("perspective-viewer #chat_log");
        await expect(log.locator(".chat-tool-chip")).toHaveText("stuck");
        await page.locator("perspective-viewer #chat_stop_button").click();
        await expect(log.locator(".chat-error")).toHaveText("Stopped");
        expect(await page.evaluate(() => window["__ABORTED__"])).toBe(true);
    });

    test("a tool's `entitlement` adds a chip which withholds it", async ({
        page,
    }) => {
        await configure(page, [], ["stuck"]);
        await openWorkspaceTab(page, "chat");
        const chip = page.locator("perspective-viewer .chat-entitlement");
        await expect(
            page.locator("perspective-viewer #chat_input"),
        ).toBeVisible();

        await expect(chip).toHaveCount(0);
        await configure(
            page,
            [
                { tool: "lookup", args: { id: "7" } },
                { text: "Could not look it up." },
            ],
            ["lookup", "flaky", "stuck"],
        );

        await expect(chip).toHaveCount(1);
        await expect(chip).toHaveAttribute("data-entitlement", "app");

        await expect(chip).toHaveAttribute("aria-pressed", "true");
        await expect(chip).toHaveAttribute("title", "lookup, flaky");
        await chip.click();
        await expect(chip).toHaveAttribute("aria-pressed", "false");
        expect(await prompt(page, "Who is customer 7?")).toEqual({
            answer: "Could not look it up.",
        });

        const { requests, calls } = await page.evaluate(() => ({
            requests: window["__REQUESTS__"],
            calls: window["__CALLS__"],
        }));

        const names = requests[0].tools.map((x) => x.function.name);
        expect(names).toEqual(["stuck"]);
        expect(JSON.parse(requests[1].messages.at(-1).content)).toEqual({
            error: "Unknown tool `lookup`",
        });

        expect(calls).toEqual([]);
    });

    test("a tool that resets its own agent ends the turn", async ({ page }) => {
        await configure(
            page,
            [{ tool: "reset" }, { text: "Fresh." }],
            ["reset"],
        );
        await openWorkspaceTab(page, "chat");
        expect(await prompt(page, "Reset yourself")).toEqual({
            error: "Stopped",
        });

        await page.waitForFunction(() => window["__RESET_DONE__"]);
        const log = page.locator("perspective-viewer #chat_log");
        await expect(log.locator(".chat-message")).toHaveCount(0);
        await expect(log.locator(".chat-tool-chip")).toHaveCount(0);
        expect(await prompt(page, "Hello again")).toEqual({ answer: "Fresh." });

        const requests = await page.evaluate(() => window["__REQUESTS__"]);
        expect(requests.length).toEqual(2);
        expect(requests[1].messages.map((x) => x.role)).toEqual(["user"]);
    });
});

async function toolResults(page) {
    const requests = await page.evaluate(() => window["__REQUESTS__"]);
    return requests.slice(1).map((x) => JSON.parse(x.messages.at(-1).content));
}

test.describe("llm-agent request tools", () => {
    test("a GET request expands its URL and returns the selected JSON", async ({
        page,
    }) => {
        const seen = [];
        await page.route("**/__agent__/**", async (route) => {
            seen.push({
                url: route.request().url(),
                method: route.request().method(),
            });

            await route.fulfill({
                json: { entries: [{ level: "error", message: "boom" }] },
            });
        });

        await configureTools(
            page,
            [
                {
                    tool: "logs",
                    args: { request_id: "a/b&c#d' é", tags: ["x", "y z"] },
                },
                { text: "Found it." },
            ],
            {
                logs: {
                    description: "Search logs for one request.",
                    parameters: {
                        type: "object",
                        properties: {
                            request_id: { type: "string" },
                            level: { type: "string" },
                            tags: { type: "array", items: { type: "string" } },
                        },
                        required: ["request_id"],
                    },
                    request: {
                        url: "/__agent__/logs/{request_id}{?level,tags*}",
                        select: "/entries",
                    },
                },
            },
        );

        expect(await prompt(page, "Why did a/b fail?")).toEqual({
            answer: "Found it.",
        });

        expect(seen.length).toEqual(1);
        expect(seen[0].method).toEqual("GET");
        expect(seen[0].url.slice(seen[0].url.indexOf("/__agent__/"))).toEqual(
            "/__agent__/logs/a%2Fb%26c%23d%27%20%C3%A9?tags=x&tags=y%20z",
        );

        expect(await toolResults(page)).toEqual([
            [{ level: "error", message: "boom" }],
        ]);
    });

    test("a POST request sends the arguments its URL doesn't use", async ({
        page,
    }) => {
        const seen = [];
        await page.route("**/__agent__/**", async (route) => {
            const request = route.request();
            seen.push({
                url: request.url(),
                method: request.method(),
                contentType: request.headers()["content-type"],
                apiKey: request.headers()["x-api-key"],
                body: request.postDataJSON(),
            });

            await route.fulfill({ json: { hits: 3 } });
        });

        await configureTools(
            page,
            [
                {
                    tool: "search",
                    args: {
                        index: "logs",
                        query: { match: { level: "error" } },
                        size: 5,
                    },
                },
                { text: "Three hits." },
            ],
            {
                search: {
                    description: "Search an index.",
                    parameters: {
                        type: "object",
                        properties: {
                            index: { type: "string" },
                            query: { type: "object" },
                            size: { type: "integer" },
                        },
                        required: ["index", "query"],
                    },
                    request: {
                        url: "/__agent__/search/{index}",
                        method: "POST",
                        headers: { "x-api-key": "secret" },
                    },
                },
            },
        );

        expect(await prompt(page, "How many errors?")).toEqual({
            answer: "Three hits.",
        });

        expect(seen.length).toEqual(1);
        expect(seen[0].url.endsWith("/__agent__/search/logs")).toBe(true);
        expect(seen[0].method).toEqual("POST");
        expect(seen[0].contentType).toEqual("application/json");
        expect(seen[0].apiKey).toEqual("secret");
        expect(seen[0].body).toEqual({
            query: { match: { level: "error" } },
            size: 5,
        });

        expect(await toolResults(page)).toEqual([{ hits: 3 }]);
    });

    test("text, error statuses and missing arguments reach the model", async ({
        page,
    }) => {
        const seen = [];
        await page.route("**/__agent__/**", async (route) => {
            const url = route.request().url();
            seen.push(url);
            if (url.endsWith("/text")) {
                await route.fulfill({
                    contentType: "text/plain",
                    body: "plain text",
                });
            } else {
                await route.fulfill({
                    status: 404,
                    contentType: "text/plain",
                    body: "no such note",
                });
            }
        });

        await configureTools(
            page,
            [
                { tool: "notes", args: { id: "text" } },
                { tool: "notes", args: { id: "gone" } },
                { tool: "notes", args: {} },
                { text: "Done." },
            ],
            {
                notes: {
                    description: "Read a note.",
                    parameters: {
                        type: "object",
                        properties: { id: { type: "string" } },
                    },
                    request: { url: "/__agent__/notes/{id}" },
                },
            },
        );

        expect(await prompt(page, "Read the notes")).toEqual({
            answer: "Done.",
        });

        const [text, missing, required] = await toolResults(page);
        expect(text).toEqual("plain text");
        expect(missing.error).toMatch(/^HTTP 404( Not Found)?: no such note$/);
        expect(required).toEqual({ error: "Missing argument `id`" });
        expect(seen.length).toEqual(2);
    });

    test("maxLength truncates the result unless it is negative", async ({
        page,
    }) => {
        await page.route("**/__agent__/**", async (route) => {
            await route.fulfill({
                contentType: "text/plain",
                body: "x".repeat(25000),
            });
        });

        await configureTools(
            page,
            [
                { tool: "big_default" },
                { tool: "big_100" },
                { tool: "big_all" },
                { text: "Done." },
            ],
            {
                big_default: {
                    description: "A large response.",
                    request: { url: "/__agent__/big" },
                },
                big_100: {
                    description: "A large response.",
                    request: { url: "/__agent__/big", maxLength: 100 },
                },
                big_all: {
                    description: "A large response.",
                    request: { url: "/__agent__/big", maxLength: -1 },
                },
            },
        );

        expect(await prompt(page, "Fetch everything")).toEqual({
            answer: "Done.",
        });

        expect(await toolResults(page)).toEqual([
            { truncated: true, length: 25000, content: "x".repeat(20000) },
            { truncated: true, length: 25000, content: "x".repeat(100) },
            "x".repeat(25000),
        ]);
    });

    test("agentConfig() skips invalid request tools with a warning", async ({
        page,
    }) => {
        const warnings = collectWarnings(page);
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            const parameters = (...names) => ({
                type: "object",
                properties: Object.fromEntries(
                    names.map((x) => [x, { type: "string" }]),
                ),
            });

            const cases = [
                { execute: () => null, request: { url: "/__agent__/x" } },
                {},
                {
                    request: { url: "/__agent__/{+a}" },
                    parameters: parameters("a"),
                },
                {
                    request: { url: "/__agent__/{a:3}" },
                    parameters: parameters("a"),
                },
                {
                    request: { url: "https://{host}/" },
                    parameters: parameters("host"),
                },
                {
                    request: { url: "https://example.com:{port}/" },
                    parameters: parameters("port"),
                },
                { request: { url: "/__agent__/{a}" } },
                {
                    request: { url: "/__agent__/{a}" },
                    parameters: parameters("a", "b"),
                },
                { request: { url: "/__agent__/x", select: "entries" } },
                { request: { url: "/__agent__/x", maxLength: 0 } },
                { request: { url: "/__agent__/x", maxLength: 1.5 } },
                { request: { url: "/__agent__/x", maxLength: false } },
                { request: { url: "/__agent__/x", maxLength: Infinity } },
                { request: { url: "/__agent__/x", methd: "POST" } },
            ];

            for (const x of cases) {
                await viewer.agentConfig({
                    name: "webllm",
                    engine: window["__MAKE_ENGINE__"]([]),
                    docs: { tools: { logs: { description: "x", ...x } } },
                });
            }
        });

        const expressions =
            "expressions are `{a,b}`, `{/a,b}`, `{?a,b}` or `{&a,b}`, and a name may end in `*`";
        const origin =
            "Tool `logs`: `url` must start with `http://` or `https://` and a literal host, or with a single `/`";
        const maxLength =
            "expected `maxLength` to be a nonzero integer, negative for unlimited";

        expect(
            warnings
                .filter((x) => x.startsWith(SKIPPED))
                .map((x) => x.slice(SKIPPED.length)),
        ).toEqual([
            "Tool `logs` must have exactly one of `execute` or `request`",
            "Tool `logs` must have exactly one of `execute` or `request`",
            `Tool \`logs\`: unsupported \`url\` expression \`{+a}\` - ${expressions}`,
            `Tool \`logs\`: unsupported \`url\` expression \`{a:3}\` - ${expressions}`,
            origin,
            origin,
            "Tool `logs`: `url` variable `a` is not a property in `parameters`",
            "Tool `logs`: property `b` in `parameters` is not in `url`, so a `GET` request would never send it",
            "Tool `logs`: `select` must be a JSON Pointer, empty or starting with `/`, not `entries`",
            `Tool \`logs\`: invalid \`request\` - invalid value: integer \`0\`, ${maxLength}`,
            `Tool \`logs\`: invalid \`request\` - invalid value: floating point \`1.5\`, ${maxLength}`,
            `Tool \`logs\`: invalid \`request\` - invalid type: boolean \`false\`, ${maxLength}`,
            `Tool \`logs\`: invalid \`request\` - invalid value: floating point \`inf\`, ${maxLength}`,
            "Tool `logs`: invalid `request` - unknown field `methd`, expected one of `url`, `method`, `headers`, `credentials`, `select`, `maxLength`",
        ]);
    });

    test("stop aborts a pending request", async ({ page }) => {
        let onRoute;
        const routed = new Promise((resolve) => {
            onRoute = resolve;
        });

        await page.route("**/__agent__/**", (route) => onRoute(route));

        await configureTools(page, [{ tool: "hang" }], {
            hang: {
                description: "Never answers.",
                request: { url: "/__agent__/hang" },
            },
        });

        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("Fetch the slow thing");
        await input.press("Enter");
        await routed;

        const failed = page.waitForEvent("requestfailed", (x) =>
            x.url().includes("/__agent__/hang"),
        );

        await page.locator("perspective-viewer #chat_stop_button").click();
        const log = page.locator("perspective-viewer #chat_log");
        await expect(log.locator(".chat-error")).toHaveText("Stopped");
        await failed;
    });
});
