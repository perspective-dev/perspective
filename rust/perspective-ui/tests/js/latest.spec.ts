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
        Array.from((window as any).fixtures.latest_log()),
    );
}

async function call(page: any, names: string[]) {
    await page.evaluate((names: string[]) => {
        for (const name of names) {
            (window as any).fixture.call(name);
        }
    }, names);
}

async function finish(page: any, ok = true) {
    await page.evaluate(
        (ok: boolean) => (window as any).fixture.finish(ok),
        ok,
    );
}

async function state(page: any) {
    return await page.evaluate(() => {
        const fixture = (window as any).fixture;
        return { most: fixture.most(), held: fixture.is_held() };
    });
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        (window as any).fixture = new fixtures.LatestFixture();
    });
});

test.describe("F13 latest", () => {
    test("a burst of callers makes two runs, and every caller settles", async ({
        page,
    }) => {
        await call(page, ["a", "b", "c", "d", "e"]);
        expect(await log(page)).toEqual(["start:a"]);
        expect(await state(page)).toEqual({ most: 1, held: true });
        await finish(page);
        expect(await log(page)).toEqual(["settled:a:1", "start:b"]);
        await finish(page);
        expect(await log(page)).toEqual([
            "settled:b:1",
            "settled:c:0",
            "settled:d:0",
            "settled:e:0",
        ]);

        expect(await state(page)).toEqual({ most: 1, held: false });
    });

    test("a caller which arrives while the second run is running waits for a third", async ({
        page,
    }) => {
        await call(page, ["a", "b"]);
        await finish(page);
        await call(page, ["c", "d"]);
        expect(await log(page)).toEqual(["start:a", "settled:a:1", "start:b"]);
        await finish(page);
        expect(await log(page)).toEqual(["settled:b:1", "start:c"]);
        await finish(page);
        expect(await log(page)).toEqual(["settled:c:1", "settled:d:0"]);
        expect(await state(page)).toEqual({ most: 1, held: false });
    });

    test("a run which fails fails its own caller, and releases those which waited for it", async ({
        page,
    }) => {
        await call(page, ["a", "b", "c"]);
        await finish(page);
        await log(page);
        await finish(page, false);
        expect(await log(page)).toEqual(["settled:b:failed:b", "settled:c:0"]);
        await call(page, ["d"]);
        expect(await log(page)).toEqual(["start:d"]);
    });
});
