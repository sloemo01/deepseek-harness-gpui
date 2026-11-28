# Integrated-head production placeholder scan

Baseline: `57a22bc1c9` (`57a22bc1c9747bb065bf72aa8a7435697f503641`), scanned read-only at `2026-11-28T04:11:01.072727+00:00`.

## Verdict

**Integrated head is still a partial migration scaffold, not production parity.** The scan confirms 222 empty generated production target scopes and critical composition-root wiring gaps across agent presets, built-in plugins, models/providers, General settings, and Settings/More. These are integrated-head defects, not merely pre-integration baseline notes.

## Exact integrated-head counts

| Metric | Count |
|---|---:|
| Rust files scanned in `rust/crates`, `rust/apps`, `rust/python` | 2569 |
| Manifest implementation units | 472 |
| Manifest crate/package target scopes | 662 |
| Target scopes with Rust implementation evidence | 434 |
| Empty generated production placeholder scopes | 222 |
| Intentional empty composition scopes (excluded) | 6 |
| Oracle LOC assigned to empty placeholder scopes | 310418 / 691152 (44.91%) |
| `todo!` occurrences | 0 |
| `unimplemented!` occurrences | 0 |
| Confirmed production `panic!` placeholders | 0 |
| Crate `lib.rs` files that are only `pub mod units;` | 372 / 419 |

## Critical integrated-head wiring defects

| ID | Defect | Integrated-head evidence | Oracle / validation |
|---|---|---|---|
| `D-INTEG-001` | **hardcoded-local-mock-conversation** — Sending a message must enter the real profile-composed session/agent pipeline, stream model/provider results and tool events through the Host protocol, persist them in the session log, and support cancellation/reconnect. | `rust/apps/dsh-gpui/src/main.rs`:49; The shell stores conversation state only in local memory. | `apps/cli/src/profile-boot.ts:1-5,279-333`; Side-by-side oracle/Rust launch with the same workspace and prompt: compare session events, persisted log, streamed frames, cancellation, errors, and reconnect. A local echo without a model call is a failure. |
| `D-INTEG-002` | **empty-host-no-profile-plugin-composition** — `dsh` must load supported profiles, compose built-in bundles/plugins/presets/providers, expose authenticated unary and streaming Remote endpoints, and fail loud on misconfiguration. | `rust/apps/dsh/src/config.rs`:5; Only web and desktop-host commands are exposed. | `apps/cli/src/profile-boot.ts:1-5,192-232,279-333`; Launch oracle and Rust `dsh --profile headless`/`--profile web`; compare accepted profiles, registered endpoints, admission behavior, a keyless recorded-session turn, and a controlled provider stream. |
| `D-INTEG-003` | **missing-settings-more-plugin-registration-wiring** — The native shell must mount the complete More and Settings composition: General rows, Models/providers, Agent presets, Plugins and nested plugin configuration, Account, Remote connection, schedules/jobs/entries, localization, persistence, and all edge states. | `rust/apps/dsh-gpui/Cargo.toml`; No dependency on any client settings, sidebar feature, agent-preset, plugin-manager, model-settings, remote-connection, or slot composition crate. | `packages/client/ui-settings-general/src/client/index.ts:1-8,85-104,145-210`; Run oracle and GPUI with identical locale/theme/profile fixtures; traverse every Settings/More entry and compare slot registrations, navigation, copy, controls, persistence, empty/error states, keyboard/focus behavior, and pixel layout. |
| `D-INTEG-004` | **desktop-oracle-shell-units-empty** — Port the complete native Desktop shell behavior, including main process, backend supervision/retry, window chrome, welcome/mandatory update, deep links, menus/tray, updates, file actions, crash recovery, and packaging support. | `rust/apps/desktop/src/units/u016c/mod.rs`:3; The target scope owning apps/desktop/src/main.ts is empty. | `apps/desktop/src/main.ts:1-3,29-73`; Run the oracle desktop specs and packaged smoke matrix against the Rust/GPUI product on macOS and Windows; compare startup, reopen, deep link, close-to-tray, update, quit, crash, and upgrade behavior. |
| `D-INTEG-005` | **model-layer-partial-empty-placeholders** — All provider-neutral LLM runtime behavior and every provider adapter/catalog/listing/serialization path must be implemented and registered through profile composition. | `rust/crates/llm/llm-deepseek/src/units/u087b/mod.rs`:3; The unit owning listing, model metadata, request serialization, upload index, transport, SSE, and wire types is empty. | `packages/llm/llm-deepseek/src/index.ts:40-49`; Replay controlled provider fixtures and real DeepSeek streaming/listing/file requests against oracle and Rust; compare request bytes, retry/timeout, chunk order, errors, pricing/capability metadata, and cancellation. |
| `D-INTEG-006` | **remote-stream-mux-not-wired-into-host** — The running Host must admit and upgrade `/api/remote.mux`, bind one Peer at upgrade, dispatch logical streams with ordering/backpressure/cancellation/heartbeat semantics, and clean up on disconnect. | `rust/crates/host/src/lib.rs`:98; The runnable Host router exposes health and unary RPC only. | `packages/api/gateway/src/stream-server.ts:1,56-98`; Use protocol fixtures to open concurrent streams, interleave uplink/downlink/cancel/end, hit byte budgets, close/reconnect, and compare exact frame ordering and failures with the oracle. |
| `D-INTEG-007` | **hardcoded-unimplemented-rrule-runtime-branch** — RRULE schedules must validate, normalize, persist, dispatch, and advance exactly like the oracle recurrence engine. | `rust/crates/schedule/schedule/src/units/u024a/domain.rs`:555; RRule records always return InvalidRule in this runtime facade instead of resolving the next occurrence. | `packages/schedule/schedule/src/domain.ts:1197-1273`; Run oracle schedule recurrence fixtures across time zones, DST, invalid/effective rules, dispatch ordering, catch-up, pause/resume, and persistence reload; compare errors and scheduledAt exactly. |
| `D-INTEG-008` | **windows-desktop-backend-control-unimplemented** — Windows must launch and supervise the backend with equivalent readiness, control, teardown, process-tree containment, tray/relaunch, and installer handoff behavior. | `rust/crates/host/src/supervisor.rs`:926; Non-Unix process backend start always fails because the desktop control channel is unimplemented. | `apps/desktop/src/host-process.ts:entire file`; Run clean Windows install/launch/relaunch/quit/update/orphan-process tests against oracle and Rust artifacts; validate child readiness, control channel, teardown escalation, and session-end behavior. |

## Required Settings/More parity roll-up

Counts roll up every manifest target scope owned by the packages named in `rust/migration/fusion/more-settings-parity.json`; they are surface-impact counts, not claims that every line of a shared package is a Settings row.

| Surface | Target scopes | Empty placeholders | Oracle LOC in empty scopes |
|---|---:|---:|---:|
| `more` | 30 | 24 | 35018 / 39190 |
| `settings-shell` | 4 | 2 | 2538 / 3748 |
| `general` | 36 | 28 | 39244 / 47532 |
| `account` | 4 | 0 | 0 / 4426 |
| `models` | 6 | 2 | 2868 / 7557 |
| `agent-presets` | 2 | 0 | 0 / 3272 |
| `remote-connection` | 3 | 2 | 2312 / 3736 |
| `plugin-management` | 46 | 27 | 39602 / 65562 |

## Empty-placeholder domain roll-up

| Domain | Empty target scopes | Assigned oracle LOC |
|---|---:|---:|
| `architecture-experimental-support` | 64 | 92786 |
| `architecture-ui-foundation` | 31 | 46730 |
| `architecture-ui-conversation` | 30 | 42926 |
| `architecture-apps-shell` | 18 | 22824 |
| `architecture-ui-workspace` | 17 | 22793 |
| `architecture-ui-settings` | 16 | 21529 |
| `architecture-core-runtime` | 14 | 17593 |
| `architecture-plugin-system` | 13 | 15507 |
| `architecture-model-layer` | 8 | 13620 |
| `architecture-tools-execution` | 8 | 10053 |
| `architecture-api-host` | 3 | 4057 |

## Highest-impact exact placeholder paths

Every one of these files consists only of generated comments and the line `Replace this placeholder with the Rust implementation owned by this unit.` Full ownership and oracle-file expansion is in `placeholder-scan.json` and `ownership-map.json`.

| Crate/unit | Path | Source package | Oracle LOC | Parity surface |
|---|---|---|---:|---|
| `dsh-client-ui-trajectory` / `u136b` | `rust/crates/client/ui-trajectory/src/units/u136b/mod.rs` | `packages/client/ui-trajectory` | 3607 | — |
| `dsh-typert-generator` / `u088` | `rust/crates/typert/generator/src/units/u088/mod.rs` | `packages/typert/generator` | 3471 | — |
| `dsh-client-ui-conversation` / `u118a` | `rust/crates/client/ui-conversation/src/units/u118a/mod.rs` | `packages/client/ui-conversation` | 3255 | general, more |
| `dsh-client-ui-trajectory` / `u140b` | `rust/crates/client/ui-trajectory/src/units/u140b/mod.rs` | `packages/client/ui-trajectory` | 2188 | — |
| `dsh-experimental-timeline` / `u074b` | `rust/crates/experimental/timeline/src/units/u074b/mod.rs` | `packages/experimental/timeline` | 2175 | plugin-management |
| `dsh-client-ui-trajectory` / `u135b` | `rust/crates/client/ui-trajectory/src/units/u135b/mod.rs` | `packages/client/ui-trajectory` | 2086 | — |
| `dsh-experimental-client-ui-forge` / `u056c` | `rust/crates/experimental/client-ui-forge/src/units/u056c/mod.rs` | `packages/experimental/client-ui-forge` | 2000 | plugin-management |
| `dsh-experimental-client-ui-forge` / `u050b` | `rust/crates/experimental/client-ui-forge/src/units/u050b/mod.rs` | `packages/experimental/client-ui-forge` | 1996 | plugin-management |
| `dsh-experimental-liveshare` / `u061c` | `rust/crates/experimental/liveshare/src/units/u061c/mod.rs` | `packages/experimental/liveshare` | 1996 | — |
| `dsh-extensions-cordis-host-runner` / `u095b` | `rust/crates/extensions/cordis-host-runner/src/units/u095b/mod.rs` | `packages/extensions/cordis-host-runner` | 1994 | — |
| `dsh-client-ui-dockkit` / `u128c` | `rust/crates/client/ui-dockkit/src/units/u128c/mod.rs` | `packages/client/ui-dockkit` | 1992 | — |
| `dsh-extensions-cordis-client-runner` / `u096b` | `rust/crates/extensions/cordis-client-runner/src/units/u096b/mod.rs` | `packages/extensions/cordis-client-runner` | 1991 | — |
| `dsh-client-ui-schedule` / `u160b` | `rust/crates/client/ui-schedule/src/units/u160b/mod.rs` | `packages/client/ui-schedule` | 1990 | more |
| `dsh-session-session-format-v0-to-v1` / `u025b` | `rust/crates/session/session-format-v0-to-v1/src/units/u025b/mod.rs` | `packages/session/session-format-v0-to-v1` | 1986 | — |
| `dsh-client-ui-schedule` / `u149a` | `rust/crates/client/ui-schedule/src/units/u149a/mod.rs` | `packages/client/ui-schedule` | 1982 | more |
| `dsh-client-ui-primitives` / `u131a` | `rust/crates/client/ui-primitives/src/units/u131a/mod.rs` | `packages/client/ui-primitives` | 1976 | — |
| `dsh-app-desktop` / `u014b` | `rust/apps/desktop/src/units/u014b/mod.rs` | `apps/desktop` | 1973 | — |
| `dsh-experimental-webworker-runtime` / `u076b` | `rust/crates/experimental/webworker-runtime/src/units/u076b/mod.rs` | `packages/experimental/webworker-runtime` | 1972 | — |
| `dsh-app-desktop` / `u015c` | `rust/apps/desktop/src/units/u015c/mod.rs` | `apps/desktop` | 1970 | — |
| `dsh-client-ui-primitives` / `u130a` | `rust/crates/client/ui-primitives/src/units/u130a/mod.rs` | `packages/client/ui-primitives` | 1967 | — |
| `dsh-client-ui-plugin-manager` / `u151b` | `rust/crates/client/ui-plugin-manager/src/units/u151b/mod.rs` | `packages/client/ui-plugin-manager` | 1967 | plugin-management |
| `dsh-experimental-client-ui-forge` / `u067b` | `rust/crates/experimental/client-ui-forge/src/units/u067b/mod.rs` | `packages/experimental/client-ui-forge` | 1965 | plugin-management |
| `dsh-experimental-deepseek-chat-import` / `u071b` | `rust/crates/experimental/deepseek-chat-import/src/units/u071b/mod.rs` | `packages/experimental/deepseek-chat-import` | 1964 | — |
| `dsh-experimental-claude-code-mods` / `u063c` | `rust/crates/experimental/claude-code-mods/src/units/u063c/mod.rs` | `packages/experimental/claude-code-mods` | 1961 | — |
| `dsh-app-desktop` / `u014a` | `rust/apps/desktop/src/units/u014a/mod.rs` | `apps/desktop` | 1959 | — |
| `dsh-experimental-liveshare` / `u065b` | `rust/crates/experimental/liveshare/src/units/u065b/mod.rs` | `packages/experimental/liveshare` | 1959 | — |
| `dsh-client-ui-chat` / `u116c` | `rust/crates/client/ui-chat/src/units/u116c/mod.rs` | `packages/client/ui-chat` | 1957 | general |
| `dsh-session-session-persistence-jsonl` / `u020b` | `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs` | `packages/session/session-persistence-jsonl` | 1955 | — |
| `dsh-experimental-inspector` / `u047a` | `rust/crates/experimental/inspector/src/units/u047a/mod.rs` | `packages/experimental/inspector` | 1949 | — |
| `dsh-llm-llm-deepseek` / `u087b` | `rust/crates/llm/llm-deepseek/src/units/u087b/mod.rs` | `packages/llm/llm-deepseek` | 1949 | — |
| `dsh-client-ui-chat` / `u116b` | `rust/crates/client/ui-chat/src/units/u116b/mod.rs` | `packages/client/ui-chat` | 1947 | general |
| `dsh-llm-llm-pi-ai` / `u084b` | `rust/crates/llm/llm-pi-ai/src/units/u084b/mod.rs` | `packages/llm/llm-pi-ai` | 1943 | — |
| `dsh-client-ui-deliverables` / `u167b` | `rust/crates/client/ui-deliverables/src/units/u167b/mod.rs` | `packages/client/ui-deliverables` | 1940 | — |
| `dsh-experimental-liveshare` / `u065a` | `rust/crates/experimental/liveshare/src/units/u065a/mod.rs` | `packages/experimental/liveshare` | 1930 | — |
| `dsh-app-desktop` / `u012b` | `rust/apps/desktop/src/units/u012b/mod.rs` | `apps/desktop` | 1923 | — |
| `dsh-client-ui-workspace` / `u163b` | `rust/crates/client/ui-workspace/src/units/u163b/mod.rs` | `packages/client/ui-workspace` | 1919 | — |
| `dsh-client-ui-sidebar` / `u168b` | `rust/crates/client/ui-sidebar/src/units/u168b/mod.rs` | `packages/client/ui-sidebar` | 1917 | more |
| `dsh-app-desktop` / `u013b` | `rust/apps/desktop/src/units/u013b/mod.rs` | `apps/desktop` | 1913 | — |
| `dsh-experimental-liveshare` / `u061b` | `rust/crates/experimental/liveshare/src/units/u061b/mod.rs` | `packages/experimental/liveshare` | 1911 | — |
| `dsh-experimental-inspector` / `u066a` | `rust/crates/experimental/inspector/src/units/u066a/mod.rs` | `packages/experimental/inspector` | 1911 | — |

## Pre-integration versus integrated-head evidence

- **Pre-integration evidence (not counted as a production defect):** `rust/migration/fusion/rust-gpui-integration-plan.md:58-62` recorded the earlier scaffold: a static GPUI demo, no host connection, and placeholder RPC. `rust/migration/fusion/more-settings-parity.json` recorded no More/Settings entry points wired into the root.
- **Integrated-head evidence (counted):** at `57a22bc1c9`, `dsh-gpui` still stores sent messages in a local `Vec` and never invokes the backend; `dsh` still constructs an empty `HostState::default`; the native shell manifest links no settings/plugin/model/agent-preset feature crates; and 222 manifest target scopes remain exact generated placeholders.

## Negative scan results and exclusions

- No `todo!` or `unimplemented!` macro occurrences were found.
- No confirmed production `panic!` placeholder was found. Bare `panic!()` occurrences are test assertion helpers; other panic uses are invariant assertions or tests.
- No confirmed placeholder UI copy (`coming soon`, `under construction`, etc.) was found. Composer `placeholder.*` keys are legitimate input-copy keys.
- Six intentionally empty composition modules are excluded because they explicitly export no Rust runtime surface and declare runtime rows in `cordis.patch.yml`.
- `rust/migration/**`, `rust/tools/**`, build outputs, and generated support artifacts were excluded as defect locations. Migration/fusion files were used only as oracle or pre-integration evidence.

## Artifact guide

- `placeholder-scan.json`: complete scan metadata, counts, evidence, and all defect records.
- `placeholder-scan.csv`: compact one-row-per-defect export.
- `ownership-map.json` / `ownership-map.csv`: all 662 target scopes with unit/crate/source ownership, status, oracle files, LOC, and parity-surface mapping.
- `scan.py`: reproducible read-only scanner used to generate these artifacts.
