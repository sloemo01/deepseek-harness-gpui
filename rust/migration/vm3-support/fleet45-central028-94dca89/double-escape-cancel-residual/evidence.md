# double-escape-cancel-residual validation evidence

Lane: `double-escape-cancel-residual`  
Candidate: `94dca89161d346718661593dcac0d0b06be36273`  
Runtime manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json` (`built_at` `2026-11-29T06:01:22.763363+00:00`)  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Freshness and exact-source method

- `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size 59,586,688: matches manifest.
- `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size 58,362,464: matches manifest.
- Binary verification time: see `binary-verification.json` (`verified_at`).
- Static inspection used only `git show 94dca89161d346718661593dcac0d0b06be36273:<path>`; no branch switch and no product-source edit.
- Exact numbered excerpts are in `candidate-excerpts.txt` and `oracle-excerpts.txt`; mechanical string/block checks are in `static-checks.json` and reproducible by `static_validate.py`.

## fleet44 staleness check

The exact relevant implementation did **not** change materially after fleet44:

- `rust/apps/dsh-gpui/src/stop_sequence.rs`: whole-file hash identical to fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.
- `rust/apps/dsh-gpui/src/main.rs`: whole file changed only elsewhere (model-picker integration), but the extracted `shortcut_key_down`, `escape_key_down`, and root capture-registration blocks are byte-identical.
- `rust/apps/dsh-gpui/src/shortcuts.rs`, `rust/crates/client/ui-conversation/src/units/u121a/apply.rs`, `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`, and `rust/crates/api/session-controller/src/units/u003/session.rs`: whole-file identical.

Machine-readable hashes: `fleet44-comparison.json`. Therefore fleet44 defect overlap is not copied by inference; each item below was mechanically rechecked at the exact fleet45 candidate.

A platform-neutral `EscapeShortcut` port exists in `rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs`, including `default_prevented` and hit-test gates, but exact-commit grep (`u121c-usage-grep.txt`) shows production `main.rs` imports only context-pressure helpers from `u121c`; `EscapeShortcut`/`EscapeTargetFacts` have no production use. It therefore does not satisfy the production parity contract.

## Oracle contract

1. `StopSequence.press` clears the pending press before either cancellation or arming, accepts the inclusive endpoint (`performance.now() <= first.deadline`), expires at `intervalMs + 1`, rereads volatile interval for each first press, and compares session id, turn, generation object identity, and region Element identity: oracle `packages/client/ui-conversation/src/client/stop-sequence.ts:38-52`.
2. Fixed input rejects/resets for repeat, composition, `defaultPrevented`, modifiers, modal context, terminal region, or null target; it then requires the event target to be inside both `[data-conversation-session]` and `[data-conversation-region]`, rejects approval/iframes/xterm/inert, consumes valid input, and installs watchers that reset when the binding, turn, session state, or pending interaction changes: oracle `stop-shortcut.ts:31-64`.
3. DOM keyboard installation resets fixed sequences on composition start/end, focusin, pointerdown, blur, quick successive capture-phase keydowns, and modal/mutation changes; the actual fixed-input callback runs in the bubble-phase listener after local controls can prevent default: oracle `packages/client/shortcuts/src/client/dom.ts:37-62,64-101`. The desktop native bridge additionally resets fixed sequences when native input bypasses DOM delivery: `packages/client/shortcuts/src/client/native.ts:17-30`.
4. Oracle registers `response.stop` as fixed input metadata with keys `Esc`, `Esc`: oracle `packages/client/ui-conversation/src/client/apply.ts:286-296`.
5. `Session.cancel` writes `{op:'stop',error}` to `promptError` on failure; the composer announces `promptError` in the toast slot with diagnostic message/code: oracle `packages/api/session-controller/src/client/sessions/session.ts:371-388` and `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141`.

## Candidate parity findings

### What passes static comparison

- Default/configured timing exists: `main.rs:1824-1828` validates 1..=2,147,483,646 with fallback 500; `main.rs:5814` initializes the atomic to 500; `main.rs:7370-7374` synchronizes `shortcuts.stopSequenceMs`; `stop_sequence.rs:84` rereads the closure.
- Inclusive endpoint and expiry exist: `stop_sequence.rs:101` uses `now <= first.deadline`; `stop_sequence.rs:124` sleeps `interval_ms + 1`; timer generation invalidates stale expiry threads at `stop_sequence.rs:69-75`.
- Tuple comparison exists: `stop_sequence.rs:97-101` compares session id, turn, generation, and region.
- Keyboard cancellation reaches the same scoped runtime cancellation as the Stop button through the host event and `cancel_active_session`; generation is checked before invoking and publishing results: `main.rs:9433-9444,13497-13544`.
- The Rust session lower layer records `prompt_error` with `PromptOperation::Stop` on remote cancellation error: `rust/crates/api/session-controller/src/units/u003/session.rs:625-630`.

These passes do not overcome the user-visible semantic defects below.

### Defect R1 — residual/expanded: non-Escape input, pointer, focus, blur, composition, modal, and lifecycle invalidation are missing

Exact candidate evidence:

- Production constructs the sequence with an empty release closure: `main.rs:5976-5979` (`Arc::new(|| {})`).
- Root pointer capture updates modality/popovers but never calls `stop_sequence.reset()`: `main.rs:20615-20621`.
- `shortcut_key_down` routes non-Escape keys to normal shortcut dispatch without resetting the armed sequence: `main.rs:9134-9177`; oracle `stop-shortcut.ts:34` resets whenever `gesture.code !== 'Escape'`.
- The only production `stop_sequence.reset()` call sites are inside Escape filtering/target-unavailable paths: `main.rs:9345,9353,9375,9428`; there is no focusin/blur/composition/modal-observer reset equivalent.
- No turn/binding/pending-interaction watchers are installed after a first press; unlike oracle `stop-shortcut.ts:58-62`, nothing resets when a pending interaction appears and then disappears inside the interval.

Reproduction: during a live stream with composer focus, press Escape once, click inside the composer within 500 ms, then press Escape again within the original interval. Oracle `pointerdown` reset makes the second key only a new first press; GPUI has no pointer reset, so identical tuple state causes cancellation. Equivalently, type any ordinary non-Escape key between the two presses: oracle fixed input resets on that key, while GPUI leaves the first press armed. A lifecycle variant is: first Escape, a pending interaction appears and is resolved within 500 ms, then second Escape; oracle watchers invalidate the first press, GPUI still matches the stale tuple.

Classification vs fleet44: **residual/expanded** (same implementation blocks byte-identical; this lane additionally isolates the non-Escape-key reset miss that fleet44 did not separately call out).

### Defect R2 — residual: Escape cancellation is accepted from non-Conversation shell focus and region identity is overbroad

Exact candidate evidence:

- `shortcut_region` classifies every non-terminal/non-editable focus as `ShortcutRegion::Page`: `main.rs:9089-9099`.
- The Escape path rejects only Terminal region: `main.rs:9350-9355`.
- The target is always the active runtime session, with no conversation occurrence/region containment check: `main.rs:9387-9414`.
- Region identity collapses to integer `1` for composer and `2` for every other focus: `main.rs:9445-9458`.

Oracle evidence: `stop-shortcut.ts:37-44` requires actual target containment in a conversation occurrence and region, rejects approval/iframe/xterm/inert, and uses Element object identity.

Reproduction: during a live stream, focus a sidebar/session-list or other shell control outside the Conversation and press Escape twice quickly. Oracle rejects because the target is outside Conversation; GPUI uses the active runtime session and matching scalar region `2`, so it cancels. Moving focus between two distinct non-composer shell controls also falsely preserves region identity.

Classification vs fleet44: **residual**.

### Defect R3 — residual: root capture routing preempts local menu/defaultPrevented arbitration

Exact candidate evidence:

- The shell installs `capture_key_down(Self::shortcut_key_down)`: `main.rs:20613`.
- Escape is routed immediately during capture: `main.rs:9122-9136`.
- Valid target handling always stops propagation: `main.rs:9463` (also filtered/target-unavailable branches at `9347,9377,9384,9430`).
- Composer slash/reference menu Escape handling exists only in a normal child key handler: `input_bar.rs:843-851`; the candidate's shell-surface guard `escape_close_surface_open` covers terminal shell menu/settings/sidebar/drawer, not composer command/reference menus: `main.rs:9311-9318`.
- There is no `defaultPrevented` equivalent in the GPUI fixed-input path.

Oracle evidence: fixed input runs after local handlers in the bubble-phase listener (`dom.ts:90-100`) and rejects/reset when `gesture.defaultPrevented` is true (`stop-shortcut.ts:34-36`). The composer editor consumes Escape when menu arbitration owns it and calls `event.preventDefault()`: `packages/client/ui-conversation/src/client/input/editor/keymap.ts:299-307`.

Reproduction: during a live stream, open the composer slash/reference menu and press Escape twice quickly. Oracle local/menu handling consumes the first Escape, so no cancellation; GPUI capture sees both keys before the menu child handler and can arm/cancel while leaving menu arbitration bypassed.

Classification vs fleet44: **residual**.


### Defect R6 — new lane finding: approval/question pending-interaction eligibility uses the wrong source

Exact candidate evidence:

- Target eligibility decodes the `inbox` projection and treats only `next_step` rows whose source kind is `user` as pending interaction: `main.rs:9391-9397` (`inbox.next_step.iter().any(HubQueuedMessage::is_user_source)`).
- `HubQueuedMessage::is_user_source` is a queue-row source test, not an approval/question pending-interaction service: `rust/crates/client/ui-conversation/src/units/u121b/hub.rs:143-151`.

Oracle evidence:

- `stop-shortcut.ts:48-50` rejects the current turn when `uiSession.pendingInteractions.getSnapshot().get(sessionId) !== undefined`.
- `uiSession.pendingInteractions` is the cross-domain pending interaction publication service (`ui-session/src/client/index.ts:284-294,398-417`), used by approval/question domains.
- Oracle regression coverage explicitly requires an approval appearing and disappearing between presses to invalidate the first press: `tests/stop-shortcut.client.spec.ts:124-139`.

Reproduction: during a live stream, press Escape once, cause an approval or user question to appear and then be answered within the sequence interval, then press Escape again with the same session/turn still running. Oracle invalidates the first press and the second only re-arms; GPUI never models that pending interaction in this target check, so the stale tuple can cancel. Independently, pressing Escape twice while such an approval/question is pending can cancel in GPUI even though oracle target resolution returns no turn.

Classification vs fleet44: **new lane finding** (the same wrong predicate existed in the byte-identical fleet44 escape block, but fleet44 did not isolate it as a defect).

### Defect R4 — residual: fixed `response.stop` registration and Esc Esc shortcut reference remain absent

Exact candidate evidence:

- `fixed_stop_shortcut()` exists with `id: "response.stop"` and keys `Esc`, `Esc`, but has no production caller: `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406` (grep evidence shows only its definition).
- Production `create_registry` registers only `ui::fixed_commands(locale)`: `rust/apps/dsh-gpui/src/shortcuts.rs:249-266`.
- `fixed_commands` contains only `fixed.move`, `fixed.select`, `fixed.dismiss`: `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52`; its own test expects exactly those three rows at lines 58-69.

Oracle evidence: `apply.ts:289-296` registers `response.stop` with `keys: ['Esc','Esc']` and publishes those keys to the stop control.

Reproduction: open shortcut reference/conflict metadata or inspect stop-control shortcut metadata while streaming. Oracle exposes `response.stop`/`Esc Esc`; GPUI does not register it.

Classification vs fleet44: **residual**.

### Defect R5 — residual: cancellation failure is not surfaced in the oracle composer toast slot

Exact candidate evidence:

- Lower-level session cancellation does record `prompt_error` with `PromptOperation::Stop`: `session.rs:625-630`.
- But the shell hardcodes `InputBarFacts.toast` to `None`: `main.rs:19049`.
- `prompt_error` is not referenced anywhere in `main.rs` (mechanical check evidence), and cancellation failure is instead written to `runtime.error`: `main.rs:13521-13530`.

Oracle evidence: `InputBar.tsx:131-140` watches `promptError` and shows either localized writer-held copy or `${error.message} (${error.code})` in the composer toast.

Reproduction: force session cancellation/subagent interruption failure while streaming, then use Stop or double-Escape. Oracle surfaces the failure in the composer toast; GPUI leaves composer toast absent and routes text to runtime/transcript error presentation.

Classification vs fleet44: **residual**.

## Runtime evidence

Runtime measurement was **blocked by serialization**, not by missing/stale binaries:

- Manifest candidate and both sha256/size values verified exactly at `2026-11-29T06:07:43Z` (`binary-verification.json`).
- The lane's runtime driver began fair lock acquisition at `2026-11-29T06:07:42.998391Z` using `mkdir /tmp/dsh45-runtime-lock` and never stole or removed another lane's lock.
- Observed owners included `memory-base-light`, `commands-catalog-residual`, `composer-submit-draft-paste`, `workspace-relaunch-autoselect`, `sync-session-multiclient-residual`, `right-sidebar-start-cards-residual`, `settings-chat-effects-popovers`, `file-rwe-tools-residual`, and `tool-rows-residual` (`runtime-actions.jsonl`).
- The driver never acquired the lock, never launched `dsh-gpui`, and was terminated before measurement so no stray process could acquire the lock after validation closed. No screenshots, trace lines, or runtime behavior are claimed.
- Temporary runtime state `/tmp/dsh45-double-escape-cancel-residual` was never created; no temp cleanup remained.

The fail verdict is therefore exact-source/static. It is independently decisive because the production implementations of every reported defect are byte-identical or mechanically present at the exact candidate; no runtime inference is needed.
