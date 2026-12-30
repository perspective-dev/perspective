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
        Array.from((window as any).fixtures.tasks_log()),
    );
}

async function shown(page: any) {
    return await page.evaluate(() => {
        const text = (id: string) =>
            document.getElementById(id)?.textContent ?? null;

        return { fast: text("fast"), safe: text("safe") };
    });
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        const target = document.createElement("div");
        document.body.append(target);
        (window as any).fixture = new fixtures.TasksFixture(target);
    });
});

test.describe("F11 tasks of a scope", () => {
    test("a task starts once the code which spawned it has returned", async ({
        page,
    }) => {
        expect(await log(page)).toEqual(["shown::", "made:view"]);
        expect(await shown(page)).toEqual({ fast: "", safe: "" });
    });

    test("a task gives its output to the scope which spawned it, and each poll is one commit", async ({
        page,
    }) => {
        await log(page);
        await page.evaluate(() => (window as any).fixture.reply(7));
        expect(await log(page)).toEqual([
            "dropped:read",
            "done:read",
            "shown:7:",
            "done:write",
            "shown:7:7",
        ]);

        expect(await shown(page)).toEqual({ fast: "7", safe: "7" });
    });

    test("releasing the scope drops one task where it waits, and discards what the other returns", async ({
        page,
    }) => {
        await log(page);
        await page.evaluate(() => (window as any).fixture.set_shown(false));
        expect(await log(page)).toEqual(["dropped:read"]);
        await page.evaluate(() => (window as any).fixture.reply(7));
        expect(await log(page)).toEqual(["deleted:view"]);
        expect(await shown(page)).toEqual({ fast: null, safe: null });
        await page.evaluate(() => (window as any).fixture.set_shown(true));
        expect(await shown(page)).toEqual({ fast: "", safe: "" });
    });

    test("a scope which is built again starts its tasks again", async ({
        page,
    }) => {
        await page.evaluate(() => (window as any).fixture.set_shown(false));
        await page.evaluate(() => (window as any).fixture.set_shown(true));
        await log(page);
        await page.evaluate(() => (window as any).fixture.reply(3));
        expect(await log(page)).toEqual([
            "deleted:view",
            "dropped:read",
            "done:read",
            "shown:3:",
            "done:write",
            "shown:3:3",
        ]);

        expect(await shown(page)).toEqual({ fast: "3", safe: "3" });
    });
});
