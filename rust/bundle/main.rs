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

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, exit};

use wasm_bindgen_cli_support::{Bindgen, EncodeInto};

const USAGE: &str = "Usage: bundle <ARTIFACT> [-r | --release | --fast] [--features <FEATURES>] \
                     [--no-tracing] [--example-of <PACKAGE>]";

/// Command line arguments for the `bundle` tool.
#[derive(Default)]
struct BundleArgs {
    /// Artifact name
    artifact: String,

    /// Compile in release mode?
    release: bool,

    /// Compile with the `fast` profile?
    fast: bool,

    /// Extra features to build with
    features: Option<String>,

    /// Omit the `tracing/release_max_level_warn` feature, for crates which do
    /// not depend on `tracing`.
    no_tracing: bool,

    /// The package the artifact is an example of, when it is not a package's
    /// library.
    example_of: Option<String>,
}

impl BundleArgs {
    /// Parse the process arguments, exiting with [`USAGE`] when malformed.
    fn parse() -> Self {
        Self::parse_from(env::args().skip(1)).unwrap_or_else(|msg| {
            eprintln!("{msg}\n\n{USAGE}");
            exit(2)
        })
    }

    /// Parse an argument list, or describe why it is malformed.
    fn parse_from(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self::default();
        let mut artifact = None;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => {
                    println!("{USAGE}");
                    exit(0)
                },
                "-r" | "--release" => parsed.release = true,
                "--fast" => parsed.fast = true,
                "--no-tracing" => parsed.no_tracing = true,
                "--features" => {
                    parsed.features = Some(args.next().ok_or("`--features` requires a value")?)
                },
                "--example-of" => {
                    parsed.example_of = Some(args.next().ok_or("`--example-of` requires a value")?)
                },
                flag if flag.starts_with('-') => match flag.strip_prefix("--features=") {
                    Some(features) => parsed.features = Some(features.to_owned()),
                    None => return Err(format!("Unknown argument `{flag}`")),
                },
                _ if artifact.is_some() => return Err(format!("Unexpected argument `{arg}`")),
                _ => artifact = Some(arg),
            }
        }

        if parsed.release && parsed.fast {
            return Err("`--release` and `--fast` are mutually exclusive".to_owned());
        }

        parsed.artifact = artifact.ok_or("Missing <ARTIFACT>")?;
        Ok(parsed)
    }
}

/// The `cargo` profile to build and bundle.
#[derive(Clone, Copy, PartialEq)]
enum Profile {
    Dev,
    Release,
    Fast,
}

impl Profile {
    /// The `cargo build` arguments which select this profile.
    fn cargo_args(self) -> &'static [&'static str] {
        match self {
            Profile::Dev => &[],
            Profile::Release => &["--release"],
            Profile::Fast => &["--profile", "fast"],
        }
    }

    /// The name of this profile's directory under the `cargo` target dir.
    fn dir(self) -> &'static str {
        match self {
            Profile::Dev => "debug",
            Profile::Release => "release",
            Profile::Fast => "fast",
        }
    }
}

/// Run the packages `build` task with the appropriate flags. These can't be
/// defined in the `/.cargo/config.toml` because they would define this build
/// script's parameters also, and there is no way to reset e.g. the `target`
/// field to the host platform.
fn build(
    pkg: Option<&str>,
    example: Option<&str>,
    profile: Profile,
    features: Vec<String>,
    tracing: bool,
) {
    let features = if tracing {
        format!("tracing/release_max_level_warn,{}", features.join(","))
    } else {
        features.join(",")
    };

    // Build RUSTFLAGS including target-specific flags from config.toml and new
    // panic flags These are the flags from .cargo/config.toml for
    // wasm32-unknown-unknown target
    let target_flags = [
        "--cfg=getrandom_backend=\"wasm_js\"",
        "--cfg=web_sys_unstable_apis",
        "-Ctarget-feature=+bulk-memory,+simd128,+relaxed-simd,+reference-types",
    ];

    let rustflags = target_flags.join(" ");
    let mut cmd = Command::new("cargo");
    cmd.env("RUSTFLAGS", rustflags)
        .args(["build"])
        .args(["--features", &features])
        .args(["--target", "wasm32-unknown-unknown"])
        .args(["-Z", "build-std=std,panic_abort"])
        .args(profile.cargo_args());

    if let Some(pkg) = pkg {
        cmd.args(["-p", pkg]);
    }

    match example {
        Some(example) => cmd.args(["--example", example]),
        None => cmd.args(["--lib"]),
    };

    cmd.execute()
}

/// The workspace root, per the repo-wide `$PSP_ROOT_DIR` convention (set by
/// each package's `build.mjs`).
fn root_dir() -> Option<PathBuf> {
    Some(PathBuf::from(env::var("PSP_ROOT_DIR").ok()?))
}

/// The `cargo` target directory: `$CARGO_TARGET_DIR` when set (which
/// [`build`]'s `cargo` invocation honors too, keeping the two coherent),
/// else the workspace-config target directory under `$PSP_ROOT_DIR`.
fn target_dir() -> PathBuf {
    let dir = env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .ok()
        .or_else(|| Some(root_dir()?.join("rust/target")));

    let Some(dir) = dir else {
        eprintln!("Set $PSP_ROOT_DIR (or $CARGO_TARGET_DIR) to locate build artifacts.");
        exit(1);
    };

    dir
}

/// Generate the `wasm-bindgen` JavaScript and WASM bindings.
fn bindgen(outdir: &Path, artifact: &str, is_example: bool, profile: Profile) {
    let mut input = target_dir()
        .join("wasm32-unknown-unknown")
        .join(profile.dir());

    if is_example {
        input.push("examples");
    }

    input.push(format!("{artifact}.wasm"));

    // `reference_types` is deprecated but the internal detection
    // mechanism that replaces it fails silently with perspective's
    // copmiler optimziations, namely `strip = true`.
    #[allow(deprecated)]
    Bindgen::new()
        .web(true)
        .unwrap()
        .keep_debug(profile == Profile::Dev)
        .input_path(input)
        .encode_into(EncodeInto::Always)
        .typescript(true)
        .reference_types(true)
        .out_name(&format!("{}.wasm", artifact.replace('_', "-")))
        .generate(outdir)
        .unwrap();
}

/// The oldest Binaryen accepted. Version 116 verifiably lacks `table.fill`
/// parsing, which wasm-bindgen's externref pass emits when the artifact is
/// built without `strip`; `install_binaryen.mjs` pins 132. The floor is
/// defensive, not exact.
const WASM_OPT_MIN_VERSION: u32 = 118;

/// One command line for EVERY bundle build. The feature set is the union of
/// what `build`'s RUSTFLAGS request and what the `target_features` section
/// advertises un-stripped (among them `multivalue`, which `wasm-bindgen`
/// auto-enables from that same section). `-g` preserves the name section
/// when one exists; on a stripped artifact it costs only an empty
/// name-section header, so prod and dev need not diverge.
const WASM_OPT_ARGS: &[&str] = &[
    "-Oz",
    "--enable-bulk-memory",
    "--enable-reference-types",
    "--enable-simd",
    "--enable-relaxed-simd",
    "--enable-nontrapping-float-to-int",
    "--enable-multivalue",
    "--enable-sign-ext",
    "--enable-mutable-globals",
    "-g",
];

/// Locate the Binaryen `wasm-opt` binary: `$WASM_OPT`, the native toolchain
/// installed by `tools/scripts/install_binaryen.mjs` under `$PSP_ROOT_DIR`,
/// then `$PATH`.
fn find_wasm_opt() -> Option<PathBuf> {
    if let Ok(path) = env::var("WASM_OPT") {
        return Some(PathBuf::from(path));
    }

    if let Some(toolchain) = root_dir().map(|x| x.join(".binaryen/bin/wasm-opt"))
        && toolchain.exists()
    {
        return Some(toolchain);
    }

    Some(PathBuf::from("wasm-opt")).filter(|x| {
        Command::new(x)
            .arg("--version")
            .output()
            .is_ok_and(|x| x.status.success())
    })
}

/// Binaryen's major version, from `wasm-opt --version`.
fn wasm_opt_version(bin: &Path) -> Option<u32> {
    let output = Command::new(bin).arg("--version").output().ok()?;
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .find_map(|x| x.parse().ok())
}

/// Run `wasm-opt` and output the new binary on top of the old one.
fn opt(outpath: &Path, profile: Profile) {
    if profile != Profile::Release {
        return;
    }

    let Some(bin) = find_wasm_opt() else {
        eprintln!(
            "`wasm-opt` (Binaryen >= {WASM_OPT_MIN_VERSION}) is required. `pnpm run \
             postinstall:binaryen` installs it under $PSP_ROOT_DIR/.binaryen, or set $WASM_OPT."
        );

        exit(1);
    };

    match wasm_opt_version(&bin) {
        Some(version) if version >= WASM_OPT_MIN_VERSION => (),
        version => {
            let version = version.map_or("unknown".to_string(), |x| x.to_string());
            eprintln!(
                "{} is Binaryen version {version}; version >= {WASM_OPT_MIN_VERSION} is required \
                 (`table.fill` parsing, emitted by wasm-bindgen's externref pass on un-stripped \
                 artifacts).",
                bin.display(),
            );

            exit(1);
        },
    }

    Command::new(&bin)
        .args(WASM_OPT_ARGS)
        .arg(outpath)
        .arg("-o")
        .arg(outpath)
        .execute();
}

fn main() {
    let args = BundleArgs::parse();
    let outdir = Path::new("dist/wasm");
    let profile = match (args.release, args.fast) {
        (_, true) => Profile::Fast,
        (true, _) => Profile::Release,
        _ => Profile::Dev,
    };

    let example = args.example_of.is_some().then(|| args.artifact.clone());
    let package = args
        .example_of
        .clone()
        .unwrap_or_else(|| args.artifact.replace('_', "-"));

    let outpath = &Path::new(outdir).join(format!(
        "{}.wasm",
        args.artifact.replace("-js", "").replace('_', "-")
    ));

    let features = args
        .features
        .unwrap_or_default()
        .split(',')
        .map(|x| x.to_string())
        .collect();

    build(
        Some(package.as_str()),
        example.as_deref(),
        profile,
        features,
        !args.no_tracing,
    );

    bindgen(outdir, args.artifact.as_str(), example.is_some(), profile);
    opt(outpath, profile);
}

trait SimpleCommand {
    fn execute(&mut self);
}

impl SimpleCommand for Command {
    fn execute(&mut self) {
        match self.status().ok().and_then(|x| x.code()) {
            Some(0) => (),
            Some(x) => exit(x),
            None => exit(1),
        }
    }
}
