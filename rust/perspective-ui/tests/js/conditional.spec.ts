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

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        const target = document.createElement("div");
        target.id = "target";
        document.body.append(target);
        (window as any).fixture = new fixtures.ConditionalFixture(target);
    });
});

test.describe("F7 blocks around an element", () => {
    test("a block with nothing to show leaves one marker", async ({ page }) => {
        const html = await page.evaluate(
            () => document.querySelector("#target")!.innerHTML,
        );

        expect(html).toBe(
            '<div id="host"><section id="layout">' +
                '<span id="count">0</span></section>' +
                '<p id="footer">off</p></div>',
        );
    });

    test("the blocks around an element never replace it", async ({ page }) => {
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const host = document.querySelector("#host")!;
            const layout = document.querySelector("#layout")!;
            let pings = 0;
            layout.addEventListener("ping", () => pings++);
            const states: [boolean, boolean, number][] = [
                [true, false, 0],
                [true, true, 1],
                [false, true, 2],
                [true, false, 0],
                [false, false, 3],
            ];

            const seen = states.map(([banner, footer, count]) => {
                fixture.set(banner, footer, count);
                fixture.flush();
                document
                    .querySelector("#layout")!
                    .dispatchEvent(new Event("ping"));

                return [...host.children]
                    .map((x) => `${x.id}=${x.textContent}`)
                    .join(" ");
            });

            return {
                kept: document.querySelector("#layout") === layout,
                pings,
                seen,
            };
        });

        expect(result).toEqual({
            kept: true,
            pings: 5,
            seen: [
                "banner=banner layout=0 footer=off",
                "banner=banner layout=1 footer=on positive=1",
                "layout=2 footer=on positive=2",
                "banner=banner layout=0 footer=off",
                "layout=3 footer=off positive=3",
            ],
        });
    });

    test("a block is built again only when its condition changes value", async ({
        page,
    }) => {
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const find = (x: string) => document.querySelector(x);
            const set = (footer: boolean, count: number) => {
                fixture.set(false, footer, count);
                fixture.flush();
            };

            set(false, 1);
            const positive = find("#positive")!;
            const footer = find("#footer")!;
            set(false, 2);
            const updated = [
                find("#positive") === positive,
                find("#footer") === footer,
                positive.textContent,
            ];

            set(false, 0);
            const removed = [find("#positive"), positive.isConnected];
            set(false, 5);
            const rebuilt = [
                find("#positive") === positive,
                find("#positive")!.textContent,
                find("#footer") === footer,
            ];

            set(true, 5);
            const swapped = [
                find("#footer") === footer,
                find("#footer")!.textContent,
                footer.isConnected,
            ];

            return { updated, removed, rebuilt, swapped };
        });

        expect(result).toEqual({
            updated: [true, true, "2"],
            removed: [null, false],
            rebuilt: [false, "5", true],
            swapped: [false, "on", false],
        });
    });

    test("removes its nodes when it is freed", async ({ page }) => {
        const children = await page.evaluate(() => {
            (window as any).fixture.free();
            return document.querySelector("#target")!.childNodes.length;
        });

        expect(children).toBe(0);
    });
});
