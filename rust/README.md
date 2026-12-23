# DSH in Rust

This directory is DSH, the native Rust rewrite of DeepSeek Harness. [AGENTS.md](AGENTS.md) describes the layout, the build commands and the rules for changes.

- `apps/dsh-gpui-web`: the application, shared by the macOS program and the WebAssembly browser version.
- `apps/dsh-native`: the macOS program.
- `apps/web`: the backend both versions use.
- `apps/dsh`: the host and plugin profile startup.
- `crates/<group>/<package>`: Rust versions of `packages/<group>/<package>`.
- `crates/cordis`: the plugin system and its bridge to the Node process that runs JavaScript plugins.
- `vendor/gpui`: DSH's modified copy of GPUI.
- `vendor/gpui_platform`: GPUI's GPU renderer and its macOS and browser platforms.
- `migration/manifest.json` and `tools/generate_scaffold.py`: records of how the original's packages were first divided into crates.
