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

const DEFAULT_LIMIT = 4;

const SPLIT_OVER = 2500;

const TITLE_LENGTH = 60;

const K1 = 1.2;

const B = 0.75;

const STOP_WORDS = new Set([
    "the",
    "a",
    "an",
    "of",
    "to",
    "is",
    "in",
    "and",
    "or",
    "for",
]);

/** Lowercase tokens, where an identifier containing `_` also yields its parts. */
function tokenize(text) {
    return text
        .toLowerCase()
        .split(/[^\p{Alphabetic}\p{N}_]+/u)
        .filter((x) => x && !STOP_WORDS.has(x))
        .flatMap((x) =>
            x.includes("_") ? [x, ...x.split("_").filter(Boolean)] : [x],
        );
}

/** `chunk` split at paragraph boundaries into parts of a searchable size. */
function splitChunk({ title, path = "", text }) {
    const parts = [];
    if (text.length <= SPLIT_OVER) {
        parts.push(text);
    } else {
        let part = "";
        for (const paragraph of text.split("\n\n")) {
            if (part && part.length + paragraph.length > SPLIT_OVER) {
                parts.push(part);
                part = "";
            }

            part = part ? `${part}\n\n${paragraph}` : paragraph;
        }

        parts.push(part);
    }

    return parts.map((x) => ({
        title: title || text.slice(0, TITLE_LENGTH),
        path,
        text: x,
    }));
}

function buildIndex(entries) {
    const chunks = entries.flatMap(splitChunk);
    const postings = new Map();
    const lengths = chunks.map(({ title, text }, idx) => {
        const tokens = tokenize(`${title} ${text}`);
        for (const token of tokens) {
            if (!postings.has(token)) {
                postings.set(token, new Map());
            }

            const posting = postings.get(token);
            posting.set(idx, (posting.get(idx) ?? 0) + 1);
        }

        return tokens.length;
    });

    const total = lengths.reduce((x, y) => x + y, 0);
    const average = Math.max(total / Math.max(lengths.length, 1), 1);
    return { entries, chunks, postings, lengths, average };
}

/** The best `limit` chunks for a keyword query, ranked by BM25. */
function search({ chunks, postings, lengths, average }, query, limit) {
    const scores = new Map();
    for (const term of new Set(tokenize(query))) {
        const posting = postings.get(term);
        if (!posting) {
            continue;
        }

        const df = posting.size;
        const idf = Math.log((chunks.length - df + 0.5) / (df + 0.5) + 1);
        for (const [idx, tf] of posting) {
            const norm = K1 * (1 - B + (B * lengths[idx]) / average);
            const score = (idf * tf) / (tf + norm);
            scores.set(idx, (scores.get(idx) ?? 0) + score);
        }
    }

    return [...scores]
        .sort((x, y) => y[1] - x[1] || x[0] - y[0])
        .slice(0, limit)
        .map(([idx]) => chunks[idx]);
}

export default function ({ query, limit }, { docs, state }) {
    const entries = docs.chunks ?? [];
    if (state.docs_index?.entries !== entries) {
        state.docs_index = buildIndex(entries);
    }

    const results = search(state.docs_index, query, limit ?? DEFAULT_LIMIT);
    return results.length > 0
        ? { results }
        : {
              results,
              hint: "No matches - retry with different, more specific keywords",
          };
}
