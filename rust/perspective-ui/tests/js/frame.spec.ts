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

async function log(page: any): Promise<string[]> {
    return await page.evaluate(() =>
        Array.from((window as any).fixtures.frame_log()),
    );
}

async function shape(page: any) {
    return await page.evaluate(() => {
        const plugin = (window as any).plugin as HTMLElement;
        const frame = document.getElementById("frame");
        const target = document.getElementById("target")!;
        return {
            frame: Array.from(frame?.children ?? [], (x) => x.id),
            title: frame?.getAttribute("title") ?? null,
            parent: (plugin.parentNode as Element | null)?.id ?? null,
            connected: plugin.isConnected,
            slotted: plugin.assignedSlot !== null,
            inside: Array.from(plugin.children, (x) => x.localName),
            target: target.children.length,
            empty: target.childNodes.length === 0,
        };
    });
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        customElements.define(
            "x-frame",
            class extends HTMLElement {
                constructor() {
                    super();
                    const root = this.attachShadow({ mode: "open" });
                    root.innerHTML = '<div id="chrome"><slot></slot></div>';
                }
            },
        );

        const fixtures = (window as any).fixtures;
        const target = document.createElement("div");
        target.id = "target";
        document.body.append(target);
        const plugin = document.createElement("div");
        plugin.id = "plugin";
        plugin.innerHTML = '<button id="inside">Inside</button>';
        (window as any).plugin = plugin;
        (window as any).fixture = new fixtures.FrameFixture(target, plugin);
    });
});

test.describe("F9 a frame which slots its children", () => {
    test("a handler on the frame fires for an event in a slotted child", async ({
        page,
    }) => {
        await page.locator("#inside").click();
        expect(await log(page)).toEqual([
            "pointerdown:frame:inside",
            "click:frame:inside",
        ]);

        await page.locator("#own").click();
        expect(await log(page)).toEqual([
            "pointerdown:frame:own",
            "click:frame:own",
        ]);
    });

    test("a foreign element is the page's own element, with its children left alone", async ({
        page,
    }) => {
        await page.evaluate(() => {
            (window as any).plugin.append(document.createElement("i"));
            (window as any).fixture.set_title("second");
        });

        expect(await shape(page)).toEqual({
            frame: ["own", "plugin"],
            title: "second",
            parent: "frame",
            connected: true,
            slotted: true,
            inside: ["button", "i"],
            target: 1,
            empty: false,
        });
    });

    test("a block takes a foreign element out and puts the same one back", async ({
        page,
    }) => {
        await page.evaluate(() => (window as any).fixture.set_shown(false));
        expect(await shape(page)).toMatchObject({
            frame: ["own"],
            parent: null,
            inside: ["button"],
        });

        await page.evaluate(() => (window as any).fixture.set_shown(true));
        expect(await shape(page)).toMatchObject({
            frame: ["own", "plugin"],
            parent: "frame",
            slotted: true,
            inside: ["button"],
        });
    });

    test("a foreign element which the page moved away is left where it is", async ({
        page,
    }) => {
        await page.evaluate(() => {
            const holder = document.createElement("div");
            holder.id = "holder";
            document.body.append(holder);
            holder.append((window as any).plugin);
            (window as any).fixture.set_shown(false);
        });

        expect(await shape(page)).toMatchObject({
            frame: ["own"],
            parent: "holder",
            inside: ["button"],
        });
    });

    test("unmounting takes a foreign element off the page with its frame, and keeps its children", async ({
        page,
    }) => {
        await page.evaluate(() => (window as any).fixture.unmount());
        expect(await shape(page)).toEqual({
            frame: [],
            title: null,
            parent: "frame",
            connected: false,
            slotted: true,
            inside: ["button"],
            target: 0,
            empty: true,
        });
    });
});
