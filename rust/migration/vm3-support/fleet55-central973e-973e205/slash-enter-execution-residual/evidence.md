# fleet55 slash Enter execution residual validation

Lane: `slash-enter-execution-residual`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: `2026-11-29T12:35:05.302108Z`

## Verdict

**FAIL — 5 behavioral defects remain.** The important fleet54 change is real: `commands/execute` is now statically composed through the live desktop command runtime, so EXEC-01 is fixed rather than residual. However, every relevant GPUI slash/Enter client control-flow block is byte-identical to fleet54 after line shifting (`logs/main-relevant-diff-scan.txt`): cold/failed catalogs can still leak literal slash prompts, claimed arguments still use the Plain trigger guard, menu keyboard arbitration is still broken, admission misses are silent, and input commands still execute as detached draft-clearing RPCs that drop transaction/attachment semantics.

The post-fleet54 live desktop permission presets, configured browser models, native-manager controls, browser shortcut dialog, live-profile questions, plugin eligibility, theme surfaces, live model settings, and native reply bubbles do not alter these slash Enter control-flow blocks.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`, candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, built at `2026-11-29T12:16:25.255056+00:00`.
- Verified `/Users/devin/dsh-fleet55-runtime/dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b` and size `60532864`; `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a` and size `60422256`. Both match the manifest. Details: `logs/binary-verification.json`; verification time `2026-11-29T12:22:37.907169Z`.
- Runtime probe: `blocked-shared-runtime-lock-active`; started `2026-11-29T12:20:21.073909Z`, finished `2026-11-29T12:30:21.587621Z` after 600 seconds waiting. Lock acquired: never. Launch time: none. Screenshot time: none (backend unary probe design; no GUI screenshot). Observed 14 other lane lock owners in `logs/runtime-actions.jsonl`.
- No stale binary was launched. Temporary `/tmp/dsh55-slash-enter-runtime` was removed. No process tree remains from this lane's probe.

No binary, `node_modules`, payload cache, target directory, or extraction tree was copied into artifacts.

## Exact commands / methods

See `logs/exact-commands.txt`. Key methods:

- `git -C /Users/devin/repos/deepseek-harness-gpui show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` for every candidate excerpt; no mutable parent checkout source was used.
- `git -C /Users/devin/repos/deepseek-harness show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` for oracle excerpts.
- Exact block sha256 comparison of fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` to candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb` in `logs/main-relevant-diff-scan.txt`.
- `python3 collect_static.py` wrote `static-analysis.json`, `candidate-excerpts.txt`, and `oracle-excerpts.txt` using exact commits.
- `python3 runtime_backend_probe.py` verified the manifest binary and waited for `/tmp/dsh55-runtime-lock`; it did not launch because the lock never became available to this lane.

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

## Defects and fixed row

### EXEC-01 — new relative to fleet45 in fleet54; fixed at 973e205 (route/composition); stale validation contract note remains: command dispatch backend composition

Summary: Fixed statically. The candidate now registers cancellable commands/execute, resolves the live agent, executes through the backend command_runtime with LiveSlashCommandAgent, injects the booted profile’s exact commands service into BrowserBackend, and mirrors captured JS command registrations into that same runtime. This removes the fleet54 missing-route/backend-registry ownership defect. The migration validation contract still says GPUI-BC-004 is not composed, contradicting the implementation; that stale documentation is noted but not counted as a behavioral defect. Runtime confirmation was blocked by the shared lock.

Candidate refs: `rust/apps/web/src/backend.rs:2896-2939`; `rust/apps/web/src/backend.rs:5682-5705`; `rust/apps/dsh/src/desktop.rs:197-220`; `rust/apps/dsh/src/desktop_remote.rs:758-810`; `rust/apps/web/src/backend.rs:2750-2753`; `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1208-1240`; `rust/apps/dsh/src/desktop_remote.rs:1797-1807 (exact unit-test expectation, not executed by this lane)`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435`; `packages/client/ui-commands/src/client/service.ts:468-478`

Reproduction:
1. Static exact-source inspection now finds the route and live composition, so the fleet54 missing-route reproduction no longer applies.
2. Expected oracle-shaped path: GPUI posts `commands/execute`; backend resolves the live session agent and invokes the same command runtime that serves `commands/list`.
3. Runtime endpoint confirmation was not possible in this lane because the shared runtime lock was never acquired.

Evidence: `logs/backend-command-plane-excerpts.txt`, `logs/live-slash-command-agent-excerpt.txt`, `logs/desktop-command-runtime-injection-excerpt.txt`, `logs/desktop-remote-backend-options-excerpt.txt`, `logs/command-runtime-ownership-excerpt.txt`, `logs/js-command-mirror-excerpt.txt`, `logs/commands-execute-composition-scan.txt`, `logs/desktop-remote-command-route-test-excerpt.txt`, `logs/commands-execute-contract-excerpt.txt`

### D1 — fleet45 residual; UI control flow unchanged at 973e205; backend-registry ownership subcomponent fixed/narrowed: cold/failed catalog literal leakage

Summary: Typed slash Enter synchronously reads only command_catalog; a cache miss falls through to ordinary prompt admission. Catalog loading is asynchronous, an error is cached as Vec::new(), and contains_key blocks retry; there is no oracle directory.ensureReady strong wait and no adjudication failure notice. The fleet54 backend empty-registry ownership problem is fixed, but this cold/failed-cache literal-leakage defect is byte-identical after line shifting.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5018-5070`; `rust/apps/dsh-gpui/src/main.rs:12034-12071`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:321-367`; `packages/client/ui-commands/src/client/directory.ts:136-147`; `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-183`

Reproduction:
1. Open or switch to a session and type a known command such as `/goal investigate regression` before `commands/list` resolves. If Enter reaches submit while the cache is cold, the candidate does not strong-wait; cache miss falls through to prompt admission.
2. Deterministic failure variant: force one `commands/list` failure. Because empty is cached and never retried, later known commands continue to miss and can be sent as literal prompts.
3. Oracle behavior instead enters adjudication, strong-waits `directory.ensureReady`, and surfaces warmup failure as an error notice rather than leaking the slash text as a prompt.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `logs/oracle-match-enter-excerpt.txt`, `logs/main-relevant-diff-scan.txt`

### D2 — fleet45 residual; unchanged at 973e205: claimed command argument trigger guard

Summary: Trigger detection remains hardcoded GuardTier::Plain in both the render path and command-menu toggle path. The shell derives InputPhase::Claimed only later for facts; it never feeds that phase back into detect_trigger. Because slash detection is suppressed only for GuardTier::Claimed, slash tokens inside claimed command arguments can reopen completion and capture keyboard ownership.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:18689-18695`; `rust/apps/dsh-gpui/src/main.rs:13547-13555`; `rust/apps/dsh-gpui/src/main.rs:18850-18895`; `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515`

Oracle refs: `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`

Reproduction:
1. With a warm catalog containing input commands, enter `/goal ` and then an argument containing a slash token at a trigger boundary, for example `/goal use /comp`.
2. Oracle behavior: phase `claimed` maps to guard tier `claimed`, so no slash completion opens inside the arguments.
3. Candidate behavior: detection remains Plain. A slash token can open menu state and Enter/navigation can be captured or a bare inline candidate can replace/remove the token rather than submitting the intended `/goal` line.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `logs/menu-state-and-trigger-excerpts.txt`, `logs/main-relevant-diff-scan.txt`

### D3 — fleet45 residual and worsened by the post-fleet45 CommandKey forwarding regression; unchanged at 973e205: menu keyboard arbitration

Summary: Menu keyboard ownership is broken at two layers. ComposerInput publishes only DraftChanged/Submit; overlay-claimed Enter resolves Consume and is then prevent_default/stop_propagation without a CommandKey event. Arrow/home/end handling likewise stops propagation in the focused child. InputBar’s parent on_key_down is bubble-phase in gpui 0.2.2 and therefore normally never receives those keys to emit CommandMenuKey. Independently, command_menu_open/enter_claimed are raw loading-or-nonempty catalog trigger state, not oracle ready-row/highlight state; loading or query-filtered empty menus can consume/drop Enter instead of passing/adjudicating.

Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:15-19`; `rust/crates/ui-prelude/src/composer_view.rs:86-116`; `rust/crates/ui-prelude/src/composer_view.rs:141-170,209-216,248-255`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:543-581,753-764`; `rust/apps/dsh-gpui/src/main.rs:18715-18736`; `rust/apps/dsh-gpui/src/main.rs:18909-18910`; `rust/apps/dsh-gpui/src/main.rs:18949-18980`; `rust/apps/dsh-gpui/src/main.rs:12791-12848`; `rust/apps/dsh-gpui/src/main.rs:12189-12220`; `rust/crates/client/ui-core/src/composer/draft_state.rs:333-349`

Oracle refs: `packages/client/ui-input-trigger/src/client/controller.ts:265-311`; `packages/client/ui-input-trigger/src/core/menu.ts:77-128`; `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`

Reproduction:
1. Warm the menu, type `/`, and press Enter on a highlighted row. Oracle picks the row. Candidate sets `enter_claimed` but the editor consumes Enter without emitting a command-menu key; no pick occurs.
2. Press arrows in the same menu. Oracle moves the menu highlight; candidate editor caret movement owns the key before the parent menu listener.
3. Type `/` while rows are loading. Oracle pending/no-highlight Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed and drops or mishandles it.
4. Warm the menu, then refine to a query with no rows such as `/z`. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open and the empty handler returns.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/menu-key-forwarding-regression-excerpt.txt`, `logs/gpui-key-propagation-excerpt.txt`, `logs/menu-state-and-trigger-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `logs/main-relevant-diff-scan.txt`

### D4 — fleet45 residual; no longer merely latent because EXEC-01 is fixed at 973e205: commands.execute admission-miss notice

Summary: The command runtime defines Ok(None) for syntax/name admission misses, the remote layer maps null to None, and the session facade maps that to false; execute_command_line handles only Err(error) and discards Ok(false). Oracle runDetached converts the same no-lifecycle admission failure into an error notice. Since commands/execute is now composed, this silent path is no longer masked by a missing route.

Candidate refs: `rust/crates/interaction/commands/src/units/u007c/runtime.rs:756-770`; `rust/crates/api/session-controller/src/units/u003/remote.rs:173-181`; `rust/apps/dsh-gpui/src/remote.rs:377-390`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`; `rust/apps/dsh-gpui/src/main.rs:12129-12149`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435,460-478`

Reproduction:
1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value.
2. `commands.execute` resolves successfully but with no admission value (`null`/`None`, mapped to false).
3. Oracle `runDetached` converts that outcome to an error notice because no command lifecycle was logged.
4. Candidate does nothing: no lifecycle, no error, no composer feedback.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `logs/command-runtime-execute-excerpt.txt`, `runtime-results.json`, `runtime-summary.json`

### D5 — new relative to fleet45; residual and unchanged at 973e205: input-command dispatch transaction

Summary: Bare and input commands both use detached execute_command_line. The draft clears before the RPC, there is no composer_submitting/frozen in-flight transaction or repeat protection for command execution, no failure retention/restoration path, and session.command always passes Vec::new() attachments. Oracle claimed commands occupy the frozen submitting transaction, restore/retain the claim and draft after failure, and either forward accepted serialized attachments or refuse unsupported attachments before submit.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5056-5067`; `rust/apps/dsh-gpui/src/main.rs:12129-12149`; `rust/apps/dsh-gpui/src/main.rs:13453 (ordinary prompt submitting flag only)`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`

Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-203`; `packages/client/ui-commands/src/client/service.ts:397-405,420-435`

Reproduction:
1. Warm catalog; type `/goal investigate` and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user’s command text is not restored; `Ok(false)` is silent.
2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.
3. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.txt`, `logs/oracle-submit-settled-excerpt.txt`, `runtime-results.json`, `runtime-summary.json`

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Area | ID | Verdict |
|---|---|---|
| command dispatch backend composition | EXEC-01 | pass-fixed-static |
| cold/failed catalog literal leakage | D1 | fail |
| claimed command argument trigger guard | D2 | fail |
| menu keyboard arbitration | D3 | fail |
| commands.execute admission-miss notice | D4 | fail |
| input-command dispatch transaction | D5 | fail |
| warm typed command canonical string construction | PASS-1 | static-pass-shaped-only |
| fresh nonempty menu Enter pick | PASS-2 | fail-covered-by-D3 |
| stale backend contract documentation | DOC-EXEC | stale-documentation-note-not-counted |

## fleet45/fleet54 overlap classification

- Fixed at `973e20525b92dc7cd03d9f693c4dac30531dc9eb`: EXEC-01 command dispatch backend composition; the backend command-registry ownership subcomponent of D1.
- Residual from fleet45: D1, D2, D3, D4.
- New relative to fleet45 and still residual: D5.
- Changed/narrowed: D1 is now only the client-side cold/failed catalog strong-wait defect; D4 is no longer masked by a missing route because EXEC-01 is fixed.
- Worsened/changed relative to fleet45: D3 still includes removal of the explicit menu-key forwarding bridge; no part of that regression was repaired.
- Stale non-counted documentation inconsistency: `rust/migration/validation/gpui-desktop-backend-contract.md` still labels `commands/execute` as GPUI-BC-004/not composed despite the exact candidate implementation.
- fleet54-to-fleet55 candidate delta: all relevant `main.rs` slash/menu/execution/trigger blocks are byte-identical after line shifting; the non-main client files are byte-identical. The candidate delta repairs backend dispatch composition but does not repair the GPUI client behavior defects.

Static/runtime behavioral defect count: **5**. Overall lane status: **fail**.
