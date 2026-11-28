# Next-wave routing — main 2de7d16d3d + vm4 9a2c28a3

Machine-readable inventory: `next-wave-routing.json`.

## vm4-backend (38)

| Lane | Kind | Defects | Title |
|---|---|---|---|
| `NX4-001` | implementation | `PS-001`, `PPM-008` | Resolve native composition inventory and legacy escape ledger |
| `NX4-002` | implementation | `PS-001`, `PPM-008`, `WTB-010` | Native core plugin factories: session/persistence/projection |
| `NX4-003` | implementation | `PS-001`, `PPM-008`, `PPM-001` | Native core plugin factories: LLM/provider/runtime |
| `NX4-004` | implementation | `PS-001`, `PS-003`, `PPM-008` | Native core plugin factories: tools/execution |
| `NX4-005` | implementation | `PS-001`, `PPM-008` | Native product plugin factories wave A |
| `NX4-006` | implementation | `PS-001`, `PPM-008` | Native product plugin factories wave B |
| `NX4-007` | implementation | `PS-001`, `PPM-008` | Native product plugin factories wave C |
| `NX4-008` | implementation | `PS-001`, `PPM-008` | Remove production Node bridge first-party rows |
| `NX4-009` | implementation | `PS-002` | Canonical tool contract residual unification |
| `NX4-010` | implementation | `PS-003` | Canonical tool adapter consumer migration batch 1 |
| `NX4-011` | implementation | `PS-003` | Canonical tool adapter consumer migration batch 2 |
| `NX4-012` | implementation | `PS-003` | Canonical tool adapter consumer migration batch 3 |
| `NX4-013` | implementation | `TS2RUST-FE4A6A311B-002`, `TS2RUST-FE4A6A311B-005` | Session surface residual type exactness |
| `NX4-014` | implementation | `TS2RUST-FE4A6A311B-003` | Session preparation lifetime completion |
| `NX4-015` | implementation | `WTB-011` | JSONL format catalog integration |
| `NX4-016` | implementation | `WTB-012` | Divergent JSONL implementation quarantine |
| `NX4-017` | implementation | `WTB-010` | Persistence backend profile selection |
| `NX4-018` | implementation | `PS-004`, `SP-003` | Projection registration completion |
| `NX4-019` | implementation | `SP-004`, `SP-008` | Token meter integration reconciliation |
| `NX4-020` | implementation | `TS2RUST-FE4A6A311B-001` | SettingsForms residual lifecycle parity |
| `NX4-021` | implementation | `TS2RUST-FE4A6A311B-009` | Workspace registry service composition |
| `NX4-022` | implementation | `WTB-003` | Workspace order/membership persistence |
| `NX4-023` | implementation | `PPM-001` | LLM runtime plane residual adapters |
| `NX4-024` | implementation | `PPM-003`, `TS2RUST-FE4A6A311B-004` | DeepSeek provider lifecycle completion |
| `NX4-025` | implementation | `PPM-002` | pi-ai adapter core |
| `NX4-026` | implementation | `PPM-002` | pi-ai auth/login flows |
| `NX4-027` | implementation | `PPM-002`, `PPM-007` | pi-ai metadata/model catalog |
| `NX4-028` | implementation | `PS-005` | System prompt registration adapter |
| `NX4-029` | implementation | `PPM-006` | Persona/preset system prompt integration |
| `NX4-030` | implementation | `PPM-004` | Agent preset composition mounting |
| `NX4-031` | implementation | `PPM-005` | Agent preset remote/session projection |
| `NX4-032` | implementation | `PPM-011` | Plugin lifecycle backend service |
| `NX4-033` | implementation | `PPM-011` | Plugin lifecycle operations/persistence |
| `NX4-034` | implementation | `PS-006` | Checkpoint waterfall production wiring |
| `NX4-035` | implementation | `PS-006` | Checkpoint failure-path completion |
| `NX4-036` | implementation | `TS2RUST-FE4A6A311B-008` | Win32 process contract surface |
| `NX4-037` | implementation | `TS2RUST-FE4A6A311B-008` | Cross-platform process behavior validation fixes |
| `NX4-038` | implementation | `GAP-COMPOSER-001` | Composer production adapter hardening |

## vm5-product-web (37)

| Lane | Kind | Defects | Title |
|---|---|---|---|
| `NX5-001` | implementation | `SMP-004`, `SMP-016`, `SMP-017`, `SMP-018`, `SMP-019` | Settings shell verification fixes |
| `NX5-002` | implementation | `SMP-008`, `SMP-009`, `SMP-011`, `SMP-012`, `SMP-013` | General settings control fixes |
| `NX5-003` | implementation | `SMP-010` | Shortcuts editor behavior fixes |
| `NX5-004` | implementation | `SMP-014`, `SMP-007`, `SMP-015`, `SMP-021`, `SMP-022` | Updates/remote/version/locale fixes |
| `NX5-005` | implementation | `SMP-005`, `PPM-009` | Models settings catalog/write fixes |
| `NX5-006` | implementation | `SMP-006`, `PPM-010`, `PPM-012` | Preset/plugin settings behavior fixes |
| `NX5-007` | implementation | `SMP-002`, `SMP-020` | Account launcher/menu fixes |
| `NX5-008` | implementation | `SMP-002` | Account auth/settings flow fixes |
| `NX5-009` | implementation | `SMP-003` | Onboarding flow fixes |
| `NX5-010` | implementation | `WTB-003`, `WTB-004`, `WTB-005` | Workspace browser mutation fixes |
| `NX5-011` | implementation | `WTB-003`, `WTB-006` | Workspace ownership/file-context fixes |
| `NX5-012` | implementation | `WTB-001` | Session branching UX fixes |
| `NX5-013` | implementation | `WTB-007`, `WTB-008` | Terminal controller integration fixes |
| `NX5-014` | implementation | `WTB-007`, `WTB-009` | Terminal rendering/scrollback fixes |
| `NX5-015` | implementation | `SP-001`, `SP-002`, `TS2RUST-FE4A6A311B-006` | StatsPills/ContextMeter fixes |
| `NX5-016` | implementation | `SP-005`, `SP-007` | Turn-tail usage integration fixes |
| `NX5-017` | implementation | `SP-006`, `TS2RUST-FE4A6A311B-007`, `TS2RUST-FE4A6A311B-010` | Compaction/turn navigator fixes |
| `NX5-018` | implementation | `PS-011`, `PS-012`, `PS-013`, `PS-014` | Shared UI asset/store dedupe completion |
| `NX5-019` | implementation | `PS-008` | StatsTable experimental behavior completion |
| `NX5-020` | implementation | `PS-009` | Voice capture/device state completion |
| `NX5-021` | implementation | `PS-009` | Voice transcription/dialog completion |
| `NX5-022` | implementation | `WEB-UI-003` | Web boot/routing/deep-link fixes |
| `NX5-023` | implementation | `WEB-UI-008` | Web transcript parity fixes |
| `NX5-024` | implementation | `WEB-UI-010` | Web navigation freshness fixes |
| `NX5-025` | implementation | `WEB-UI-013`, `WEB-UI-009` | Web interactions/queue/feedback fixes |
| `NX5-026` | implementation | `WEB-UI-011`, `WEB-UI-009` | Web settings/account/models/presets fixes |
| `NX5-027` | implementation | `WEB-UI-012`, `WEB-UI-009` | Web files/terminal/open-in-app fixes |
| `NX5-028` | implementation | `WEB-UI-015` | Web localization/accessibility fixes |
| `NX5-029` | implementation | `WEB-UI-016` | Web styling/CSP fixes |
| `NX5-030` | implementation | `WEB-UI-009` | Web composition orphan-slot activation fixes |
| `NX5-031` | implementation | `WEB-UI-005`, `WEB-UI-007` | Web exact API transport client fixes |
| `NX5-032` | implementation | `WEB-UI-004`, `WEB-UI-006` | Web binary attachment client fixes |
| `NX5-033` | implementation | `GAP-COMPOSER-001` | Desktop composer execution UX wiring |
| `NX5-034` | implementation | `SMP-017`, `WEB-UI-015` | GPUI responsive/focus/accessibility residue |
| `NX5-035` | implementation | `SMP-001`, `SMP-022`, `PS-014` | Product localization/key regression fixes |
| `NX5-036` | implementation | `PS-013`, `WEB-UI-012` | Open-in-app/store integration fixes |
| `NX5-037` | implementation | `WTB-005`, `WEB-UI-010` | Workspace search/result pagination fixes |

## vm3-validation-memory-parity (38)

| Lane | Kind | Defects | Title |
|---|---|---|---|
| `VM3X-001` | validation+fix | `PS-001` | Desktop cold-start RSS under 150MiB verification |
| `VM3X-002` | validation+fix | `WTB-002` | Desktop idle memory after session open |
| `VM3X-003` | validation+fix | `SP-005`, `TS2RUST-FE4A6A311B-007` | Long transcript memory boundedness |
| `VM3X-004` | validation+fix | `WTB-003` | Workspace browser memory boundedness |
| `VM3X-005` | validation+fix | `WTB-009` | Terminal scrollback memory boundedness |
| `VM3X-006` | validation+fix | `WEB-UI-009` | Web browser client memory/asset footprint |
| `VM3X-007` | validation+fix | `SP-003`, `SP-009` | Session projection memory/cache boundedness |
| `VM3X-008` | validation+fix | `PS-008`, `PS-009` | Voice/stats/media memory boundedness |
| `VM3X-009` | validation+fix | `SMP-004`, `SMP-017` | Settings shell behavior verification matrix |
| `VM3X-010` | validation+fix | `SMP-008`, `SMP-009`, `SMP-011` | General settings oracle diff verification |
| `VM3X-011` | validation+fix | `SMP-010` | Shortcuts editor oracle verification |
| `VM3X-012` | validation+fix | `SMP-005`, `PPM-009` | Models settings provider/catalog verification |
| `VM3X-013` | validation+fix | `SMP-006`, `PPM-010`, `PPM-012` | Preset/plugin settings verification |
| `VM3X-014` | validation+fix | `SMP-002`, `SMP-020` | Account/auth/more launcher verification |
| `VM3X-015` | validation+fix | `SMP-003` | Onboarding sequence verification |
| `VM3X-016` | validation+fix | `WTB-003`, `WTB-004`, `WTB-005` | Workspace grouping/actions/search verification |
| `VM3X-017` | validation+fix | `WTB-007`, `WTB-008`, `WTB-009` | Terminal controller/rendering verification |
| `VM3X-018` | validation+fix | `WTB-001` | Session branching/fork verification |
| `VM3X-019` | validation+fix | `SP-001`, `SP-002` | StatsPills/context meter verification |
| `VM3X-020` | validation+fix | `SP-005`, `SP-006`, `SP-007` | Turn-tail/compaction usage verification |
| `VM3X-021` | validation+fix | `WEB-UI-003` | Web boot/deep-link verification |
| `VM3X-022` | validation+fix | `WEB-UI-008`, `WEB-UI-010` | Web transcript/navigation verification |
| `VM3X-023` | validation+fix | `WEB-UI-013` | Web interaction/feedback verification |
| `VM3X-024` | validation+fix | `WEB-UI-011` | Web settings/account verification |
| `VM3X-025` | validation+fix | `GAP-COMPOSER-001` | Composer execution verification on merged branches |
| `VM3X-026` | validation+fix | `GAP-COMPOSER-001` | Composer cancellation/queue/steer verification |
| `VM3X-027` | validation+fix | `WTB-010`, `WTB-011`, `WTB-012` | Persistence JSONL roundtrip/migration verification |
| `VM3X-028` | validation+fix | `PS-004`, `SP-003`, `SP-004` | Projection replay/sessionStats/tokenmeter verification |
| `VM3X-029` | validation+fix | `PPM-001`, `PPM-003` | LLM provider/stream/error parity verification |
| `VM3X-030` | validation+fix | `PS-002`, `PS-003` | Tool schema/tool execution parity verification |
| `VM3X-031` | validation+fix | `TS2RUST-FE4A6A311B-002`, `TS2RUST-FE4A6A311B-005` | TS2RUST session conversion quality re-audit |
| `VM3X-032` | validation+fix | `TS2RUST-FE4A6A311B-001` | TS2RUST settings conversion quality re-audit |
| `VM3X-033` | validation+fix | `TS2RUST-FE4A6A311B-006`, `TS2RUST-FE4A6A311B-007`, `TS2RUST-FE4A6A311B-010` | TS2RUST conversation conversion quality re-audit |
| `VM3X-034` | validation+fix | `PS-008`, `PS-009`, `PS-011` | Placeholder/shallow/duplicate implementation rescan |
| `VM3X-035` | validation+fix | `SMP-001`, `SMP-022`, `PS-011`, `PS-014` | Localization key/asset duplicate verification |
| `VM3X-036` | validation+fix | `WEB-UI-005`, `WEB-UI-007` | Wire/protocol oracle diff harness |
| `VM3X-037` | validation+fix | `WTB-010`, `WTB-011` | Persistence/wire migration fixture harness |
| `VM3X-038` | validation+fix | `TS2RUST-FE4A6A311B-008`, `WTB-006` | Cross-platform path/process verification |

## primary-integration-composer (37)

| Lane | Kind | Defects | Title |
|---|---|---|---|
| `NXP-001` | implementation | `SP-004`, `SP-008` | Resolve token-meter merge conflict semantically |
| `NXP-002` | implementation | `TS2RUST-FE4A6A311B-002`, `TS2RUST-FE4A6A311B-005` | Merge vm4 session-surface changes into main |
| `NXP-003` | implementation | `PS-002`, `PS-003` | Merge vm4 canonical tool changes into main |
| `NXP-004` | implementation | `TS2RUST-FE4A6A311B-001` | Merge vm4 settingsforms into main |
| `NXP-005` | implementation | `WTB-010`, `WTB-011`, `WTB-012` | Merge vm4 persistence composition into main |
| `NXP-006` | implementation | `PPM-001`, `PPM-003` | Merge vm4 llm-plane into main |
| `NXP-007` | implementation | `PS-006` | Merge vm4 checkpoint policy into main |
| `NXP-008` | implementation | `GAP-COMPOSER-001` | Merge vm4 composer execution into main |
| `NXP-009` | validation+fix | `GAP-COMPOSER-001` | Composer REAL-composition happy path |
| `NXP-010` | validation+fix | `GAP-COMPOSER-001` | Composer cancellation during model stream |
| `NXP-011` | validation+fix | `GAP-COMPOSER-001` | Composer cancellation during tool execution |
| `NXP-012` | validation+fix | `GAP-COMPOSER-001` | Composer queue/steer/followup matrix |
| `NXP-013` | validation+fix | `GAP-COMPOSER-001`, `PPM-001` | Composer provider failure/retry matrix |
| `NXP-014` | validation+fix | `GAP-COMPOSER-001`, `PS-003` | Composer tool failure/unknown outcome matrix |
| `NXP-015` | validation+fix | `GAP-COMPOSER-001`, `SP-003`, `SP-004` | Composer usage accounting verification |
| `NXP-016` | validation+fix | `GAP-COMPOSER-001`, `WTB-010` | Composer resume/replay verification |
| `NXP-017` | validation+fix | `GAP-COMPOSER-001`, `WEB-UI-007` | Web session/prompt end-to-end verification |
| `NXP-018` | validation+fix | `GAP-COMPOSER-001` | Desktop session/prompt end-to-end verification |
| `NXP-019` | implementation | `PS-001`, `PPM-008` | Host composition factory integration wave 1 |
| `NXP-020` | implementation | `PS-001`, `PPM-008` | Host composition factory integration wave 2 |
| `NXP-021` | implementation | `PS-001` | Host startup assertions/legacy escape enforcement |
| `NXP-022` | implementation | `WEB-UI-002`, `WEB-UI-007` | Web backend composition coordination |
| `NXP-023` | implementation | `WEB-UI-005` | Web transport/mux/recovery integration |
| `NXP-024` | implementation | `WEB-UI-004`, `WEB-UI-006` | Web byte upload/binary attachment integration |
| `NXP-025` | implementation | `WEB-UI-014`, `PS-007` | Web TLS/public-url/trusted-host integration |
| `NXP-026` | validation+fix | `WTB-003`, `TS2RUST-FE4A6A311B-009` | Workspace controller integration validation |
| `NXP-027` | validation+fix | `WTB-007` | Terminal controller integration validation |
| `NXP-028` | validation+fix | `TS2RUST-FE4A6A311B-001`, `SMP-004` | Settings remote/controller integration validation |
| `NXP-029` | validation+fix | `PPM-004`, `PPM-005` | Preset composition integration validation |
| `NXP-030` | validation+fix | `PPM-011`, `PPM-008` | Plugin lifecycle integration validation |
| `NXP-031` | implementation | `PS-001` | Cargo workspace check/fix integration |
| `NXP-032` | implementation | `PS-001` | Formatting/typecheck integration gate |
| `NXP-033` | validation+fix | `GAP-COMPOSER-001` | Desktop launch smoke validation |
| `NXP-034` | validation+fix | `WEB-UI-001`, `GAP-COMPOSER-001` | Web launch smoke validation |
| `NXP-035` | validation+fix | `PS-001` | Packaging/resource size validation |
| `NXP-036` | validation+fix | `PS-001` | Final memory whole-app RSS gate |
| `NXP-037` | validation | `PS-001` | Final parity defect triage/update |

## Initial execution

Started workflow `wfr-46847bcbca3b48dba38c91a082ad8eff` with 8 high-confidence shared-VM verify-and-fix lanes owned by the validation/memory/parity fleet. Lane evidence lands in `lane-results/`; production fixes are isolated `vm3rem/<lane>` branches/worktrees and are not PRs.

## Central baseline update `3e49246a50`

vm4 remediation/composer is merged centrally at `3e49246a50`; `9a2c28a3` is now an ancestor of the baseline. Routing lanes `NXP-001` through `NXP-008` are obsolete/complete as merge lanes. `NXP-009` through `NXP-037` remain validation/integration gates and should run from `3e49246a50`. The central report says the real NIM composer smoke passes in 0.54s with exact event order and usage 20/8/28; independent validation lanes should still verify behavior and parity rather than treating smoke success as full parity.

## Turn elapsed parity requirement

`UI-ELAPSED-001` is routed into `VM3X-020` and the running `stats-usage-surface` verify/fix lane. It requires exact Rust GPUI/Web transcript parity for running and completed elapsed-time UI such as `Completed in 48s`, including cancellation/failure variants, localization key `message.turnProcess.took`, formatting rules, missing start/end behavior, and reconnect clock behavior.

## Central baseline update `2e24373669`

vm4 wave-3 backend/persistence/provider/plugin/win32 integration is merged centrally at `2e24373669`; use this baseline for new validation/memory/parity lanes. Remaining `implemented-or-partial-in-vm4-unmerged` routing statuses were normalized to `implemented-or-partial-in-central-needs-verification` because the vm4 branch is now an ancestor of central main.
