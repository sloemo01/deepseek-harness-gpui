# fleet58 slash Enter execution/residual validation

Lane: `slash-enter-execution-residual`  
Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (`gpui-rust-rewrite` direct central snapshot)  
Immediate baseline: fleet57 candidate `4265dcaee0524760e053106a80a1dab890e3831f`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 5 behavioral defects remain residual**

## Method and freshness

- Static candidate evidence uses only `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` in `/Users/devin/repos/deepseek-harness-gpui`; oracle evidence uses only `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` in `/Users/devin/repos/deepseek-harness`. No mutable parent checkout source was used for behavior conclusions.
- Mechanical continuity against fleet57 is in `static-analysis.json`: every focused slash/menu/execution/trigger behavior block listed under `fleet57_focused_block_continuity` is byte-identical to fleet57, including `typed_submit_slash_admission`, `ensure_command_catalog`, `execute_command_line`, `command_menu_key_and_pick`, `toggle_command_menu_plain_guard`, `render_trigger_state`, `inputbar_facts_and_menu_overlay`, `inputbar_parent_key_listener`, `composer_input_key_handling`, `backend_execute_slash_command`, `backend_commands_execute_route`, and `desktop_remote_command_runtime_injection`.
- Whole files `main.rs`, `backend.rs`, and `desktop_remote.rs` did change after fleet57 for streaming/browser/backend/model work, but the focused behavior blocks did not. `input_bar.rs`, `composer_view.rs`, `draft_state.rs`, `ui-input-trigger`, the command remote/session facade, command runtime, `desktop.rs`, boot factories, and the validation contract are whole-file identical. Diff evidence: `logs/relevant-diff-fleet57-to-candidate.stat.txt` and `logs/relevant-diff-fleet57-to-candidate.txt`.
- Binary freshness was verified before any launch attempt. Manifest candidate is exactly `725e33f29b3c3e336fa9aade145c7de68d95701b`; build time `2026-11-29T14:26:27.184922+00:00`. `dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd` and `dsh-gpui` sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda` match the manifest exactly (`logs/binary-verification.json`).
- Runtime serialization was respected. The probe observed `/tmp/dsh58-runtime-lock` continuously owned by other fleet58 lanes (`tool-rows-residual`, `memory-base-light`, `hero-session-list-visual`, `stop-click-cancel-residual`, `runtime-smoke-version-preview`, `terminal-basic-lifecycle-residual`, then `bash-jobs-lifecycle-residual`). It never acquired the lock, never launched `dsh`/`dsh-gpui`, and was terminated. Therefore no runtime result or GUI screenshot is claimed (`runtime-results.json`, `screenshots/no-gui-screenshot.json`). This does not weaken the static fail findings because the exact control flow mechanically contradicts the oracle.

## Findings

### EXEC-01 — fixed and still fixed: command dispatch backend composition

Exact candidate evidence:

- `rust/apps/web/src/backend.rs:5828-5851` registers cancellable `commands/execute` with `{agentId,line,submittedAttachments}` and owner-access checking.
- `rust/apps/web/src/backend.rs:2952-2993` resolves the live agent, constructs `LiveSlashCommandAgent`, and executes through `command_runtime` with cancellation forwarding.
- `rust/apps/web/src/backend.rs:2787` chooses the injected/profile command runtime.
- `rust/apps/dsh/src/desktop.rs:197-222` requires the booted profile `commands` service and passes it into desktop remote composition.
- `rust/apps/dsh/src/desktop_remote.rs:845-851` injects `profile.commands` into `BrowserBackendOptions.command_runtime`.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1208-1244` creates `CommandRuntime`, provides it as `commands`, and installs the JS command mirror.

Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435,460-478`.

The focused `execute_slash_command` and `commands/execute` route blocks are byte-identical to fleet57 despite unrelated backend edits. Runtime endpoint confirmation remained blocked by the shared lock, so this is exact-source static confirmation.

### D1 — residual: cold/failed catalog literal leakage

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5051-5103`, `12093-12131`  
Oracle refs: `packages/client/ui-commands/src/client/service.ts:321-367`; `packages/client/ui-commands/src/client/directory.ts:136-147`; `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-183`

The candidate Submit handler synchronously reads only `this.command_catalog` (`main.rs:5058-5077`). If a descriptor is not already cached, control reaches `submit_composer_admission` at `main.rs:5103`, so a known slash command can be sent as an ordinary prompt. Catalog loading is asynchronous (`main.rs:12093-12131`). A `commands/list` error is cached as `Vec::new()` at `main.rs:12120`, and `contains_key` at `main.rs:12102` prevents later retry.

Oracle behavior is materially different: slash input enters adjudication (`machine.ts:149-151`), `matchEnter` awaits `directory.ensureReady` (`service.ts:344`), failed warmup throws an error (`directory.ts:142-143`), and adjudication failure produces an error notice (`machine.ts:178-183`).

Reproduction:

1. Open or switch to a session and type `/goal investigate regression` before `commands/list` has populated. If Enter reaches Submit while the cache is absent, the candidate cannot resolve the command synchronously and falls through to ordinary prompt admission.
2. Force one `commands/list` failure. The candidate caches an empty vector and does not retry; later known commands continue to miss and can leak literally.
3. Oracle behavior waits for directory readiness or reports warmup failure; it does not silently leak a known slash command as a prompt.

Status: **fleet45/fleet57 residual; still residual at 725e33f2.**

### D2 — residual: claimed command argument trigger guard

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13606-13615`, `18892-18899`, `19053-19098`; `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515`  
Oracle refs: `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`

Both candidate trigger-detection calls hardcode `GuardTier::Plain` (`main.rs:13612` and `main.rs:18896`). `InputPhase::Claimed` is only derived later for display facts (`main.rs:19053-19098`) and never feeds back into detection. `detect_trigger` suppresses slash triggers only when `guard.tier == GuardTier::Claimed` (`u141b/mod.rs:499`). Therefore slash tokens inside claimed command arguments can reopen completion and capture keyboard ownership.

Oracle `guardOf` maps machine phase `claimed` to guard tier `claimed` (`facade.ts:96-103`) and passes that tier into trigger tracking (`facade.ts:258-260`).

Reproduction: with a warm catalog, type `/goal use /comp`. Oracle suppresses slash completion inside the claimed `/goal` argument; candidate detection remains Plain and can reopen capture/menu behavior at `/comp`.

Status: **fleet45/fleet57 residual; still residual at 725e33f2.**

### D3 — residual: menu keyboard arbitration

Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:15-19`, `86-118`, `209-218`, `248-255`; `rust/crates/client/ui-core/src/composer/draft_state.rs:333-350`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:753-765`; `rust/apps/dsh-gpui/src/main.rs:12211-12278`, `18918-18939`, `19112-19113`, `19145-19186`  
Oracle refs: `packages/client/ui-input-trigger/src/client/controller.ts:265-311`; `packages/client/ui-input-trigger/src/core/menu.ts:77-128`; `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`

Two independent defects remain:

1. **No menu-key event crosses the focused editor boundary.** `ComposerInputEvent` has only `DraftChanged` and `Submit` (`composer_view.rs:15-19`). Overlay-claimed Enter resolves `Consume` because `claimed_by_overlay` is set (`draft_state.rs:343-344`), after which key handling falls through to `window.prevent_default()` and `cx.stop_propagation()` (`composer_view.rs:215-216`). Arrow/home/end handling reaches the same propagation stop. `InputBar` does have a parent listener that would emit `CommandMenuKey` (`input_bar.rs:753-765`), but `on_key_down` is bubble-phase in gpui 0.2.2, dispatch iterates focused child toward root, and the child’s stop prevents the parent listener from running (`logs/gpui-key-propagation-excerpt.txt`).
2. **Open/claim state is raw trigger/catalog state, not oracle row/highlight state.** Candidate `command_menu_open` and `enter_claimed` are both just `slash_trigger_open || reference_trigger_open` (`main.rs:19112-19113`). `slash_trigger_open` is true while catalogs are loading or nonempty (`main.rs:18918-18939`). The overlay hides only when not loading and commands are empty (`main.rs:19145-19186`), but `enter_claimed` does not depend on a ready highlighted row. `handle_command_menu_key` returns immediately for empty candidates (`main.rs:12248-12250`).

Oracle behavior is precise: Enter passes when no highlight exists (`controller.ts:288`), consumes pending refinement without picking stale rows (`controller.ts:289-294`), picks only ready highlighted rows (`controller.ts:293-295`), auto-closes all-ready-empty groups (`menu.ts:118,126`), and only after arbitration passes does the editor submit (`keymap.ts:330-340`).

Reproduction:

1. Warm the menu, type `/`, and press Enter on a highlighted row. Oracle picks the row. Candidate consumes Enter inside `ComposerInput` without emitting a menu key, so no pick occurs.
2. Press arrows in the same menu. Oracle moves the highlight; candidate editor caret movement owns the key before the parent menu listener.
3. Type `/` while rows are loading. Oracle pending/no-highlight Enter passes into slash adjudication; candidate treats raw loading state as overlay-claimed and drops/mishandles it.
4. Refine to a no-row query such as `/z`. Oracle auto-closes all-ready-empty groups; candidate can keep raw menu state open and the empty key handler returns.

Status: **fleet45/fleet57 residual, including the menu-key forwarding regression; still residual at 725e33f2.**

### D4 — residual: `commands.execute` admission-miss notice

Candidate refs: `rust/crates/interaction/commands/src/units/u007c/runtime.rs:756-771`; `rust/crates/api/session-controller/src/units/u003/remote.rs:170-193`; `rust/apps/dsh-gpui/src/remote.rs:377-391`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-670`; `rust/apps/dsh-gpui/src/main.rs:12188-12209`  
Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435,460-478`

The backend command runtime returns `Ok(None)` for syntax/name admission misses (`runtime.rs:764-770`). The remote trait explicitly defines `Ok(None)` as no match (`u003/remote.rs:173-181`), the GPUI remote filters null to `None` (`remote.rs:377-391`), and the session facade maps that to `false` (`session.rs:665-669`). `execute_command_line` handles only `Err(error)` and discards `Ok(false)` (`main.rs:12200-12206`).

Oracle `execute` converts `result.value === undefined` to an error outcome (`service.ts:427`), and even detached execution reports that error as a composer notice because no lifecycle was logged (`service.ts:468-478`).

Reproduction: use a stale catalog row or otherwise cause backend admission to return no value. The wire call succeeds with null/no admission; candidate maps it to false and silently drops it, leaving no lifecycle and no composer feedback. Oracle shows an error notice.

Status: **fleet45/fleet57 residual; still residual at 725e33f2, active because `commands/execute` composition remains present.**

### D5 — residual/new relative to fleet45: input-command dispatch transaction

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5051-5103`, `12188-12209`, `13512` (ordinary prompt submitting flag only); `rust/crates/api/session-controller/src/units/u003/session.rs:652-670`  
Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-203`; `packages/client/ui-commands/src/client/service.ts:397-435`

Candidate bare and input commands both call detached `execute_command_line` (`main.rs:5099`). That function clears the draft before the RPC (`main.rs:12192-12198`) and only handles transport `Err` (`main.rs:12201`). The convenience `session.command` always sends `Vec::new()` attachments (`session.rs:652-653`). There is no command-specific frozen submitting transaction, repeat protection, failure retention/restoration, or attachment forwarding. `composer_submitting` at `main.rs:13512` is the ordinary prompt path, not this detached command path.

Oracle input commands become claims whose submit closure forwards serialized attachments (`service.ts:397-405`). Enter in a claimed phase begins a submitting transaction (`machine.ts:141-145`); while adjudicating/submitting/sending, later Enter is ignored (`machine.ts:139`); failed settlement retains/restores the claim and emits an error notice (`machine.ts:198-202`). Unsupported attachments are refused before submit (`service.ts:359-364`).

Reproduction:

1. Warm the catalog, type `/goal investigate`, and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the command text is not restored; `Ok(false)` is silent.
2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments; candidate silently sends no attachments.
3. During the RPC, candidate execution is detached and lacks the oracle-equivalent frozen read-only transaction.

Status: **new relative to fleet45; fleet57 residual; still residual at 725e33f2.**

### PASS-1 — narrow pass-shaped construction only: warm typed command canonicalization

When the cache is warm and contains a matching descriptor, the candidate canonicalizes typed commands to the catalog name plus arguments before dispatch (`main.rs:5078-5099`), matching the narrow oracle construction (`service.ts:347-366`). This does not mitigate D1-D5.

### PASS-2 — not fixed: fresh nonempty menu Enter pick

Even when a fresh nonempty menu sets `enter_claimed`, Enter is consumed inside `ComposerInput` and never reaches the parent menu-key listener. This is covered by D3 and is not an additional defect count.

### DOC-EXEC — stale non-counted documentation inconsistency

`rust/migration/validation/gpui-desktop-backend-contract.md:35` still says `commands/execute` is not composed and line 65 still lists GPUI-BC-004 as residual. Exact candidate source contradicts that. This is documentation/validation-maintenance inconsistency and is **not** included in the behavioral defect count.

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

## fleet45/fleet57 overlap classification

- Fixed relative to fleet45 and still fixed at `725e33f2`: EXEC-01 command dispatch backend composition; the backend command-registry ownership subcomponent of D1 remains fixed.
- Residual from fleet45/fleet57: D1, D2, D3, D4.
- New relative to fleet45 and still residual: D5.
- Changed/narrowed: D1 remains narrowed to the client-side cold/failed catalog strong-wait/retry defect; D4 remains active rather than masked because EXEC-01 remains fixed.
- Worsened/changed relative to fleet45: D3 still includes the missing menu-key forwarding bridge; no part of that regression was repaired.
- Post-fleet57 central changes did not repair or alter the focused behavior: all focused blocks are byte-identical to fleet57 even where surrounding whole files changed.
- Stale non-counted documentation inconsistency: the validation contract still labels `commands/execute` as GPUI-BC-004/not composed.

Static behavioral defect count: **5**. Overall lane status: **fail**.
