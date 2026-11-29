# Slash Enter execution residual — fleet52 central c9ff5b75 validation

Lane: `slash-enter-execution-residual`  
Exact Rust/GPUI candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 5 defect classes**. This is an exact-candidate reread, not a fleet45/fleet51 copy.

## Evidence discipline

- Rust evidence used `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` only; the mutable parent checkout (`HEAD` was later than the candidate) was not used as product evidence.
- Oracle evidence used `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` only.
- Mechanical extraction: `static-analysis.json` (`collect_static.py`, output log `logs/collect-static-output.jsonl`).
- Exact source excerpts: `candidate-excerpts.txt`, `candidate-main-numbered-excerpts.txt`, `oracle-excerpts.txt`, `oracle-service-numbered-excerpt.txt`.
- Behavior matrix: `pass-fail-matrix.json`.
- Exact commands: `logs/exact-commands.log`.
- No product source, branch, commit, PR, cargo build, dependency install, or extra worktree was touched.

## Continuity and why central c9ff5b75 was still reread

`logs/fleet51-to-candidate-all-files.txt` records 27 files changed from fleet51 candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` to this candidate. Those changes include backend/preset/command-registration remediation (`rust/crates/interaction/commands/...`, scope, boot, web, and preset files). However `static-analysis.json` also records sha256 continuity: every slash/Enter UI/session file relevant to this lane is byte-identical between fleet51 and c9ff5b75:

- `rust/apps/dsh-gpui/src/main.rs`
- `rust/apps/dsh-gpui/src/remote.rs`
- `rust/crates/api/session-controller/src/units/u003/session.rs`
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`
- `rust/crates/client/ui-core/src/composer/draft_state.rs`
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs`
- `rust/crates/ui-prelude/src/composer_view.rs`

That continuity does **not** make this a copied conclusion: the exact candidate was mechanically re-extracted, oracle locations were mechanically re-extracted, and the backend changes were checked against the defect control flow. The backend remediation can alter catalog availability/lifecycle, but it does not replace the missing client-side strong wait, trigger guard, empty-menu arbitration, admission-miss notice, or input-command transaction semantics below.

## Runtime freshness and serialization

Manifest snapshot: `logs/build-manifest.json`; verification: `logs/binary-verification.json`.

- Manifest `candidate_commit`: exact match `c9ff5b7565c004d124b2c523119c712b01256938`.
- Manifest/binary build time: `2026-11-29T09:59:45.796335+00:00`.
- Verification time: `2026-11-29T10:05:44.127896Z`.
- `/Users/devin/dsh-fleet52-runtime/dsh-gpui`: sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59,335,840, exact match.
- `/Users/devin/dsh-fleet52-runtime/dsh`: sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58,411,904, exact match.
- The corresponding `/tmp/dshcentralrel-target/release` outputs also hash/size-match the manifest.

Runtime probe status is recorded in `runtime-summary.json`, `runtime-results-probe1-appleevents-no-text.json`, `runtime-results-probe2-coregraphics-no-text.json`, and `logs/runtime-actions.jsonl`. The lane obeyed `/tmp/dsh52-runtime-lock`; it did not steal another lane's lock. Two short serialized probes were run:

1. pid 39066 launched `2026-11-29T10:11:09.343394Z`, backend ready `10:11:09.610978Z`, screenshots through `10:11:27.059705Z`, lock released `10:11:28.098165Z`. AppleEvents keystroke input did not reach the composer.
2. pid 69215 launched `2026-11-29T10:15:07.211283Z`, backend ready `10:15:07.752334Z`, screenshots through `10:15:25.474007Z`, lock released about `10:15:26.5Z`. CoreGraphics keycode input changed focus/caret state but likewise did not enter slash text.

Both probes are **inconclusive input-path failures**, not behavior pass/fail evidence: screenshots are preserved under `screenshots/probe1-appleevents-no-text/` and `screenshots/probe2-coregraphics-no-text/`; session logs contain no user text or command events. Runtime evidence is supplemental only: the failures below are direct exact-candidate control-flow mismatches.

## Mechanical oracle references

- `packages/client/ui-commands/src/client/service.ts:321-367`: `matchEnter` strong-waits `directory.ensureReady` at line 344 before resolving typed slash text; input commands return claims and bare no-input commands detach only after catalog resolution.
- `packages/client/ui-commands/src/client/directory.ts:136-147`: cold/failed directories retry through `ensureReady`; failed warmup rejects.
- `packages/client/ui-conversation/src/client/input/machine.ts:138-153`: busy adjudicating/submitting/sending Enter is ignored; unclaimed slash Enter enters adjudication; a claim outcome begins a submitting transaction.
- `packages/client/ui-conversation/src/client/input/machine.ts:178-203`: adjudication failure surfaces an error notice; failed claimed submission retains/restores claim state.
- `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`: machine phase `claimed` maps to trigger guard tier `claimed` and feeds trigger tracking.
- `packages/client/ui-input-trigger/src/client/controller.ts:268,288-309`: closed/no-highlight Enter passes; pending/non-ready rows consume; ready highlighted rows pick.
- `packages/client/ui-input-trigger/src/core/menu.ts:78,118,126`: all-ready-empty groups auto-close.
- `packages/client/ui-conversation/src/client/input/editor/keymap.ts:332-339`: menu arbitration runs before submit; only `pass` reaches ordinary submit.
- `packages/client/ui-commands/src/client/service.ts:420-435,460-478`: `commands.execute` undefined admission is an error outcome; detached execution surfaces error outcomes because no command lifecycle was logged.
- Oracle attachment behavior: `service.ts:359-361,397-405,420-435`; tests `packages/client/ui-commands/tests/service.client.spec.ts:821-868` and `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:218-276`.

## Defects

### D1 — residual: cold/failed catalog can leak known slash command text as an ordinary prompt

Candidate evidence:

- `rust/apps/dsh-gpui/src/main.rs:5171-5223`: submit resolution synchronously reads only `this.command_catalog.get(session_id.as_str())`; a miss reaches `submit_composer_admission` at line 5223.
- `main.rs:12200-12238`: catalog loading is asynchronous. On `commands/list` error, line 12227 caches `Vec::new()`.
- `main.rs:12209`: `contains_key` prevents a later retry, so one failure permanently looks like an empty catalog for that session.
- There is no oracle equivalent of `directory.ensureReady` in the submit path.

Reproduction:

1. Open or switch to a session and type a known command such as `/goal investigate regression` before `commands/list` resolves. If Enter reaches submit while the cache is cold (for example after dismissing the menu or in a race before loading state is visible), the candidate does not strong-wait; cache miss falls through to prompt admission.
2. More deterministic variant: force one `commands/list` failure. Because empty is cached and never retried, later known commands continue to miss and can be sent as literal prompts.
3. Expected oracle behavior: wait for catalog resolution and either execute/claim or surface an adjudication error. Literal command text must not silently downgrade to a user prompt.

Classification: **fleet45 residual**. central c9ff5b75 backend remediation does not add the missing client-side adjudication wait or failure retry.

### D2 — residual: claimed command arguments are not protected by the claimed trigger guard

Candidate evidence:

- `main.rs:18851-18856` passes `TriggerGuard { tier: GuardTier::Plain }` to composer trigger detection.
- `main.rs:13715-13721` does the same in the toggle path.
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515` suppresses slash detection only for `GuardTier::Claimed` (line 499).
- `main.rs:19012-19041` can derive a visual/input command claim, but that claim is not fed back into trigger detection.

Reproduction:

1. With a warm catalog containing input commands, enter `/goal ` and then an argument containing a slash token at a trigger boundary, for example `/goal use /comp`.
2. Oracle behavior: phase `claimed` maps to guard tier `claimed`, so no slash completion opens inside the arguments.
3. Candidate behavior: detection remains Plain. A slash token can open menu state and Enter/navigation can be captured or a bare inline candidate can replace/remove the token rather than submitting the intended `/goal` line.

Classification: **fleet45 residual**.

### D3 — residual, narrowed: empty/no-highlight menus still swallow Enter and navigation; stale-cache fresh-menu Enter remains fixed

What is fixed:

- fleet45/fleet48 computed `enter_claimed` from the previous `command_menu_candidates` cache. At c9ff5b75, `main.rs:19071-19072` sets both `command_menu_open` and `enter_claimed` directly from `slash_trigger_open || reference_trigger_open`.
- Therefore the old first-render nonempty-menu stale-cache Enter subpart is **fixed statically**; this lane does not count it as a current defect.

What remains failing:

- `main.rs:18877-18898` makes `slash_trigger_open` true when catalogs are merely loading or nonempty; it is not filtered-row/highlight aware.
- `main.rs:19071-19072` publishes that raw state as both `command_menu_open` and `enter_claimed`.
- `main.rs:12950-12998` can filter the current query to zero rows and writes the empty candidate vector at line 12984.
- `main.rs:12355-12358` immediately returns for empty candidates.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:753-764` captures up/down/home/end/enter/tab/escape whenever raw `command_menu_open` is true.
- `rust/crates/client/ui-core/src/composer/draft_state.rs:332-349` consumes overlay-claimed Enter.

Reproduction shapes:

1. Type `/` while catalog rows are still loading. Oracle's initial pending menu has no highlight, so Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed; the empty row cache drops Enter.
2. Warm the menu, then refine to a query with no rows such as `/z`. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open, filters to zero rows, captures Enter, and drops it.
3. In the same empty-result state press arrows/escape/tab. Oracle either closes or applies explicit highlight-aware arbitration; candidate captures and drops them in the empty handler.

Classification: **fleet45 residual but narrowed**. The stale-render fresh nonempty Enter subpart is fixed; empty/no-highlight keyboard ownership remains residual and the loading/no-highlight Enter shape remains explicitly broadened.

### D4 — residual: `commands.execute` admission misses remain silent

Candidate evidence:

- `rust/crates/api/session-controller/src/units/u003/remote.rs:170-181` defines `Ok(None)` as no match/admission miss.
- `rust/apps/dsh-gpui/src/remote.rs:376-382`: absent/null `value` becomes `None`.
- `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`: `session.command` maps the remote optional value to `bool` with `value.is_some()`.
- `main.rs:12295-12315`: `execute_command_line` handles only `Err(error)` from `session.command(line).await`; the `Ok(false)` admission miss is discarded.

Reproduction:

1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value (for example after command scope/registration changes).
2. `commands.execute` resolves successfully but with no admission value.
3. Oracle `runDetached` converts that outcome to an error notice because no command lifecycle was logged.
4. Candidate does nothing: no lifecycle, no error, no composer feedback.

Classification: **fleet45 residual**. The c9ff5b75 backend scope remediation may change how often stale registrations occur, but the client still explicitly discards the admission-miss boolean whenever one occurs.

### D5 — regression residual at c9ff5b75: input commands are optimistically detached, clear before admission, lose failure retention/freeze, and drop attachment semantics

fleet45/fleet48 still had a dedicated `execute_claimed_command`; exact mechanical extraction confirms `fn execute_claimed_command` is absent at c9ff5b75. At this candidate:

- `main.rs:5198-5220` sends both bare commands and input commands to `execute_command_line(line, true, cx)`.
- `main.rs:12299-12305` clears the draft **before** the RPC when `clear_draft` is true.
- `main.rs:12307-12315` then spawns detached execution with no `composer_submitting`, no `composer_submit_gate`, no in-flight attempt/generation, and no restoration path.
- The only `composer_submitting = true` assignment is the ordinary prompt path (`main.rs:13619-13621`).
- `main.rs` has no `command_with_attachments` call. `execute_command_line` uses `session.command` at line 12308; the convenience method always passes `Vec::new()` at `session.rs:652-653`.

Oracle mismatch:

- Claimed/input commands occupy the frozen in-flight submitting slot (`machine.ts:138-153,162-170`).
- Failure retains/restores claim and draft (`machine.ts:185-203`).
- Attachment-accepting claims forward serialized attachments; non-accepting claims refuse before submit (`service.ts:359-361,397-405,420-435`).

Reproduction shapes:

1. Warm catalog; type `/goal investigate` and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user's command text is not restored; `Ok(false)` is silent.
2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.
3. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.

Classification: **not a fleet45 defect; introduced by the central43a8 dispatch regression and residual at c9ff5b75**. The c9ff5b75 backend remediation did not restore the missing client transaction.

## Pass/fail summary

Machine-readable matrix: `pass-fail-matrix.json`.

| Area | Verdict |
|---|---|
| Warm typed input-command canonical name/args construction | narrow static pass-shaped |
| Warm bare command dispatch shape | narrow static pass-shaped |
| Cold typed known command / no literal leakage | **fail D1** |
| Catalog failure caching/retry | **fail D1** |
| Claimed-argument slash trigger suppression | **fail D2** |
| Fresh nonempty menu Enter pick | **fixed subpart of D3, static pass-shaped** |
| Loading/no-highlight menu Enter | **fail D3** |
| Query-filtered empty menu Enter/arrows/escape | **fail D3** |
| Detached admission-miss notice | **fail D4** |
| Input-command frozen transaction/failure retention/attachments | **fail D5** |

## fleet45 overlap classification

- Fixed: the stale-cache fresh nonempty menu Enter subpart of old D3.
- Stale/no-longer-applicable: none of the primary defect classes.
- Residual: D1, D2, D3 (narrowed), D4.
- New relative to fleet45 and still residual at c9ff5b75: D5, introduced when central43a8 removed the dedicated input-claim execution path.

Static defect count: **5**. Overall lane status: **fail**.
