# Verify/fix lane summary

Baseline: `2e24373669`
Workflow: `wfr-46847bcbca3b48dba38c91a082ad8eff`

Lanes: 8; statuses: fix-committed=6, partial=2

## Pushed production fix branches

- `vm3rem/localization-key-asset-audit` at `0ff439e78f86` — fix-committed; artifacts `lane-results/localization-key-asset-audit/`
- `vm3rem/memory-transcript-boundedness` at `5f527a41c92f` — fix-committed; artifacts `lane-results/memory-transcript-boundedness/`
- `vm3rem/settings-shell-behavior` at `7330efab80aa` — fix-committed; artifacts `lane-results/settings-shell-behavior/`
- `vm3rem/stats-usage-surface` at `37e906e1758f` — partial; artifacts `lane-results/stats-usage-surface/`
- `vm3rem/terminal-controller-rendering` at `612ea0207c55` — fix-committed; artifacts `lane-results/terminal-controller-rendering/`
- `vm3rem/tool-schema-execution-parity` at `f87117202d93` — fix-committed; artifacts `lane-results/tool-schema-execution-parity/`
- `vm3rem/workspace-actions-search` at `e7b1a8f214ba` — fix-committed; artifacts `lane-results/workspace-actions-search/`

## Validation-only/partial lanes

- `persistence-roundtrip-migration` — partial; no branch because residual defects are centrally owned backend migration integration scope.

## Integration overlap risks

- `vm3rem/localization-key-asset-audit` ∩ `vm3rem/memory-transcript-boundedness`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/localization-key-asset-audit` ∩ `vm3rem/settings-shell-behavior`: `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs`
- `vm3rem/localization-key-asset-audit` ∩ `vm3rem/stats-usage-surface`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/localization-key-asset-audit` ∩ `vm3rem/terminal-controller-rendering`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/localization-key-asset-audit` ∩ `vm3rem/workspace-actions-search`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/memory-transcript-boundedness` ∩ `vm3rem/settings-shell-behavior`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/memory-transcript-boundedness` ∩ `vm3rem/stats-usage-surface`: `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
- `vm3rem/memory-transcript-boundedness` ∩ `vm3rem/terminal-controller-rendering`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/memory-transcript-boundedness` ∩ `vm3rem/workspace-actions-search`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/settings-shell-behavior` ∩ `vm3rem/stats-usage-surface`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/settings-shell-behavior` ∩ `vm3rem/terminal-controller-rendering`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/settings-shell-behavior` ∩ `vm3rem/workspace-actions-search`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/stats-usage-surface` ∩ `vm3rem/terminal-controller-rendering`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/stats-usage-surface` ∩ `vm3rem/workspace-actions-search`: `rust/apps/dsh-gpui/src/main.rs`
- `vm3rem/terminal-controller-rendering` ∩ `vm3rem/workspace-actions-search`: `rust/apps/dsh-gpui/src/main.rs`

## Required residual parity work

- `UI-ELAPSED-001`: exact running/completed/stopped/failed elapsed UI remains unfixed; production fragments exist but are not wired.
- `SP-001`/`SP-002`: composer StatsPills/ContextMeter projection wiring remains absent.
- `SP-006`: compaction progress/preview integration remains partial.
- Persistence migration/catalog integration remains vm4/F05-owned; direct JSONL/SQLite roundtrips pass.
