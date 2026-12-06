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

import type { Page } from "@playwright/test";
import { expect, test } from "@perspective-dev/test";
import { calibratePlotBaseline, gotoBasic, waitOneFrame } from "./helpers";

async function loadIsolated(
    page: Page,
    name: string,
    data: { x: string[]; v: (number | null)[] },
    plugin: string,
    plugin_config: Record<string, number>,
): Promise<void> {
    await page.evaluate(
        async ({ name, data, plugin, plugin_config }) => {
            const worker = (window as any).__TEST_WORKER__;
            const tables = ((window as any).__isolated ??= new Set());
            if (!tables.has(name)) {
                tables.add(name);
                await worker.table(data, { name });
            }

            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.restore({
                table: name,
                plugin,
                plugin_config,
                columns: ["v"],
                group_by: ["x"],
            });

            await viewer.flush();
        },
        { name, data, plugin, plugin_config },
    );

    await waitOneFrame(page);
    await waitOneFrame(page);
}

test.describe("Line isolated points", () => {
    test.beforeEach(async ({ page }) => {
        await gotoBasic(page);
    });

    for (const [title, name, data] of [
        [
            "values between nulls",
            "isolated_gaps",
            { x: ["a", "b", "c", "d", "e"], v: [5, null, 7, null, 9] },
        ],
        ["a single category", "isolated_single", { x: ["a"], v: [5] }],
    ] as const) {
        test(`Y Line draws ${title} as Y Scatter points twice the line width`, async ({
            page,
        }) => {
            const rows = { x: [...data.x], v: [...data.v] };
            await loadIsolated(page, name, rows, "Y Scatter", {
                point_size_px: 6,
            });
            const reference = await calibratePlotBaseline(page);
            expect(reference).toBeGreaterThan(0);

            await loadIsolated(page, name, rows, "Y Line", {
                line_width_px: 3,
            });
            expect(await calibratePlotBaseline(page)).toEqual(reference);
        });
    }
});
