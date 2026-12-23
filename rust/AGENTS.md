# DSH (Rust)

DSH is a native rewrite of DeepSeek Harness in Rust. The interface is drawn with GPUI; sessions, the agent loop and storage run in the same process. JavaScript plugins, and bundled packages DSH has no Rust version of, run in a Node child process. The original TypeScript application in `../packages` and `../apps` is the reference for intended behavior and is read-only.

## Where things are

| Path | Holds |
|---|---|
| `apps/dsh-gpui-web/` | The application. `src/app/` is the interface, `src/platform/` what differs between macOS and the browser. The same code compiles to WebAssembly for the browser version. |
| `apps/dsh-native/` | The macOS program: `src/main.rs` reads the arguments, starts the host and opens the application. |
| `apps/web/` | The backend both versions use: sessions, tools, prompts (`src/session_content.rs`, `src/product.rs`), files, accounts. `assets/skills/` holds the skills DSH gives its agent. |
| `apps/dsh/` | Starts the host and the plugin profile. |
| `crates/<group>/<package>/` | Rust versions of the original's `packages/<group>/<package>/`. |
| `crates/cordis/` | The plugin system and the bridge to the Node process (`src/js_bridge/`). |
| `computer-use/` | The helper that runs computer use with trycua's Cua Driver. It is a Cargo workspace of its own; see [computer-use/README.md](computer-use/README.md). |
| `vendor/gpui/` | DSH's own modified copy of GPUI: elements, layout, windows and the scene. `vendor/GPUI-WASM-PLAN.md` logs the changes. |
| `vendor/gpui_platform/` | What GPUI runs on: the GPU renderer (`src/gpu_renderer/`), macOS (`src/mac/`), the browser (`src/web/`) and the text system both use. |
| `apps/dsh-gpui-web/docs/architecture/` | Design notes and measurements. They record the state at their date; check the code. |

`apps/dsh-gpui/` and `apps/desktop*/` are earlier shells and not the shipped application, but `dsh-native` compiles `apps/dsh-gpui/src/launch.rs`.

## Build and check

Run from `rust/`:

```sh
cargo check --locked -p dsh-native
cargo test --locked -p dsh-gpui-web --lib
cargo test --locked -p dsh-app-web --lib <filter>
cargo build --profile fast --locked -p dsh-native
cargo build --release --locked -p dsh-native
```

Use the `fast` profile to try a change; it compiles only the changed parts of a crate. Measure and install `release` builds.

Only `apps/dsh-native` may depend on `vendor/gpui_platform` on macOS. A renderer or macOS change then compiles that crate and the program, not the interface. Every program calls `gpui_platform::install()` before it creates a `gpui::Application`.

The root `pnpm` commands build and test the original, not DSH. The browser version needs its own build; see [apps/dsh-gpui-web/README.md](apps/dsh-gpui-web/README.md). Packaging is described in [apps/dsh-gpui-web/tools/PACKAGING.md](apps/dsh-gpui-web/tools/PACKAGING.md).

A change reaches the user only after the application is rebuilt, installed and restarted. Quitting DSH ends the sessions running in it, so ask before installing or restarting.

## Rules

- Match the original's behavior unless the user asks for something else, and check its source rather than guessing.
- Code under `src/app/` runs on macOS and in the browser. Put system calls in `src/platform/`, with a version for each.
- Text the user sees comes from the locale tables, in every supported language.
- Run the tests of the crate you changed. Look at interface changes in the running application, in the light and dark themes.
