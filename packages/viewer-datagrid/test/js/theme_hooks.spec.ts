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

import { expect, test } from "@perspective-dev/test";

async function goto_ready(page: any) {
    await page.goto("/tools/test/src/html/basic-test.html");
    await page.evaluate(async () => {
        while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }

        const viewer = document.querySelector("perspective-viewer") as any;
        await viewer.restore({ plugin: "Datagrid", split_by: ["Region"] });
    });
}

async function read_table_style(page: any, set: [string, string][]) {
    return await page.evaluate(async (set: [string, string][]) => {
        const viewer = document.querySelector("perspective-viewer")!;
        const plugin = viewer.querySelector(
            "perspective-viewer-datagrid",
        ) as HTMLElement;

        for (const [name, value] of set) {
            plugin.style.setProperty(name, value);
        }

        const table = plugin.shadowRoot!.querySelector("regular-table")!;
        const th = table.querySelector("thead tr:last-child th")!;
        return {
            gap: getComputedStyle(table)
                .getPropertyValue("--psp-mh-gap")
                .trim(),
            header_color: getComputedStyle(th).color,
            header_border: getComputedStyle(th).borderBottomWidth,
        };
    }, set);
}

test.describe("Datagrid theme hooks", () => {
    test("miter gap and header variables reach the table", async ({ page }) => {
        await goto_ready(page);
        const before = await read_table_style(page, []);
        expect(before.gap).toBe("8px");
        expect(before.header_border).toBe("1px");

        const after = await read_table_style(page, [
            ["--psp-datagrid--miter--gap", "0px"],
            ["--psp-datagrid--header--color", "rgb(255, 0, 255)"],
            ["--psp-datagrid--header--border-width", "3px"],
        ]);

        expect(after.gap).toBe("0px");
        expect(after.header_color).toBe("rgb(255, 0, 255)");
        expect(after.header_border).toBe("3px");
    });
});
