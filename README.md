# DeepSeek Harness GPUI Rewrite

English | [中文](README.zh.md)

> **Work in progress:** this repository is an experimental native Rust rewrite of [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness). It is **not yet a complete or drop-in replacement**. Expect incomplete features, breaking changes, unstable behavior, and rapid iteration while implementation, integration, and parity validation continue. There is no signed or packaged release yet.

## Planned product

The goal is a full DeepSeek Harness application rebuilt around Rust:

- **Native Rust backend** for sessions, agents, tools, workflows, subagents, skills, persistence, terminals, workspace files, models, providers, settings, accounts, permissions, and plugin orchestration.
- **Native GPUI desktop application** targeting pixel-for-pixel and behavior-for-behavior parity with the original desktop UI, including icons, fonts, themes, locales, keyboard/mouse behavior, Settings, More, General, model/provider settings, agent presets, built-in plugins, branching, transcript usage popovers, and workspace surfaces.
- **Rust browser web UI** written in Rust, compiled to WebAssembly, and served by a Rust Axum backend.
- **No Electron shell in the shipped product.** The original TypeScript tree is present only temporarily as the migration oracle.

## Plugin compatibility architecture

DeepSeek Harness's everything-is-a-plugin architecture is a first-class target — including the third-party market. The full market catalog (29,657 plugin repos) has been downloaded, scanned, and classified: ~25% pure-backend plugins (tools, models, agents), ~20% clean slot-rendering UI plugins, and ~55% UI plugins that use raw DOM, CSS selectors, canvas/WebGL, or host hacks.

Support is built on three render tiers, decided per plugin at **install time** by a static classifier and cached in a zero-copy index, so startup cost is constant regardless of how many plugins are installed:

1. **Native hoisting** — static themes, wallpapers, fonts, icons, and token-only skins are extracted at install time and rendered directly by GPUI with no web runtime at all.
2. **JSC-native slots** — clean React slot plugins execute in JavaScriptCore with their output rasterized into native GPUI surfaces.
3. **Embedded oracle bridge** — plugins that need a real DOM get one: the genuine oracle client code runs inside a single shared transparent WebKit overlay composited over the native shell. Because it is the oracle's own code executing, behavior is oracle-identical by construction.

Each shell region (sidebar, composer, header, conversation) independently picks one of three ownership states: untouched regions render as pure native GPUI at zero cost; regions with additive overlays composite plugin content on top; regions destructively rewritten by a plugin hand their pixels to the live oracle DOM inside the overlay, degrading that region only — never below oracle quality anywhere.

The design targets are explicit: startup time constant regardless of plugin count (500 installed plugins is the scaling bar), input-ready under 280ms cold, and idle memory below 195MiB. The full reasoning is in [rust/apps/dsh-gpui-web/docs/architecture/](rust/apps/dsh-gpui-web/docs/architecture/) — the master plan, the market scan report, the walls-and-breakthroughs analysis, and the zero-bug audit.

## Operational hardening plan

The rewrite is explicitly designed around user-reported operational pain in the original application, especially memory and process behavior. The hard product target is a base/light-use native application below **150 MiB RSS**, with no uncontrolled memory spillover or hidden growth:

- bounded host history and request residency;
- bounded persistence, cold search, indexing, and rebuild work;
- bounded transcript, terminal, catalog, scrollback, media, and diagnostic memory;
- byte-based stream backpressure and cancellation propagation;
- supervised process-tree ownership, cleanup, shutdown, and interrupted-session recovery;
- lower idle CPU, no production development polling, and observable memory/queue/pressure diagnostics.

The detailed operational requirements are in [oom-and-operational-issue-research.md](rust/migration/fusion/oom-and-operational-issue-research.md).

## What works today

Verified in the packaged native application with real model turns:

- **End-to-end chat** — sessions, workspaces, streaming turns, tool calls, markdown transcripts, usage accounting, permissions pills, interactive ask-question, session titles, and terminal execution against the live provider.
- **Real market plugins rendering natively** — multiple independent overlay plugins (mascots, floating status text, glyph toolbars, injected widgets) composite simultaneously through the shared overlay while a model turn completes. Plugins that were previously invisible or flagged unsupported now render.
- **Plugin infrastructure** — install-time classification, the zero-copy tier index, event-driven bridge lifecycle, persistent plugin storage (`localStorage`/IndexedDB survive restarts through a deterministic origin), and single-process WebContent consolidation.
- **Memory discipline in the WASM engine** — the vendored GPUI crate compiles to `wasm32-unknown-unknown`; the browser client boots at ~14MiB linear memory with zero growth across hundreds of repaints under real LRU glyph-atlas eviction.
- **Measurement culture** — an independent cold-start baseline is committed, and speed/memory claims are verified externally rather than self-reported.

## What is not done yet

Honest gaps, in rough priority order:

- **Exact visual parity** — many surfaces converge but are not pixel-identical to the oracle; the extraction/diff tooling (`rust/tools/extract-ui-spec.mjs`, `rust/tools/diff-ui-specs.py`) measures this element-by-element and drives fixes.
- **Known bugs** — an exhaustive audit of the native app produced a 28-item zero-bug mandate ([ZERO-BUG-MANDATE-AUDIT.md](rust/apps/dsh-gpui-web/docs/architecture/ZERO-BUG-MANDATE-AUDIT.md)) covering crash, leak, race, and correctness defects currently being fixed in severity order.
- **Destructive-plugin State 2 support** — additive overlay plugins render; deep shell rewrites are partially supported and under active construction.
- **Cold-start and memory endgame** — the measured baselines exist; the optimization levers (Node off the critical path, in-process host plane, lazy WebKit, Slim Anchor memory diet) are mid-implementation.
- **Top-10 market plugin verification** — the compatibility matrix is defined; per-plugin verification with screenshots is in progress.
- **Settings/presets/accounts/workflows parity**, real-time multi-client sync, packaging, and final budget proofs.

Use the upstream [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) repository for the current supported product.

## Original project

DeepSeek Harness (`dsh`) is an open-source agent harness developed by [DeepSeek AI](https://deepseek.com), built on an everything-is-a-plugin architecture and powered by [Cordis](https://github.com/cordiverse/cordis). This repository preserves the original project license and attribution while experimenting with a native Rust implementation.

## License

[MIT](LICENSE)

Third-party dependencies and their licenses are disclosed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
