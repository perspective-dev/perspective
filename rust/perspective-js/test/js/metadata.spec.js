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

import { test, expect } from "@perspective-dev/test";
import perspective from "./perspective_client";
import { make_client, PerspectiveServer } from "@perspective-dev/client";

const SALES = { description: "**Gross** sales in USD" };
const REGION = { description: "Where the order shipped" };
const METADATA = {
    description: "One row per order",
    columns: { sales: SALES, region: REGION },
};

const DATA = {
    id: [1, 2, 3],
    region: ["east", "west", "east"],
    sales: [10.5, 20.5, 30.5],
};

function two_clients() {
    const server = new PerspectiveServer();
    const clients = [];
    const sent = [0, 0];
    for (let i = 0; i < 2; i++) {
        const session = server.make_session(async (msg) => {
            await clients[i].handle_response(msg);
        });

        clients.push(
            make_client(async (msg) => {
                sent[i] += 1;
                await session.handle_request(msg.slice());
            }),
        );
    }

    return { clients, sent };
}

test.describe("Table metadata", function () {
    test("a new table has none", async function () {
        const table = await perspective.table(DATA);
        expect(await table.metadata()).toEqual({});
        await table.delete();
    });

    test("the metadata option round-trips", async function () {
        const table = await perspective.table(DATA, { metadata: METADATA });
        expect(await table.metadata()).toEqual(METADATA);
        await table.delete();
    });

    test("empty descriptions are dropped", async function () {
        const table = await perspective.table(DATA, {
            metadata: {
                description: "",
                columns: { sales: SALES, region: { description: "" } },
            },
        });

        expect(await table.metadata()).toEqual({ columns: { sales: SALES } });
        await table.delete();
    });

    test("an unknown column rejects and creates no table", async function () {
        const name = Math.random().toString();
        await expect(
            perspective.table(DATA, {
                name,
                metadata: { columns: { missing: SALES } },
            }),
        ).rejects.toThrow(/has no column "missing"/);

        expect(await perspective.get_hosted_table_names()).not.toContain(name);
    });

    test("replace() and clear() keep it", async function () {
        const table = await perspective.table(DATA, { metadata: METADATA });
        await table.replace({ id: [4], region: ["north"], sales: [1.5] });
        expect(await table.metadata()).toEqual(METADATA);
        await table.clear();
        expect(await table.metadata()).toEqual(METADATA);
        await table.delete();
    });

    test("get_hosted_table_metadata() lists only described tables", async function () {
        const described = await perspective.table(DATA, {
            name: Math.random().toString(),
            metadata: METADATA,
        });

        const plain = await perspective.table(DATA, {
            name: Math.random().toString(),
        });

        const metadata = await perspective.get_hosted_table_metadata();
        expect(metadata[await described.get_name()]).toEqual(METADATA);
        expect(Object.keys(metadata)).not.toContain(await plain.get_name());
        await plain.delete();
        await described.delete();
    });

    test("a table made from a view inherits column descriptions only", async function () {
        const table = await perspective.table(DATA, { metadata: METADATA });
        const view = await table.view({ columns: ["id", "sales"] });
        const derived = await perspective.table(view);
        expect(await derived.metadata()).toEqual({ columns: { sales: SALES } });
        await derived.delete();
        await view.delete();
        await table.delete();
    });

    test("explicit metadata on a table made from a view replaces inheritance", async function () {
        const table = await perspective.table(DATA, { metadata: METADATA });
        const view = await table.view({ columns: ["id", "sales"] });
        const derived = await perspective.table(view, {
            metadata: { description: "Sales only" },
        });

        expect(await derived.metadata()).toEqual({ description: "Sales only" });
        await derived.delete();
        await view.delete();
        await table.delete();
    });

    test("a join table inherits both sources' column descriptions", async function () {
        const owner = { description: "Account owner" };
        const left = await perspective.table(DATA, { metadata: METADATA });
        const right = await perspective.table(
            { id: [1, 2, 3], owner: ["a", "b", "c"] },
            { metadata: { columns: { owner } } },
        );

        const joined = await perspective.join(left, right, "id");
        expect(await joined.metadata()).toEqual({
            columns: { sales: SALES, region: REGION, owner },
        });

        await joined.delete();
        await right.delete();
        await left.delete();
    });
});

test.describe("Table metadata cache", function () {
    test("an unchanged listing sends one request", async function () {
        const { clients, sent } = two_clients();
        await clients[0].table(DATA, { name: "a", metadata: METADATA });
        await clients[1].get_hosted_table_names();
        const before = sent[1];
        await clients[1].get_hosted_table_names();
        expect(sent[1] - before).toEqual(1);
        expect(await (await clients[1].open_table("a")).metadata()).toEqual(
            METADATA,
        );
    });

    test("a changed listing refreshes the metadata", async function () {
        const { clients } = two_clients();
        await clients[0].table(DATA, { name: "a" });
        expect(await clients[1].get_hosted_table_metadata()).toEqual({});
        await clients[0].table(DATA, { name: "b", metadata: METADATA });
        expect(await clients[1].get_hosted_table_names()).toContain("b");
        expect(await clients[1].get_hosted_table_metadata()).toEqual({
            b: METADATA,
        });
    });

    test("a metadata subscription delivers new tables' metadata", async function () {
        const { clients, sent } = two_clients();
        await clients[1].get_hosted_table_names();
        const { promise, resolve } = Promise.withResolvers();
        await clients[1].on_hosted_tables_update(resolve, { metadata: true });
        await clients[0].table(DATA, { name: "a", metadata: METADATA });
        await promise;
        const before = sent[1];
        expect(await clients[1].get_hosted_table_metadata()).toEqual({
            a: METADATA,
        });

        expect(sent[1]).toEqual(before);
    });

    test("delete and recreate on one client returns the new metadata", async function () {
        const { clients } = two_clients();
        const first = await clients[0].table(DATA, {
            name: "a",
            metadata: METADATA,
        });

        expect(await first.metadata()).toEqual(METADATA);
        await first.delete();
        const second = await clients[0].table(DATA, {
            name: "a",
            metadata: { description: "Second" },
        });

        expect(await second.metadata()).toEqual({ description: "Second" });
    });
});

function own_server_client() {
    const server = new PerspectiveServer();
    let client;
    const session = server.make_session(async (msg) => {
        await client.handle_response(msg);
    });

    client = make_client(async (msg) => {
        await session.handle_request(msg.slice());
    });

    return client;
}

test.describe("Replica metadata", function () {
    test("a replica of another client's view inherits column descriptions only", async function () {
        const source = own_server_client();
        const replica_client = own_server_client();
        const table = await source.table(DATA, { metadata: METADATA });
        const view = await table.view({ columns: ["id", "sales"] });
        const replica = await replica_client.table(view);
        expect(await replica.metadata()).toEqual({
            columns: { sales: SALES },
        });

        await replica.delete();
        await view.delete();
        await table.delete();
    });

    test("explicit metadata on a replica replaces inheritance", async function () {
        const source = own_server_client();
        const replica_client = own_server_client();
        const table = await source.table(DATA, { metadata: METADATA });
        const view = await table.view();
        const replica = await replica_client.table(view, {
            metadata: { description: "Mirror" },
        });

        expect(await replica.metadata()).toEqual({ description: "Mirror" });
        await replica.delete();
        await view.delete();
        await table.delete();
    });

    test("a replica of a split_by view inherits nothing", async function () {
        const source = own_server_client();
        const replica_client = own_server_client();
        const table = await source.table(DATA, { metadata: METADATA });
        const view = await table.view({
            columns: ["sales"],
            split_by: ["region"],
        });

        const replica = await replica_client.table(view);
        expect(await replica.metadata()).toEqual({});
        await replica.delete();
        await view.delete();
        await table.delete();
    });
});
