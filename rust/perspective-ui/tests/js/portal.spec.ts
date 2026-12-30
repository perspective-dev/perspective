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

async function shape(page: any) {
    return await page.evaluate(() => {
        const layer = document.getElementById("layer")!;
        const host = layer.firstElementChild as HTMLElement | null;
        const root = host?.shadowRoot;
        const menu = root?.querySelector(".menu");
        const target = document.getElementById("target")!;
        return {
            hosts: layer.children.length,
            tag: host?.localName ?? null,
            id: host?.id ?? null,
            popover: host?.getAttribute("popover") ?? null,
            open: host?.matches(":popover-open") ?? false,
            label: root?.querySelector(".label")?.textContent ?? null,
            color: menu ? getComputedStyle(menu).color : null,
            sheets: root?.adoptedStyleSheets.length ?? 0,
            target: Array.from(target.children, (x) => x.id),
            nodes: target.childNodes.length,
        };
    });
}

async function counts(page: any) {
    return await page.evaluate(() => {
        const [pointerdowns, blurs, closed] = (window as any).fixture.counts();
        return { pointerdowns, blurs, closed };
    });
}

async function blur(page: any) {
    await page.evaluate(() => {
        const layer = document.getElementById("layer")!;
        const host = layer.firstElementChild ?? (window as any).host;
        (window as any).host = host;
        host.dispatchEvent(new FocusEvent("blur"));
    });
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        const [target, layer] = ["target", "layer"].map((id) => {
            const element = document.createElement("div");
            element.id = id;
            document.body.append(element);
            return element;
        });

        (window as any).fixture = new fixtures.PortalFixture(target, layer);
    });
});

test.describe("F10 portal", () => {
    test("an open portal shows its content in the top layer, in a shadow root which has its sheet", async ({
        page,
    }) => {
        expect(await shape(page)).toMatchObject({
            hosts: 0,
            target: ["open", "after"],
        });

        await page.locator("#open").click();
        expect(await shape(page)).toMatchObject({
            hosts: 1,
            tag: "x-menu",
            id: "menu",
            popover: "manual",
            open: true,
            label: "",
            color: "rgb(0, 0, 255)",
            sheets: 1,
            target: ["open", "after"],
        });
    });

    test("a binding inside the portal follows a store of the component which declares it", async ({
        page,
    }) => {
        await page.locator("#open").click();
        await page.evaluate(() => (window as any).fixture.set_label("Copy"));
        expect((await shape(page)).label).toBe("Copy");
    });

    test("a handler inside the portal closes it", async ({ page }) => {
        await page.locator("#open").click();
        await page.locator("#layer .close").click();
        expect(await shape(page)).toMatchObject({ hosts: 0, open: false });
        expect(await counts(page)).toMatchObject({ closed: 1 });
    });

    test("listeners on the document and on the host go when the portal closes", async ({
        page,
    }) => {
        await page.locator("#open").click();
        await page.mouse.click(600, 600);
        await blur(page);
        expect(await counts(page)).toEqual({
            pointerdowns: 1,
            blurs: 1,
            closed: 0,
        });

        await page.keyboard.press("Escape");
        expect((await shape(page)).hosts).toBe(0);
        await page.mouse.click(600, 600);
        await blur(page);
        expect(await counts(page)).toEqual({
            pointerdowns: 1,
            blurs: 1,
            closed: 1,
        });

        await page.locator("#open").click();
        await page.mouse.click(600, 600);
        expect(await counts(page)).toEqual({
            pointerdowns: 2,
            blurs: 1,
            closed: 1,
        });
    });

    test("opening and closing leaves the block's place in its template as it was", async ({
        page,
    }) => {
        const before = await shape(page);
        for (let i = 0; i < 2; i++) {
            await page.evaluate(() => (window as any).fixture.set_open(true));
            expect(await shape(page)).toMatchObject({
                hosts: 1,
                target: before.target,
            });

            await page.evaluate(() => (window as any).fixture.set_open(false));
        }

        expect(await shape(page)).toEqual(before);
    });

    test("unmounting while the portal is open removes its host and its listeners", async ({
        page,
    }) => {
        await page.locator("#open").click();
        await page.evaluate(() => (window as any).fixture.unmount());
        await page.mouse.click(600, 600);
        expect(await shape(page)).toMatchObject({
            hosts: 0,
            target: [],
            nodes: 0,
        });

        expect(await counts(page)).toEqual({
            pointerdowns: 0,
            blurs: 0,
            closed: 1,
        });
    });
});
