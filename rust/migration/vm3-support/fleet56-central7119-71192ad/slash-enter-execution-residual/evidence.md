# fleet56 slash Enter execution residual validation

Lane: `slash-enter-execution-residual`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61` (exact `gpui-rust-rewrite` snapshot; all candidate source read through `git show 71192adb8480ad4c6102f808a241edc620829e61:path`)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (current `/Users/devin/repos/deepseek-harness` HEAD, unchanged from fleet55)  
Generated: `2026-11-29T13:13:41.106608Z`

## Verdict

**FAIL — 5 behavioral defects remain residual.** The backend `commands/execute` composition fixed in fleet55 remains fixed at `71192adb8480ad4c6102f808a241edc620829e61`, but the GPUI client slash Enter behavior defects D1-D5 are unchanged. This is not a blind fleet55 copy: `static-analysis.json` mechanically compares exact candidate source with exact fleet55 source and shows every focused slash/menu/execution behavior block byte-identical (`typed_submit_slash_admission`, `ensure_command_catalog`, `execute_command_line`, `command_menu_key_and_pick`, `toggle_command_menu_plain_guard`, `render_trigger_state`, `inputbar_facts_and_menu_overlay`, `inputbar_parent_key_listener`, and `composer_input_key_handling`). The only relevant-file deltas are unrelated Ask-answer copy state in `main.rs`, a `composer-card` debug selector in `input_bar.rs`, profile LLM injection in `desktop_remote.rs`, and profile LLM/settings work in `backend.rs`; see `logs/main-relevant-diff-scan.txt`.

## Runtime freshness / serialization

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`, candidate `71192adb8480ad4c6102f808a241edc620829e61`, built at `2026-11-29T13:05:31.842708+00:00`.
- Binary verification before any launch attempt: `logs/binary-verification.json`; both `dsh` and `dsh-gpui` sha256 and sizes match the manifest exactly.
- Serialized probe window: started `2026-11-29T13:10:01.951504Z`, ended `2026-11-29T13:11:17.107178Z`.
- `/tmp/dsh56-runtime-lock` stayed owned by other fleet56 lanes for the full 75-second probe window (`workspace-relaunch-autoselect-rpc`, then `plugin-invoke-registry-residual`, then `right-sidebar-panels-residual`). No `dsh`/`dsh-gpui` process was launched by this lane, no GUI screenshot exists, and no old binary was used. See `runtime-results.json`, `logs/runtime-actions.jsonl`, and `screenshots/no-gui-screenshot.json`.
- Runtime launch time/screenshot time: none (blocked). Static exact-source control-flow evidence is decisive for the reported residual defects; backend runtime confirmation remains unperformed rather than assumed.

## Exact oracle contract anchors

- `packages/client/ui-commands/src/client/service.ts:321-367`: typed slash Enter strong-waits `directory.ensureReady`, resolves the catalog descriptor, canonicalizes, refuses unsupported attachments, claims input commands, or detached-executes bare commands.
- `packages/client/ui-commands/src/client/directory.ts:136-147`: cold/failed catalog refreshes and strong-waits; failure throws a warmup error.
- `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-203`: slash input enters adjudication; claimed commands enter a frozen submitting transaction; failure retains/restores claim state and emits notices.
- `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`: claimed phase maps to guard tier `claimed` and feeds trigger tracking.
- `packages/client/ui-input-trigger/src/client/controller.ts:265-311`: closed/no-highlight Enter passes; pending stale highlight consumes; ready highlighted row picks.
- `packages/client/ui-input-trigger/src/core/menu.ts:77-128`: all-ready-empty groups auto-close.
- `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`: menu arbitration runs before submit; only `pass` reaches ordinary submit.
- `packages/client/ui-commands/src/client/service.ts:397-405,420-435,460-478`: claim submit forwards serialized attachments; undefined admission is an error outcome; detached execution surfaces admission errors because no lifecycle was logged.

## Defects and fixed rows

### EXEC-01 — new relative to fleet45 in fleet54; fixed at fleet55 and still fixed at 71192ad; stale validation contract note remains: command dispatch backend composition

Summary: The exact candidate still registers cancellable commands/execute, resolves the live session agent, executes through the backend command_runtime with LiveSlashCommandAgent, injects the booted profile commands service into BrowserBackend, and creates/mirrors the command runtime in the booted profile. The post-fleet55 backend diff adds profile LLM/settings plumbing but does not alter these command-dispatch blocks. Runtime endpoint confirmation remained blocked by the shared lock, so this is static exact-source confirmation.

Candidate refs: `rust/apps/web/src/backend.rs:2905-2948`; `rust/apps/web/src/backend.rs:5701-5724`; `rust/apps/web/src/backend.rs:2759-2762`; `rust/apps/dsh/src/desktop.rs:197-220`; `rust/apps/dsh/src/desktop_remote.rs:758-815`; `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1208-1240`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435`; `packages/client/ui-commands/src/client/service.ts:468-478`

Evidence: `candidate-excerpts.txt`, `logs/backend-composition-excerpts.txt`, `static-analysis.json`, `logs/main-relevant-diff-scan.txt`, `runtime-results.json`

### D1 — fleet45 residual; still residual and behavior-block-identical at 71192ad; backend-registry ownership subcomponent fixed/narrowed: cold/failed catalog literal leakage

Summary: Typed slash Enter synchronously reads only command_catalog. A cold cache or still-pending load falls through to ordinary prompt admission, leaking the slash text as a prompt. Catalog loading is asynchronous; an error is cached as Vec::new(); contains_key then blocks retry. There is no oracle directory.ensureReady strong wait and no adjudication-failure notice. The typed-submit and catalog blocks are byte-identical to fleet55.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5020-5072`; `rust/apps/dsh-gpui/src/main.rs:12039-12076`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:321-367`; `packages/client/ui-commands/src/client/directory.ts:136-147`; `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-183`

Reproduction:
1. Open or switch to a session and type a known command such as `/goal investigate regression` before commands/list resolves. Enter does not wait; because the cache has no entry, control reaches submit_composer_admission and sends the slash text as a prompt.
2. Force one commands/list failure. The candidate caches Vec::new() at main.rs:12066 and future ensure_command_catalog calls return at main.rs:12048, so later known commands continue to miss and can leak literally.
3. Oracle behavior enters adjudication for slash input, strong-waits directory.ensureReady, and reports warmup failure as an error notice instead of prompt leakage.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/focused-candidate-excerpts.raw.txt`, `logs/main-relevant-diff-scan.txt`

### D2 — fleet45 residual; still residual and behavior-block-identical at 71192ad: claimed command argument trigger guard

Summary: Trigger detection remains hardcoded GuardTier::Plain in both the toggle path and render path. The shell derives InputPhase::Claimed only later for InputBarFacts; it never feeds that phase back into detect_trigger. Because slash detection is suppressed only for GuardTier::Claimed, slash tokens inside claimed command arguments can reopen completion and capture keyboard ownership.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13552-13560`; `rust/apps/dsh-gpui/src/main.rs:18694-18700`; `rust/apps/dsh-gpui/src/main.rs:18855-18900`; `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515`

Oracle refs: `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`

Reproduction:
1. With a warm catalog containing input commands, enter `/goal ` and then an argument containing a slash token at a trigger boundary, for example `/goal use /comp`.
2. Oracle behavior: phase claimed maps to guard tier claimed, so no slash completion opens inside arguments.
3. Candidate behavior: detection remains Plain. The slash token can open menu state; Enter/navigation can be captured or the token can be rewritten instead of submitting the intended `/goal` line.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/nonmain-candidate-excerpts.txt`, `logs/main-relevant-diff-scan.txt`

### D3 — fleet45 residual and worsened by the post-fleet45 CommandKey forwarding regression; still residual and behavior-block-identical at 71192ad: menu keyboard arbitration

Summary: Menu keyboard ownership is broken at two layers. ComposerInput publishes only DraftChanged/Submit; overlay-claimed Enter resolves Consume and then reaches prevent_default/stop_propagation without a CommandKey event. Arrow/home/end handling likewise stops propagation in the focused child. InputBar’s parent on_key_down is bubble-phase in gpui 0.2.2, and the focused child precedes it in bubble order, so those keys never emit CommandMenuKey. Independently, command_menu_open/enter_claimed are raw loading-or-nonempty catalog trigger state rather than oracle ready-row/highlight state; loading or query-filtered empty menus can consume/drop Enter instead of passing/adjudicating.

Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:15-19`; `rust/crates/ui-prelude/src/composer_view.rs:86-116`; `rust/crates/ui-prelude/src/composer_view.rs:141-170,209-216,248-255`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:543-581,753-764`; `rust/apps/dsh-gpui/src/main.rs:18720-18741`; `rust/apps/dsh-gpui/src/main.rs:18914-18915`; `rust/apps/dsh-gpui/src/main.rs:18946-18985`; `rust/apps/dsh-gpui/src/main.rs:12157-12224`; `rust/apps/dsh-gpui/src/main.rs:12823-12840`; `rust/crates/client/ui-core/src/composer/draft_state.rs:333-349`

Oracle refs: `packages/client/ui-input-trigger/src/client/controller.ts:265-311`; `packages/client/ui-input-trigger/src/core/menu.ts:77-128`; `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`

Reproduction:
1. Warm the menu, type `/`, and press Enter on a highlighted row. Oracle picks the row. Candidate sets enter_claimed but the editor consumes Enter without emitting a command-menu key; no pick occurs.
2. Press arrows in the same menu. Oracle moves the menu highlight; candidate editor caret movement owns the key before the parent menu listener.
3. Type `/` while rows are loading. Oracle pending/no-highlight Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed and drops or mishandles it.
4. Warm the menu, then refine to a query with no rows such as `/z`. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open and the empty handler returns.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/menu-key-forwarding-regression-excerpt.txt`, `logs/gpui-key-propagation-excerpt.txt`, `logs/nonmain-candidate-excerpts.txt`, `logs/main-relevant-diff-scan.txt`

### D4 — fleet45 residual; still residual at 71192ad and active because commands/execute composition remains present: commands.execute admission-miss notice

Summary: The command runtime defines Ok(None) for syntax/name admission misses, the remote layer maps null to None, and the session facade maps that to false; execute_command_line handles only Err(error) and discards Ok(false). Oracle runDetached converts the same no-lifecycle admission failure into an error notice. Since commands/execute remains composed, this silent path is not masked by a missing route.

Candidate refs: `rust/crates/interaction/commands/src/units/u007c/runtime.rs:756-770`; `rust/crates/api/session-controller/src/units/u003/remote.rs:170-181`; `rust/apps/dsh-gpui/src/remote.rs:377-390`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`; `rust/apps/dsh-gpui/src/main.rs:12134-12154`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435,460-478`

Reproduction:
1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value.
2. commands.execute resolves successfully but with no admission value (null/None, mapped to false).
3. Oracle runDetached converts that outcome to an error notice because no command lifecycle was logged.
4. Candidate does nothing: no lifecycle, no error, no composer feedback.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/nonmain-candidate-excerpts.txt`, `runtime-results.json`

### D5 — new relative to fleet45; still residual and behavior-block-identical at 71192ad: input-command dispatch transaction

Summary: Bare and input commands both use detached execute_command_line. The draft clears before the RPC, there is no composer_submitting/frozen in-flight transaction or repeat protection for command execution, no failure retention/restoration path, and session.command always passes Vec::new() attachments. Oracle claimed commands occupy the frozen submitting transaction, restore/retain the claim and draft after failure, and either forward accepted serialized attachments or refuse unsupported attachments before submit.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5058-5069`; `rust/apps/dsh-gpui/src/main.rs:12134-12154`; `rust/apps/dsh-gpui/src/main.rs:13458 (ordinary prompt submitting flag only)`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`

Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-203`; `packages/client/ui-commands/src/client/service.ts:397-405,420-435`

Reproduction:
1. Warm catalog; type `/goal investigate` and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user’s command text is not restored; Ok(false) is silent.
2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.
3. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.

Evidence: `static-analysis.json`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `logs/nonmain-candidate-excerpts.txt`, `runtime-results.json`

### PASS-1 — not a defect; narrow construction only: warm typed command canonical string construction

Summary: When the cache is warm and contains a matching descriptor, typed commands are canonicalized to the catalog name with arguments before dispatch. This narrow construction is pass-shaped, but cold-cache admission, transaction, attachment, menu keyboard, and admission-miss behavior remain defective.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5020-5072`

Oracle refs: `packages/client/ui-commands/src/client/service.ts:344-367`

Evidence: `candidate-excerpts.txt`, `oracle-excerpts.txt`

### PASS-2 — not fixed; prior fresh-nonempty fixed-subpart conclusion remains stale/incorrect at exact reread: fresh nonempty menu Enter pick

Summary: Even if enter_claimed is true for a fresh nonempty menu, Enter is consumed inside ComposerInput without emitting a menu command key; the InputBar bubble listener sits behind the focused child in GPUI dispatch, so the highlighted row is not picked.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:18914-18915`; `rust/crates/ui-prelude/src/composer_view.rs:99-115,215-216`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:753-764`

Oracle refs: `packages/client/ui-input-trigger/src/client/controller.ts:287-295`

Evidence: `logs/menu-key-forwarding-regression-excerpt.txt`, `logs/gpui-key-propagation-excerpt.txt`

### DOC-EXEC — stale documentation inconsistency at 71192ad; not counted as a behavioral defect: stale backend contract documentation

Summary: The validation contract still states commands/execute is not composed and lists GPUI-BC-004 as residual even though exact candidate source registers and composes it. This is documentation/validation-maintenance inconsistency, not a separately counted slash Enter behavior defect.

Candidate refs: `rust/migration/validation/gpui-desktop-backend-contract.md:34-35`; `rust/migration/validation/gpui-desktop-backend-contract.md:65`; `rust/apps/web/src/backend.rs:5701-5724`

Oracle refs: none

Evidence: `candidate-excerpts.txt`, `logs/backend-composition-excerpts.txt`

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

## fleet45/fleet55 overlap classification

- Fixed at `71192adb8480ad4c6102f808a241edc620829e61`: EXEC-01 command dispatch backend composition; the backend command-registry ownership subcomponent of D1 remains fixed.
- Residual from fleet45: D1, D2, D3, D4.
- New relative to fleet45 and still residual: D5.
- Changed/narrowed: D1 remains narrowed to the client-side cold/failed catalog strong-wait defect; D4 remains active rather than masked because EXEC-01 remains fixed.
- Worsened/changed relative to fleet45: D3 still includes the missing menu-key forwarding bridge; no part of that regression was repaired.
- Stale non-counted documentation inconsistency: `rust/migration/validation/gpui-desktop-backend-contract.md` still labels `commands/execute` as GPUI-BC-004/not composed despite the exact candidate implementation.
- fleet55-to-fleet56 candidate delta: all focused `main.rs` slash/menu/execution/trigger blocks are byte-identical after line shifting; the non-main GPUI client behavior files are byte-identical except one input_bar debug selector. Backend command-dispatch blocks are also unchanged even though `backend.rs`/`desktop_remote.rs` contain unrelated profile LLM/settings deltas. The candidate delta does not repair the GPUI client behavior defects.

Static/runtime behavioral defect count: **5**. Overall lane status: **fail**.
