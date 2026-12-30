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

async function read(page: any) {
    return await page.evaluate(async () => {
        await Promise.resolve();
        const field = document.querySelector("#field") as HTMLInputElement;
        const link = document.querySelector("#link")!;
        return {
            value: field.value,
            href: link.getAttribute("href"),
            hidden: link.getAttribute("hidden"),
            n: link.getAttribute("data-n"),
            badges: Array.from(document.querySelectorAll(".badge")).map(
                (x) => `${x.getAttribute("data-count")}|${x.textContent}`,
            ),
        };
    });
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        const target = document.createElement("div");
        target.id = "target";
        document.body.append(target);
        (window as any).fixture = new fixtures.GrammarFixture(target);
    });
});

test.describe("the template grammar", () => {
    test("static text and attributes are escaped as written", async ({
        page,
    }) => {
        const result = await page.evaluate(() => {
            const escaped = document.querySelector("#escaped")!;
            const field = document.querySelector("#field") as HTMLInputElement;
            return {
                title: escaped.getAttribute("title"),
                text: escaped.textContent,
                style: document.querySelector("style")!.textContent,
                type: field.type,
                disabled: field.disabled,
                breaks: document.querySelectorAll("br").length,
                top: Array.from(
                    document.querySelector("#target")!.children,
                ).map((x) => x.localName),
            };
        });

        expect(result).toEqual({
            title: 'a "quoted" & <tag>',
            text: "1 < 2 & 3 > 2",
            style: ".grammar > p { color: red; }",
            type: "text",
            disabled: true,
            breaks: 1,
            top: [
                "p",
                "input",
                "a",
                "br",
                "style",
                "span",
                "span",
                "button",
                "span",
                "span",
            ],
        });
    });

    test("attributes, properties and component properties follow the store", async ({
        page,
    }) => {
        expect(await read(page)).toEqual({
            value: "",
            href: null,
            hidden: null,
            n: "0",
            badges: ["1|plain: ", "3|full: "],
        });

        await page.evaluate(() =>
            (window as any).fixture.set("abc", "https://example.com/", true, 5),
        );

        expect(await read(page)).toEqual({
            value: "abc",
            href: "https://example.com/",
            hidden: "",
            n: "5",
            badges: ["1|plain: ", "3|full: abc"],
        });

        await page.evaluate(() =>
            (window as any).fixture.set("", undefined, false, 0),
        );

        expect(await read(page)).toEqual({
            value: "",
            href: null,
            hidden: null,
            n: "0",
            badges: ["1|plain: ", "3|full: "],
        });
    });

    test("a generic component, a computed default and listener options", async ({
        page,
    }) => {
        const shown = await page.evaluate(() =>
            Array.from(document.querySelectorAll(".shown")).map(
                (x) => x.textContent,
            ),
        );

        expect(shown).toEqual(["value=7", "name=seven"]);
        await page.locator("#once").click();
        await page.locator("#once").click();
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const button = document.querySelector("#once")!;
            button.dispatchEvent(new CustomEvent("ping"));
            button.dispatchEvent(new CustomEvent("ping"));
            return { clicks: fixture.clicks(), pings: fixture.pings() };
        });

        expect(result).toEqual({ clicks: 1, pings: 2 });
    });

    test("a ref holds its element, and freeing removes every node", async ({
        page,
    }) => {
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const id = fixture.ref_id();
            fixture.free();
            const target = document.querySelector("#target")!;
            return { id, children: target.childNodes.length };
        });

        expect(result).toEqual({ id: "field", children: 0 });
    });
});
