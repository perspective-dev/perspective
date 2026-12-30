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

const PLACES = [
    { place: "root", title: "the copied element is defined by the root's" },
    { place: "portal", title: "an element in a portal is defined by the" },
];

function run(place: string) {
    const fixtures = (window as any).fixtures;
    class Probe extends HTMLElement {}
    let registry: any = customElements;
    let is_private = false;
    try {
        registry = new (window as any).CustomElementRegistry();
        is_private = true;
    } catch {}

    registry.define("x-probe", Probe);
    const host = document.createElement("div");
    const layer = document.createElement("div");
    document.body.append(host, layer);
    const root = host.attachShadow({
        mode: "open",
        ...(is_private ? { customElementRegistry: registry } : {}),
    } as any);

    const in_portal = place === "portal";
    const fixture = in_portal
        ? fixtures.RegistryFixture.in_portal(root, layer)
        : new fixtures.RegistryFixture(root);

    const tree: any = in_portal ? layer.firstElementChild!.shadowRoot : root;
    const probe = tree.querySelector("x-probe") as any;
    const first = tree.querySelector(".label")!.textContent;
    fixture.set_label("second");
    return Promise.resolve().then(() => ({
        is_private,
        is_upgraded: probe instanceof Probe,
        is_global: customElements.get("x-probe") !== undefined,
        has_registry:
            !is_private ||
            (probe.customElementRegistry === registry &&
                tree.customElementRegistry === registry),
        labels: [first, tree.querySelector(".label")!.textContent],
    }));
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
});

test.describe("F15 a custom element under a private registry", () => {
    for (const { place, title } of PLACES) {
        test(`${title} registry`, async ({ page, browserName }) => {
            const result = await page.evaluate(run, place);
            expect(result).toEqual({
                is_private: browserName === "chromium",
                is_upgraded: true,
                is_global: browserName !== "chromium",
                has_registry: true,
                labels: ["first", "second"],
            });
        });
    }
});
