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

import { benchmark } from "./src/js/benchmark.mjs";
import {
    check_version_gte,
    new_keyed_superstore_table,
} from "./src/js/superstore.mjs";

const NUM_CLIENTS = 8;

const VIEW_CONFIG = {
    group_by: ["State"],
    split_by: ["Category"],
    columns: ["Sales", "Profit"],
    aggregates: { Sales: "sum", Profit: "avg" },
};

const READ_VIEWPORT = { end_row: 50 };

/**
 * Measures a server which is busy with more than one client at once, where
 * `real_time` is how long every client waited. `connect` returns a new client
 * connected to the same server.
 */
export async function concurrency_suite(connect, metadata) {
    if (!check_version_gte(metadata.version, "4.0.0")) {
        return;
    }

    const clients = [];
    for (let i = 0; i < NUM_CLIENTS; i++) {
        clients.push(await connect());
    }

    const [owner] = clients;

    async function host_tables(prefix, count) {
        const arrow = await new_keyed_superstore_table(owner, metadata);
        const hosted = [];
        for (let i = 0; i < count; i++) {
            const options = { name: `${prefix} ${i}`, index: "uid" };
            hosted.push(await owner.table(arrow.slice(), options));
        }

        return { arrow, hosted };
    }

    async function delete_all(views, tables) {
        for (const view of views) {
            await view.delete();
        }

        for (const table of tables) {
            await table.delete();
        }
    }

    await benchmark({
        name: `.to_csv() from ${NUM_CLIENTS} clients, same table`,
        metadata,
        async before_all() {
            const { hosted } = await host_tables("read same", 1);
            const views = [];
            for (const client of clients) {
                const table = await client.open_table("read same 0");
                views.push(await table.view());
            }

            return { hosted, views };
        },
        async after_all({ hosted, views }) {
            await delete_all(views, hosted);
        },
        async test({ views }) {
            await Promise.all(views.map((view) => view.to_csv()));
        },
    });

    await benchmark({
        name: `table.update(arrow) from ${NUM_CLIENTS} clients, separate tables`,
        metadata,
        async before_all() {
            const { arrow, hosted } = await host_tables("write", NUM_CLIENTS);
            const tables = [];
            const views = [];
            for (let i = 0; i < NUM_CLIENTS; i++) {
                const table = await clients[i].open_table(`write ${i}`);
                views.push(await table.view(VIEW_CONFIG));
                tables.push(table);
            }

            return { arrow, hosted, tables, views };
        },
        async after_all({ hosted, views }) {
            await delete_all(views, hosted);
        },
        async test({ arrow, tables }) {
            await Promise.all(
                tables.map(async (table) => {
                    await table.update(arrow.slice());
                    await table.size();
                }),
            );
        },
    });

    async function benchmark_read_beside(name, prefix, start_work) {
        await benchmark({
            name,
            metadata,
            async before_all() {
                const { arrow, hosted } = await host_tables(prefix, 2);
                const busy = await clients[1].open_table(`${prefix} 0`);
                const busy_views = [];
                for (let i = 0; i < NUM_CLIENTS; i++) {
                    busy_views.push(await busy.view(VIEW_CONFIG));
                }

                const idle = await clients[2].open_table(`${prefix} 1`);
                const view = await idle.view();
                return { arrow, hosted, busy, busy_views, view };
            },
            async after_all({ hosted, busy_views, view }) {
                await delete_all([...busy_views, view], hosted);
            },
            async before({ arrow, busy }) {
                return { work: start_work(busy, arrow) };
            },
            async after(_, { work }) {
                await work;
            },
            async test({ view }) {
                for (let i = 0; i < 10; i++) {
                    await view.to_columns(READ_VIEWPORT);
                }
            },
        });
    }

    await benchmark_read_beside(
        `.to_columns() x10 during table.update(arrow) of another table`,
        "read beside update",
        async (table, arrow) => {
            await table.update(arrow.slice());
            await table.size();
        },
    );

    await benchmark_read_beside(
        `.to_columns() x10 during .view() of another table`,
        "read beside view",
        async (table) => {
            const views = await Promise.all(
                Array.from({ length: 4 }, () => table.view(VIEW_CONFIG)),
            );

            await Promise.all(views.map((view) => view.delete()));
        },
    );
}
