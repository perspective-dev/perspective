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

import type { FacetRanges } from "../../layout/facet-axes.ts";

/**
 * Numeric extent — used by series + candlestick build pipelines for
 * value / category axis domains.
 */
export interface Domain {
    min: number;
    max: number;
}

/**
 * Union `next` (a freshly-computed extent) with `prev` (the prior
 * accumulator) IN PLACE on `next`, then return a fresh copy to store
 * back as the new accumulator. Idempotent when `prev` is null — `next`
 * is left untouched.
 *
 * Used by the `domain_mode: "expand"` mirror-back step in the series /
 * candlestick / cartesian build pipelines: mutating `next` in place
 * means every downstream assignment that reads from the pipeline
 * result struct automatically picks up the grown extent.
 */
export function expandDomainInPlace(prev: Domain | null, next: Domain): Domain {
    if (prev) {
        next.min = Math.min(prev.min, next.min);
        next.max = Math.max(prev.max, next.max);
    }

    return { min: next.min, max: next.max };
}

/**
 * Per-facet counterpart of {@link expandDomainInPlace}: union every
 * facet's fresh range with the accumulator entry stored under its
 * LABEL, in place on `ranges`, and return the next accumulator.
 *
 * Keyed by label rather than facet index — a split arriving or leaving
 * between updates shifts every later index. Labels absent from this
 * build are dropped from the returned map, so a departed facet neither
 * pins its history nor leaks. Idempotent across the chunks of one
 * upload: re-running it over ranges that already hold the union leaves
 * both sides unchanged.
 */
export function expandFacetRangesInPlace(
    prev: Map<string, Domain> | null,
    labels: readonly string[],
    ranges: FacetRanges,
): Map<string, Domain> {
    const next = new Map<string, Domain>();
    const n = Math.min(labels.length, ranges.count);
    for (let i = 0; i < n; i++) {
        const before = prev?.get(labels[i]);
        if (before) {
            ranges.widen(i, before.min, before.max);
        }

        // An untouched slot is inverted (`min > max`): nothing to keep.
        if (ranges.min[i] <= ranges.max[i]) {
            next.set(labels[i], { min: ranges.min[i], max: ranges.max[i] });
        }
    }

    return next;
}
