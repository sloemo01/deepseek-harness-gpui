# Slash Enter execution residual — fleet46 evidence

Lane: `slash-enter-execution-residual`
Exact Rust/GPUI candidate: `31fa71b4669701467269b310d760e99e69779a77` (`devin/vm3-central6eebbc-ui-validation` / centralec5 integration)
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged since fleet45)
fleet45 baseline revalidated, not copied: candidate `94dca89161d346718661593dcac0d0b06be36273`

## Evidence discipline and freshness

- Exact candidate source was read with `git show 31fa71b4669701467269b310d760e99e69779a77:<path>`; the mutable parent checkout was not used as product evidence.
- Exact oracle source was read at oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Candidate excerpts: `candidate-excerpts.txt`; oracle excerpts: `oracle-excerpts.txt`.
- Pass/fail matrix: `pass-fail-matrix.json`; commands: `logs/exact-commands.log`; mechanical refs: `static-analysis.json`.
- fleet45-to-candidate diff of `rust/apps/dsh-gpui/src/main.rs`: `logs/fleet45-to-candidate-main-rs.diff` (514 lines, entirely subagent-panel additions). Zero added/removed lines match any slash-mechanics symbol (`execute_claimed_command`, `execute_command_line`, `command_catalog`, `GuardTier`, `enter_claimed`, `command_menu_candidates`, `command_menu_open`, `detect_trigger`, `commands/execute`, `commands/list`, `composer_submitting`).
- The wave26/central `u144b` command-surface rework (`rust/crates/client/ui-commands/src/units/u144b/{catalog,surface}.rs`, 594+541 changed lines) is real but targets the web/Leptos client: `rust/apps/dsh-gpui/Cargo.toml` declares no `ui-commands` dependency and `main.rs` never references `u144b`. The GPUI composer therefore still uses the hand-rolled `main.rs` implementation, and each fleet45 defect was re-read at exact candidate control flow rather than assumed stale or fixed.
- No product source, branch, commit, PR, cargo build, dependency install, or extra worktree was touched.

## Runtime binary freshness

Manifest: `logs/build-manifest.json`; verification: `logs/binary-verification.json`.

- Manifest `candidate_commit` exactly matches `31fa71b4669701467269b310d760e99e69779a77`.
- Manifest build time: `2026-11-29T06:28:47.371348+00:00`.
- `/Users/devin/dsh-fleet46-runtime/dsh-gpui`: sha256 `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b`, size 58,968,816 — matches manifest.
- `/Users/devin/dsh-fleet46-runtime/dsh`: sha256 `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16`, size 60,176,688 — matches manifest.
- Binary verification time: see `logs/binary-verification.json` (`verified_at`).

## Runtime serialization outcome

RUNTIME_SECTION_PLACEHOLDER

## Mechanical oracle references (re-confirmed at oracle HEAD)

- `packages/client/ui-commands/src/client/service.ts:321-345`: `matchEnter` strong-waits `directory.ensureReady` (line 344) before resolving a typed slash token.
- `packages/client/ui-conversation/src/client/input/facade.ts:96-108,259`: guard tier derives from machine phase (`claimed`/`frozen`) and is passed into trigger detection; `frozen` makes adjudicating/submitting/sending read-only.
- `packages/client/ui-conversation/src/client/input/machine.ts:137-152`: Enter during `adjudicating`/`submitting`/`sending` is ignored — one frozen in-flight slot.
- `packages/client/ui-input-trigger/src/core/menu.ts:77-120`: all-ready-empty groups auto-close.
- `packages/client/ui-commands/src/client/service.ts:460-478`: `runDetached` surfaces admission-miss error outcomes because no lifecycle was logged.

## Candidate implementation references (exact commit)

- `rust/apps/dsh-gpui/src/main.rs:5026-5058`: Enter first tries `execute_claimed_command`, then synchronously checks only the already populated `command_catalog`; otherwise `submit_composer_admission` (line 5057) admits the text as an ordinary prompt.
- `rust/apps/dsh-gpui/src/main.rs:12331,12349`: catalog loading; `commands/list` failure is cached as `Vec::new()` and `contains_key` blocks any retry.
- `rust/apps/dsh-gpui/src/main.rs:12479-12614`: claimed input commands use `commands/execute`, canonicalize, report transport/unknown failure, clear only after success — but no in-flight state is set.
- `rust/apps/dsh-gpui/src/main.rs:12616-12637`: detached `execute_command_line` handles only `Err`; the `bool` admission value is discarded.
- `rust/crates/api/session-controller/src/units/u003/session.rs:651-657`: `session.command` returns `RemoteResult<bool>` (`value.is_some()`).
- `rust/apps/dsh-gpui/src/main.rs:12676` and `:12650`: empty command candidates / empty reference rows swallow keys with an early return.
- `rust/apps/dsh-gpui/src/main.rs:13755,18888`: trigger detection always passes `GuardTier::Plain` — the composer claim state is never consulted.
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:474-517`: slash detection is suppressed only for `GuardTier::Claimed` (condition at :501).
- `rust/apps/dsh-gpui/src/main.rs:19104-19110`: `InputBarFacts` computes `command_menu_open` and cache-dependent `enter_claimed` before the overlay is constructed.
- `rust/apps/dsh-gpui/src/main.rs:13321`: the menu overlay writes `command_menu_candidates` during construction, which happens after facts are computed but before `composer.update` publishes them (`main.rs:19211`) — facts remain one render stale.
- `rust/crates/ui-prelude/src/composer_view.rs:145-160,185-197`: open menus capture up/down/escape; Enter is overlay-owned only when the published `enter_claimed` cell is true.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:621-630,709-710`: `enter_claimed`/`menu_open` cells copy from facts.
- `rust/apps/dsh-gpui/src/main.rs:13616`: the only `composer_submitting = true` assignment is the ordinary prompt path.

## Defects and reproduction

### D1 — cold/failed catalog can still leak known slash text as a prompt — fleet45 residual

Reproduction:

1. Start or switch to a session so `commands/list` is still in flight.
2. Type a known input command such as `/goal race probe` and press Enter before `command_catalog` contains that session.
3. `main.rs:5027-5041` resolves only the synchronous cache. On a miss, `main.rs:5057` calls `submit_composer_admission`, admitting the body as an ordinary prompt.
4. Oracle `service.ts:344` strong-waits the catalog before deciding, so the same known command must adjudicate as a command rather than a prompt.
5. Failure variant: force `commands/list` to fail. `main.rs:12349` caches `Vec::new()`; because `contains_key` blocks retry (`main.rs:12331`), even later known commands fall through as prompts. Oracle warmup failure rejects adjudication with a composer error instead.

Verdict: **fail, fleet45 residual**. Zero slash-mechanics lines changed since fleet45; exact candidate control flow re-read.

### D2 — slash tokens inside claimed arguments are not guard-tier protected — fleet45 residual

Reproduction:

1. Warm the catalog and claim an input command, e.g. `/goal `.
2. Type an argument containing a slash token, e.g. `use /plan`.
3. Claim sync runs, but trigger detection still passes `GuardTier::Plain` (`main.rs:18888`); no claim-dependent guard exists anywhere in the composer path.
4. `detect_trigger` suppresses `/` only for `GuardTier::Claimed` (`u141b/mod.rs:501`), so `/plan` opens completion inside the arguments and Enter can be captured by the menu instead of submitting `/goal use /plan`.
5. Oracle `facade.ts:96-103,259` derives a claimed/frozen guard from machine phase and passes it to trigger tracking.

Verdict: **fail, fleet45 residual**. Unchanged at exact candidate.

### D3 — menu keyboard arbitration remains stale-render/empty-menu incorrect — fleet45 residual

Ordering re-verified at exact candidate:

1. `facts` and cache-dependent `enter_claimed` computed at `main.rs:19104-19110` (inside the facts struct assembled before overlay construction).
2. `command_menu_overlay` constructed later writes `command_menu_candidates` at `main.rs:13321`.
3. `composer.update` publishes the already-computed stale facts at `main.rs:19211`; `input_bar.rs:709-710` copies them into the cells the editor keymap consults.

Consequences (unchanged from fleet45):

- **Fresh nonempty menu:** first render of `/` in a warm session computes `enter_claimed` from the previous empty cache; `composer_view.rs:185-197` treats Enter as ordinary submit rather than a menu pick.
- **Transition to empty rows:** `/` then `/z`: one render still marks Enter overlay-owned, the overlay writes an empty vector, and `handle_command_menu_key` returns immediately on empty candidates (`main.rs:12676`) — Enter is swallowed as a no-op instead of passing to adjudication after the oracle's empty-menu auto-close (`menu.ts:77-120`).
- **Empty-row arrows:** `command_menu_open` is raw trigger/catalog state (`main.rs:19104`), so `composer_view.rs:145-160` captures up/down and the same empty-candidate return drops them, swallowing editor navigation.

Verdict: **fail, fleet45 residual**. Ordering and empty-menu behavior unchanged; both manifestations revalidated at exact candidate.

### D4 — command dispatch transaction/admission handling remains incomplete — fleet45 residual

Reproduction:

1. Warm the catalog and type or pick a bare no-input command such as `/compact`.
2. Dispatch reaches `execute_command_line` (`main.rs:5053` or menu pick).
3. `session.command` returns `Ok(false)` when the remote execution produces no value/admission (`session.rs:651-657`).
4. `execute_command_line` handles only `Err` (`main.rs:12628-12634`) and discards `Ok(false)` — no composer error. Oracle `runDetached` surfaces the admission miss (`service.ts:460-478`).

In-flight transaction mismatch (fleet45 broadening re-confirmed):

1. Oracle claimed commands occupy the single frozen in-flight slot: Enter during `adjudicating`/`submitting`/`sending` is ignored (`machine.ts:137-145`), and `facade.ts:106-108` makes the editor read-only until settlement.
2. Candidate `execute_claimed_command` spawns `commands/execute` (`main.rs:12479-12614`) without setting `composer_submitting` (only assigned in the ordinary prompt path at `main.rs:13616`) or any per-command in-flight state.
3. The editor therefore stays editable while the RPC is in flight; repeated Enter presses spawn overlapping `commands/execute` calls and the user can mutate the draft mid-transaction. The success path merely declines to clear a changed draft.

Verdict: **fail, fleet45 residual**; settled-error retention improvement stands, but in-flight freezing/repeat protection is still absent and detached bare admission misses remain silent.

## Pass/fail summary

Machine-readable matrix: `pass-fail-matrix.json`.

| Area | Verdict |
|---|---|
| Warm typed input command canonical dispatch | static-pass-shaped |
| Cold typed known command | **fail D1** |
| Catalog failure reuse/retry behavior | **fail D1** |
| Claimed-argument slash trigger suppression | **fail D2** |
| Fresh menu Enter arbitration | **fail D3** |
| Empty-result Enter arbitration | **fail D3** |
| Empty-result arrow ownership | **fail D3** |
| Input-claim settled transport/unknown failure retention | narrow static-pass-shaped |
| Input-claim in-flight freeze/repeated Enter protection | **fail D4** |
| Detached bare admission miss reporting | **fail D4** |
| Runtime GUI confirmation | RUNTIME_VERDICT_PLACEHOLDER |

## fleet45 overlap classification

- Fixed: none of the four defect classes.
- Stale/no-longer-applicable: none. (The u144b rework does not apply to dsh-gpui — it is not wired into the GPUI app — so no fleet45 defect was invalidated by wave26/central ec5e99a5.)
- Residual: D1, D2, D3, D4 — all re-read at exact candidate control flow.
- New: none identified in this lane.

Static defect count: **4**. Overall lane status: **fail**.
