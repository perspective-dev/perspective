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

import { test, expect } from "@playwright/test";

const PAGE = "/rust/perspective-ui/tests/html/index.html";

const GROUPINGS = ["per_binding", "selective"];

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
});

for (const grouping of GROUPINGS) {
    test.describe(`F3 status bar, ${grouping}`, () => {
        test.beforeEach(async ({ page }) => {
            await page.evaluate((name) => {
                const fixtures = (window as any).fixtures;
                const target = document.createElement("div");
                target.id = "target";
                document.body.append(target);
                (window as any).fixture =
                    fixtures.StatusBarFixture[name](target);
            }, grouping);
        });

        test("copies the template with its positions empty", async ({
            page,
        }) => {
            const html = await page.evaluate(
                () => document.querySelector("#target")!.innerHTML,
            );

            const evaluations = await page.evaluate(() =>
                (window as any).fixture.evaluations(),
            );

            expect(html).toBe(
                '<div class="status"><span class="rows"></span>' +
                    '<span class="title"></span>' +
                    "<button>Reset</button></div>",
            );

            expect(evaluations).toBe(3);
        });

        test("a tick writes one text node and keeps every element", async ({
            page,
        }) => {
            const result = await page.evaluate(() => {
                const fixture = (window as any).fixture;
                const select = () => [
                    document.querySelector(".status"),
                    document.querySelector(".rows"),
                    document.querySelector(".rows")!.firstChild,
                    document.querySelector(".title"),
                    document.querySelector("button"),
                ];

                fixture.set_title("Sales");
                fixture.tick(1);
                fixture.flush();
                const before = select();
                const evaluations = fixture.evaluations();
                const observer = new MutationObserver(() => {});
                observer.observe(document.body, {
                    subtree: true,
                    childList: true,
                    characterData: true,
                    attributes: true,
                });

                fixture.tick(2);
                fixture.flush();
                const records = observer.takeRecords();
                const after = select();
                return {
                    mutations: records.map(
                        (x) => `${x.type}:${x.target.parentElement?.className}`,
                    ),
                    kept: before.every((x, i) => x !== null && x === after[i]),
                    rows: document.querySelector(".rows")!.textContent,
                    title: document.querySelector(".title")!.textContent,
                    evaluations: fixture.evaluations() - evaluations,
                };
            });

            expect(result).toEqual({
                mutations: ["characterData:rows"],
                kept: true,
                rows: "2",
                title: "Sales",
                evaluations: 1,
            });
        });

        test("a tick with the same value writes nothing", async ({ page }) => {
            const mutations = await page.evaluate(() => {
                const fixture = (window as any).fixture;
                fixture.tick(4);
                fixture.flush();
                const observer = new MutationObserver(() => {});
                observer.observe(document.body, {
                    subtree: true,
                    childList: true,
                    characterData: true,
                    attributes: true,
                });

                fixture.tick(4);
                fixture.set_title(undefined);
                fixture.flush();
                return observer.takeRecords().length;
            });

            expect(mutations).toBe(0);
        });

        test("applies the writes of one synchronous segment in one flush", async ({
            page,
        }) => {
            const result = await page.evaluate(async () => {
                const fixture = (window as any).fixture;
                const rows = () => document.querySelector(".rows")!.textContent;
                fixture.tick(5);
                fixture.tick(6);
                const before = rows();
                await Promise.resolve();
                return { before, after: rows() };
            });

            expect(result).toEqual({ before: "", after: "6" });
        });

        test("shows the title, the error class and takes clicks", async ({
            page,
        }) => {
            await page.evaluate(() => {
                const fixture = (window as any).fixture;
                fixture.set_title("Profit");
                fixture.set_error("broken");
                fixture.flush();
            });

            await expect(page.locator(".title")).toHaveText("Profit");
            await expect(page.locator(".status")).toHaveClass("status errored");
            await page.locator("button").click();
            await page.locator("button").click();
            const resets = await page.evaluate(() => {
                const fixture = (window as any).fixture;
                fixture.set_title(undefined);
                fixture.set_error(undefined);
                fixture.flush();
                return fixture.resets();
            });

            expect(resets).toBe(2);
            await expect(page.locator(".title")).toHaveText("");
            await expect(page.locator(".status")).toHaveClass("status");
        });

        test("removes its nodes when it is freed", async ({ page }) => {
            const children = await page.evaluate(() => {
                (window as any).fixture.free();
                return document.querySelector("#target")!.childNodes.length;
            });

            expect(children).toBe(0);
        });
    });
}
