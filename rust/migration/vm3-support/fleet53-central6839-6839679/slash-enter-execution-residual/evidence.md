# Slash Enter execution residual — fleet53 central 6839679c validation

Lane: `slash-enter-execution-residual`  
Exact Rust/GPUI candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 6 defect classes**. This is an exact-candidate reread, not a fleet45/fleet52 copy.

## Evidence discipline

- Rust product evidence used `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` only. The mutable parent checkout (`HEAD` `57a22bc1c9747bb065bf72aa8a7435697f503641`) was not product evidence.
- Oracle evidence used `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` only.
- Mechanical extraction: `static-analysis.json` (`collect_static.py`, output `logs/collect-static-output.json`).
- Exact source excerpts: `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/commands-execute-contract-excerpt.txt`, `logs/input-command-transaction-regression-excerpt.txt`, `logs/menu-key-forwarding-regression-excerpt.txt`, `logs/gpui-key-propagation-excerpt.txt`.
- Behavior matrix: `pass-fail-matrix.json`; exact commands: `logs/exact-commands.log`.
- No product source, branch, commit, PR, cargo build, dependency install, or extra worktree was touched.

## Continuity and changed evidence at 6839679c

`static-analysis.json` mechanically compares exact file bytes with fleet52 candidate `c9ff5b7565c004d124b2c523119c712b01256938`. Every lane-relevant GPUI/client file is byte-identical:

- `rust/apps/dsh-gpui/src/main.rs`
- `rust/apps/dsh-gpui/src/remote.rs`
- `rust/crates/api/session-controller/src/units/u003/session.rs`
- `rust/crates/api/session-controller/src/units/u003/remote.rs`
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`
- `rust/crates/client/ui-core/src/composer/draft_state.rs`
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs`
- `rust/crates/ui-prelude/src/composer_view.rs`

That continuity is not a copied conclusion: the exact candidate and oracle were mechanically re-extracted. The central 6839679c backend/plugin changes do not replace the missing client wait, guard, menu arbitration, admission notice, or input-command transaction. Two exact rereads materially change the fleet52 interpretation:

1. `commands/execute` is not merely unable to return an admission miss in some races; it is **not composed at all** in the production desktop backend. This is documented in the candidate itself and confirmed by exact registration scans.
2. The fleet52 “fresh nonempty menu Enter subpart fixed” conclusion is unsound. Although `enter_claimed` no longer depends on the stale row cache, the explicit `CommandKey` forwarding path that existed at fleet45 is absent. The focused editor consumes/stops Enter and arrows before the owner's bubble-phase menu listener, so a highlighted row is not picked.

## Runtime freshness and serialization

Manifest snapshot: `logs/build-manifest.json`; verification: `logs/binary-verification.json`.

- Manifest `candidate_commit`: exact match `6839679c8d6163bd9a392e397c242a1b385b661f`.
- Manifest/binary build time: `2026-11-29T10:56:56.692688+00:00`.
- Verification time: `2026-11-29T11:01:35.235715Z`.
- `/Users/devin/dsh-fleet53-runtime/dsh-gpui`: sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size 59,335,328, exact match.
- `/Users/devin/dsh-fleet53-runtime/dsh`: sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size 59,119,360, exact match.

Runtime probe status is finalized in `runtime-results.json` and `runtime-summary.json`. The probe used `/tmp/dsh53-runtime-lock` and never stole another lane's lock. It waited through other owners from 11:05:41Z, acquired the lock at `2026-11-29T11:13:01.632382Z`, launched the exact `dsh` binary at `2026-11-29T11:13:01.632879Z` (pid 85955), and released the lock at `2026-11-29T11:13:02.338826Z`; temporary runtime state `/tmp/dsh53-slash-enter-runtime` was removed. This was a serialized desktop-host unary command-plane probe, not GUI driving, so there is no screenshot timestamp.

Dynamic results:

- `session/create`: HTTP 200, session `session-da06a0dc-cac5-422c-99df-55c0a469e873`.
- `commands/list`: HTTP 200 with `ok: true` but an empty value (`[]`).
- `commands/execute` `/goal runtime probe`: HTTP 404, body `not found`.
- `commands/execute` `/compact`: HTTP 404, body `not found`.
- `commands/execute` `/definitely-not-a-command`: HTTP 404, body `not found`.
- `session/events`: HTTP 200 with zero records.

This dynamically confirms EXEC-01: the production command execution route is absent. **Catalog caveat:** `commands/list` returning `[]` is not positive evidence for the backend-runtime ownership problem because `logs/dsh-desktop-host.stderr.log` (small excerpt: `logs/runtime-profile-resolution-limitation.txt`) shows this intentionally minimal isolated profile could not resolve JavaScript product plugin packages. The empty runtime catalog is therefore probe-environment confounded and is not used as proof of D1. The `commands/execute` 404 remains valid route evidence because exact static registration scans and the candidate's own backend contract show that the production route is not composed. Because dispatch is absent and the catalog is confounded, runtime cannot isolate warm client behavior or client-side D4/D5; those remain exact static defects and are classified as masked/latent where noted. Static failures below are direct exact-control-flow mismatches and do not depend on runtime inference.

## Mechanical oracle references

- `packages/client/ui-commands/src/client/service.ts:321-367`: `matchEnter` strong-waits `directory.ensureReady` at line 344 before resolving typed slash text; input commands return claims and bare no-input commands detach only after catalog resolution.
- `packages/client/ui-commands/src/client/directory.ts:136-147`: cold/failed directories retry through `ensureReady`; failed warmup rejects.
- `packages/client/ui-conversation/src/client/input/machine.ts:138-153`: busy adjudicating/submitting/sending Enter is ignored; unclaimed slash Enter enters adjudication; a claim outcome begins a submitting transaction.
- `packages/client/ui-conversation/src/client/input/machine.ts:178-203`: adjudication failure surfaces an error notice; failed claimed submission retains/restores claim state.
- `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`: machine phase `claimed` maps to trigger guard tier `claimed` and feeds trigger tracking.
- `packages/client/ui-input-trigger/src/client/controller.ts:265-311`: closed/no-highlight Enter passes; pending/non-ready rows consume; ready highlighted rows pick.
- `packages/client/ui-input-trigger/src/core/menu.ts:77-128`: all-ready-empty groups auto-close.
- `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`: menu arbitration runs before submit; only `pass` reaches ordinary submit.
- `packages/client/ui-commands/src/client/service.ts:397-405,420-435,460-478`: claim submit forwards serialized attachments; undefined admission is an error outcome; detached execution surfaces admission errors because no lifecycle was logged.

## Defects

### EXEC-01 — new regression relative to fleet45: production command dispatch endpoint is absent

Candidate evidence:

- `rust/migration/validation/gpui-desktop-backend-contract.md:34-35` explicitly says `commands/execute` is consumed by the shell but **not composed** (`GPUI-BC-004`); line 65 repeats the implementation requirement.
- `rust/apps/dsh-gpui/src/remote.rs:350-390` posts to `/api/commands/execute` and expects the Remote JSON envelope.
- Exact scan (`logs/commands-execute-composition-scan.txt`) finds no production `commands/execute` registration in `rust/apps/web/src/backend.rs`, `rust/apps/dsh/src/desktop_remote.rs`, `rust/crates/interaction/commands`, or `rust/crates/api/session-controller`; only `commands/list` is registered at `rust/apps/web/src/backend.rs:5408`.
- fleet45 comparison in the same scan shows `rust/apps/web/src/backend.rs:626-662` did register `commands.execute`, and lines 3289-3300 invoked `command_runtime.execute`.

Reproduction:

1. Create a desktop session.
2. Submit any slash command that reaches dispatch, for example `/goal runtime probe` or `/compact`.
3. The GPUI client posts `commands/execute`; the production backend has no such unary route, so the oracle command lifecycle cannot start. Missing-route responses are transport/internal failures rather than oracle admission outcomes.

Classification: **new regression relative to fleet45**, cross-owned by the command backend lanes but counted here because this lane explicitly covers dispatch/admission behavior. It masks D4 and runtime execution of D5 but does not erase those client defects.

### D1 — residual: cold/failed catalog can leak known slash command text as an ordinary prompt

Candidate evidence:

- `rust/apps/dsh-gpui/src/main.rs:5171-5223`: submit resolution synchronously reads only `this.command_catalog.get(session_id.as_str())`; a miss reaches `submit_composer_admission` at line 5223.
- `main.rs:12200-12238`: catalog loading is asynchronous. On `commands/list` error, line 12227 caches `Vec::new()`.
- `main.rs:12209`: `contains_key` prevents a later retry, so one failure permanently looks like an empty catalog for that session.
- There is no oracle equivalent of `directory.ensureReady` in the submit path.
- Backend ownership context (`logs/command-runtime-ownership-excerpt.txt`) makes the catalog situation worse: `commands/list` reads the backend's own `CommandRuntime` (`backend.rs:2672,5415`), while the Cordis `CommandsPlugin` creates a separate runtime (`factories.rs:1225-1228`). That cross-owned catalog defect can make even “warm” catalogs empty, but the client-side missing strong wait is independent.

Reproduction:

1. Open or switch to a session and type a known command such as `/goal investigate regression` before `commands/list` resolves. If Enter reaches submit while the cache is cold, the candidate does not strong-wait; cache miss falls through to prompt admission.
2. Deterministic failure variant: force one `commands/list` failure. Because empty is cached and never retried, later known commands continue to miss and can be sent as literal prompts.
3. Expected oracle behavior: wait for catalog resolution and either execute/claim or surface an adjudication error. Literal command text must not silently downgrade to a user prompt.

Classification: **fleet45 residual**.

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

### D3 — residual and worsened: menu keyboard arbitration/forwarding is incorrect

Exact reread first establishes a propagation regression:

- `rust/crates/ui-prelude/src/composer_view.rs:15-19` has only `DraftChanged` and `Submit` events; there is no `CommandKey` event or menu-open gate.
- `composer_view.rs:99-115` consumes overlay-claimed Enter without emitting any menu key.
- `composer_view.rs:141-170,209-216` handles up/down/home/end in the editor and then calls `window.prevent_default()` plus `cx.stop_propagation()`.
- `input_bar.rs:543-581` subscribes only to `DraftChanged` and `Submit`; no bridge emits `InputBarEvent::CommandMenuKey` from the focused editor.
- `input_bar.rs:753-764` is a bubble-phase parent listener. gpui 0.2.2 dispatch evidence (`logs/gpui-key-propagation-excerpt.txt`) shows `on_key_down` is bubble-only, dispatch paths are root-to-focused, and bubble iterates focused-to-root. Consequently the child editor runs first; its stop prevents the parent listener for Enter/arrows/home/end.
- fleet45 had the exact missing bridge: `composer_view.rs:141-159` emitted `ComposerInputEvent::CommandKey`, and `input_bar.rs:662-664` forwarded it. See `logs/menu-key-forwarding-regression-excerpt.txt`.

Independent raw-state/empty-menu mismatch remains:

- `main.rs:18877-18898` makes `slash_trigger_open` true when catalogs are merely loading or nonempty; it is not filtered-row/highlight aware.
- `main.rs:19071-19072` publishes that raw state as both `command_menu_open` and `enter_claimed`.
- `main.rs:12984-13000` can filter the current query to zero rows.
- `main.rs:12355-12358` immediately returns for empty candidates.
- `input_bar.rs:753-764` and `draft_state.rs:332-349` show the intended owner/consumer path, but the forwarding regression means Enter/arrows generally never reach it from the focused editor.

Reproduction shapes:

1. Warm the menu, type `/`, and press Enter on a highlighted row. Oracle picks the row. Candidate sets `enter_claimed` but the editor consumes Enter without emitting a command-menu key; no pick occurs.
2. Press arrows in the same menu. Oracle moves the menu highlight; candidate editor caret movement owns the key before the parent menu listener.
3. Type `/` while rows are loading. Oracle's initial pending/no-highlight Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed and drops or mishandles it.
4. Warm the menu, then refine to a query with no rows such as `/z`. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open and the empty handler returns.

Classification: **fleet45 residual and worsened**. The old stale-cache fact computation changed, but the fleet52 “fresh nonempty Enter fixed” conclusion is stale/incorrect because the menu key never reaches the menu handler. The empty/no-highlight mismatch remains residual.

### D4 — residual, currently masked: `commands.execute` admission misses remain silent

Candidate evidence:

- `rust/crates/api/session-controller/src/units/u003/remote.rs:170-181` defines `Ok(None)` as no match/admission miss.
- `rust/apps/dsh-gpui/src/remote.rs:376-382`: absent/null `value` becomes `None`.
- `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`: `session.command` maps the remote optional value to `bool` with `value.is_some()`.
- `main.rs:12295-12315`: `execute_command_line` handles only `Err(error)` from `session.command(line).await`; the `Ok(false)` admission miss is discarded.

Reproduction:

1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value.
2. `commands.execute` resolves successfully but with no admission value.
3. Oracle `runDetached` converts that outcome to an error notice because no command lifecycle was logged.
4. Candidate does nothing: no lifecycle, no error, no composer feedback.

Classification: **fleet45 residual**, currently latent/masked by EXEC-01 because the endpoint is not composed. If the endpoint is restored, this client defect remains.

### D5 — regression residual: input commands are optimistically detached, clear before admission, lose failure retention/freeze, and drop attachment semantics

fleet45 still had a dedicated `execute_claimed_command`; exact mechanical extraction confirms it is absent at 6839679c. At this candidate:

- `main.rs:5198-5220` sends both bare commands and input commands to `execute_command_line(line, true, cx)`.
- `main.rs:12299-12305` clears the draft **before** the RPC when `clear_draft` is true.
- `main.rs:12307-12315` then spawns detached execution with no `composer_submitting`, no submit gate, no in-flight attempt/generation, and no restoration path.
- The only `composer_submitting = true` assignment is the ordinary prompt path (`main.rs:13619-13621`).
- `main.rs` has no `command_with_attachments` call. `execute_command_line` uses `session.command` at line 12308; the convenience method always passes `Vec::new()` at `session.rs:652-653`.
- `logs/input-command-transaction-regression-excerpt.txt` preserves the fleet45 comparison: the old dedicated path serialized attachments, refused unsupported attachments, mapped missing admission, and cleared only after success.

Oracle mismatch:

- Claimed/input commands occupy the frozen in-flight submitting slot (`machine.ts:138-153,162-170`).
- Failure retains/restores claim and draft (`machine.ts:185-203`).
- Attachment-accepting claims forward serialized attachments; non-accepting claims refuse before submit (`service.ts:359-361,397-405,420-435`).

Reproduction shapes:

1. Warm catalog; type `/goal investigate` and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user's command text is not restored; `Ok(false)` is silent.
2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.
3. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.

Classification: **new relative to fleet45 and residual at 6839679c**. EXEC-01 currently makes the transport failure universal, but the client transaction/attachment defect is independent.

## Pass/fail summary

Machine-readable matrix: `pass-fail-matrix.json`.

| Area | Verdict |
|---|---|
| Production `commands/execute` dispatch endpoint | **fail EXEC-01** |
| Warm typed input-command canonical name/args construction | narrow static pass-shaped only; not end-to-end pass |
| Cold typed known command / no literal leakage | **fail D1** |
| Catalog failure caching/retry | **fail D1** |
| Claimed-argument slash trigger suppression | **fail D2** |
| Fresh nonempty menu Enter pick / arrows | **fail D3** |
| Loading/no-highlight menu Enter | **fail D3** |
| Query-filtered empty menu Enter/arrows/escape | **fail D3** |
| Detached admission-miss notice | **fail D4** |
| Input-command frozen transaction/failure retention/attachments | **fail D5** |

## fleet45 overlap classification

- Fixed: none verified.
- Stale/no-longer-applicable: none of the primary fleet45 classes.
- Residual: D1, D2, D3, D4.
- Worsened/changed: D3 now includes removal of the explicit menu-key forwarding bridge; the claimed fleet52 fixed Enter subpart is not a fix.
- New relative to fleet45: EXEC-01 (`commands/execute` no longer composed) and D5 (dedicated input-claim execution path removed).

Static defect count: **6**. Overall lane status: **fail**.
