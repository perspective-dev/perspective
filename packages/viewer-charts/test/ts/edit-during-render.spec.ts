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

const INACTIVE_DRAG =
    "#sub-columns .column-selector-column:not(.column-selector-column-hidden) .column-selector-draggable";

test("a column dropped on group_by during a slow render stays in the settings panel", async ({
    page,
}) => {
    await page.goto("/tools/test/src/html/basic-test.html");
    await page.evaluate(async () => {
        while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }

        const perspective = (
            await import(
                "/node_modules/@perspective-dev/client/dist/cdn/perspective.js" as any
            )
        ).default;

        const gate = { count: 0, held: -1 };
        (window as any).__GATE__ = gate;
        let chain = Promise.resolve();

        // eslint-disable-next-line prefer-const
        let proxy: any;
        const session = (window as any).__TEST_WORKER__.new_proxy_session(
            (bytes: Uint8Array) => proxy.handle_response(bytes),
        );

        proxy = await perspective.make_client(async (bytes: Uint8Array) => {
            const copy = bytes.slice();
            chain = chain.then(async () => {
                gate.count += 1;
                if (gate.count === gate.held) {
                    await new Promise((x) => setTimeout(x, 2000));
                }

                await session.handle_request(copy);
            });
        });

        document.querySelector("perspective-viewer")!.remove();
        const viewer = document.createElement("perspective-viewer") as any;
        document.body.append(viewer);
        await viewer.load(proxy);
        await viewer.restore({
            table: "load-viewer-csv",
            settings: true,
            plugin: "Y Bar",
            group_by: ["Region"],
            columns: ["Sales"],
        });

        await viewer.flush();
        const list = viewer.shadowRoot!.querySelector("#group_by")!;
        const read = () =>
            [...list.querySelectorAll(".column_name")]
                .map((x) => x.textContent)
                .join(",");

        const states = [read()];
        (window as any).__STATES__ = states;
        new MutationObserver(() => {
            const next = read();
            if (next !== states[states.length - 1]) {
                states.push(next);
            }
        }).observe(list, {
            subtree: true,
            childList: true,
            characterData: true,
        });

        gate.held = gate.count + 2;
    });

    await page
        .locator("perspective-viewer #group_by .row_close")
        .first()
        .click();

    await page.waitForTimeout(500);
    await page
        .locator(`perspective-viewer ${INACTIVE_DRAG}`)
        .first()
        .dragTo(page.locator("perspective-viewer #group_by"), { steps: 50 });

    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.flush();
    });

    const result = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        return {
            states: (window as any).__STATES__,
            saved: (await viewer.save()).group_by,
        };
    });

    expect(result).toEqual({
        states: ["Region", "", "Category"],
        saved: ["Category"],
    });
});
