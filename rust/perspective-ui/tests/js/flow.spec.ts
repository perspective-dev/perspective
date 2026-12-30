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
        (window as any).fixture = new fixtures.FlowFixture(target);
    });
});

test.describe("blocks and children", () => {
    test("`if let` builds its content from a value, and again when the value changes", async ({
        page,
    }) => {
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const selected = document.querySelector("#selected")!;
            const select = (x?: string) => {
                fixture.set_selected(x);
                fixture.flush();
                return selected.querySelector("em");
            };

            const none = selected.textContent;
            const first = select("a");
            const text = selected.textContent;
            const same = select("a") === first;
            const second = select("b");
            const changed = [second === first, selected.textContent];
            const last = [select(), selected.textContent];
            return { none, text, same, changed, last };
        });

        expect(result).toEqual({
            none: "nothing",
            text: "a",
            same: true,
            changed: [false, "b"],
            last: [null, "nothing"],
        });
    });

    test("`match` picks an arm by its pattern and by its guard", async ({
        page,
    }) => {
        const seen = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const tab = document.querySelector("#tab")!;
            const steps: (() => void)[] = [
                () => {},
                () => fixture.set_tab("debug", 5),
                () => fixture.set_level(7),
                () => fixture.set_level(2),
                () => fixture.set_tab("attributes", 0),
                () => fixture.set_tab("debug", 1),
                () => fixture.set_tab("style", 0),
            ];

            return steps.map((step) => {
                step();
                fixture.flush();
                return tab.textContent;
            });
        });

        expect(seen).toEqual([
            "style",
            "debug 5",
            "other",
            "debug 5",
            "other",
            "other",
            "style",
        ]);
    });

    test("`else if` chooses among more than two", async ({ page }) => {
        const seen = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const chain = document.querySelector("#chain")!;
            return [0, 1, 2, 9, 1, 0].map((level) => {
                fixture.set_level(level);
                fixture.flush();
                return chain.textContent;
            });
        });

        expect(seen).toEqual(["zero", "one", "many", "many", "one", "zero"]);
    });

    test("children are built in the component and read the stores of where they are written", async ({
        page,
    }) => {
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const legends = () =>
                [...document.querySelectorAll("legend")].map(
                    (x) => x.textContent,
                );

            fixture.set_title("first");
            fixture.flush();
            const inside = document.querySelector("#inside")!;
            const first = [inside.textContent, ...legends()];
            fixture.set_title("second");
            fixture.flush();
            const frames = document.querySelectorAll(".frame");
            return {
                first,
                second: [inside.textContent, ...legends()],
                kept: document.querySelector("#inside") === inside,
                parent: inside.parentElement === frames[0],
                empty: frames[1].children.length,
            };
        });

        expect(result).toEqual({
            first: ["first", "first", "empty"],
            second: ["second", "second", "empty"],
            kept: true,
            parent: true,
            empty: 1,
        });
    });

    test("blocks nest, and what a row owns ends with its item", async ({
        page,
    }) => {
        const seen = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const steps: (() => void)[] = [
                () => fixture.set_items(["a", "b", "c"]),
                () => fixture.set_open(true),
                () => fixture.set_items(["a", "c"]),
                () => fixture.set_open(false),
                () => fixture.set_open(true),
                () => fixture.unmount(),
            ];

            return steps.map((step) => {
                step();
                fixture.flush();
                const chips = [...document.querySelectorAll(".chip")];
                const names = chips.map((x) => x.textContent).join("");
                return `${names}:${fixture.dropped()}`;
            });
        });

        expect(seen).toEqual([":0", "abc:0", "ac:1", ":3", "ac:3", ":5"]);
    });

    test("a component builds its children where and when it chooses", async ({
        page,
    }) => {
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const toggled = () => document.querySelector("#toggled");
            const closed = toggled();
            fixture.set_title("t");
            fixture.set_open(true);
            fixture.flush();
            const first = toggled()!;
            const opened = [first.textContent, first.parentElement!.className];
            fixture.set_title("u");
            fixture.flush();
            const updated = [toggled() === first, first.textContent];
            fixture.set_open(false);
            fixture.flush();
            const hidden = [toggled(), first.isConnected];
            fixture.set_open(true);
            fixture.flush();
            const again = [toggled() === first, toggled()!.textContent];
            return { closed, opened, updated, hidden, again };
        });

        expect(result).toEqual({
            closed: null,
            opened: ["t", "toggle"],
            updated: [true, "u"],
            hidden: [null, false],
            again: [false, "u"],
        });
    });

    test("a row of several nodes moves as one, and its position follows it", async ({
        page,
    }) => {
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const pairs = () => [...document.querySelectorAll("#pairs > li")];
            const texts = () => pairs().map((x) => x.textContent);
            fixture.set_items(["a", "b", "c"]);
            fixture.flush();
            const before = pairs();
            const built = texts();
            (before[1] as HTMLElement).click();
            const first = fixture.picked();
            fixture.set_items(["c", "a", "b"]);
            fixture.set_selected("a");
            fixture.flush();
            const after = pairs();
            (before[1] as HTMLElement).click();
            return {
                built,
                moved: texts(),
                kept: [4, 5, 0, 1, 2, 3].every(
                    (x, i) => after[i] === before[x],
                ),
                picked: [first, fixture.picked()],
            };
        });

        expect(result).toEqual({
            built: ["a", "0", "b", "1", "c", "2"],
            moved: ["c", "0", "a", "1*", "b", "2"],
            kept: true,
            picked: [0, 1],
        });
    });

    test("rows of text follow the order of their items", async ({ page }) => {
        const seen = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const plain = document.querySelector("#plain")!;
            return [["a", "b", "c"], ["c", "a", "b"], ["b"], []].map((x) => {
                fixture.set_items(x);
                fixture.flush();
                return plain.textContent;
            });
        });

        expect(seen).toEqual(["a, b, c, ", "c, a, b, ", "b, ", ""]);
    });
});
