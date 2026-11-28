# DeepSeek Harness GPUI rewrite ownership report
Generated: 2026-11-28T02:57:49.734247Z
## Bottom line
- There are **zero unowned implementation scopes** in the 472-unit migration map. Do not start additional agents on implementation `target_scope` directories unless this orchestrator explicitly reassigns ownership.
- Safe disjoint work for extra agents is outside implementation scopes: integration/compile fixing, asset/font/icon extraction verification, E2E visual/behavior parity, OOM/performance validation, packaging validation, and harness/diff tooling.
- The attached `dsh-ownership-report.json` embeds exact per-scope ownership including files; `lanes.json` and `shared-support-assignments.json` are the authoritative underlying maps.

## Active workflow state at snapshot
- `api-model` (shared): completed; branch `devin/lane-api-model`; retained residual 11439 LOC; reassigned-to-support 42829 LOC; baseline-complete 18682 LOC; visible overlap files in support scopes: 9.
- `core-runtime` (fusion): completed; branch `devin/lane-core-runtime`; retained residual 7603 LOC; reassigned-to-support 84959 LOC; baseline-complete 0 LOC; visible overlap files in support scopes: 15.
- `experimental-a` (shared): completed; branch `devin/lane-experimental-a`; retained residual 640 LOC; reassigned-to-support 82834 LOC; baseline-complete 0 LOC; visible overlap files in support scopes: 14.
- `experimental-b` (shared): running; branch `devin/lane-experimental-b`; retained residual 4893 LOC; reassigned-to-support 78579 LOC; baseline-complete 0 LOC; visible overlap files in support scopes: 11.
- `plugin-apps-shell` (fusion): running; branch `devin/lane-plugin-apps-shell`; retained residual 2940 LOC; reassigned-to-support 82743 LOC; baseline-complete 0 LOC; visible overlap files in support scopes: 24.
- `ui-conversation-tools` (fusion): running; branch `devin/lane-ui-conversation-tools`; retained residual 18308 LOC; reassigned-to-support 76118 LOC; baseline-complete 0 LOC; visible overlap files in support scopes: 39.
- `ui-foundation` (fusion): running; branch `devin/lane-ui-foundation`; retained residual 18363 LOC; reassigned-to-support 69146 LOC; baseline-complete 0 LOC; visible overlap files in support scopes: 25.
- `ui-settings-workspace` (fusion): completed; branch `devin/lane-ui-settings-workspace`; retained residual 18354 LOC; reassigned-to-support 64014 LOC; baseline-complete 8708 LOC; visible overlap files in support scopes: 3.
- 32 support lanes are all running/shared; exact scopes in JSON. 3 initial support lanes use full worktrees and push; 29 newer use sparse rust-only worktrees and local commits.

## Completed baseline units
u001, u002, u003, u004a, u152b, u152c, u153a, u153b, u153c, u154a, u154b, u154c, u155a, u155b, u155c, u159a, u160a, u168a

## Unowned implementation scopes
None.
