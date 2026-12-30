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
    test.describe(`F6 lists, ${grouping}`, () => {
        test.beforeEach(async ({ page }) => {
            await page.evaluate((name) => {
                const fixtures = (window as any).fixtures;
                const target = document.createElement("div");
                target.id = "target";
                document.body.append(target);
                const fixture = fixtures.ListsFixture[name](target);
                fixture.set_names(["a", "b", "c", "d", "e"]);
                fixture.set_filters(["one", "two", "three", "four"]);
                fixture.flush();
                (window as any).fixture = fixture;
            }, grouping);
        });

        test("builds one row for each item, in order", async ({ page }) => {
            const result = await page.evaluate(() => {
                const names = document.querySelector("#names")!;
                const terms =
                    document.querySelectorAll<HTMLInputElement>(".term");

                return {
                    rows: [...names.querySelectorAll(".name")].map(
                        (x) =>
                            `${x.getAttribute("data-index")}:` +
                            x.querySelector(".label")!.textContent,
                    ),
                    nodes: [...names.childNodes].map((x) => x.nodeName),
                    terms: [...terms].map((x) => x.value),
                };
            });

            expect(result).toEqual({
                rows: ["0:a", "1:b", "2:c", "3:d", "4:e"],
                nodes: ["LI", "LI", "LI", "LI", "LI", "#text"],
                terms: ["one", "two", "three", "four"],
            });
        });

        test("a moved row keeps its element, its text, its focus and its transition", async ({
            page,
        }) => {
            const result = await page.evaluate(async () => {
                const fixture = (window as any).fixture;
                const rows = () => [...document.querySelectorAll(".name")];
                const frame = () =>
                    new Promise((x) => requestAnimationFrame(x));

                const before = rows();
                const moved = before[2];
                const input = moved.querySelector("input")!;
                let blurs = 0;
                let cancels = 0;
                input.addEventListener("blur", () => blurs++);
                moved.addEventListener("transitioncancel", () => cancels++);
                input.focus();
                input.value = "typed";
                fixture.set_selected("c");
                fixture.flush();
                await frame();
                await frame();
                const transition = moved.getAnimations()[0];
                fixture.set_names(["c", "a", "b", "d", "e"]);
                fixture.flush();
                await frame();
                const after = rows();
                return {
                    can_move: "moveBefore" in Element.prototype,
                    order: after.map(
                        (x) => x.querySelector(".label")!.textContent,
                    ),
                    indexes: after.map((x) => x.getAttribute("data-index")),
                    kept: [2, 0, 1, 3, 4].every(
                        (x, i) => after[i] === before[x],
                    ),
                    focused: document.activeElement === input,
                    value: input.value,
                    blurs,
                    cancels,
                    started: transition !== undefined,
                    transition:
                        moved.getAnimations()[0] === transition &&
                        transition?.playState,
                };
            });

            expect(result).toEqual({
                can_move: true,
                order: ["c", "a", "b", "d", "e"],
                indexes: ["0", "1", "2", "3", "4"],
                kept: true,
                focused: true,
                value: "typed",
                blurs: 0,
                cancels: 0,
                started: true,
                transition: "running",
            });
        });

        test("moves only the row which changed place", async ({ page }) => {
            const result = await page.evaluate(() => {
                const fixture = (window as any).fixture;
                const names = document.querySelector("#names")!;
                const label = (x: Node) =>
                    (x as Element).querySelector(".label")!.textContent;

                const before = [...names.querySelectorAll(".name")];
                const observer = new MutationObserver(() => {});
                observer.observe(names, { childList: true });
                fixture.set_names(["a", "e", "b", "c", "d"]);
                fixture.flush();
                const touched = new Set(
                    observer
                        .takeRecords()
                        .flatMap((x) => [...x.addedNodes, ...x.removedNodes]),
                );

                const after = [...names.querySelectorAll(".name")];
                return {
                    touched: [...touched].map(label),
                    order: after.map(label),
                    kept: [0, 4, 1, 2, 3].every(
                        (x, i) => after[i] === before[x],
                    ),
                };
            });

            expect(result).toEqual({
                touched: ["e"],
                order: ["a", "e", "b", "c", "d"],
                kept: true,
            });
        });

        test("a row lasts as long as its item is in the list", async ({
            page,
        }) => {
            const result = await page.evaluate(() => {
                const fixture = (window as any).fixture;
                const rows = () => [...document.querySelectorAll(".name")];
                const before = rows();
                fixture.set_names(["a", "c", "x", "e"]);
                fixture.flush();
                const after = rows();
                return {
                    order: after.map(
                        (x) => x.querySelector(".label")!.textContent,
                    ),
                    indexes: after.map((x) => x.getAttribute("data-index")),
                    kept: [0, 2, -1, 4].map((x, i) => after[i] === before[x]),
                    gone: [1, 3].map((x) => before[x].isConnected),
                };
            });

            expect(result).toEqual({
                order: ["a", "c", "x", "e"],
                indexes: ["0", "1", "2", "3"],
                kept: [true, true, false, true],
                gone: [false, false],
            });
        });

        test("equal items keep their rows in order of occurrence", async ({
            page,
        }) => {
            const result = await page.evaluate(() => {
                const fixture = (window as any).fixture;
                const rows = () => [...document.querySelectorAll(".name")];
                fixture.set_names(["a", "b", "a", "c"]);
                fixture.flush();
                const before = rows();
                fixture.set_names(["a", "a", "b", "a"]);
                fixture.flush();
                const after = rows();
                return {
                    order: after.map(
                        (x) => x.querySelector(".label")!.textContent,
                    ),
                    kept: [0, 2, 1, -1].map((x, i) => after[i] === before[x]),
                    gone: before[3].isConnected,
                };
            });

            expect(result).toEqual({
                order: ["a", "a", "b", "a"],
                kept: [true, true, true, false],
                gone: false,
            });
        });

        test("typing in a position row keeps its element and its focus", async ({
            page,
        }) => {
            const term = page.locator(".term").nth(1);
            await term.evaluate((x) => {
                (window as any).term = x;
            });

            await term.focus();
            await page.keyboard.press("End");
            await page.keyboard.type("abc");
            const result = await page.evaluate(() => {
                const term = (window as any).term;
                return {
                    kept: document.querySelectorAll(".term")[1] === term,
                    focused: document.activeElement === term,
                    value: term.value,
                    filters: (window as any).fixture.filters(),
                };
            });

            expect(result).toEqual({
                kept: true,
                focused: true,
                value: "twoabc",
                filters: ["one", "twoabc", "three", "four"],
            });
        });

        test("removing an entry above a row keeps the row and its focus", async ({
            page,
        }) => {
            const result = await page.evaluate(() => {
                const terms = () => [
                    ...document.querySelectorAll<HTMLInputElement>(".term"),
                ];

                const before = terms();
                let blurs = 0;
                before[2].addEventListener("blur", () => blurs++);
                before[2].focus();
                document.querySelector<HTMLElement>(".remove")!.click();
                const after = terms();
                return {
                    kept: after.map((x, i) => x === before[i]),
                    last: before[3].isConnected,
                    focused: document.activeElement === before[2],
                    blurs,
                    values: after.map((x) => x.value),
                    filters: (window as any).fixture.filters(),
                };
            });

            expect(result).toEqual({
                kept: [true, true, true],
                last: false,
                focused: true,
                blurs: 0,
                values: ["two", "three", "four"],
                filters: ["two", "three", "four"],
            });
        });

        test("builds and removes a few hundred rows", async ({ page }) => {
            const result = await page.evaluate(() => {
                const fixture = (window as any).fixture;
                const count = () => document.querySelectorAll(".name").length;
                const names = Array.from({ length: 300 }, (_, i) => `n${i}`);
                fixture.set_names(names);
                fixture.flush();
                const built = count();
                const last = document.querySelector(".name:last-of-type")!;
                fixture.set_names(names.slice().reverse());
                fixture.flush();
                const first = document.querySelector(".name")!;
                fixture.set_names([]);
                fixture.flush();
                return {
                    built,
                    reversed: first === last,
                    index: last.getAttribute("data-index"),
                    left: count(),
                };
            });

            expect(result).toEqual({
                built: 300,
                reversed: true,
                index: "0",
                left: 0,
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
}
