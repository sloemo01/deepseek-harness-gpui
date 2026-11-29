# fleet60 slash Enter execution residual validation

Lane: `slash-enter-execution-residual`  
Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (TypeScript/React oracle HEAD)  
Generated: `2026-11-29T15:34:56.879292Z`

## Verdict

**fail — 5 counted behavioral defects.** Exact candidate source confirms that the fleet58 residuals are still present at d6e23593. The command dispatch backend composition remains fixed. Runtime interaction was blocked by the mandated shared lock; the static verdict is nevertheless direct exact-source evidence, not copied fleet58 conclusions.

## Freshness and runtime serialization

- Manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json` names exact candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, build exit 0, built at `2026-11-29T15:20:18.665153+00:00`.
- Verified `/Users/devin/dsh-fleet60-runtime/dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size 62089168, manifest match.
- Verified `/Users/devin/dsh-fleet60-runtime/dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size 60899936, manifest match. Verification time `2026-11-29T15:28:51.756101Z`.
- `/tmp/dsh60-runtime-lock` was continuously owned by other lanes; observed owners included `right-sidebar-panels-residual`, `plugin-install-activate-residual`, `commands-compact-export-feedback-residual`, `commands-catalog-residual`, `commands-goal-plan-permission-residual`, `file-rwe-tools-residual`, `stats-pills-elapsed-residual`, and `bash-jobs-lifecycle-residual`. This lane never acquired the lock, never launched `dsh`/`dsh-gpui`, never stole the lock, removed `/tmp/dsh60-slash-enter-runtime`, and recorded `screenshots/no-gui-screenshot.json`.

## Exact-source method

All Rust evidence came from `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:path`; all oracle evidence came from `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path`. No mutable parent-checkout source was used. `collect_static.py` mechanically searched exact needles and compared focused behavior blocks byte-for-byte against fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b`. Every focused slash/menu/execution/trigger block was byte-identical to fleet58, although whole `main.rs`, `backend.rs`, and `desktop_remote.rs` changed elsewhere. See `static-analysis.json` and `logs/relevant-diff-fleet58-to-candidate.stat.txt`.

## Findings

### EXEC-01 — pass-fixed-static: command dispatch backend composition

Classification: **fixed relative to fleet45; still fixed at d6e23593**

Exact candidate registers cancellable commands/execute with owner access checking, resolves the live session agent, executes through CommandRuntime with LiveSlashCommandAgent, injects the booted profile CommandRuntime into BrowserBackend, and provides/mirrors that runtime from the booted profile. Focused blocks are byte-identical to fleet58 despite unrelated surrounding backend edits.

Candidate refs: `rust/apps/web/src/backend.rs:2787; rust/apps/web/src/backend.rs:2952-2995; rust/apps/web/src/backend.rs:5828-5851; rust/apps/dsh/src/desktop.rs:197-223; rust/apps/dsh/src/desktop_remote.rs:845-855; rust/crates/boot/app-boot/src/units/u093a/factories.rs:1208-1244`  
Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435; packages/client/ui-commands/src/client/service.ts:460-478`

### D1 — fail: cold/failed catalog literal leakage

Classification: **fleet45/fleet58 residual; still residual at d6e23593**

Typed slash Enter synchronously reads only command_catalog. If the catalog has not been populated, or a prior commands/list failure was cached as Vec::new(), a known slash command misses and control falls through to submit_composer_admission, leaking the slash text as an ordinary prompt. Catalog loading is asynchronous; the oracle enters adjudication, strong-waits directory.ensureReady, and reports warmup failure as an error notice instead of prompt leakage. contains_key after caching an error also blocks retry.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5071-5123; rust/apps/dsh-gpui/src/main.rs:12113-12151`  
Oracle refs: `packages/client/ui-commands/src/client/service.ts:321-367; packages/client/ui-commands/src/client/directory.ts:136-147; packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-183`

Reproduction:
1. Open or switch to a session and type a known command such as /goal investigate regression before commands/list has populated. If Enter reaches Submit while the cache is absent, the candidate cannot resolve the command synchronously and sends it through prompt admission.
1. Force one commands/list failure. The candidate caches Vec::new() at main.rs:12140; later ensure_command_catalog calls return at main.rs:12122 because the key exists, so known commands keep missing and can leak literally.
1. Oracle behavior strong-waits directory.ensureReady and surfaces warmup failure as an error notice.

### D2 — fail: claimed command argument trigger guard

Classification: **fleet45/fleet58 residual; still residual at d6e23593**

Trigger detection is hardcoded GuardTier::Plain in both the toggle path and render path. InputPhase::Claimed is derived only later for InputBarFacts and never feeds detect_trigger. Because detect_trigger suppresses slash detection only for GuardTier::Claimed, slash tokens inside claimed command arguments can reopen completion and capture keyboard ownership.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13626-13638; rust/apps/dsh-gpui/src/main.rs:18941-18947; rust/apps/dsh-gpui/src/main.rs:19102-19147; rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515`  
Oracle refs: `packages/client/ui-conversation/src/client/input/facade.ts:96-103; packages/client/ui-conversation/src/client/input/facade.ts:245-260`

Reproduction:
1. With a warm catalog containing input commands, enter /goal and then an argument containing a slash token at a trigger boundary, for example /goal use /comp.
1. Oracle behavior maps phase claimed to guard tier claimed, so no slash completion opens inside arguments.
1. Candidate detection remains Plain, so the slash token can reopen menu state and Enter/navigation can be captured or the token rewritten instead of submitting the intended /goal line.

### D3 — fail: menu keyboard arbitration

Classification: **fleet45/fleet58 residual and worsened by menu-key forwarding regression; still residual at d6e23593**

Menu keyboard ownership is broken at two layers. ComposerInput publishes only DraftChanged/Submit; overlay-claimed Enter resolves Consume and then reaches prevent_default/stop_propagation without a CommandKey event. Arrow/home/end handling likewise stops propagation in the focused child. InputBar’s parent on_key_down is bubble-phase in gpui 0.2.2, and the focused child precedes it in bubble order, so those keys never emit CommandMenuKey. Independently, command_menu_open/enter_claimed are raw loading-or-nonempty catalog trigger state rather than oracle ready-row/highlight state; loading or query-filtered empty menus can consume/drop Enter instead of passing/adjudicating.

Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:15-19; rust/crates/ui-prelude/src/composer_view.rs:86-118; rust/crates/ui-prelude/src/composer_view.rs:209-218,248-255; rust/crates/client/ui-core/src/composer/draft_state.rs:333-350; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:542-553,617-622,753-765; rust/apps/dsh-gpui/src/main.rs:18967-18988; rust/apps/dsh-gpui/src/main.rs:19161-19162; rust/apps/dsh-gpui/src/main.rs:19188-19235; rust/apps/dsh-gpui/src/main.rs:12231-12298`  
Oracle refs: `packages/client/ui-input-trigger/src/client/controller.ts:265-311; packages/client/ui-input-trigger/src/core/menu.ts:77-128; packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`

Reproduction:
1. Warm the menu, type /, and press Enter on a highlighted row. Oracle picks the row. Candidate sets enter_claimed but ComposerInput consumes Enter without emitting a menu command key; no pick occurs.
1. Press arrows in the same menu. Oracle moves the menu highlight; candidate editor caret movement owns the key before the parent menu listener.
1. Type / while rows are loading. Oracle pending/no-highlight Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed and drops or mishandles it.
1. Warm the menu, then refine to a query with no rows such as /z. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open and the empty handler returns.

### D4 — fail: commands.execute admission-miss notice

Classification: **fleet45/fleet58 residual; still residual at d6e23593 and active because commands/execute composition remains present**

The command runtime defines Ok(None) for syntax/name admission misses, the remote layer maps null to None, and the session facade maps that to false; execute_command_line handles only Err(error) and discards Ok(false). Oracle runDetached converts the same no-lifecycle admission failure into an error notice. Since commands/execute remains composed, this silent path is not masked by a missing route.

Candidate refs: `rust/crates/interaction/commands/src/units/u007c/runtime.rs:756-771; rust/crates/api/session-controller/src/units/u003/remote.rs:170-193; rust/apps/dsh-gpui/src/remote.rs:377-391; rust/crates/api/session-controller/src/units/u003/session.rs:652-670; rust/apps/dsh-gpui/src/main.rs:12208-12229`  
Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435; packages/client/ui-commands/src/client/service.ts:460-478`

Reproduction:
1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value.
1. commands.execute resolves successfully but with no admission value (null/None, mapped to false).
1. Oracle runDetached converts that outcome to an error notice because no command lifecycle was logged.
1. Candidate does nothing: no lifecycle, no error, no composer feedback.

### D5 — fail: input-command dispatch transaction

Classification: **new relative to fleet45; fleet58 residual; still residual at d6e23593**

Bare and input commands both use detached execute_command_line. The draft clears before the RPC, there is no composer_submitting/frozen in-flight transaction or repeat protection for command execution, no failure retention/restoration path, and session.command always passes Vec::new() attachments. Oracle claimed commands occupy the frozen submitting transaction, restore/retain the claim and draft after failure, and either forward accepted serialized attachments or refuse unsupported attachments before submit.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5071-5123; rust/apps/dsh-gpui/src/main.rs:12208-12229; rust/apps/dsh-gpui/src/main.rs:13532 (ordinary prompt submitting flag only); rust/crates/api/session-controller/src/units/u003/session.rs:652-670`  
Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-203; packages/client/ui-commands/src/client/service.ts:397-435`

Reproduction:
1. Warm catalog; type /goal investigate and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user’s command text is not restored; Ok(false) is silent.
1. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.
1. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.

### PASS-1 — static-pass-shaped-only: warm typed command canonical string construction

Classification: **narrow pass-shaped construction retained at d6e23593**

When the cache is warm and contains a matching descriptor, candidate canonicalizes typed commands to the catalog name plus arguments before dispatch. This narrow construction matches the oracle but does not mitigate D1-D5.

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5071-5123`  
Oracle refs: `packages/client/ui-commands/src/client/service.ts:321-367`

### PASS-2 — fail-covered-by-D3: fresh nonempty menu Enter pick

Classification: **not fixed at d6e23593**

Even when a fresh nonempty menu sets enter_claimed, Enter is consumed inside ComposerInput and never reaches the parent menu-key listener. Covered by D3, not separately counted.

Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:15-19,209-218; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:753-765`  
Oracle refs: `packages/client/ui-input-trigger/src/client/controller.ts:265-311`

### DOC-EXEC — stale-documentation-note-not-counted: stale backend contract documentation

Classification: **stale non-counted documentation inconsistency at d6e23593**

The validation contract still says commands/execute is not composed and lists GPUI-BC-004 as residual even though exact candidate source composes it. Documentation inconsistency only; not included in behavioral defect count.

Candidate refs: `rust/migration/validation/gpui-desktop-backend-contract.md:35,65`  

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

## fleet45/fleet58 overlap classification

- Fixed relative to fleet45 and still fixed at d6e23593: EXEC-01 command dispatch backend composition; backend command-registry ownership remains fixed.
- Residual from fleet45/fleet58: D1, D2, D3, D4.
- New relative to fleet45 and still residual: D5.
- Changed/narrowed: D1 remains narrowed to client-side cold/failed catalog strong-wait/retry behavior; D4 remains active rather than masked because EXEC-01 remains fixed.
- Worsened/changed relative to fleet45: D3 still includes the missing menu-key forwarding bridge; no part of that regression was repaired.
- Post-fleet58 central changes did not repair or alter the focused behavior: all focused blocks extracted by marker are byte-identical to fleet58 even where surrounding whole files changed.
- Stale non-counted documentation inconsistency: `rust/migration/validation/gpui-desktop-backend-contract.md:35,65` still labels `commands/execute` as GPUI-BC-004/not composed.

## Artifact index

- `result.json`
- `pass-fail-matrix.json`
- `static-analysis.json`
- `focused-candidate-excerpts.txt`
- `oracle-excerpts.txt`
- `candidate-excerpts.txt`
- `runtime-results.json`
- `runtime_validate.py`
- `collect_static.py`
- `extract_focused.py`
- `logs/binary-verification.json`
- `logs/exact-commands.txt`
- `logs/runtime-actions.jsonl`
- `logs/gpui-key-propagation-excerpt.txt`
- `logs/gpui-version-verification.txt`
- `logs/relevant-diff-fleet58-to-candidate.stat.txt`
- `logs/relevant-diff-fleet58-to-candidate.txt`
- `screenshots/no-gui-screenshot.json`

Static behavioral defect count: **5**. Overall lane status: **fail**.
