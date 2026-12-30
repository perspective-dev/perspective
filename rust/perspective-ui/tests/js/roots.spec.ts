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

const GREEN = "rgb(0, 128, 0)";

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        const roots: any = ((window as any).roots = {});
        for (const id of ["a", "b"]) {
            const host = document.createElement("div");
            host.id = id;
            document.body.append(host);
            const root = host.attachShadow({ mode: "open" });
            roots[id] = new fixtures.RootsFixture(root);
        }
    });
});

async function state(page: any, id: string) {
    return await page.evaluate((id: string) => {
        const root = document.getElementById(id)!.shadowRoot!;
        const count = root.querySelector(".count");
        return {
            count: count?.textContent ?? null,
            color: count ? getComputedStyle(count).color : null,
            sheets: root.adoptedStyleSheets.length,
            elements: root.children.length,
            empty: root.childNodes.length === 0,
        };
    }, id);
}

test.describe("F8 roots", () => {
    test("each root keeps its own state", async ({ page }) => {
        await page.locator("#a .add").click();
        await page.locator("#a .add").click();
        await page.evaluate(() => (window as any).roots.b.set(7));
        expect((await state(page, "a")).count).toBe("2");
        expect((await state(page, "b")).count).toBe("7");
    });

    test("both shadow roots adopt one stylesheet object", async ({ page }) => {
        const same = await page.evaluate(() => {
            const sheets = (id: string) =>
                document.getElementById(id)!.shadowRoot!.adoptedStyleSheets;

            return sheets("a")[0] === sheets("b")[0];
        });

        expect(same).toBe(true);
        for (const id of ["a", "b"]) {
            expect(await state(page, id)).toEqual({
                count: "0",
                color: GREEN,
                sheets: 1,
                elements: 2,
                empty: false,
            });
        }
    });

    test("an unmounted root takes its content with it, and leaves its sheet and the other root", async ({
        page,
    }) => {
        await page.locator("#a .add").click();
        expect(await state(page, "a")).toMatchObject({ elements: 3 });
        await page.evaluate(() => (window as any).roots.a.unmount());
        expect(await state(page, "a")).toEqual({
            count: null,
            color: null,
            sheets: 1,
            elements: 0,
            empty: true,
        });

        await page.locator("#b .add").click();
        expect(await state(page, "b")).toEqual({
            count: "1",
            color: GREEN,
            sheets: 1,
            elements: 3,
            empty: false,
        });
    });

    test("two roots in one shadow root adopt the sheet once", async ({
        page,
    }) => {
        await page.evaluate(() => {
            const fixtures = (window as any).fixtures;
            const root = document.getElementById("a")!.shadowRoot!;
            (window as any).roots.c = new fixtures.RootsFixture(root);
        });

        expect(await state(page, "a")).toMatchObject({
            sheets: 1,
            elements: 4,
        });

        await page.evaluate(() => (window as any).roots.a.unmount());
        expect(await state(page, "a")).toEqual({
            count: "0",
            color: GREEN,
            sheets: 1,
            elements: 2,
            empty: false,
        });

        await page.evaluate(() => (window as any).roots.c.unmount());
        expect(await state(page, "a")).toMatchObject({
            sheets: 1,
            empty: true,
        });
    });

    test("a sheet which the page adopted itself is not adopted again", async ({
        page,
    }) => {
        await page.evaluate(() => {
            const fixtures = (window as any).fixtures;
            const shared = document.getElementById("a")!.shadowRoot!;
            const host = document.createElement("div");
            host.id = "c";
            document.body.append(host);
            const root = host.attachShadow({ mode: "open" });
            root.adoptedStyleSheets.push(shared.adoptedStyleSheets[0]);
            (window as any).roots.c = new fixtures.RootsFixture(root);
        });

        expect(await state(page, "c")).toMatchObject({
            color: GREEN,
            sheets: 1,
        });

        await page.evaluate(() => (window as any).roots.c.unmount());
        expect(await state(page, "c")).toMatchObject({
            sheets: 1,
            empty: true,
        });
    });

    test("a root in the page itself adopts into the document", async ({
        page,
    }) => {
        const adopted = () =>
            page.evaluate(() => document.adoptedStyleSheets.length);

        expect(await adopted()).toBe(0);
        await page.evaluate(() => {
            const fixtures = (window as any).fixtures;
            const target = document.createElement("div");
            target.id = "plain";
            document.body.append(target);
            (window as any).roots.c = new fixtures.RootsFixture(target);
        });

        expect(await adopted()).toBe(1);
        await expect(page.locator("#plain .count")).toHaveCSS("color", GREEN);
    });
});
