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

// Regression spec for the STUCK "updating" spinner

import { test, expect } from "@perspective-dev/test";
import { PageView } from "@perspective-dev/test";
import type { Page } from "@playwright/test";
import { INACTIVE_DRAG, localDrag } from "../dragdrop/dragdrop_test_utils";

const TABLE = "load-viewer-csv";

async function goto(page: Page, path: string) {
    await page.goto(path);
    await page.evaluate(async () => {
        while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
}

async function open_settings(page: Page, selector = "perspective-viewer") {
    await page.evaluate(async (sel) => {
        await (document.querySelector(sel) as any).toggleConfig(true);
    }, selector);
}

async function assert_settled(page: Page, selector = "perspective-viewer") {
    await page.evaluate(async (sel) => {
        await (document.querySelector(sel) as any).flush();
    }, selector);

    const status = page.locator(`${selector} #status_reconnect`);
    await expect(status).not.toHaveClass(/updating/);
    await page.waitForTimeout(400);
    await expect(status).not.toHaveClass(/updating/);
}

test.describe("StatusIndicator 'updating' settles", () => {
    test("after a drag/drop config commit (T1)", async ({ page }) => {
        await goto(
            page,
            "/rust/perspective-viewer/test/html/column-settings-enabled.html",
        );
        const view = new PageView(page);
        await view.restore({ settings: true, columns: ["Sales", "Profit"] });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );
        const source = view.container.locator(INACTIVE_DRAG).first();
        const target = view.container.locator("#group_by");
        await localDrag(page, source, target);
        await configUpdated();

        const config = await view.save();
        expect(config.group_by).toEqual(["Category"]);
        await assert_settled(page);
    });

    test("after a burst of un-awaited config commits (T2)", async ({
        page,
    }) => {
        await goto(page, "/rust/perspective-viewer/test/html/superstore.html");
        await open_settings(page);
        await page.evaluate(() => {
            const viewer = document.querySelector("perspective-viewer") as any;
            const groups = ["State", "City", "Region", "Category"];
            for (let i = 0; i < 8; i++) {
                void viewer.restore({ group_by: [groups[i % groups.length]] });
            }
        });

        await assert_settled(page);
    });

    test("after a table-binding restore (commit_table_defaults) (T4)", async ({
        page,
    }) => {
        await goto(page, "/rust/perspective-viewer/test/html/superstore.html");
        await open_settings(page);
        await page.evaluate(async (table) => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.restore({ table, group_by: ["State"] });
        }, TABLE);

        await assert_settled(page);
    });

    test("across panel switches (T5)", async ({ page }) => {
        await goto(page, "/rust/perspective-viewer/test/html/superstore.html");
        await open_settings(page);
        await page.evaluate(async (table) => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.addPanel({ table, group_by: ["Region"] });
        }, TABLE);

        const names = await page.evaluate(() => {
            const viewer = document.querySelector("perspective-viewer") as any;
            return viewer.getPanelNames();
        });

        for (const name of [names[1], names[0], names[1]]) {
            await page.evaluate(
                (name) =>
                    (
                        document.querySelector("perspective-viewer") as any
                    ).setActivePanel(name),
                name,
            );
            await assert_settled(page);
        }
    });

    test("after a rejected restore (T6)", async ({ page }) => {
        await goto(page, "/rust/perspective-viewer/test/html/superstore.html");
        await open_settings(page);
        const status = page.locator("perspective-viewer #status_reconnect");
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            try {
                await viewer.restore({
                    expressions: { broken: 'upper("Sales")' },
                });
            } catch {}
        });

        await expect(status).not.toHaveClass(/errored/);
        await assert_settled(page);
    });

    test("a hidden (paused) commit still dispatches config-update and flush resolves (T7)", async ({
        page,
    }) => {
        await goto(page, "/rust/perspective-viewer/test/html/superstore.html");
        await open_settings(page);
        const view = new PageView(page);
        const configUpdated = await view.getEventListener(
            "perspective-config-update",
            { timeout: 10_000 },
        );

        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            viewer.style.display = "none";
            await new Promise((x) => setTimeout(x, 100));
            await viewer.restore({ group_by: ["Region"] });
        });

        expect(await configUpdated()).toBe(true);
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.flush();
            viewer.style.display = "";
        });

        await assert_settled(page);
    });

    test("a view-SKIP commit still dispatches config-update (T8)", async ({
        page,
    }) => {
        await goto(page, "/rust/perspective-viewer/test/html/superstore.html");
        await open_settings(page);
        const view = new PageView(page);
        await view.restore({ group_by: ["State"], title: "A" });
        await assert_settled(page);
        const configUpdated = await view.getEventListener(
            "perspective-config-update",
            { timeout: 10_000 },
        );
        await view.restore({ group_by: ["State"], title: "B" });
        expect(await configUpdated()).toBe(true);
        expect((await view.save()).title).toBe("B");
        await assert_settled(page);
    });
});

test.describe("StatusIndicator while the status bar is hidden", () => {
    async function restore_recording_status(
        page: Page,
        rename: boolean,
        options: Record<string, unknown> = {},
        table = TABLE,
    ) {
        return await page.evaluate(
            async ({ rename, options, table }) => {
                const viewer = document.querySelector(
                    "perspective-viewer",
                )! as any;

                await viewer.restore({ settings: false });
                await viewer.flush();
                const config = await viewer.saveWorkspace();
                const [id] = Object.keys(config.panels);
                const next = rename ? "renamed" : id;
                const seen = { docked: false, updating: false };
                const sample = () => {
                    const bar = viewer.shadowRoot.querySelector("#status_bar");
                    seen.docked ||= !bar.classList.contains("floating");
                    seen.updating ||= [
                        ...viewer.querySelectorAll("perspective-viewer-tab"),
                    ].some((tab: any) =>
                        tab.shadowRoot.querySelector(
                            ".psp-tab-status-updating.updating",
                        ),
                    );
                };

                const observer = new MutationObserver(sample);
                const init = {
                    attributes: true,
                    childList: true,
                    subtree: true,
                };

                observer.observe(viewer.shadowRoot, init);
                let is_running = true;
                const poll = () => {
                    sample();
                    if (is_running) {
                        requestAnimationFrame(poll);
                    }
                };

                poll();
                await viewer.restoreWorkspace(
                    {
                        panels: {
                            [next]: {
                                ...config.panels[id],
                                table,
                                group_by: ["State"],
                            },
                        },
                        layout: { type: "tab-layout", tabs: [next] },
                    },
                    options,
                );

                await viewer.flush();
                await new Promise((x) => requestAnimationFrame(x));
                is_running = false;
                observer.disconnect();
                const bar = viewer.shadowRoot.querySelector("#status_bar");
                return {
                    ...seen,
                    ends_docked: !bar.classList.contains("floating"),
                };
            },
            { rename, options, table },
        );
    }

    test.beforeEach(async ({ page }) => {
        await goto(page, "/rust/perspective-viewer/test/html/superstore.html");
    });

    for (const rename of [false, true]) {
        test(`restoreWorkspace shows its status in the tab, with ${rename ? "new" : "the same"} panel ids`, async ({
            page,
        }) => {
            expect(await restore_recording_status(page, rename)).toEqual({
                docked: false,
                updating: true,
                ends_docked: false,
            });
        });
    }

    test("a panel left pending by restoreWorkspace docks the status bar", async ({
        page,
    }) => {
        const status = await restore_recording_status(
            page,
            false,
            { wait_for_table: true },
            "missing-table",
        );

        expect(status.ends_docked).toBe(true);
    });
});
