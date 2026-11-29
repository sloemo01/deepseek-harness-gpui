# fleet57 slash Enter execution residual validation

Lane: `slash-enter-execution-residual`  
Candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (direct central `gpui-rust-rewrite` snapshot)  
Immediate baseline: fleet56 candidate `71192adb8480ad4c6102f808a241edc620829e61`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T13:52Z

## Verdict

**Fail. Behavioral defect count: 5.** D1-D5 from the fleet56 baseline are all still residual at exact candidate `4265dcae`. The decisive GPUI/client behavior blocks are byte-identical to fleet56, and the changed files since fleet56 are unrelated remote-connection/status/pairing additions that preserve command-runtime wiring.

Runtime interaction was **not** used as proof: `/tmp/dsh57-runtime-lock` remained owned by `lane=file-rwe-tools-residual` (`pid=91684`, acquired `2026-11-29T13:45:42.362089Z`). This lane never acquired the lock, never launched `dsh`/`dsh-gpui`, and took no GUI screenshot. No old binary was used. See `runtime-results.json` and `screenshots/no-gui-screenshot.json`.

## Method and freshness

Static candidate inspection used only `git show 4265dcaee0524760e053106a80a1dab890e3831f:path`; oracle inspection used only `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path`. The mutable parent checkout was not used as evidence. `collect_static.py` mechanically extracted needle locations, checked behavior predicates, and compared focused behavior blocks byte-for-byte against fleet56.

Fresh runtime binary verification (`logs/binary-verification.json`):

- Manifest candidate: `4265dcaee0524760e053106a80a1dab890e3831f` — matches.
- Manifest/build time: `2026-11-29T13:44:49.602918+00:00`.
- `/Users/devin/dsh-fleet57-runtime/dsh`: sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size `60634464`, both match manifest; mtime `2026-11-29T13:44:49.457772+00:00`.
- `/Users/devin/dsh-fleet57-runtime/dsh-gpui`: sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size `60595840`, both match manifest; mtime `2026-11-29T13:44:49.500071+00:00`.
- Probe script launch: `2026-11-29T13:47:34Z` (stdout/stderr creation timestamp, 1s resolution). It waited for the shared lock and was terminated at about `2026-11-29T13:51:36Z` without acquiring it. Because no app process launched, there is no app launch time or screenshot time.

## fleet56-to-candidate continuity

`static-analysis.json` reports these focused blocks byte-identical between fleet56 `71192adb` and candidate `4265dcae` (same start lines and hashes):

| Block | Candidate line | sha256 |
|---|---:|---|
| typed submit slash admission | 5020 | `317761a2ded0741f49c1db542a74330b58b9bd01f9c1fada5a46862c8a42c412` |
| ensure command catalog | 12039 | `330b101b50a6ab22ceab65ed3231daa9886b5258291522bad5db373d3698f174` |
| execute command line | 12134 | `26ddd2f9cde4619a0924fc7dd555c41d9d7e1d40289950aeb767e73a9bbbeac1` |
| command menu key/pick | 12157 | `2dafc794e6ede56b78c742f611e1d8314e192cc288876878cf5327643e8f2afd` |
| toggle command menu Plain guard | 13552 | `06b7d235134ffe0eaecb3ffe99278c2070bbe192f445fff80e798ab960ff6869` |
| render trigger state | 18694 | `e33730d64d86d3b76bb2820055c6e4d9e32e964042164118986ce1ada5cbf773` |
| inputbar facts/menu overlay | 18855 | `8140697124d8fd65f56e74d5bd10633684e98c5c1ae1aa6290cd52d85651a71b` |
| inputbar parent key listener | 753 | `14c2357681aafd6ffb6ffe5866e4505aecd8abdefa0ed46b23133a14d2bd6909` |
| composer input key handling | 86 | `57fc9ab65e63901cb5caa2f77d49bb9672d314afe785f9ecd8450df1bed82393` |

Whole-file continuity is also unchanged for `rust/apps/dsh-gpui/src/main.rs`, `rust/apps/dsh-gpui/src/remote.rs`, `rust/apps/web/src/backend.rs`, both session-controller files, `input_bar.rs`, `draft_state.rs`, `ui-input-trigger`, command runtime, `composer_view.rs`, and the validation contract. Only these relevant files changed: `rust/apps/dsh/src/desktop.rs`, `rust/apps/dsh/src/desktop_remote.rs`, and `rust/crates/boot/app-boot/src/units/u093a/factories.rs`. `logs/relevant-diff-fleet56-to-candidate.txt` shows those deltas are remote-connection status/pairing registration and tests; command-runtime extraction/injection remains present.

## Findings

### EXEC-01 — fixed and still fixed: command dispatch backend composition

Exact candidate evidence:

- `rust/apps/web/src/backend.rs:5701-5724` registers cancellable `commands/execute` with `{agentId,line,submittedAttachments}`.
- `rust/apps/web/src/backend.rs:2905-2948` resolves the live agent, constructs `LiveSlashCommandAgent`, and executes through `command_runtime` with cancellation forwarding.
- `rust/apps/web/src/backend.rs:2759-2762` chooses the injected/profile command runtime.
- `rust/apps/dsh/src/desktop.rs:197-222` requires the booted profile `commands` service and passes it into desktop remote composition.
- `rust/apps/dsh/src/desktop_remote.rs:842-852` injects `profile.commands` into `BrowserBackendOptions.command_runtime`.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1208-1242` creates `CommandRuntime`, provides it as `commands`, and installs the JS command mirror.

Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435,460-478`.

This is a pass-fixed-static result. Runtime endpoint confirmation remained blocked by the shared lock, but exact source composition is present and the fleet56-to-candidate diff does not remove it.

### D1 — residual: cold/failed catalog literal leakage

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5020-5072`, `12039-12076`  
Oracle refs: `packages/client/ui-commands/src/client/service.ts:321-367`; `packages/client/ui-commands/src/client/directory.ts:136-147`; `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-183`

The candidate Submit handler synchronously reads only `this.command_catalog` (`main.rs:5027-5045`). If a descriptor is not already cached, control reaches `submit_composer_admission` at `main.rs:5072`, so a known slash command can be sent as an ordinary prompt. Catalog loading is asynchronous (`main.rs:12052-12076`). A `commands/list` error is cached as `Vec::new()` at `main.rs:12066`, and `contains_key` at `main.rs:12048` prevents later retry.

Oracle behavior is materially different: slash input enters adjudication (`machine.ts:149-151`), `matchEnter` awaits `directory.ensureReady` (`service.ts:344`), failed warmup throws an error (`directory.ts:142-143`), and adjudication failure produces an error notice (`machine.ts:178-183`).

Reproduction:

1. Open or switch to a session and type `/goal investigate regression` before `commands/list` has populated. If Enter reaches Submit while the cache is absent, the candidate cannot resolve the command synchronously and falls through to ordinary prompt admission.
2. Force one `commands/list` failure. The candidate caches an empty vector and does not retry; later known commands continue to miss and can leak literally.
3. Oracle behavior waits for directory readiness or reports warmup failure; it does not silently leak a known slash command as a prompt.

Status: **fleet45 residual; still residual at 4265dcae.**

### D2 — residual: claimed command argument trigger guard

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13552-13560`, `18694-18700`, `18885-18900`; `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515`  
Oracle refs: `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`

Both candidate trigger-detection calls hardcode `GuardTier::Plain` (`main.rs:13558` and `main.rs:18698`). `InputPhase::Claimed` is only derived later for display facts (`main.rs:18893-18900`) and never feeds back into detection. `detect_trigger` suppresses slash triggers only when `guard.tier == GuardTier::Claimed` (`u141b/mod.rs:499`). Therefore slash tokens inside claimed command arguments can reopen completion and capture keyboard ownership.

Oracle `guardOf` maps machine phase `claimed` to guard tier `claimed` (`facade.ts:96-103`) and passes that tier into trigger tracking (`facade.ts:258-260`).

Reproduction: with a warm catalog, type `/goal use /comp`. Oracle suppresses slash completion inside the claimed `/goal` argument; candidate detection remains Plain and can reopen capture/menu behavior at `/comp`.

Status: **fleet45 residual; still residual at 4265dcae.**

### D3 — residual: menu keyboard arbitration

Candidate refs: `rust/crates/ui-prelude/src/composer_view.rs:15-19`, `86-116`, `141-170`, `209-216`, `248-255`; `rust/crates/client/ui-core/src/composer/draft_state.rs:333-349`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:753-764`; `rust/apps/dsh-gpui/src/main.rs:12157-12224`, `18720-18741`, `18914-18915`, `18946-18985`  
Oracle refs: `packages/client/ui-input-trigger/src/client/controller.ts:265-311`; `packages/client/ui-input-trigger/src/core/menu.ts:77-128`; `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`

Two independent defects remain:

1. **No menu-key event crosses the focused editor boundary.** `ComposerInputEvent` has only `DraftChanged` and `Submit` (`composer_view.rs:15-19`). Overlay-claimed Enter resolves `Consume` because `claimed_by_overlay` is set (`draft_state.rs:343-344`), after which key handling falls through to `window.prevent_default()` and `cx.stop_propagation()` (`composer_view.rs:215-216`). Arrow/home/end handling reaches the same propagation stop. `InputBar` does have a parent listener that would emit `CommandMenuKey` (`input_bar.rs:753-764`), but `on_key_down` is bubble-phase in gpui 0.2.2, dispatch iterates focused child toward root, and the child’s stop prevents the parent listener from running (`logs/gpui-key-propagation-excerpt.txt`).
2. **Open/claim state is raw trigger/catalog state, not oracle row/highlight state.** Candidate `command_menu_open` and `enter_claimed` are both just `slash_trigger_open || reference_trigger_open` (`main.rs:18914-18915`). `slash_trigger_open` is true while catalogs are loading or nonempty (`main.rs:18720-18741`). The overlay hides only when not loading and commands are empty (`main.rs:18981-18984`), but `enter_claimed` does not depend on a ready highlighted row. `handle_command_menu_key` returns immediately for empty candidates (`main.rs:12194-12197`).

Oracle behavior is precise: Enter passes when no highlight exists (`controller.ts:288`), consumes pending refinement without picking stale rows (`controller.ts:289-294`), picks only ready highlighted rows (`controller.ts:293-295`), auto-closes all-ready-empty groups (`menu.ts:118,126`), and only after arbitration passes does the editor submit (`keymap.ts:330-340`).

Reproduction:

1. Warm the menu, type `/`, and press Enter on a highlighted row. Oracle picks the row. Candidate consumes Enter inside `ComposerInput` without emitting a menu key, so no pick occurs.
2. Press arrows in the same menu. Oracle moves the highlight; candidate editor caret movement owns the key before the parent menu listener.
3. Type `/` while rows are loading. Oracle pending/no-highlight Enter passes into slash adjudication; candidate treats raw loading state as overlay-claimed and drops/mishandles it.
4. Refine to a no-row query such as `/z`. Oracle auto-closes all-ready-empty groups; candidate can keep raw menu state open and the empty key handler returns.

Status: **fleet45 residual, worsened by the menu-key forwarding regression; still residual at 4265dcae.**

### D4 — residual: `commands.execute` admission-miss notice

Candidate refs: `rust/crates/interaction/commands/src/units/u007c/runtime.rs:756-770`; `rust/crates/api/session-controller/src/units/u003/remote.rs:170-181`; `rust/apps/dsh-gpui/src/remote.rs:377-390`; `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`; `rust/apps/dsh-gpui/src/main.rs:12134-12154`  
Oracle refs: `packages/client/ui-commands/src/client/service.ts:420-435,460-478`

The backend command runtime returns `Ok(None)` for syntax/name admission misses (`runtime.rs:764-770`). The remote trait explicitly defines `Ok(None)` as no match (`u003/remote.rs:173-181`), the GPUI remote filters null to `None` (`remote.rs:377-390`), and the session facade maps that to `false` (`session.rs:665-669`). `execute_command_line` handles only `Err(error)` and discards `Ok(false)` (`main.rs:12146-12153`).

Oracle `execute` converts `result.value === undefined` to an error outcome (`service.ts:427`), and even detached execution reports that error as a composer notice because no lifecycle was logged (`service.ts:468-478`).

Reproduction: use a stale catalog row or otherwise cause backend admission to return no value. The wire call succeeds with null/no admission; candidate maps it to false and silently drops it, leaving no lifecycle and no composer feedback. Oracle shows an error notice.

Status: **fleet45 residual; still residual at 4265dcae, active because `commands/execute` composition remains present.**

### D5 — residual/new relative to fleet45: input-command dispatch transaction

Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5058-5069`, `12134-12154`, `13458` (ordinary prompt submitting flag only); `rust/crates/api/session-controller/src/units/u003/session.rs:652-669`  
Oracle refs: `packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-203`; `packages/client/ui-commands/src/client/service.ts:397-435`

Candidate bare and input commands both call detached `execute_command_line` (`main.rs:5068`). That function clears the draft before the RPC (`main.rs:12138-12144`) and only handles transport `Err` (`main.rs:12147`). The convenience `session.command` always sends `Vec::new()` attachments (`session.rs:652-653`). There is no command-specific frozen submitting transaction, repeat protection, failure retention/restoration, or attachment forwarding. `composer_submitting` at `main.rs:13458` is the ordinary prompt path, not this detached command path.

Oracle input commands become claims whose submit closure forwards serialized attachments (`service.ts:397-405`). Enter in a claimed phase begins a submitting transaction (`machine.ts:141-145`); while adjudicating/submitting/sending, later Enter is ignored (`machine.ts:139`); failed settlement retains/restores the claim and emits an error notice (`machine.ts:198-202`). Unsupported attachments are refused before submit (`service.ts:359-364`).

Reproduction:

1. Warm the catalog, type `/goal investigate`, and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the command text is not restored; `Ok(false)` is silent.
2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments; candidate silently sends no attachments.
3. During the RPC, candidate execution is detached and lacks the oracle-equivalent frozen read-only transaction.

Status: **new relative to fleet45; still residual at 4265dcae.**

### PASS-1 — narrow pass-shaped construction only: warm typed command canonicalization

When the cache is warm and contains a matching descriptor, the candidate canonicalizes typed commands to the catalog name plus arguments before dispatch (`main.rs:5047-5068`), matching the narrow oracle construction (`service.ts:347-366`). This does not mitigate D1-D5.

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

## fleet45/fleet56 overlap classification

- Fixed relative to fleet45 and still fixed at `4265dcae`: EXEC-01 command dispatch backend composition; the backend command-registry ownership subcomponent of D1 remains fixed.
- Residual from fleet45: D1, D2, D3, D4.
- New relative to fleet45 and still residual: D5.
- Changed/narrowed: D1 remains narrowed to the client-side cold/failed catalog strong-wait/retry defect; D4 remains active rather than masked because EXEC-01 remains fixed.
- Worsened/changed relative to fleet45: D3 still includes the missing menu-key forwarding bridge; no part of that regression was repaired.
- Stale non-counted documentation inconsistency: the validation contract still labels `commands/execute` as GPUI-BC-004/not composed.
- fleet56-to-fleet57 candidate delta: all focused slash/menu/execution/trigger behavior blocks are byte-identical. The only relevant changed files add remote-connection status/pairing wiring and tests; they do not affect the GPUI client behavior defects.

Static/runtime behavioral defect count: **5**. Overall lane status: **fail**.
