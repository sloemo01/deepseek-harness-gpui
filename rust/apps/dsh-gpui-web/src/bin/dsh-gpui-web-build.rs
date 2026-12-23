//! Builds the GPUI browser client into `<dsh-web dist>/gpui/`.
//!
//! Build tooling only: the served payload is the Rust wasm module plus
//! wasm-bindgen-generated glue and a static `index.html` and stylesheet; there is no
//! handwritten JavaScript.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const HELP: &str = "Usage: cargo run -p dsh-gpui-web --bin dsh-gpui-web-build -- [options]\n\n\
Build the GPUI browser client into <dist>/gpui/, where dsh-web serves it at /gpui/.\n\n\
Options:\n\
  --dist <directory>   dsh-web dist directory (default: DSH_WEB_DIST or apps/web/dist)\n\
  --profile <profile>  cargo profile: dev or release (default: release)\n\
  --no-precompress     skip the brotli siblings (and delete stale ones), for quick rebuilds\n\
  -h, --help           show this help\n\n\
Requirements: the wasm32-unknown-unknown Rust target and a wasm-bindgen CLI whose\n\
version matches the wasm-bindgen crate in Cargo.lock (`cargo install wasm-bindgen-cli\n\
--version <locked> --locked`), or WASM_BINDGEN pointing at one.\n";

const CRATE: &str = "dsh-gpui-web";
const ARTIFACT: &str = "dsh_gpui_web";
const SUBDIRECTORY: &str = "gpui";

/// `{version}` names the build: the Host serves these files as immutable, so an
/// unversioned URL would keep a returning visitor on the first build they loaded.
const INDEX_HTML: &str = "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"utf-8\" />\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n    <title>DSH</title>\n    <link rel=\"icon\" type=\"image/svg+xml\" href=\"./favicon.svg\" />\n    <link rel=\"stylesheet\" href=\"./gpui.css?v={version}\" />\n    <script type=\"module\" src=\"./dsh_gpui_web.js?v={version}\"></script>\n  </head>\n  <body>\n    <canvas id=\"dsh-gpui\"></canvas>\n    <noscript>DeepSeek Harness requires WebAssembly.</noscript>\n  </body>\n</html>\n";

struct Options {
    dist: PathBuf,
    profile: String,
    precompress: bool,
}

fn rust_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("apps/dsh-gpui-web is two directories below the Rust workspace root")
        .to_path_buf()
}

fn parse_args() -> Result<Option<Options>, String> {
    let root = rust_root();
    let mut dist = env::var_os("DSH_WEB_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("apps/web/dist"));
    let mut profile = "release".to_string();
    let mut precompress = true;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--dist" => {
                dist = args
                    .next()
                    .ok_or("option '--dist <directory>' argument missing")?
                    .into()
            }
            "--profile" => {
                profile = args
                    .next()
                    .ok_or("option '--profile <profile>' argument missing")?
            }
            "--no-precompress" => precompress = false,
            other => return Err(format!("unexpected argument '{other}'")),
        }
    }
    if profile != "dev" && profile != "release" {
        return Err(format!("--profile must be dev or release, got {profile:?}"));
    }
    if dist.is_relative() {
        dist = root.join(dist);
    }
    Ok(Some(Options {
        dist,
        profile,
        precompress,
    }))
}

fn run(command: &mut Command, description: &str) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|error| format!("could not start {description}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{description} failed with {status}"))
    }
}

fn build(options: &Options) -> Result<(), String> {
    let root = rust_root();
    let target_dir = root.join("target/wasm");
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsStr::new("cargo").into());
    let mut cargo = Command::new(cargo);
    if options.profile == "release" {
        // Whole-program optimization shrinks the module the browser downloads
        // and compiles; the wasm target directory is separate, so native
        // release builds keep the workspace profile.
        cargo
            .env("CARGO_PROFILE_RELEASE_LTO", "fat")
            .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1");
    }
    run(
        cargo
            .current_dir(&root)
            .env("CARGO_TARGET_DIR", &target_dir)
            .args([
                "build",
                "--lib",
                "-p",
                CRATE,
                "--target",
                "wasm32-unknown-unknown",
            ])
            .args(["--profile", &options.profile]),
        "cargo build",
    )?;
    let profile_dir = if options.profile == "dev" {
        "debug"
    } else {
        "release"
    };
    let wasm = target_dir
        .join("wasm32-unknown-unknown")
        .join(profile_dir)
        .join(format!("{ARTIFACT}.wasm"));
    let output = options.dist.join(SUBDIRECTORY);
    fs::create_dir_all(&output)
        .map_err(|error| format!("cannot create {}: {error}", output.display()))?;
    let bindgen = env::var_os("WASM_BINDGEN").unwrap_or_else(|| OsStr::new("wasm-bindgen").into());
    let mut bindgen = Command::new(bindgen);
    if options.profile == "release" {
        // Function names only serve debuggers; release pages never read them.
        bindgen.args(["--remove-name-section", "--remove-producers-section"]);
    }
    run(
        bindgen
            .args(["--target", "web", "--no-typescript", "--out-dir"])
            .arg(&output)
            .arg(&wasm),
        "wasm-bindgen",
    )?;
    let glue = output.join(format!("{ARTIFACT}.js"));
    let mut source = fs::read_to_string(&glue)
        .map_err(|error| format!("cannot read {}: {error}", glue.display()))?;
    let wasm_path = output.join(format!("{ARTIFACT}_bg.wasm"));
    let wasm = fs::read(&wasm_path)
        .map_err(|error| format!("cannot read {}: {error}", wasm_path.display()))?;
    let css = include_bytes!("../../assets/gpui.css");
    let mut hasher = DefaultHasher::new();
    (&wasm, &source, css).hash(&mut hasher);
    let version = format!("{:016x}", hasher.finish());
    source.push_str(&format!(
        "\n__wbg_init({{ module_or_path: new URL('{ARTIFACT}_bg.wasm?v={version}', import.meta.url) }});\n"
    ));
    fs::write(&glue, source).map_err(|error| format!("cannot write glue: {error}"))?;
    fs::write(output.join("gpui.css"), css)
        .map_err(|error| format!("cannot write gpui.css: {error}"))?;
    fs::write(
        output.join("favicon.svg"),
        include_bytes!("../../../web/assets/favicon.svg"),
    )
    .map_err(|error| format!("cannot write favicon.svg: {error}"))?;
    fs::write(
        output.join("index.html"),
        INDEX_HTML.replace("{version}", &version),
    )
    .map_err(|error| format!("cannot write index.html: {error}"))?;
    // The first script of the plugin page's iframe; the Host names it there.
    fs::write(
        output.join("plugin-frame.js"),
        include_bytes!("../platform/plugin_frame.js"),
    )
    .map_err(|error| format!("cannot write plugin-frame.js: {error}"))?;
    copy_plugin_runtime(&root, &output)?;
    // The host sends a `.br` sibling to browsers that accept brotli; release
    // pays for the densest setting once here instead of on every load.
    let quality = if options.profile == "release" { 11 } else { 5 };
    for name in [format!("{ARTIFACT}_bg.wasm"), format!("{ARTIFACT}.js")] {
        if options.precompress {
            precompress(&output.join(&name), quality)?;
        } else {
            // A stale sibling would be served in place of the new build.
            let stale = output.join(format!("{name}.br"));
            if stale.exists() {
                fs::remove_file(&stale)
                    .map_err(|error| format!("cannot remove {}: {error}", stale.display()))?;
            }
        }
    }
    let wasm_size = wasm.len();
    println!(
        "dsh-gpui-web: wrote {} ({wasm_size} wasm bytes)",
        output.display()
    );
    Ok(())
}

/// Copy the plugin client runtime page (`apps/web/dist-gpui-bridge`, built by
/// `vite build -c vite.gpui-bridge.config.ts`) beside the client when present.
/// Without it the client runs without third-party plugin surfaces.
fn copy_plugin_runtime(rust_root: &Path, output: &Path) -> Result<(), String> {
    let source = rust_root.join("../apps/web/dist-gpui-bridge");
    if !source.join("plugin-runtime.html").is_file() {
        println!("dsh-gpui-web: no plugin runtime at {}; skipped", source.display());
        return Ok(());
    }
    copy_tree(&source, output)
        .map_err(|error| format!("cannot copy plugin runtime: {error}"))
}

fn copy_tree(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// The build tool only runs natively; a wasm check of the package still
/// compiles this binary, where the encoder dependency is absent.
#[cfg(target_arch = "wasm32")]
fn precompress(_: &Path, _: i32) -> Result<(), String> {
    Ok(())
}

/// Write `<path>.br`, brotli-compressed at `quality` with a 16 MiB window.
#[cfg(not(target_arch = "wasm32"))]
fn precompress(path: &Path, quality: i32) -> Result<(), String> {
    let source = fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut packed = Vec::with_capacity(source.len() / 3);
    let params = brotli::enc::BrotliEncoderParams {
        quality,
        lgwin: 24,
        ..Default::default()
    };
    brotli::BrotliCompress(&mut source.as_slice(), &mut packed, &params)
        .map_err(|error| format!("cannot compress {}: {error}", path.display()))?;
    let target = path.with_file_name(format!(
        "{}.br",
        path.file_name().and_then(|name| name.to_str()).unwrap_or_default()
    ));
    fs::write(&target, packed).map_err(|error| format!("cannot write {}: {error}", target.display()))
}

fn main() -> ExitCode {
    match parse_args() {
        Ok(None) => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Ok(Some(options)) => match build(&options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("dsh-gpui-web-build: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("dsh-gpui-web-build: {error}\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}
