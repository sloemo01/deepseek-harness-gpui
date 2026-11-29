# double-escape-cancel-residual validation evidence

Lane: `double-escape-cancel-residual`  
Candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Runtime manifest: `/Users/devin/dsh-fleet47-runtime/build-manifest.json` (`built_at` `2026-11-29T06:54:46.166035+00:00`, candidate exact)  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Freshness and exact-source method

- `dsh` sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, size 61,322,320: matches the fleet47 manifest.
- `dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size 59,187,744: matches the fleet47 manifest.
- Binary verification time: `2026-11-29T06:57:36.120015Z` in `binary-verification.json`.
- Static inspection used only `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:<path>`; no branch switch, product-source edit, build, commit, push, or PR.
- Exact numbered excerpts are in `candidate-excerpts.txt` and `oracle-excerpts.txt`; mechanical string/block checks are in `static-checks.json` and reproducible by `static_validate.py`.

## fleet45 staleness check

fleet45 conclusions were not copied blindly. The lane-relevant implementation is mechanically unchanged at the fleet47 candidate:

- Whole-file identical: `rust/apps/dsh-gpui/src/stop_sequence.rs`, `rust/apps/dsh-gpui/src/shortcuts.rs`, `rust/crates/client/ui-conversation/src/units/u121a/apply.rs`, `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`, `rust/crates/api/session-controller/src/units/u003/session.rs`, and `rust/crates/client/ui-conversation/src/units/u121b/hub.rs`.
- `rust/apps/dsh-gpui/src/main.rs` changed elsewhere, but the extracted `shortcut_key_down`, `escape_key_down`, `cancel_active_session`, root capture-registration, and StopSequence-constructor blocks are byte-identical to fleet45.
- Machine-readable hashes: `fleet45-comparison.json`.

A platform-neutral `EscapeShortcut` port exists in `rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs`, including `default_prevented` and hit-test gates, but exact-commit grep (`u121c-usage-grep.txt`) shows production `main.rs` imports only context-pressure helpers from `u121c` (`main.rs:147-149`); `EscapeShortcut`/`EscapeTargetFacts` have no production use. It therefore does not satisfy the production parity contract.

## Oracle contract

1. `StopSequence.press` clears the pending press before either cancellation or arming, accepts the inclusive endpoint (`performance.now() <= first.deadline`), expires at `intervalMs + 1`, rereads volatile interval for each first press, and compares session id, turn, generation object identity, and region Element identity: oracle `packages/client/ui-conversation/src/client/stop-sequence.ts:38-50`.
2. Fixed input rejects/resets for non-Escape input, repeat, composition, `defaultPrevented`, modifiers, modal context, terminal region, or null target; it then requires the event target to be inside both `[data-conversation-session]` and `[data-conversation-region]`, rejects approval/iframes/xterm/inert, consumes valid input, and installs watchers that reset when the binding, turn, session state, or pending interaction changes: oracle `stop-shortcut.ts:31-62`.
3. DOM keyboard installation resets fixed sequences on composition start/end, focusin, pointerdown, blur, stale capture-only input, and modal/mutation changes; the fixed-input callback runs in the bubble-phase window listener after local controls can prevent default: oracle `packages/client/shortcuts/src/client/dom.ts:37-62,90-101`. The desktop native bridge additionally resets fixed sequences when native input bypasses DOM delivery: `packages/client/shortcuts/src/client/native.ts:17-30`.
4. Oracle registers `response.stop` as fixed input metadata with keys `Esc`, `Esc`: oracle `packages/client/ui-conversation/src/client/apply.ts:286-296`.
5. `Session.cancel` writes `{op:'stop',error}` to `promptError` on failure; the composer announces `promptError` in the toast slot with diagnostic message/code: oracle `packages/api/session-controller/src/client/sessions/session.ts:371-388` and `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141`.

## Candidate parity findings

### What passes static comparison

- Default/configured timing exists: `main.rs:1829-1835` validates `1..=2_147_483_646` with fallback 500; `main.rs:5972` initializes the atomic to 500; `main.rs:7570-7574` synchronizes `shortcuts.stopSequenceMs`; `stop_sequence.rs:84` rereads the closure.
- Inclusive endpoint and expiry exist: `stop_sequence.rs:101` uses `now <= first.deadline`; `stop_sequence.rs:124` sleeps `interval_ms + 1`; timer generation invalidates stale expiry threads at `stop_sequence.rs:69-75`.
- Tuple comparison exists: `stop_sequence.rs:97-100` compares session id, turn, generation, and region.
- Keyboard cancellation reaches the same scoped runtime cancellation as the Stop button through the host event and `cancel_active_session`; generation is checked before invoking and publishing results: `main.rs:9633-9644,13773-13812`.
- Session replacement uses a monotonically incremented native generation (`main.rs:2129-2146`) and `owns_session_generation` (`main.rs:1839-1843`) before completion handling.
- The Rust session lower layer records `prompt_error` with `PromptOperation::Stop` on remote cancellation error: `rust/crates/api/session-controller/src/units/u003/session.rs:625-630`.

These passes do not overcome the user-visible semantic defects below.

### Defect R1 — residual: non-Escape input, pointer, focus, blur, composition, modal, popover, and lifecycle invalidation are missing

Exact candidate evidence:

- Production constructs the sequence with an empty release closure: `main.rs:6134-6137` (`Arc::new(|| {})`).
- Root pointer capture updates modality/popovers but never calls `stop_sequence.reset()`: `main.rs:20832-20838`.
- `shortcut_key_down` routes non-Escape keys to normal shortcut dispatch without resetting the armed sequence: `main.rs:9316-9378`; oracle `stop-shortcut.ts:34` resets whenever `gesture.code !== 'Escape'`.
- The only production `stop_sequence.reset()` call sites are inside Escape filtering/target-unavailable paths: `main.rs:9545,9553,9575,9628`; there is no focusin/blur/composition/modal-observer reset equivalent.
- The stats/usage popover Escape-close branch returns without resetting the sequence: `main.rs:9580-9585`.
- No turn/binding/pending-interaction watchers are installed after a first press; unlike oracle `stop-shortcut.ts:58-62`, nothing resets when a pending interaction appears and then disappears inside the interval.

Reproduction: during a live stream with composer focus, press Escape once, click inside the composer within 500 ms, then press Escape again within the original interval. Oracle `pointerdown` reset makes the second key only a new first press; GPUI has no pointer reset, so identical tuple state causes cancellation. Equivalently, type any ordinary non-Escape key between the two presses: oracle fixed input resets on that key, while GPUI leaves the first press armed. Lifecycle variants are: first Escape, a pending interaction appears and is resolved within 500 ms, then second Escape; or arm once, open/close the stats popover with Escape, then press Escape again. Oracle watchers/defaultPrevented semantics invalidate the first press; GPUI retains the stale tuple.

Classification vs fleet45: **residual** (the implementation blocks are byte-identical; this lane preserves the expanded non-Escape/pending-interaction isolation and adds the exact stats-popover branch as another instance of the same root defect).

### Defect R2 — residual: Escape cancellation is accepted from non-Conversation shell focus and region identity is overbroad

Exact candidate evidence:

- `shortcut_region` classifies every non-terminal/non-editable focus as `ShortcutRegion::Page`: `main.rs:9289-9300`.
- The Escape path rejects only Terminal region: `main.rs:9550-9555`.
- The target is always the active runtime session, with no conversation occurrence/region containment check: `main.rs:9587-9614`.
- Region identity collapses to integer `1` for composer and `2` for every other focus: `main.rs:9645-9658`.

Oracle evidence: `stop-shortcut.ts:37-44` requires actual target containment in a conversation occurrence and region, rejects approval/iframe/xterm/inert, and uses Element object identity.

Reproduction: during a live stream, focus a sidebar/session-list or other shell control outside the Conversation and press Escape twice quickly. Oracle rejects because the target is outside Conversation; GPUI uses the active runtime session and matching scalar region `2`, so it cancels. Moving focus between two distinct non-composer shell controls also falsely preserves region identity.

Classification vs fleet45: **residual**.

### Defect R3 — residual: root capture routing preempts local menu/defaultPrevented arbitration

Exact candidate evidence:

- The shell installs `capture_key_down(Self::shortcut_key_down)`: `main.rs:20830`.
- Escape is routed immediately during capture: `main.rs:9330-9336`.
- Valid target handling always stops propagation: `main.rs:9663` (also filtered/target-unavailable branches at `9547,9577,9630`).
- Composer slash/reference menu Escape handling exists only in a normal child key handler: `input_bar.rs:843-851`; the candidate's shell-surface guard `escape_close_surface_open` covers terminal shell menu/settings/sidebar/drawer, not composer command/reference menus: `main.rs:9511-9518`.
- There is no `defaultPrevented` equivalent in the production GPUI fixed-input path. The dead platform-neutral `EscapeKeyEvent` type has such a field, but production does not use it.

Oracle evidence: fixed input runs after local handlers in the bubble-phase listener (`dom.ts:90-100`) and rejects/resets when `gesture.defaultPrevented` is true (`stop-shortcut.ts:34-36`). The composer editor consumes Escape when menu arbitration owns it and calls `event.preventDefault()`: `packages/client/ui-conversation/src/client/input/editor/keymap.ts:299-307`.

Reproduction: during a live stream, open the composer slash/reference menu and press Escape twice quickly. Oracle local/menu handling consumes the first Escape, so no cancellation; GPUI capture sees both keys before the menu child handler and can arm/cancel while leaving menu arbitration bypassed.

Classification vs fleet45: **residual**.

### Defect R6 — residual: pending-interaction eligibility uses inbox user queue rows rather than uiSession approval/question state

Exact candidate evidence:

- Target eligibility decodes the `inbox` projection and treats only `next_step` rows whose source kind is `user` as pending interaction: `main.rs:9591-9597` (`inbox.next_step.iter().any(HubQueuedMessage::is_user_source)`).
- `HubQueuedMessage::is_user_source` is a queue-row source test, not an approval/question pending-interaction service: `rust/crates/client/ui-conversation/src/units/u121b/hub.rs:148-151`.

Oracle evidence:

- `stop-shortcut.ts:48-50` rejects the current turn when `uiSession.pendingInteractions.getSnapshot().get(sessionId) !== undefined`.
- `uiSession.pendingInteractions` is the cross-domain pending interaction publication service (`packages/client/ui-session/src/client/index.ts:288-294,398-417`), used by approval/question domains.
- Oracle regression coverage explicitly requires an approval appearing and disappearing between presses to invalidate the first press: `packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:124-139`.

Reproduction: two directions expose the mismatch. First, during a live stream, queue a user follow-up and press Escape twice: oracle still permits cancellation because a queued user row is not a pending interaction, while GPUI treats `source.kind=user` inbox rows as pending and returns no target. Second, press Escape once, cause an approval or user question to appear and then be answered within the sequence interval, then press Escape again with the same session/turn still running. Oracle invalidates the first press and the second only re-arms; GPUI never models that approval/question in this target check, so the stale tuple can cancel. Independently, pressing Escape twice while such an approval/question is pending can cancel in GPUI even though oracle target resolution returns no turn.

Classification vs fleet45: **residual** (same implementation; fleet45 had isolated the approval/question side as a then-new lane finding, and this revalidation mechanically confirms it plus the inverse queued-user false negative).

### Defect R4 — residual: fixed `response.stop` registration and Esc Esc shortcut reference remain absent

Exact candidate evidence:

- `fixed_stop_shortcut()` exists with `id: "response.stop"` and keys `Esc`, `Esc`, but has no production caller: `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406`.
- Production `create_registry` registers only `ui::fixed_commands(locale)`: `rust/apps/dsh-gpui/src/shortcuts.rs:238-266`.
- `fixed_commands` contains only `fixed.move`, `fixed.select`, `fixed.dismiss`: `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52`.

Oracle evidence: `apply.ts:289-296` registers `response.stop` with `keys: ['Esc','Esc']` and publishes those keys to the stop control.

Reproduction: open shortcut reference/conflict metadata or inspect stop-control shortcut metadata while streaming. Oracle exposes `response.stop`/`Esc Esc`; GPUI does not register it.

Classification vs fleet45: **residual**.

### Defect R5 — residual: cancellation failure is not surfaced in the oracle composer toast slot

Exact candidate evidence:

- Lower-level session cancellation does record `prompt_error` with `PromptOperation::Stop`: `session.rs:625-630`.
- But the shell hardcodes `InputBarFacts.toast` to `None`: `main.rs:19205`.
- `prompt_error` is not referenced anywhere in `main.rs` (mechanical check evidence), and cancellation failure is instead written to `runtime.error`: `main.rs:13803-13806`.

Oracle evidence: `InputBar.tsx:131-140` watches `promptError` and shows either localized writer-held copy or `${error.message} (${error.code})` in the composer toast.

Reproduction: force session cancellation/subagent interruption failure while streaming, then use Stop or double-Escape. Oracle surfaces the failure in the composer toast; GPUI leaves composer toast absent and routes text to runtime/transcript error presentation.

Classification vs fleet45: **residual**.

## Runtime evidence

Runtime measurement was **blocked by serialization**, not by missing/stale binaries:

- Manifest candidate and both sha256/size values verified exactly at `2026-11-29T06:57:36.120015Z` (`binary-verification.json`); manifest `built_at` is `2026-11-29T06:54:46.166035+00:00`.
- The lane's runtime driver began fair lock acquisition at `2026-11-29T06:57:36.063359Z` using `mkdir /tmp/dsh47-runtime-lock` and never stole or removed another lane's lock.
- Observed owners included memory/base, sync, stop/cancel, prompt-error, commands, settings, runtime-smoke, workspace, bash, composer, attachment, and right-sidebar lanes; exact observations are in `runtime-actions.jsonl` and `runtime-status.json`.
- At `2026-11-29T07:06:20.797502Z` the still-waiting driver was terminated before acquisition so no stray process could later acquire the lock after validation closed. It never acquired the lock and never launched `dsh-gpui`; therefore launch time and screenshot time are null and no runtime behavior is claimed.
- Temporary runtime state `/tmp/dsh47-double-escape-cancel-residual` was never created; no temp cleanup remained.

The fail verdict is therefore exact-source/static. It is independently decisive because the production implementations of every reported defect are byte-identical or mechanically present at the exact candidate; no runtime inference is needed.

## Artifact index

- `binary-verification.json`: exact fleet47 manifest sha256/size verification.
- `static-checks.json`: 17 mechanical pass/fail checks.
- `pass-fail-matrix.json`: requirement matrix and six defect records with reproduction steps/classification.
- `fleet45-comparison.json`: exact file/block hashes showing no relevant remediation since fleet45.
- `candidate-excerpts.txt`, `oracle-excerpts.txt`: exact numbered source evidence.
- `u121c-usage-grep.txt`: exact-commit grep showing the platform-neutral Escape port is not production-wired.
- `runtime-actions.jsonl`, `runtime-status.json` when present, and runtime logs/screenshots only if the serialized launch was acquired.
- `commands.log`: exact/key commands.
