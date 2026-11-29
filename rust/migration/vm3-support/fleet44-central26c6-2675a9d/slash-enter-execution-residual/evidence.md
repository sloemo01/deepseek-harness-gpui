# Slash Enter execution residual — evidence

Lane: `slash-enter-execution-residual`  
Candidate validated: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
fleet40 baseline revalidated rather than copied: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`

## Evidence discipline and freshness

- Exact candidate source was read with `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>`; the mutable parent checkout was not used as product evidence.
- Exact source excerpts: `excerpts/rust-candidate-2675a9d.txt` and `excerpts/oracle-typescript-4b399c39.txt`; section index: `logs/static-excerpt-index.json`.
- Runtime manifest snapshot: `logs/build-manifest.json`; hash/size/mtime verification: `logs/binary-verification.json`.
- Manifest `candidate_commit` exactly matched the assigned candidate. `dsh-gpui` sha256 was `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`, size 57,649,424, mtime `2026-11-29T05:19:43.028807Z`; verification ran at `2026-11-29T05:26:11.480194Z`. Manifest build time was `2026-11-29T05:19:43.209565+00:00`.
- No product source, branch, commit, PR, cargo build, dependency install, or extra worktree was touched.

## Mechanical oracle references

- `packages/client/ui-input-trigger/src/client/controller.ts:265-311`: menu keyboard arbitration. Enter/Tab pass when highlight is null; pending/non-ready rows are consumed; ready highlighted rows pick.
- `packages/client/ui-input-trigger/src/core/menu.ts:1-15,77-88,111-129`: empty ready groups auto-close; the highlight is valid only when it points at a ready row.
- `packages/client/ui-conversation/src/client/input/editor/keymap.ts:318-340`: menu arbitration runs before submit; only `pass` reaches the submit gesture.
- `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`: claimed input phase maps to claimed trigger guard; trigger tracking uses that machine phase.
- `packages/client/ui-conversation/src/client/input/machine.ts:138-183`: unclaimed slash Enter enters adjudication; only an `undefined` adjudication reaches the default sink; adjudication failure notices and does not downgrade.
- `packages/client/ui-conversation/src/client/input/machine.ts:185-203`: failed claimed submission keeps/restores claim and draft.
- `packages/client/ui-commands/src/client/service.ts:305-369`: `matchEnter` strong-waits the catalog, claims input commands args-tolerantly, and executes only bare no-input commands detached.
- `packages/client/ui-commands/src/client/service.ts:390-435`: claim submission canonicalizes the catalog name through `command.execute`; unmatched lines are error outcomes.
- `packages/client/ui-commands/src/client/service.ts:460-478`: detached execution surfaces admission misses because they never logged a lifecycle.
- Oracle behavior tests: `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:192-203`; `packages/client/ui-commands/tests/service.client.spec.ts:762-810`.

## Candidate implementation references

- `rust/apps/dsh-gpui/src/main.rs:4861-4888`: Enter first tries `execute_claimed_command`, then synchronously looks only in the already-populated `command_catalog`; otherwise it calls ordinary prompt admission.
- `rust/apps/dsh-gpui/src/main.rs:11965-12003`: catalog loading; a list error is cached as `Vec::new()`.
- `rust/apps/dsh-gpui/src/main.rs:12060-12257`: command claim synchronization and the new claimed-input `commands/execute` transaction. This is a real candidate improvement: canonical input-command submission now clears the draft only after success and reports transport/unknown-command failure.
- `rust/apps/dsh-gpui/src/main.rs:12259-12280`: detached `execute_command_line` optionally clears the draft and handles only `Err`; the `Ok(false)` admission miss is discarded.
- `rust/crates/api/session-controller/src/units/u003/session.rs:650-657`: `session.command` returns `RemoteResult<bool>`, where false means no command value/admission miss.
- `rust/apps/dsh-gpui/src/main.rs:12282-12375`: menu key handling and command pick. Empty candidates return without action; input picks rewrite the trigger span; no-input picks execute.
- `rust/apps/dsh-gpui/src/main.rs:12877-12972`: filtering writes `command_menu_candidates` during overlay construction.
- `rust/apps/dsh-gpui/src/main.rs:18633-18655`: `sync_composer_claim` runs, but trigger detection still passes `GuardTier::Plain` unconditionally.
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:473-517`: only `GuardTier::Claimed` suppresses slash detection; Plain does not.
- `rust/apps/dsh-gpui/src/main.rs:18675-18878`: `command_menu_open` is raw-trigger/catalog based; `enter_claimed` now requires nonempty cached candidates and a valid highlight.
- `rust/apps/dsh-gpui/src/main.rs:18917-18965`: the overlay that refreshes those candidates is constructed after the facts using them.
- `rust/crates/ui-prelude/src/composer_view.rs:138-206,322-328`: menu-open up/down/escape are captured; Enter emits `CommandKey` only when the arbitration gate is true, otherwise ordinary submit can proceed.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:617-664,704-722,843-852`: gate wiring and parent key forwarding.

## Static pass/fail matrix

Machine-readable form: `static-analysis.json`.

| Case | Oracle expectation | Candidate reading | Verdict |
|---|---|---|---|
| Ready highlighted menu Enter | pick row, no ordinary submit | cached highlighted row picked when `enter_claimed` is accurate | pass-shaped |
| Menu pick input command | claim, no execution yet | textual token rewrite, no execution yet | partial; atomic chip representation absent |
| Menu pick bare command | consume token, detached execute | span removed, `session.command` execute | pass-shaped except admission miss |
| Typed input command, warm catalog | canonical command execute, never prompt | canonical `commands/execute`, clear only after success | pass-shaped |
| Typed input command, cold catalog | strong-wait catalog before adjudication | synchronous miss falls to ordinary prompt admission | **fail D1** |
| Catalog failure | adjudication failure notice, draft retained | empty catalog cached; later known commands fall to prompt | **fail D1** |
| `/token` inside claimed args | claimed guard suppresses slash trigger | detection hardcoded Plain; menu can reopen and claim Enter | **fail D2** |
| Empty/no-highlight menu Enter | menu auto-closes or Enter passes | candidate fix is stale-render dependent; first empty-filter render can still swallow Enter | **fail D3** |
| Empty menu arrows | menu closed; editor keys resume | menu_open remains raw-catalog true; up/down route to a no-op empty handler | **fail D3** |
| Input-claim submission failure | draft/claim retained or error notice | substantially fixed: draft cleared only after successful `commands/execute` | fixed for input claims |
| Detached bare admission miss | composer error notice | `Ok(false)` ignored | **fail D4** |
| Host command lifecycle | `command/run` then `command/done`, no model turn | host command runtime shape unchanged | pass-shaped |

## Defects and reproduction

### D1 — cold/failed catalog can still leak slash text as a prompt — fleet40 residual

1. Start or switch to a session so `commands/list` is still in flight.
2. Type `/goal race probe` and press Enter before `command_catalog` contains the session.
3. `main.rs:4861-4870` finds no descriptor; `main.rs:4888` calls `submit_composer_admission`; `main.rs:13246-13334` admits the body as a normal prompt.
4. Oracle `service.ts:344` strong-waits before deciding, and `controller.ts:386-397` requires rejection rather than silent downgrade.
5. Failure variant: force `commands/list` to fail. `main.rs:11991-11997` caches `Vec::new()`, so later Enter on even a known command misses and falls through.

### D2 — claimed arguments are not guard-tier protected — fleet40 residual

1. Warm the catalog and claim `/goal ` by menu or typing.
2. Add an argument containing a slash token, for example `use /plan`.
3. Although `main.rs:18634` syncs a composer claim, `main.rs:18649-18655` still calls `detect_trigger` with `GuardTier::Plain`.
4. `ui-input-trigger` suppresses slash only for `GuardTier::Claimed` (`u141b/mod.rs:501`). `/plan` is therefore detected, opens candidates, and Enter can pick/menu-rewrite instead of submitting `/goal use /plan`.
5. Oracle `facade.ts:96-103` derives Claimed from machine phase and uses it for tracking.

### D3 — empty/no-highlight menu keyboard arbitration remains wrong — fleet40 residual, changed shape

The candidate added a nonempty-candidate check to `enter_claimed` (`main.rs:18870-18877`), but the facts are computed before the overlay rewrites `command_menu_candidates` (`main.rs:18917-18965` calls `main.rs:12877-12972`). Reproduction:

1. Warm the catalog and type `/` so nonempty candidates render.
2. Type one nonmatching character, e.g. `/z`. This is the first render whose filtered row set becomes empty.
3. Facts for that render still see the prior nonempty candidate cache, so `enter_claimed` can remain true. The overlay then replaces the cache with an empty vector.
4. Press Enter. `ComposerInput` treats it as overlay-owned and emits `CommandKey("enter")`; `handle_command_menu_key` returns at `main.rs:12318-12321`. Nothing submits.
5. Independently, `command_menu_open` remains true because the raw catalog is nonempty, so up/down are captured by `composer_view.rs:145-158` and then ignored by the same empty-candidate return. Oracle empty ready groups auto-close instead.

### D4 — detached admission misses are still silent — fleet40 residual, narrowed

1. Warm the catalog and type a bare no-input command such as `/compact`, or pick one from the menu.
2. Candidate dispatch reaches `execute_command_line` (`main.rs:12259-12280`).
3. `session.command` returns `Ok(false)` for an unmatched/admission-missed line (`session.rs:650-657`). The caller handles only `Err` and drops the boolean.
4. Oracle `runDetached` surfaces admission misses because no command lifecycle exists (`service.ts:460-478`).
5. Improvement: the original fleet40 input-claim half is mostly fixed. `execute_claimed_command` now awaits `commands/execute`, treats missing values/transport failures as errors, and clears only after success (`main.rs:12122-12256`).

## Runtime section

Fresh runtime binaries were verified, but no GUI runtime measurement was launched. `/tmp/dsh44-runtime-lock` remained continuously owned by another lane during the serialized wait; observed owners are recorded in `runtime-lock-contention.json`. The lane's atomic mkdir watcher (pid 52681) was stopped at `2026-11-29T05:41:06Z` without acquiring or stealing the lock. Consequently there is no launch time, screenshot time, GUI screenshot, command lifecycle runtime log, or runtime pass/fail claim in this lane. The prepared driver is retained as `slash_runtime_driver.py` for audit, but it did not run.

This runtime blockage does not weaken the static defects above: they are direct exact-candidate/oracle mechanics, not fleet40 copies. Runtime confirmation remains an open follow-up only for observable manifestation details, not for the existence of the static mismatches.

## Current static conclusion

All four fleet40 defect classes remain relevant at the exact candidate. D3 and D4 changed materially but are not closed: D3 is stale-render/empty-menu residual, and D4 is narrowed to detached bare-command admission misses. Static defect count: 4.
