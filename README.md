# DeepSeek Harness GPUI Rewrite

> **Work in progress:** this repository is an experimental native Rust rewrite of [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness). It is **not yet a complete or drop-in replacement**. Expect incomplete features, breaking changes, unstable behavior, and rapid forceful iteration while implementation, integration, and parity validation continue.

## Planned product

The goal is an indistinguishable full DeepSeek Harness clone rebuilt around Rust:

- **Native Rust backend** for sessions, agents, tools, workflows, subagents, skills, persistence, terminals, workspace files, models, providers, settings, accounts, permissions, and plugin orchestration.
- **Native GPUI desktop application** targeting pixel-for-pixel and behavior-for-behavior parity with the original desktop UI, including icons, fonts, themes, locales, keyboard/mouse behavior, Settings, More, General, model/provider settings, agent presets, built-in plugins, branching, transcript usage popovers, and workspace surfaces.
- **Rust browser web UI** written in Rust, compiled to WebAssembly, and served by a Rust Axum backend. The planned browser client uses Leptos/WASM and the same backend/session/protocol as the desktop app.
- **No Electron, React, Vite, WebView shell, or TypeScript runtime in the shipped product.** The original TypeScript tree is present only temporarily as the migration oracle.

## Plugin compatibility plan

DeepSeek Harness's everything-is-a-plugin architecture is in scope. Core and built-in plugins are being reimplemented in native Rust. Existing and third-party `cordis.yml` / `!!js` plugins are planned to run through a narrow JavaScript compatibility bridge with API shims; plugins that depend on unusual Node or Electron internals may require additional shims, and those gaps are treated as parity defects.

## Operational hardening plan

The rewrite is explicitly designed around user-reported operational pain in the original application, especially memory and process behavior. The hard product target is a base/light-use native application below **150 MiB RSS**, with no uncontrolled memory spillover or hidden growth:

- bounded host history and request residency;
- bounded persistence, cold search, indexing, and rebuild work;
- bounded transcript, terminal, catalog, scrollback, media, and diagnostic memory;
- byte-based stream backpressure and cancellation propagation;
- supervised process-tree ownership, cleanup, shutdown, and interrupted-session recovery;
- lower idle CPU, no production development polling, and observable memory/queue/pressure diagnostics.

The detailed operational requirements are in [oom-and-operational-issue-research.md](rust/migration/fusion/oom-and-operational-issue-research.md).

## Migration and validation plan

- TypeScript/React source, tests, styles, assets, locales, and running UI behavior are treated as the parity oracle.
- A deterministic TypeScript-to-Rust extraction pipeline generates machine-readable IR, type/function skeletons, JSX maps, and conversion bundles for implementation lanes.
- UI logic is being separated into platform-neutral state/view models so GPUI and Leptos adapters do not diverge.
- Validation includes Rust compile/format checks, oracle-derived behavior tests, Settings/More/plugin/model parity matrices, placeholder/shallow-port scans, browser security checks, keyless session replay, and end-to-end desktop/browser recordings.
- The TypeScript oracle tree will be removed or isolated after migration validation, leaving the repository overwhelmingly Rust.

## Current progress

This is **not ready for users yet**, but the rewrite has moved beyond a scaffold:

- latest central milestones: the **vm4 backend remediation wave-4 deep merge is central** (`baea3d31c2`) after full cross-branch integration repair — it carries session-controller hardening, model-catalog composition with picker directory + composer fallback, endpoint surface expansion, web backend composition fixes, and terminal/workspace depth, validated by green cargo checks across the gpui/web/desktop apps; **two Fusion audit-fix agents are now running continuous compare-then-fix passes** against the live oracle for both the native GPUI app and the browser WebUI, walking every user-visible surface (including scrollable settings contents, right-sidebar panels, dark mode, working-turn states, and animations) and fixing each verified delta in small rebased commits; earlier milestones: **real tool-using turns execute end-to-end** through the live NIM pipeline (oracle `write`/`bash` tools run, not just text responses); the browser WebUI runtime hang is fixed and validated; session reselection correctly restores transcripts with oracle hero/settling phases; transcript typing/markdown rendering is oracle-aligned and runtime-verified (bold markdown renders correctly); the memory-boot explosion is root-caused and fixed; the sandbox host-unary parity matrix passes; Web Settings mutation/composition, composer Enter behavior, plugin settings cards, and post-turn frame parity (session header, Chat/Trajectory tabs, Environment panel, model+effort label, turn counter) are merged; the browser right sidebar now renders its real oracle contents (Workspace files, New terminal, shell chooser, Browser, More tools, split/fullscreen/collapse controls); the bottom-left sidebar item correctly reads `More` in both apps; **the dsh-plugin.org registry compatibility matrix is 20/20 plugins installing and 16/20 activating** with real invocation passing on several, the remaining failure classes under active remediation; integration validation passes cargo checks and pre-push typecheck 5/5 on every merge; fresh runtime validation now confirms Bash/tool transcript rows render in the browser WebUI (live during turns and expandable after completion), the hero surface renders the oracle's centered `Into the Unknown` home with workspace/mode chips, the `Completed in Xs` hierarchy sits at the top of turn output, context-injection rows project during turns, the native session frame and open-in picker exist, and the trajectory swimlane rebuild plus collapsed-rail surfaces have landed in the native app — while browser-client wiring of several of those surfaces, session-title generation, usage-accounting completeness, and exact transcript action chrome remain under active remediation;
- the Rust workspace contains the migrated backend, session/persistence, tool, provider, plugin, workspace, terminal, settings, chat, and GPUI/Web UI crate families;
- the native GPUI application shell and the Rust/Leptos/WASM browser shell exist and share the Rust backend direction;
- workspace/session creation, listing, rename/follow behavior, persistence foundations, session projections, live Agent objects, controller facades, token accounting, and large parts of the settings/workspace/terminal/plugin surface are implemented in Rust;
- production composer execution is wired through the Rust `session/prompt` → agent facade → AgentLoop path and has been smoke-tested against NVIDIA NIM using `nvidia/nemotron-3.5-bolt-e4b`; the verified turn streamed visible assistant text, committed real usage accounting, and completed in about half a second in the development smoke;
- session persistence/migration catalog work, DeepSeek provider lifecycle work, plugin lifecycle work, workspace service behavior, and process-management foundations have been merged centrally;
- focused desktop development measurements currently show the native GPUI process starting about **4.8× faster** and using dramatically less memory than the original Electron development tree, but these are incomplete-development-build measurements rather than final product benchmarks;
- the full sidebar-files Rust test suite currently passes, including cancellation and subtree-cleanup lifecycle coverage;
- the first verify/fix remediation wave is merged centrally: localization/asset cleanup, bounded transcript row projection, settings-shell behavior, terminal styled rendering/scrollback ownership, ask-user tool error contracts, workspace row actions/remote search, and native stats/compaction surface fixes. Its integration validation included focused passing tests across ui-core, settings-general, terminal-controller, ask-user, and ui-prelude plus compile validation for the GPUI/chat/core crates;
- the first 38-lane backend remediation fleet is also merged centrally: it includes native service factories, session projection/publication work, system-prompt/persona composition, tool batching and cancellation repairs, persistence migration/runtime work, provider/catalog work, plugin lifecycle fixes, memory-budget hardening, and the first desktop connection/composition wiring. A later boot-composition fix centrally removed the prior Tokio runtime crash and missing native tool-executor factory, so the desktop backend now reaches `Ready` and the shell connects without manual recovery in the latest native runtime validation;
- the 38-lane product/web verify-and-fix fleet is merged centrally as well, covering broad desktop/browser product-surface repairs across session/composer UI behavior, settings/controller integration, workspace/terminal surfaces, accessibility/localization end-to-end fixes, and web host composition;
- the first exact visual-parity integration is central: the oracle-derived browser first-run shell and native GPUI first-run geometry/sidebar/composer parity work are merged, with Rust/WASM dependency isolation validated;
- the next visual wave is also central: browser first-run continuation, oracle-derived Settings modal/theme/control improvements, and the first native right-sidebar panel alignment are merged. Fresh screenshot comparison shows real convergence — the Rust shell now has a right-side terminal panel/chip and a closer Settings modal — but it is still visibly incomplete rather than indistinguishable;
- focused validation for that visual wave passed: Rust formatting, native GPUI check, 32/32 native shell tests, native and wasm32 `dsh-client-web` checks, and the repository pre-push typecheck gates;
- memory hardening now has its first measured baseline: debug whole-process-tree RSS peaked at **177.8 MiB** with only **0.1–0.2 MiB** quiescent growth and passing process-tree cleanup after two unbounded notification channels were bounded. This is not release compliance: the sub-150MiB target applies to optimized release builds, which still must be measured, and interactive transcript/terminal/workspace memory coverage remains incomplete;
- the browser chat slice now has its first central running-turn parity pass: oracle-shaped square stop control, animated running/elapsed-time state, initial token/elapsed completion line, blank-session reuse, exact browser tool-call edge-state preservation, usage detail accounting, websocket-driven live assistant streaming through `session/follow`, and explicit interrupted-turn terminal markers;
- the merged backend wave now includes host startup readiness, session attach/follow, terminal process-plane composition, LLM provider discovery, assistant-stream bridging, desktop prompt execution, and fork/attachment/update-queue command-plane work;
- real stop/cancel is proven end-to-end in the browser backend: a prompt was admitted, `session/cancel` was accepted, and the durable session recorded `turn/end` as user-aborted before returning to `running:false`;
- the native GPUI composer now reaches the real backend/model path: a fresh development-build test completed an NVIDIA NIM/Nemotron turn with assistant text and correct usage accounting (`20 input / 8 output / 28 total`), and the Preview Notice acknowledgement now persists; native live turns now render and restore across selection, and a second prompt can complete successfully; startup now connects cleanly, session reselection restored the completed transcript in the latest quick validation, and terminal creation is fixed end-to-end enough for a live bash prompt to run `echo hi`; raw internal control/status/requestConfig/usage/timing JSON no longer renders in the native transcript after the typed projection fix, and fresh-build runtime validation confirms bold markdown renders correctly; remaining blockers are transcript row-type parity (Completed header placement, Think/Tool/Ask-question disclosure rows), incomplete terminal/panel parity, and broader exact visual parity.

Active shared-VM verification and remediation fleets are continuously checking and fixing parity rather than only inventorying gaps. The latest native runtime audit is materially improved but still deliberately blocks release claims: backend startup reaches `Starting → Ready`, the shell connects without manual recovery, Preview Notice acknowledgement persists, a real NIM/Nemotron prompt completes, session reselection restored the transcript in a quick validation, and bash terminal creation now opens a live prompt that can execute input. Browser prompt execution also has a real working path through the Rust backend, AgentLoop, and NIM adapter, with live websocket streaming, usage/elapsed display, and explicit stop/interrupted markers. These are still interim compositions: browser prompting is text-only and does not yet expose the full production tool registry/provider catalog/settings mutation plane; native transcripts no longer dump the previously observed raw internal JSON, but still have incorrect unknown-system-row and markdown-rendering parity defects; the right sidebar still lacks exact oracle Start/workspace/browser/tool panel parity; Settings, plugins, presets, accounts, workflow surfaces, and terminal behavior remain incomplete. Major unfinished areas include exact TypeScript-derived visual parity across every UI state, full Settings/More/account/preset/plugin parity, full legacy JavaScript plugin compatibility, real-time multi-client synchronization, transcript/tool/workflow edge cases, packaging, final memory-budget proof, and end-to-end desktop/browser recordings.

Use the upstream [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) repository for the current supported product.

## Original project

DeepSeek Harness (`dsh`) is an open-source agent harness developed by [DeepSeek AI](https://deepseek.com), built on an everything-is-a-plugin architecture and powered by [Cordis](https://github.com/cordiverse/cordis). This repository preserves the original project license and attribution while experimenting with a native Rust implementation.

## License

[MIT](LICENSE)

Third-party dependencies and their licenses are disclosed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
