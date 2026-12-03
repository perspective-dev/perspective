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

/** The `ServerInitOptions` of Web Worker `i`'s engine. */
export function worker_server_options(i) {
    return {
        name: `Web Worker ${i}`,
        metadata: {
            description: [
                `The Perspective engine running in **Web Worker ${i}**.`,
                "",
                "Each `perspective.worker()` call starts its own engine, private to this page.",
            ].join("\n"),
        },
    };
}

/** The `perspective.worker()` options of Web Worker `i`'s `Client` and engine. */
export function worker_client_options(i) {
    return {
        name: `worker-${i}`,
        metadata: {
            description: `A \`Client\` connected to Web Worker **${i}** over \`postMessage\`.`,
        },
        server: worker_server_options(i),
    };
}

/** The `TableMetadata` of a copy of Superstore, hosted by `host`. */
export function superstore_metadata(host) {
    return {
        description: `A copy of the **Superstore** sample dataset, hosted by ${host}: one row per order line.`,
        columns: {
            "Order Date": { description: "The day the order was placed." },
            "Ship Mode": {
                description: [
                    "| Mode | Speed |",
                    "| --- | ---: |",
                    "| Same Day | 1 (fastest) |",
                    "| First Class | 2 |",
                    "| Second Class | 3 |",
                    "| Standard Class | 4 |",
                ].join("\n"),
            },
            Segment: {
                description:
                    "The kind of customer:\n\n- Consumer\n- Corporate\n- Home Office",
            },
            Region: { description: "The US Census region of the customer." },
            Sales: { description: "The order line's **sales**, in USD." },
            Quantity: { description: "How many units were ordered." },
            Profit: {
                description:
                    "What the store made on this order line, in USD.\n\n> Can be negative.",
            },
            Discount: { description: "The fraction taken off the price." },
        },
    };
}
