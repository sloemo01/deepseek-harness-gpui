# Overlap reconciliation: UI conversation/tools

Read-only support analysis for `devin/lane-ui-conversation-tools` at `911ba90ca7340061a778cba9bb7c537b03b8959f` (`origin/devin/lane-ui-conversation-tools`). Inputs were `/Users/devin/repos/deepseek-harness-gpui`, the TypeScript oracle `/Users/devin/repos/deepseek-harness`, and the copied ownership files under `../ownership/`. No production implementation, manifest, ownership file, or git ref was modified.

## Bottom line

- The current lane has **41 overlapping files** inside support-owned implementation `target_scope` directories. The copied ownership report says 39 because it was generated when the lane head was `5e217a4815ea9a8d1cf05d19cf63e1f584a4a749`; the lane has since added the two MCP files listed below.
- `vm2-ui-conversation`, `vm2-ui-chat`, and `vm2-fs-shell-terminal` are visible at zero-change head `11b690809265bc02b50f6e292a51bba4e64243bd`; representative unit `mod.rs` files there are still placeholders. For those lanes there is currently no support implementation to three-way diff in this checkout.
- `support-ui-panels` (`318c625c68391e209b023735a942c14cd64c27cc`, 9 changed files at the ownership snapshot) and `vm2-execution-runtime` (`21747def0bb5bc8a51e24022737eea8ec65f9f0a`, 8 changed files) have nonzero heads whose objects are **not visible** in the shared checkout. Their actual implementations could not be compared; do not overwrite them.
- The lane overlap is mostly partial/prototype coverage, not completion. Locale key sets are the strongest reusable part: all six checked Rust locale tables exactly match the TypeScript key sets. Behavior-heavy modules contain verified oracle mismatches.

## Exact overlapping files

`A` means added by the lane relative to the migration base; `M` means modified. Line counts are at the analyzed lane head.

### support-ui-panels (21)

- `rust/crates/client/ui-approval/src/units/u124a/card.rs` (A, 363 lines)
- `rust/crates/client/ui-approval/src/units/u124a/l10n.rs` (A, 43 lines)
- `rust/crates/client/ui-approval/src/units/u124a/locales.rs` (A, 92 lines)
- `rust/crates/client/ui-approval/src/units/u124a/mod.rs` (M, 5 lines)
- `rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs` (A, 372 lines)
- `rust/crates/client/ui-message-feedback/src/units/u125c/l10n.rs` (A, 43 lines)
- `rust/crates/client/ui-message-feedback/src/units/u125c/locales.rs` (A, 384 lines)
- `rust/crates/client/ui-message-feedback/src/units/u125c/mod.rs` (M, 5 lines)
- `rust/crates/client/ui-renderer/src/units/u124a/mod.rs` (M, 3 lines)
- `rust/crates/client/ui-renderer/src/units/u124a/registry.rs` (A, 161 lines)
- `rust/crates/client/ui-session-panel/src/units/u126b/l10n.rs` (A, 43 lines)
- `rust/crates/client/ui-session-panel/src/units/u126b/locales.rs` (A, 96 lines)
- `rust/crates/client/ui-session-panel/src/units/u126b/mod.rs` (M, 5 lines)
- `rust/crates/client/ui-session-panel/src/units/u126b/visibility.rs` (A, 146 lines)
- `rust/crates/client/ui-session/src/units/u123a/mod.rs` (M, 3 lines)
- `rust/crates/client/ui-session/src/units/u123a/pending.rs` (A, 146 lines)
- `rust/crates/client/ui-user-questions/src/units/u123a/draft.rs` (A, 412 lines)
- `rust/crates/client/ui-user-questions/src/units/u123a/l10n.rs` (A, 43 lines)
- `rust/crates/client/ui-user-questions/src/units/u123a/locales.rs` (A, 452 lines)
- `rust/crates/client/ui-user-questions/src/units/u123a/mod.rs` (M, 6 lines)
- `rust/crates/client/ui-user-questions/src/units/u123a/reply.rs` (A, 159 lines)

### vm2-execution-runtime (3)

- `rust/crates/mcp/mcp-client/src/units/u106a/mod.rs` (M, 4 lines)
- `rust/crates/mcp/mcp-client/src/units/u106a/stdio.rs` (A, 646 lines)
- `rust/crates/subprocess/subprocess-local/src/units/u104a/mod.rs` (M, 103 lines)

### vm2-fs-shell-terminal (6)

- `rust/crates/fs/fs-local/src/units/u112a/mod.rs` (M, 1 line)
- `rust/crates/fs/tool-fs/src/units/u107a/README.md` (A, 3 lines)
- `rust/crates/fs/tool-fs/src/units/u107a/mod.rs` (M, 386 lines)
- `rust/crates/fs/tool-fs/src/units/u107a/window.rs` (A, 137 lines)
- `rust/crates/shell/tool-bash/src/units/u111a/README.md` (A, 3 lines)
- `rust/crates/shell/tool-bash/src/units/u111a/mod.rs` (M, 283 lines)

### vm2-ui-chat (5)

- `rust/crates/client/ui-chat/src/units/u115a/l10n.rs` (A, 43 lines)
- `rust/crates/client/ui-chat/src/units/u115a/locales.rs` (A, 4048 lines)
- `rust/crates/client/ui-chat/src/units/u115a/mod.rs` (M, 6 lines)
- `rust/crates/client/ui-chat/src/units/u115a/process.rs` (A, 282 lines)
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` (A, 246 lines)

### vm2-ui-conversation (6)

- `rust/crates/client/ui-conversation/src/units/u117a/README.md` (A, 37 lines)
- `rust/crates/client/ui-conversation/src/units/u117a/assembler.rs` (A, 633 lines)
- `rust/crates/client/ui-conversation/src/units/u117a/l10n.rs` (A, 43 lines)
- `rust/crates/client/ui-conversation/src/units/u117a/locales.rs` (A, 5804 lines)
- `rust/crates/client/ui-conversation/src/units/u117a/mod.rs` (M, 6 lines)
- `rust/crates/client/ui-conversation/src/units/u117a/records.rs` (A, 399 lines)

## Verified divergences and completeness

The detailed machine-readable assessment is `reconciliation-assessment.json`. Highest-impact verified facts:

1. **Pending precedence is inverted.** Rust `ui-session/pending.rs` lines 32-34 and 92-105 sort lower precedence first; oracle `packages/client/ui-session/src/client/index.ts` lines 391-399 and 468-485 specify larger-wins cross-domain projection.
2. **Session-panel probe aggregation is inverted.** Rust `visibility.rs` lines 66-70 requires every probe to fit; oracle `packages/client/ui-session-panel/src/client/visibility.ts` lines 69-74 and 177-185 define true while **any** probe fits.
3. **Conversation assembler is not oracle-equivalent.** Rust `assembler.rs` lines 90-105 drops non-increasing durable seqs and uses a hard-coded linear fold. Oracle `conversation/assembler.ts` lines 198-272 and 393-471 has registry-driven contexts/views/groups, sorted window replacement, dependency replay, and failure recovery.
4. **Chat process details diverge.** Rust `process.rs` lines 98-178 truncates by Rust chars, reparses partial JSON, lacks call-id dedupe/latest-time selection/reasoning fallback. Oracle `process-activity.ts` lines 27-164 uses grapheme segmentation, lazy `ToolArgs`, distinct call IDs, latest running tool, and reasoning fallback.
5. **Feedback concurrency semantics differ.** Rust `controller.rs` lines 142-195 makes `resync()` a direct synchronous refresh. Oracle `controller.ts` lines 124-149 and 259-285 collapses reads and queues resync behind mutations.
6. **Tool surfaces are incomplete.** Rust tool-fs exposes only read/write/edit and lacks sandbox escalation fields, system-prompt registration, render, and presentation metadata (`tool-fs/mod.rs` lines 16-21, 241-313). Oracle evidence includes `packages/fs/tool-fs/src/write.ts` lines 62-125 and `read.ts` lines 68-122. Rust bash is foreground-only (`tool-bash/mod.rs` lines 23-31, 115-173, 219-246); oracle `tool-bash/src/index.ts` lines 1-7, 63-80, 531-580 is job-aware and sandbox-aware.
7. **MCP is stdio-only.** Rust exports only a hand-written stdio client (`mcp-client/stdio.rs` lines 54-67, 237-273). Oracle `mcp-client/src/index.ts` lines 61-139 and `connection.ts` lines 38-140 cover stdio plus Streamable HTTP, OAuth/config validation, reconnect supervision, startup semantics, and tool-loading policy.
8. **UI composition is missing.** Example: oracle approval `apply` registers copy, shortcuts, pending interaction state, slots, and the remote waterfall (`packages/client/ui-approval/src/client/index.ts` lines 79-109); the lane overlap is a target-neutral card/state machine only.

Completeness by scope is not captured by line-count ratios. In particular, `ui-conversation` covers 6 overlap files against a 98-file/20,514-LOC oracle package; `ui-chat` covers 5 files against a 127-file/19,329-LOC oracle package. `fs-local` is only a one-line re-export and `subprocess-local` is a resolver/re-export against 5,171 oracle LOC. See `overlap-report.json` for exact source-file inventories.

## Merge/reconciliation guidance

Verified constraints:

- Support lanes own these implementation `target_scope` directories. Lane content is overlap evidence, not ownership evidence.
- Because `support-ui-panels` and `vm2-execution-runtime` objects are unavailable locally, their changed content cannot be diffed or safely overwritten.
- For the three zero-change lanes, the support-side scopes are placeholders, so there is no content conflict yet; the lane files can be transferred as reviewed starting patches.

Recommended sequence:

1. Freeze further `devin/lane-ui-conversation-tools` edits in the 13 overlapping support scopes.
2. Publish/copy the missing `support-ui-panels` and `vm2-execution-runtime` objects before conflict resolution.
3. For zero-change lanes, use **path-limited** patches for the exact files above. Do not wholesale cherry-pick lane commits: they interleave support scopes, retained scopes, and crate manifests.
4. Reuse locale tables first, subject to message-text review. Treat behavior modules as prototypes until oracle divergences are fixed.
5. Reconcile foundations before dependents: `ui-session`/`ui-renderer` before cards; `ui-conversation` before `ui-chat`; `subprocess-local` before bash/MCP; fs provider/policy seams before tool-fs.
6. Resolve same-file conflicts using TypeScript oracle semantics, not file recency. Add the acceptance tests enumerated in `reconciliation-assessment.json` before marking scopes complete.

## Artifacts and reproduction

- `collect_overlap.py` — read-only collector/validator. It uses git only for `merge-base`, `diff`, `show`, `log`, `rev-parse`, and `cat-file`.
- `overlap-report.json` — generated inventory with per-file symbols, commits, support states, scope summaries, source-file inventories, and locale key checks.
- `overlap-files.csv` — compact exact overlap table.
- `reconciliation-assessment.json` — curated behavior findings, completeness assessment, and merge guidance.

Reproduce/refresh from this directory:

```sh
python3 -m py_compile collect_overlap.py
python3 collect_overlap.py
python3 -m json.tool overlap-report.json >/dev/null
python3 -m json.tool reconciliation-assessment.json >/dev/null
```

The collector was run successfully and wrote 41 rows. No Rust compilation or broad build was run.
