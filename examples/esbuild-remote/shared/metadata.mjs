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

// Table and column metadata shared by the server and the browser client, which
// `<perspective-viewer>` shows in the workspace panel and in each column's
// settings "Info" tab.

export const SECURITIES_METADATA = {
    description: [
        "Randomly generated **quotes**, streamed from the server.",
        "",
        "The server appends a batch of rows on a timer and keeps the most recent rows only, so this table never stops updating.",
    ].join("\n"),
    columns: {
        name: { description: "The security's ticker symbol." },
        client: { description: "The (fictional) client who placed the quote." },
        lastUpdate: { description: "When the server generated this row." },
        chg: {
            description: "Percent change, uniformly random in `[-10, 10)`.",
        },
        bid: { description: "Bid price, uniformly random in `[90, 100)`." },
        ask: { description: "Ask price, uniformly random in `[100, 110)`." },
        vol: { description: "Volume, uniformly random in `[100, 110)`." },
    },
};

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
            Sales: { description: "The order line's **sales**, in USD." },
            Profit: {
                description:
                    "What the store made on this order line, in USD.\n\n> Can be negative.",
            },
            Discount: { description: "The fraction taken off the price." },
        },
    };
}
