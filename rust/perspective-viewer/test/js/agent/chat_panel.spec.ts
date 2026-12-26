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

// The chat sidebar tab (feature `llm-agent`), driven through the same fake
// OpenAI-compatible engine as `agent.spec.ts`. The chat panel is a pure view
// over the shared agent slot, so the transcript must survive tab switches.

import {
    test,
    expect,
    compareInnerHTMLToSnapshot,
    openWorkspaceTab,
} from "../helpers.ts";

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

                        if (step.hang) {
                            return await new Promise(() => {});
                        }

                        // `{stream: [...]}` returns the WebLLM `stream:
                        // true` shape - an async iterable of chunk deltas.
                        // A `{gate: "name"}` delta pauses the stream until
                        // the test calls `window[name]()`; `{hang: true}`
                        // never resumes (Stop-mid-stream tests).
                        if (step.stream) {
                            const deltas = step.stream;
                            return {
                                [Symbol.asyncIterator]: async function* () {
                                    for (const delta of deltas) {
                                        if (delta.gate) {
                                            await new Promise((resolve) => {
                                                window[delta.gate] = resolve;
                                            });
                                        } else if (delta.hang) {
                                            await new Promise(() => {});
                                        } else {
                                            yield {
                                                choices: [{ delta }],
                                            };
                                        }
                                    }
                                },
                            };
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
    });
});

async function configure(page, script, extra = {}) {
    await page.evaluate(
        async ({ script, extra }) => {
            const viewer = document.querySelector("perspective-viewer");
            await viewer.agentConfig({
                name: "webllm",
                model: "fake-model",
                docs: fetch(
                    "/rust/perspective-viewer/dist/docs/perspective-docs.json",
                ),
                engine: window["__MAKE_ENGINE__"](script),
                ...extra,
            });
        },
        { script, extra },
    );
}

async function send(page, prompt) {
    const input = page.locator("perspective-viewer #chat_input");
    await input.fill(prompt);
    await input.press("Enter");
}

async function entitlement_states(page) {
    return await page
        .locator("perspective-viewer .chat-entitlement")
        .evaluateAll((xs) =>
            xs.map((x) => [
                x.getAttribute("data-entitlement"),
                x.getAttribute("aria-pressed"),
            ]),
        );
}

test.describe("llm-agent chat panel", () => {
    test("chat tab is hidden until agentConfig() is called", async ({
        page,
    }) => {
        await openWorkspaceTab(page, "tables");
        const tab = page.locator("perspective-viewer #workspace_chat_tab");
        await expect(
            page.locator("perspective-viewer #workspace_tables_tab"),
        ).toBeVisible();

        await expect(tab).toHaveCount(0);
        await configure(page, []);
        await expect(tab).toBeVisible();
        await expect(
            page.locator("perspective-viewer #chat_tabbar_tab"),
        ).toHaveCount(0);
    });

    test("sending a prompt renders the transcript and applies the config", async ({
        page,
    }) => {
        await configure(page, [
            { tool: "get_schema" },
            {
                tool: "set_view_config",
                args: { config: { group_by: ["State"], columns: ["Sales"] } },
            },
            { text: "Grouped by state." },
        ]);

        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("Show me sales by state");
        await input.press("Enter");

        const log = page.locator("perspective-viewer #chat_log");
        await expect(
            log.locator(".chat-assistant:not(.chat-pending)"),
        ).toHaveText("Grouped by state.", { timeout: 10000 });

        await compareInnerHTMLToSnapshot(log);

        const config = await page.evaluate(async () => {
            return await document.querySelector("perspective-viewer").save();
        });

        expect(config.group_by).toEqual(["State"]);
        expect(config.columns).toEqual(["Sales"]);
    });

    test("stop cancels an in-flight turn", async ({ page }) => {
        await configure(page, [{ hang: true }]);
        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("This will hang");
        await input.press("Enter");

        const log = page.locator("perspective-viewer #chat_log");
        await expect(log.locator(".chat-pending")).toBeVisible();
        await page.locator("perspective-viewer #chat_stop_button").click();
        await expect(log.locator(".chat-error")).toHaveText("Stopped");
        await compareInnerHTMLToSnapshot(log, ["stopped"]);
        await expect(input).toBeEnabled();
    });

    test("streamed text renders incrementally", async ({ page }) => {
        await configure(page, [
            {
                stream: [
                    { role: "assistant" },
                    { content: "**Str" },
                    { gate: "__RELEASE__" },
                    { content: "eaming** done" },
                ],
            },
        ]);

        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("Stream it");
        await input.press("Enter");

        // The partial text is visible BEFORE the stream completes...
        const log = page.locator("perspective-viewer #chat_log");
        await expect(log.locator(".chat-streaming")).toContainText("Str");
        await page.waitForFunction(() => window["__RELEASE__"]);
        await page.evaluate(() => window["__RELEASE__"]());

        // ...and the final entry is markdown-rendered from the full fold.
        const message = log.locator(
            ".chat-assistant:not(.chat-pending):not(.chat-streaming)",
        );

        await expect(message).toHaveText("Streaming done");
        await compareInnerHTMLToSnapshot(log, ["final"]);
    });

    test("reasoning follows its tail until the reader scrolls away", async ({
        page,
    }) => {
        // Enough lines to overflow the capped body twice over.
        const bulk = (n) =>
            Array.from({ length: n }, (_, i) => `thought ${i}`).join("\n");

        await configure(page, [
            {
                stream: [
                    { reasoning_content: bulk(40) },
                    { gate: "__MORE__" },
                    { reasoning_content: "\n" + bulk(40) },
                    { gate: "__DONE__" },
                    { content: "Finished." },
                ],
            },
        ]);

        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("Think at length");
        await input.press("Enter");

        const body = page.locator(
            "perspective-viewer .chat-streaming .chat-reasoning-body",
        );

        await expect(body).toContainText("thought 39");

        // Pinned at the tail: appending scrolls to the new bottom.
        await page.waitForFunction(() => window["__MORE__"]);
        await page.evaluate(() => window["__MORE__"]());
        await expect
            .poll(async () =>
                body.evaluate(
                    (x) => x.scrollHeight - x.scrollTop - x.clientHeight,
                ),
            )
            .toBeLessThan(24);

        // Scroll away, and the next delta must NOT yank the view back.
        await body.evaluate((x) => x.scrollTo({ top: 0 }));
        await page.waitForFunction(() => window["__DONE__"]);
        await page.evaluate(() => window["__DONE__"]());
        await expect(
            page.locator(
                "perspective-viewer .chat-assistant:not(.chat-pending):not(.chat-streaming)",
            ),
        ).toContainText("Finished.");

        expect(
            await page
                .locator("perspective-viewer .chat-reasoning-body")
                .evaluate((x) => x.scrollTop),
        ).toBeLessThan(24);
    });

    test("reasoning streamed under either field name folds into one block", async ({
        page,
    }) => {
        await configure(page, [
            {
                stream: [
                    { role: "assistant" },
                    { reasoning_content: "th" },
                    { reasoning: "ink" },
                    { content: "Hel" },
                    { content: "lo", reasoning: "" },
                ],
            },
        ]);

        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("Think");
        await input.press("Enter");

        const message = page.locator(
            "perspective-viewer .chat-assistant:not(.chat-pending):not(.chat-streaming)",
        );

        await expect(message).toContainText("Hello");
        await expect(
            page.locator("perspective-viewer .chat-reasoning-body"),
        ).toHaveText("think");
    });

    test("interleaved tool-call fragments assemble by index and both calls run", async ({
        page,
    }) => {
        const call = (index, fields) => ({
            tool_calls: [{ index, ...fields }],
        });

        await configure(page, [
            {
                stream: [
                    call(0, {
                        id: "c0",
                        function: { name: "get_schema", arguments: "" },
                    }),
                    call(1, {
                        id: "c1",
                        function: {
                            name: "set_view_config",
                            arguments: '{"config":{"group_by":["Sta',
                        },
                    }),
                    call(1, { function: { arguments: 'te"]}}' } }),
                ],
            },
            { text: "Grouped." },
        ]);

        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("Group by state");
        await input.press("Enter");

        await expect(
            page.locator(
                "perspective-viewer .chat-assistant:not(.chat-pending):not(.chat-streaming)",
            ),
        ).toHaveText("Grouped.", { timeout: 10000 });

        const config = await page.evaluate(async () => {
            return await document.querySelector("perspective-viewer").save();
        });

        expect(config.group_by).toEqual(["State"]);
        const requests = await page.evaluate(() => window["__REQUESTS__"]);
        const assistant = requests[1].messages.find(
            (x) => x.role === "assistant",
        );

        expect(
            assistant.tool_calls.map((x) => [
                x.id,
                x.type,
                x.function.name,
                x.function.arguments,
            ]),
        ).toEqual([
            ["c0", "function", "get_schema", ""],
            [
                "c1",
                "function",
                "set_view_config",
                '{"config":{"group_by":["State"]}}',
            ],
        ]);
    });

    for (const field of ["reasoning_content", "reasoning"]) {
        test(`${field} is never sent back to the model`, async ({ page }) => {
            await configure(page, [
                {
                    stream: [
                        { [field]: "secret thought" },
                        {
                            tool_calls: [
                                {
                                    index: 0,
                                    id: "c0",
                                    function: {
                                        name: "get_schema",
                                        arguments: "{}",
                                    },
                                },
                            ],
                        },
                    ],
                },
                { text: "Done." },
            ]);

            await openWorkspaceTab(page, "chat");
            const input = page.locator("perspective-viewer #chat_input");
            await input.fill("Think then act");
            await input.press("Enter");

            await expect(
                page.locator(
                    "perspective-viewer .chat-assistant:not(.chat-pending):not(.chat-streaming)",
                ),
            ).toHaveText("Done.", { timeout: 10000 });

            const requests = await page.evaluate(() => window["__REQUESTS__"]);
            expect(requests).toHaveLength(2);
            expect(JSON.stringify(requests[1])).not.toContain("secret thought");
        });
    }

    test("a failed tool call renders an error chip with the failure in its tooltip", async ({
        page,
    }) => {
        await configure(page, [
            {
                tool: "set_view_config",
                args: { config: { expressions: { Bad: '"Sales" +' } } },
            },
            { text: "That expression is invalid." },
        ]);

        await openWorkspaceTab(page, "chat");
        const input = page.locator("perspective-viewer #chat_input");
        await input.fill("Add a computed column");
        await input.press("Enter");

        const log = page.locator("perspective-viewer #chat_log");
        await expect(
            log.locator(".chat-assistant:not(.chat-pending)"),
        ).toHaveText("That expression is invalid.");

        await compareInnerHTMLToSnapshot(log);
    });
});

test.describe("llm-agent chat entitlements and reset", () => {
    test("entitlement toggles list only the host grant", async ({ page }) => {
        await configure(page, []);
        await openWorkspaceTab(page, "chat");
        await expect(
            page.locator("perspective-viewer .chat-entitlement"),
        ).toHaveCount(4);

        expect(await entitlement_states(page)).toEqual([
            ["read_view", "true"],
            ["configure_view", "true"],
            ["manage_layout", "true"],
            ["read_docs", "true"],
        ]);

        await configure(page, [], {
            entitlements: [
                "execute_code",
                "configure_view",
                "read_view",
                "configure_view",
            ],
        });

        await expect(
            page.locator(
                'perspective-viewer .chat-entitlement[data-entitlement="execute_code"]',
            ),
        ).toHaveCount(1);

        expect(await entitlement_states(page)).toEqual([
            ["read_view", "true"],
            ["configure_view", "true"],
            ["execute_code", "true"],
        ]);
    });

    for (const open_first of [true, false]) {
        test(`a docs function is called once when the panel shows, ${open_first ? "already open" : "opened later"}`, async ({
            page,
        }) => {
            const lazy = () =>
                page.evaluate(async () => {
                    const viewer = document.querySelector("perspective-viewer");
                    window["__DOCS_CALLS__"] = 0;
                    await viewer.agentConfig({
                        name: "webllm",
                        docs: () => {
                            window["__DOCS_CALLS__"]++;
                            return fetch(
                                "/rust/perspective-viewer/dist/docs/perspective-docs.json",
                            );
                        },
                        engine: window["__MAKE_ENGINE__"]([{ text: "ok" }]),
                    });
                });

            const calls = () => page.evaluate(() => window["__DOCS_CALLS__"]);
            if (open_first) {
                await configure(page, []);
                await openWorkspaceTab(page, "chat");
                await lazy();
            } else {
                await lazy();
                expect(await calls()).toBe(0);
                await openWorkspaceTab(page, "chat");
            }

            await expect(
                page.locator("perspective-viewer #chat_docs_status"),
            ).toHaveAttribute("data-loaded", "true");

            await expect(
                page.locator("perspective-viewer .chat-entitlement").first(),
            ).toBeVisible();

            await send(page, "hello");
            await expect(
                page.locator("perspective-viewer .chat-assistant"),
            ).toHaveText("ok");

            expect(await calls()).toBe(1);
        });
    }

    test("switching an entitlement off withholds its tools from the next request", async ({
        page,
    }) => {
        await configure(page, [{ text: "Done." }]);
        await openWorkspaceTab(page, "chat");
        const chip = page.locator(
            'perspective-viewer .chat-entitlement[data-entitlement="configure_view"]',
        );

        await chip.click();
        await expect(chip).toHaveAttribute("aria-pressed", "false");
        await send(page, "hello");
        const log = page.locator("perspective-viewer #chat_log");
        await expect(
            log.locator(".chat-assistant:not(.chat-pending)"),
        ).toHaveText("Done.", { timeout: 10000 });

        const requests = await page.evaluate(() => window["__REQUESTS__"]);
        const names = requests[0].tools.map((x) => x.function.name);
        expect(names).not.toContain("set_view_config");
        expect(names).toContain("get_schema");
    });

    test("a call to a switched-off tool is refused", async ({ page }) => {
        await configure(page, [
            {
                tool: "set_view_config",
                args: { config: { group_by: ["State"] } },
            },
            { text: "Configuring is switched off." },
        ]);

        const before = await page.evaluate(async () => {
            return await document.querySelector("perspective-viewer").save();
        });

        await openWorkspaceTab(page, "chat");
        await page
            .locator(
                'perspective-viewer .chat-entitlement[data-entitlement="configure_view"]',
            )
            .click();

        await send(page, "Group by state");
        const log = page.locator("perspective-viewer #chat_log");
        await expect(
            log.locator(".chat-assistant:not(.chat-pending)"),
        ).toHaveText("Configuring is switched off.", { timeout: 10000 });

        await expect(log.locator(".chat-tool-chip")).toHaveCount(0);
        const requests = await page.evaluate(() => window["__REQUESTS__"]);
        const result = requests[1].messages.find((x) => x.role === "tool");
        expect(result.content).toContain("Unknown tool `set_view_config`");
        const after = await page.evaluate(async () => {
            return await document.querySelector("perspective-viewer").save();
        });

        expect(after.group_by).toEqual(before.group_by);
    });

    test("Reset is disabled on an empty conversation and controls are disabled while a turn runs", async ({
        page,
    }) => {
        await configure(page, [{ hang: true }]);
        await openWorkspaceTab(page, "chat");
        const reset = page.locator("perspective-viewer #chat_reset_button");
        const chips = page.locator("perspective-viewer .chat-entitlement");
        await expect(reset).toBeDisabled();
        for (const chip of await chips.all()) {
            await expect(chip).toBeEnabled();
        }

        await send(page, "This will hang");
        const log = page.locator("perspective-viewer #chat_log");
        await expect(log.locator(".chat-pending")).toBeVisible();
        await expect(reset).toBeDisabled();
        for (const chip of await chips.all()) {
            await expect(chip).toBeDisabled();
        }

        await page.locator("perspective-viewer #chat_stop_button").click();
        await expect(log.locator(".chat-error")).toHaveText("Stopped");
        await expect(reset).toBeEnabled();
        for (const chip of await chips.all()) {
            await expect(chip).toBeEnabled();
        }
    });

    test("agentConfig() turns every entitlement back on", async ({ page }) => {
        await configure(page, []);
        await openWorkspaceTab(page, "chat");
        const chip = page.locator(
            'perspective-viewer .chat-entitlement[data-entitlement="manage_layout"]',
        );

        await chip.click();
        await expect(chip).toHaveAttribute("aria-pressed", "false");
        await configure(page, []);
        await expect(chip).toHaveAttribute("aria-pressed", "true");
        expect(await entitlement_states(page)).toEqual([
            ["read_view", "true"],
            ["configure_view", "true"],
            ["manage_layout", "true"],
            ["read_docs", "true"],
        ]);
    });

    test("with every entitlement off the request carries no tools", async ({
        page,
    }) => {
        await configure(page, [{ text: "Just chatting." }], {
            entitlements: ["configure_view", "manage_layout"],
        });

        await openWorkspaceTab(page, "chat");
        const chips = page.locator("perspective-viewer .chat-entitlement");
        for (const chip of await chips.all()) {
            await chip.click();
            await expect(chip).toHaveAttribute("aria-pressed", "false");
        }

        await send(page, "hello");
        const log = page.locator("perspective-viewer #chat_log");
        await expect(
            log.locator(".chat-assistant:not(.chat-pending)"),
        ).toHaveText("Just chatting.", { timeout: 10000 });

        const requests = await page.evaluate(() => window["__REQUESTS__"]);
        expect("tools" in requests[0]).toBe(false);
    });

    test("Reset clears the conversation and keeps the toggles", async ({
        page,
    }) => {
        await configure(page, [{ text: "First." }, { text: "Second." }]);
        await openWorkspaceTab(page, "chat");
        await send(page, "one");
        const log = page.locator("perspective-viewer #chat_log");
        await expect(
            log.locator(".chat-assistant:not(.chat-pending)"),
        ).toHaveText("First.", { timeout: 10000 });

        const chip = page.locator(
            'perspective-viewer .chat-entitlement[data-entitlement="manage_layout"]',
        );

        await chip.click();
        const reset = page.locator("perspective-viewer #chat_reset_button");
        await reset.click();
        await expect(log.locator(".chat-message")).toHaveCount(0);
        await expect(reset).toBeDisabled();
        await expect(chip).toHaveAttribute("aria-pressed", "false");
        await send(page, "two");
        await expect(
            log.locator(".chat-assistant:not(.chat-pending)"),
        ).toHaveText("Second.");

        const requests = await page.evaluate(() => window["__REQUESTS__"]);
        expect(requests[1].messages.map((x) => x.role)).toEqual([
            "system",
            "user",
        ]);

        expect(requests[1].tools.map((x) => x.function.name)).not.toContain(
            "add_panel",
        );
    });
});
