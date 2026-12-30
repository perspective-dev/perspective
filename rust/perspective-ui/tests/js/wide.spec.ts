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
        (window as any).fixture = new fixtures.WideFixture(document.body);
    });
});

test.describe("a template with more than 64 bindings", () => {
    test("the last positions run again together, and the others alone", async ({
        page,
    }) => {
        const result = await page.evaluate(() => {
            const fixture = (window as any).fixture;
            const shown = () =>
                [...document.querySelectorAll("#wide > i")]
                    .map((x) => x.textContent)
                    .join(" ");

            const step = (...values: number[]) => {
                fixture.set(...values);
                fixture.flush();
                return [[...fixture.ran()], shown()];
            };

            return {
                built: [[...fixture.ran()], shown()],
                fillers: document.querySelectorAll("#wide > b").length,
                first: step(1, 0, 0, 0),
                near: step(1, 2, 0, 0),
                late: step(1, 2, 3, 0),
                later: step(1, 2, 3, 4),
                all: step(5, 6, 7, 8),
                none: step(5, 6, 7, 8),
            };
        });

        expect(result).toEqual({
            built: [[0, 62, 63, 64], "0 0 0 0"],
            fillers: 61,
            first: [[0], "1 0 0 0"],
            near: [[62], "1 2 0 0"],
            late: [[63, 64], "1 2 3 0"],
            later: [[63, 64], "1 2 3 4"],
            all: [[0, 62, 63, 64], "5 6 7 8"],
            none: [[], "5 6 7 8"],
        });
    });
});
