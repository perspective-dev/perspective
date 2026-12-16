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

import {
    test,
    expect,
    DEFAULT_CONFIG,
    compareContentsToSnapshot,
    getShadowContents,
} from "../helpers.ts";

const get_contents = getShadowContents;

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
        });
    });
});

test.describe("Filter Config", () => {
    test("not_in > renders filtered results correctly", async ({ page }) => {
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            await viewer.restore({
                group_by: ["State"],
                columns: ["Sales"],
                settings: true,
                filter: [
                    ["State", "not in", ["California", "Texas", "New York"]],
                ],
            });
        });

        const contents = await get_contents(page);

        await compareContentsToSnapshot(contents);
    });

    test("in > generates correct config from dropdown selection", async ({
        page,
    }) => {
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            await viewer.restore({
                group_by: ["State"],
                columns: ["Sales"],
                settings: true,
                filter: [["State", "in", []]],
            });

            const filter = viewer.shadowRoot.querySelector(
                ".pivot-column input[type=search]",
            );
            filter.value = "C";
            const event = new Event("input", {
                bubbles: true,
                cancelable: true,
            });

            filter.dispatchEvent(event);
        });

        const elem = await page.waitForSelector("perspective-dropdown");
        await page.evaluate((elem) => {
            let node = elem.shadowRoot.querySelector("span:first-of-type");
            var clickEvent = document.createEvent("MouseEvents");
            clickEvent.initEvent("mousedown", true, true);
            node.dispatchEvent(clickEvent);
        }, elem);

        const config = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            await viewer.flush();
            return await viewer.save();
        });

        expect(config).toEqual({
            ...DEFAULT_CONFIG,
            columns: ["Sales"],
            filter: [["State", "in", ["California"]]],
            group_by: ["State"],
            plugin: "Debug",
            settings: true,
        });

        const contents = await get_contents(page);
        await compareContentsToSnapshot(contents);
    });

    test("numeric input > appends digits without re-rendering on trailing zeroes", async ({
        page,
    }) => {
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            await viewer.restore({
                filter: [["Sales", ">", 1.1]],
                settings: true,
            });
        });

        const numFilter = page.locator("perspective-viewer input.num-filter");
        await numFilter.focus();
        await numFilter.pressSequentially("0001");
        await numFilter.blur();

        const value = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            await viewer.flush();
            return viewer.shadowRoot.querySelector("input.num-filter").value;
        });

        expect(value).toEqual("1.10001");
        const contents = await get_contents(page);
        await compareContentsToSnapshot(contents);
    });

    test.describe("string autocomplete", () => {
        const search = (page) =>
            page.locator("perspective-viewer input[type=search]");

        const dropdown = (page) => page.locator("perspective-dropdown");

        async function saved_filter(page) {
            return await page.evaluate(async () => {
                const viewer = document.querySelector("perspective-viewer");
                await viewer.flush();
                return (await viewer.save()).filter;
            });
        }

        test.beforeEach(async ({ page }) => {
            await page.evaluate(async () => {
                const viewer = document.querySelector("perspective-viewer");
                const table = await window["__TEST_WORKER__"].table([
                    { area: "EE" },
                    { area: "LT" },
                    { area: "LV" },
                ]);

                await viewer.load(table);
                await viewer.restore({
                    plugin: "Debug",
                    settings: true,
                    filter: [["area", "==", ""]],
                });
            });
        });

        test("Enter after typing an exact value keeps it", async ({ page }) => {
            await search(page).focus();
            await search(page).pressSequentially("L");
            await expect(dropdown(page)).toBeVisible();
            await search(page).pressSequentially("V");
            await expect(dropdown(page)).toBeHidden();
            await search(page).press("Enter");
            expect(await saved_filter(page)).toEqual([["area", "==", "LV"]]);
            await expect(search(page)).toHaveValue("LV");
        });

        test("ArrowDown after typing an exact value is a no-op", async ({
            page,
        }) => {
            await search(page).focus();
            await search(page).pressSequentially("LV");
            await expect(dropdown(page)).toBeHidden();
            await search(page).press("ArrowDown");
            expect(await saved_filter(page)).toEqual([["area", "==", "LV"]]);
            await expect(search(page)).toHaveValue("LV");
        });

        test("a slow value fetch answers only the latest input", async ({
            page,
        }) => {
            await page.evaluate(async () => {
                const perspective = (
                    await import(
                        "/node_modules/@perspective-dev/client/dist/cdn/perspective.js" as any
                    )
                ).default;

                const gate = { count: 0, slow: false };
                let chain = Promise.resolve();
                let proxy: any;
                const worker = (window as any).__TEST_WORKER__;
                const session = worker.new_proxy_session((bytes: Uint8Array) =>
                    proxy.handle_response(bytes),
                );

                proxy = await perspective.make_client(
                    async (bytes: Uint8Array) => {
                        const copy = bytes.slice();
                        chain = chain.then(async () => {
                            gate.count += 1;
                            if (gate.slow) {
                                await new Promise((x) => setTimeout(x, 100));
                            }

                            await session.handle_request(copy);
                        });
                    },
                );

                (window as any).__DRAIN__ = async () => {
                    let seen: number;
                    do {
                        seen = gate.count;
                        await chain;
                        await new Promise((x) => setTimeout(x, 100));
                    } while (seen !== gate.count);
                };

                await worker.table(
                    [{ area: "EE" }, { area: "LT" }, { area: "LV" }],
                    { name: "slow-areas" },
                );

                document.querySelector("perspective-viewer")!.remove();
                const viewer = document.createElement(
                    "perspective-viewer",
                ) as any;

                document.body.append(viewer);
                await viewer.load(proxy);
                await viewer.restore({
                    table: "slow-areas",
                    plugin: "Debug",
                    settings: true,
                    filter: [["area", "==", ""]],
                });

                await viewer.flush();
                gate.slow = true;
            });

            await search(page).focus();
            const open = await page.evaluate(async () => {
                const viewer = document.querySelector(
                    "perspective-viewer",
                ) as any;

                const input = viewer.shadowRoot.querySelector(
                    "input[type=search]",
                ) as HTMLInputElement;

                const type = (value: string) => {
                    input.value = value;
                    input.dispatchEvent(
                        new InputEvent("input", { bubbles: true }),
                    );
                };

                const shown = new Promise<void>((resolve) => {
                    const observer = new MutationObserver(() => {
                        if (viewer.querySelector("perspective-dropdown")) {
                            observer.disconnect();
                            type("LV");
                            resolve();
                        }
                    });

                    observer.observe(viewer, { childList: true });
                });

                type("L");
                await shown;
                await (window as any).__DRAIN__();
                await viewer.flush();
                return viewer.querySelector("perspective-dropdown") !== null;
            });

            expect(open).toBe(false);
            expect(await saved_filter(page)).toEqual([["area", "==", "LV"]]);
        });

        test("Enter on a visible list accepts the highlighted suggestion", async ({
            page,
        }) => {
            await search(page).focus();
            await search(page).pressSequentially("L");
            const highlighted = await page
                .locator("perspective-dropdown span.selected")
                .textContent();

            await search(page).press("Enter");
            expect(await saved_filter(page)).toEqual([
                ["area", "==", highlighted],
            ]);

            await expect(dropdown(page)).toBeHidden();
        });

        test("Tab dismisses the list without accepting", async ({ page }) => {
            await search(page).focus();
            await search(page).pressSequentially("L");
            await expect(dropdown(page)).toBeVisible();
            await search(page).press("Tab");
            await expect(dropdown(page)).toBeHidden();
            expect(await saved_filter(page)).toEqual([["area", "==", "L"]]);
        });

        test("in > Enter after an exact last token keeps it", async ({
            page,
        }) => {
            await page.evaluate(async () => {
                const viewer = document.querySelector("perspective-viewer");
                await viewer.restore({ filter: [["area", "in", []]] });
            });

            await search(page).focus();
            await search(page).pressSequentially("E");
            await expect(dropdown(page)).toBeVisible();
            await search(page).pressSequentially("E");
            await expect(dropdown(page)).toBeHidden();
            await search(page).press("Enter");
            expect(await saved_filter(page)).toEqual([["area", "in", ["EE"]]]);
        });
    });
});

test.describe("Completion dropdown placement", () => {
    test("the column dropdown of a 400-column table opened from the filter slot stays inside the viewport", async ({
        page,
    }) => {
        await page.evaluate(async () => {
            const schema = Object.fromEntries(
                Array.from({ length: 400 }, (_, i) => [
                    `c_${String(i).padStart(3, "0")}`,
                    "float",
                ]),
            );

            await window["__TEST_WORKER__"].table(schema, { name: "wide" });
            const viewer = document.querySelector("perspective-viewer");
            await viewer.restore({
                table: "wide",
                plugin: "Debug",
                settings: true,
                columns: ["c_000"],
            });

            await viewer.flush();
        });

        const input = page.locator(
            "perspective-viewer #filter .column-empty-input",
        );

        await input.click();
        await input.pressSequentially("c_");
        const dropdown = page.locator("perspective-dropdown");
        await expect(dropdown).toBeVisible();
        const viewport = page.viewportSize()!;
        await expect
            .poll(async () => (await dropdown.boundingBox())!.y)
            .toBeGreaterThanOrEqual(0);

        const box = (await dropdown.boundingBox())!;
        expect(box.y + box.height).toBeLessThanOrEqual(viewport.height);
    });

    test("a filter dropdown with long values near the right edge keeps its width", async ({
        page,
    }) => {
        await page.evaluate(async () => {
            const values = Array.from(
                { length: 12 },
                (_, i) =>
                    `v_${i} ` + "lorem ipsum dolor ".repeat(11).slice(0, 190),
            );

            await window["__TEST_WORKER__"].table(
                { label: values },
                { name: "long_values" },
            );

            const viewer = document.querySelector("perspective-viewer");
            await viewer.restore({
                table: "long_values",
                plugin: "Debug",
                settings: true,
                filter: [["label", "in", []]],
            });

            await viewer.flush();
        });

        await page
            .locator("perspective-viewer #filter input[type=search]")
            .click();

        const dropdown = page.locator("perspective-dropdown");
        await expect(dropdown.locator("span").first()).toBeVisible();
        const viewport = page.viewportSize()!;
        await expect
            .poll(async () => (await dropdown.boundingBox())!.y)
            .toBeGreaterThanOrEqual(0);

        const box = (await dropdown.boundingBox())!;
        expect(box.width).toBeGreaterThan(250);
        expect(box.height).toBeLessThan(400);
        expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
        expect(box.y + box.height).toBeLessThanOrEqual(viewport.height);
    });

    test("a filter dropdown follows its input when the page scrolls", async ({
        page,
    }) => {
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            viewer.style.position = "absolute";
            viewer.style.height = "600px";
            document.body.style.height = "3000px";
            await viewer.restore({
                plugin: "Debug",
                settings: true,
                filter: [["State", "==", ""]],
            });

            await viewer.flush();
        });

        const input = page.locator(
            "perspective-viewer #filter input[type=search]",
        );

        await input.click();
        const dropdown = page.locator("perspective-dropdown");
        await expect(dropdown.locator("span").first()).toBeVisible();
        const offset = async () =>
            (await dropdown.boundingBox())!.y - (await input.boundingBox())!.y;

        const before = await offset();
        await page.evaluate(() => window.scrollTo(0, 30));
        await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(30);
        await expect
            .poll(async () => Math.abs((await offset()) - before))
            .toBeLessThanOrEqual(1);
    });
});
