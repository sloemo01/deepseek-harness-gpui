# fleet54 slash Enter execution residual validation

Lane: `slash-enter-execution-residual`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: `2026-11-29T11:54:55.482505Z`

## Verdict

**FAIL — 6 defects remain.** Exact candidate revalidation does not show any fleet53/fleet45 defect fixed. The post-fleet53 changes in `main.rs` do not touch the relevant slash/command blocks: the typed-submit, catalog-loading, detached-execution, menu-key, trigger-fact, and menu-claim blocks are byte-identical after line shifting (`logs/main-relevant-diff-scan.txt`). The other key client files are byte-identical to fleet53. `backend.rs` changed substantially for other planes, but exact scans still show no production `commands/execute` composition and the candidate contract still labels that gap GPUI-BC-004.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet54-runtime/build-manifest.json`, candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, built at `2026-11-29T11:33:17.537254+00:00`.
- Verified `/Users/devin/dsh-fleet54-runtime/dsh` sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58` and size `59126688` against the manifest at `2026-11-29T11:44:23.548165Z`; `dsh-gpui` was also hash/size verified. Details: `logs/binary-verification.json`.
- Runtime probe status: `blocked-shared-runtime-lock-active`. Lock acquired: `not acquired`. Launch: `not launched`. Probe finished: `finished 2026-11-29T11:53:21.589251Z`. Screenshot time: none (backend unary probe; no GUI screenshot).
- Runtime lock required by fleet54 rules: `/tmp/dsh54-runtime-lock`; serialized observations are in `logs/runtime-actions.jsonl`.
- Runtime probe was blocked before launch; static exact-source evidence remains decisive. No old binary was used.
- Runtime observations: `{}`

No binary, `node_modules`, payload cache, target directory, or extraction tree was copied into artifacts. Temporary runtime state is removed by the probe.

## Exact commands / methods

- `git -C /Users/devin/repos/deepseek-harness-gpui show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` for every candidate excerpt; no mutable parent checkout source was used.
- `git diff -U3 6839679c8d6163bd9a392e397c242a1b385b661f 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 -- rust/apps/dsh-gpui/src/main.rs` plus exact block sha256 comparison (`logs/main-relevant-diff-scan.txt`).
- `git grep` exact-candidate scans in `logs/commands-execute-composition-scan.txt` and `logs/command-runtime-ownership-excerpt.txt`.
- `python3 collect_static.py` wrote `static-analysis.json`, `candidate-excerpts.txt`, and `oracle-excerpts.txt` using exact candidate and oracle commits.
- `python3 runtime_backend_probe.py` verifies the manifest binary, waits for `/tmp/dsh54-runtime-lock`, launches `dsh desktop-host` only after lock acquisition, probes `session/create`, `commands/list`, `commands/execute`, and `session/events`, then kills its process tree and removes `/tmp/dsh54-slash-enter-runtime`.
- `shasum` equivalent Python sha256/size verification of both runtime binaries (`logs/binary-verification.json`).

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

### EXEC-01 — new regression relative to fleet45; residual at 4e9cc501; cross-owned backend command-plane defect: command dispatch backend composition

Summary: commands/execute is consumed by the GPUI shell but is not composed. The exact candidate contract still labels it GPUI-BC-004, exact scans find no production execute registration while commands/list is registered at backend.rs:5426, and the desktop route coverage pins commands/list but not commands/execute. Runtime probe was blocked before launch; static exact-source evidence remains decisive. No old binary was used.

Candidate refs: `rust/migration/validation/gpui-desktop-backend-contract.md:34-35`; `rust/migration/validation/gpui-desktop-backend-contract.md:65`; `rust/apps/dsh-gpui/src/remote.rs:350-390`; `rust/apps/web/src/backend.rs:5426-5434 (only commands/list registration found)`; `rust/apps/web/src/backend.rs:2678,2779-2780,5433`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435`; `packages/client/ui-commands/src/client/service.ts:468-478`

Reproduction:
1. Create a desktop session.
2. Submit any slash command that reaches dispatch, for example `/goal runtime probe` or `/compact`.
3. The GPUI client posts `commands/execute`; the production backend has no such unary route, so the oracle command lifecycle cannot start. Missing-route responses are transport/internal failures rather than oracle admission outcomes.

Evidence: `logs/commands-execute-composition-scan.txt`, `logs/commands-execute-contract-excerpt.txt`, `runtime-results.json`, `runtime-summary.json`, `logs/runtime-actions.jsonl`

### D1 — fleet45 residual; unchanged at 4e9cc501: cold/failed catalog literal leakage

Summary: Typed slash Enter synchronously reads only command_catalog and a cache miss falls through to ordinary prompt admission. Catalog loading is asynchronous, an error is cached as Vec::new(), and contains_key blocks retry; there is no oracle directory.ensureReady strong wait. Independently, the backend commands/list registry is a fresh CommandRuntime with no production registration path while CommandsPlugin constructs a separate runtime, so even a successful catalog response is not evidence of the real command registry.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5078-5130`; `rust/apps/dsh-gpui/src/main.rs:12083-12120`; `rust/apps/web/src/backend.rs:2678,2779-2780,5433`; `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1196-1228`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:321-367`; `packages/client/ui-commands/src/client/directory.ts:136-147`; `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-183`

Reproduction:
1. Open or switch to a session and type a known command such as `/goal investigate regression` before `commands/list` resolves. If Enter reaches submit while the cache is cold, the candidate does not strong-wait; cache miss falls through to prompt admission.
2. Deterministic failure variant: force one `commands/list` failure. Because empty is cached and never retried, later known commands continue to miss and can be sent as literal prompts.
3. Even without a transport failure, backend registry ownership means the composed `commands/list` registry has no production command registrations, so a warm empty catalog can produce the same fallthrough.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `logs/command-runtime-ownership-excerpt.txt`, `logs/main-relevant-diff-scan.txt`

### D2 — fleet45 residual; unchanged at 4e9cc501: claimed command argument trigger guard

Summary: Trigger detection remains hardcoded GuardTier::Plain in both the render path and command-menu toggle path. The shell derives InputPhase::Claimed only later for facts; it never feeds that phase back into detect_trigger. Because slash detection is suppressed only for GuardTier::Claimed, slash tokens inside claimed command arguments can reopen completion and capture keyboard ownership.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:18734-18740`; `rust/apps/dsh-gpui/src/main.rs:18896-18940`; `rust/apps/dsh-gpui/src/main.rs:13596-13608`; `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515`

Oracle refs: `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`

Reproduction:
1. With a warm catalog containing input commands, enter `/goal ` and then an argument containing a slash token at a trigger boundary, for example `/goal use /comp`.
2. Oracle behavior: phase `claimed` maps to guard tier `claimed`, so no slash completion opens inside the arguments.
3. Candidate behavior: detection remains Plain. A slash token can open menu state and Enter/navigation can be captured or a bare inline candidate can replace/remove the token rather than submitting the intended `/goal` line.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `logs/main-relevant-diff-scan.txt`

### D3 — fleet45 residual and worsened by the post-fleet45 CommandKey forwarding regression; unchanged at 4e9cc501: menu keyboard arbitration

Summary: Menu keyboard ownership is broken at two layers. ComposerInput publishes only DraftChanged/Submit; overlay-claimed Enter resolves Consume and is then prevent_default/stop_propagation without a CommandKey event. Arrow/home/end handling likewise stops propagation in the focused child. InputBar’s parent on_key_down is bubble-phase in gpui 0.2.2 and therefore normally never receives those keys to emit CommandMenuKey. Independently, command_menu_open/enter_claimed are raw loading-or-nonempty catalog trigger state, not oracle ready-row/highlight state; loading or query-filtered empty menus can consume/drop Enter instead of passing/adjudicating.

Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:15-19`; `rust/crates/ui-prelude/src/composer_view.rs:86-116`; `rust/crates/ui-prelude/src/composer_view.rs:141-170,209-216,248-255`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:543-581,753-764`; `rust/apps/dsh-gpui/src/main.rs:18760-18781`; `rust/apps/dsh-gpui/src/main.rs:18954-18955`; `rust/apps/dsh-gpui/src/main.rs:12238-12240`; `rust/apps/dsh-gpui/src/main.rs:12840-12849`; `rust/crates/client/ui-core/src/composer/draft_state.rs:333-349`

Oracle refs: `packages/client/ui-input-trigger/src/client/controller.ts:265-311`; `packages/client/ui-input-trigger/src/core/menu.ts:77-128`; `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`

Reproduction:
1. Warm the menu, type `/`, and press Enter on a highlighted row. Oracle picks the row. Candidate sets `enter_claimed` but the editor consumes Enter without emitting a command-menu key; no pick occurs.
2. Press arrows in the same menu. Oracle moves the menu highlight; candidate editor caret movement owns the key before the parent menu listener.
3. Type `/` while rows are loading. Oracle pending/no-highlight Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed and drops or mishandles it.
4. Warm the menu, then refine to a query with no rows such as `/z`. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open and the empty handler returns.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/menu-key-forwarding-regression-excerpt.txt`, `logs/gpui-key-propagation-excerpt.txt`, `logs/focused-candidate-excerpts.txt`, `logs/main-relevant-diff-scan.txt`

### D4 — fleet45 residual; latent/masked by EXEC-01 at 4e9cc501: commands.execute admission-miss notice

Summary: The remote contract defines Ok(None) as no match/admission miss, the session facade maps it to false, but execute_command_line handles only Err(error) and discards Ok(false). Oracle runDetached converts that outcome into an error notice because no command lifecycle was logged. EXEC-01 prevents dynamic isolation, but the client control-flow defect is exact.

Candidate refs: `rust/crates/api/session-controller/src/units/u003/remote.rs:170-181`; `rust/apps/dsh-gpui/src/remote.rs:376-382`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`; `rust/apps/dsh-gpui/src/main.rs:12178-12199`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435,460-478`

Reproduction:
1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value.
2. `commands.execute` resolves successfully but with no admission value.
3. Oracle `runDetached` converts that outcome to an error notice because no command lifecycle was logged.
4. Candidate does nothing: no lifecycle, no error, no composer feedback.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `runtime-results.json`, `runtime-summary.json`

### D5 — new relative to fleet45; residual at 4e9cc501: input-command dispatch transaction

Summary: Bare and input commands both use detached execute_command_line. The draft clears before the RPC, there is no composer_submitting/frozen in-flight transaction or repeat protection for command execution, no failure retention/restoration path, and session.command always passes Vec::new() attachments. Oracle claimed commands occupy the frozen submitting transaction, restore/retain the claim and draft after failure, and either forward accepted serialized attachments or refuse unsupported attachments before submit.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5116-5127`; `rust/apps/dsh-gpui/src/main.rs:12178-12199`; `rust/apps/dsh-gpui/src/main.rs:13502`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`

Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:138-153,162-170,185-203`; `packages/client/ui-commands/src/client/service.ts:397-405,420-435`

Reproduction:
1. Warm catalog; type `/goal investigate` and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user’s command text is not restored; `Ok(false)` is silent.
2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.
3. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `logs/input-command-transaction-regression-excerpt.txt`, `runtime-results.json`, `runtime-summary.json`

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Area | ID | Verdict |
|---|---|---|
| command dispatch backend composition | EXEC-01 | fail |
| cold/failed catalog literal leakage | D1 | fail |
| claimed command argument trigger guard | D2 | fail |
| menu keyboard arbitration | D3 | fail |
| commands.execute admission-miss notice | D4 | fail |
| input-command dispatch transaction | D5 | fail |
| warm typed command canonical string construction | PASS-1 | static-pass-shaped-only |
| fresh nonempty menu Enter pick | PASS-2 | fail-covered-by-D3 |

## fleet45/fleet53 overlap classification

- Fixed at `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`: none verified.
- Residual from fleet45: D1, D2, D3, D4.
- New relative to fleet45 and still residual: EXEC-01, D5.
- Worsened/changed relative to fleet45: D3 still includes removal of the explicit menu-key forwarding bridge; no part of that regression was repaired.
- fleet53-to-fleet54 candidate delta: no relevant repair. `main.rs` changed outside this lane's blocks; `backend.rs` still lacks `commands/execute`; all other key files are unchanged. The native agent-plane sharing/preset/catalog/browser changes listed for this candidate do not alter the slash Enter claim/dispatch/menu/admission control flow.

Static/runtime defect count: **6**. Overall lane status: **fail**.
