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

import { execSync } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import * as url from "node:url";

const HERE = path.dirname(url.fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "../../..");
const HOST = /host: (.+?)$/m.exec(execSync("rustc -vV").toString())[1];
const VERSION = /^version = "(.+?)"$/m.exec(
    fs.readFileSync(path.join(HERE, "../Cargo.toml"), "utf8"),
)[1];

const FLAG = process.argv.indexOf("--benchmark-dir");
const BENCHMARK_DIR = path.resolve(
    FLAG >= 0
        ? process.argv[FLAG + 1]
        : path.join(ROOT, "js_framework_benchmarks"),
);

const NAME = "perspective-ui";

/** The `package.json` and `package-lock.json` the benchmark reads an entry from. */
function descriptors(name) {
    const head = {
        name: `js-framework-benchmark-keyed-${name}`,
        version: "1.0.0",
    };

    const manifest = {
        ...head,
        description: `Benchmark for ${name}`,
        license: "Apache-2.0",
        "js-framework-benchmark": {
            frameworkVersion: VERSION,
            frameworkHomeURL: "https://github.com/perspective-dev/perspective",
            issues: [1139],
            language: "Rust",
        },
        scripts: {
            "build-prod":
                "echo The built files are written by rust/perspective-ui/bench/build.mjs",
        },
    };

    const lock = {
        ...head,
        lockfileVersion: 3,
        requires: true,
        packages: { "": { ...head, license: "Apache-2.0" } },
    };

    return { "package.json": manifest, "package-lock.json": lock };
}

/** Build the benchmark entry in `dist/<name>`, and copy it into the benchmark when that is checked out. */
function build(name) {
    execSync(
        `cargo bundle --target=${HOST} -- perspective_ui_bench --example-of perspective-ui --release --no-tracing`,
        {
            cwd: HERE,
            stdio: "inherit",
            env: { ...process.env, PSP_ROOT_DIR: "../../.." },
        },
    );

    const entry = path.join(HERE, "dist", name);
    fs.mkdirSync(entry, { recursive: true });
    fs.cpSync(path.join(HERE, "dist/wasm"), path.join(entry, "dist"), {
        recursive: true,
        filter: (x) => !x.endsWith(".d.ts"),
    });

    fs.copyFileSync(
        path.join(HERE, "index.html"),
        path.join(entry, "index.html"),
    );

    for (const [file, json] of Object.entries(descriptors(name))) {
        fs.writeFileSync(
            path.join(entry, file),
            JSON.stringify(json, null, 2) + "\n",
        );
    }

    const keyed = path.join(BENCHMARK_DIR, "frameworks/keyed");
    if (fs.existsSync(keyed)) {
        fs.cpSync(entry, path.join(keyed, name), { recursive: true });
        console.log(`Copied ${name} to ${path.join(keyed, name)}`);
    } else {
        console.log(`Built ${entry}; no benchmark at ${BENCHMARK_DIR}`);
    }
}

build(NAME);
