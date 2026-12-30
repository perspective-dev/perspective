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
        Array.from((window as any).fixtures.queue_log()),
    );
}

async function push(page: any, ops: [string, number][]) {
    await page.evaluate((ops: [string, number][]) => {
        for (const [name, keys] of ops) {
            (window as any).fixture.push(name, keys);
        }
    }, ops);
}

async function finish(page: any, ok = true) {
    await page.evaluate(
        (ok: boolean) => (window as any).fixture.finish(ok),
        ok,
    );
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        (window as any).fixture = new fixtures.QueueFixture();
    });
});

test.describe("F12 queue", () => {
    test("operations run one at a time, in the order they were submitted", async ({
        page,
    }) => {
        await push(page, [
            ["a", 1],
            ["b", 2],
        ]);

        expect(await log(page)).toEqual(["start:a"]);
        await finish(page);
        expect(await log(page)).toEqual([
            "end:a:live",
            "start:b",
            "ticket:a:done",
        ]);

        await finish(page);
        expect(await log(page)).toEqual(["end:b:live", "ticket:b:done"]);
    });

    test("an operation which a later one covers never starts, and both tickets settle together", async ({
        page,
    }) => {
        await push(page, [
            ["a", 1],
            ["b", 2],
            ["c", 6],
        ]);

        expect(await log(page)).toEqual(["start:a"]);
        await finish(page);
        expect(await log(page)).toEqual([
            "end:a:live",
            "start:c",
            "ticket:a:done",
        ]);

        await finish(page);
        expect(await log(page)).toEqual([
            "end:c:live",
            "ticket:b:done",
            "ticket:c:done",
        ]);
    });

    test("a step which fails fails its own ticket and the ticket it covered", async ({
        page,
    }) => {
        await push(page, [
            ["a", 1],
            ["b", 2],
            ["c", 6],
        ]);

        await finish(page);
        await log(page);
        await finish(page, false);
        expect(await log(page)).toEqual([
            "end:c:live",
            "ticket:b:failed:c",
            "ticket:c:failed:c",
        ]);
    });

    test("releasing the owner cancels what has not started, and lets the running step finish", async ({
        page,
    }) => {
        await push(page, [
            ["a", 1],
            ["b", 2],
        ]);

        await page.evaluate(() => (window as any).fixture.release());
        expect(await log(page)).toEqual(["start:a", "ticket:b:cancelled"]);
        await finish(page);
        expect(await log(page)).toEqual(["end:a:stale", "ticket:a:done"]);
        await push(page, [["c", 1]]);
        expect(await log(page)).toEqual(["ticket:c:cancelled"]);
    });

    test("the queue is idle once every ticket has settled", async ({
        page,
    }) => {
        await push(page, [
            ["a", 1],
            ["b", 2],
        ]);

        await page.evaluate(() => (window as any).fixture.watch_idle());
        await finish(page);
        expect(await log(page)).not.toContain("idle");
        await finish(page);
        expect(await log(page)).toEqual([
            "end:b:live",
            "ticket:b:done",
            "idle",
        ]);
    });
});
