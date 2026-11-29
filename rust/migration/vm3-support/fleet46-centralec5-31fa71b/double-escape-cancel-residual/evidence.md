# fleet46 double-Escape cancellation residual validation

Lane: `double-escape-cancel-residual`  
Exact candidate: `31fa71b4669701467269b310d760e99e69779a77`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness`)  
Artifact timestamps are UTC.

## Verdict

**Fail.** All six fleet45 double-Escape/cancellation defects remain residual at the exact fleet46 candidate. This is not a blind copy: the candidate was read through `git show 31fa71b4669701467269b310d760e99e69779a77:<path>` and mechanically compared with both the oracle and fleet45. Although `rust/apps/dsh-gpui/src/main.rs` changed overall, the four semantic blocks that own this lane (`StopSequence` construction, `shortcut_key_down`, `escape_key_down`, and root pointer capture) are byte-identical to fleet45 (`semantic-block-comparison.json`). The supporting `stop_sequence.rs`, shortcut registry, fixed-command list, input bar, hub predicate, and session cancellation files are also byte-identical (`relevant-file-comparison.json`).

## Fresh binary verification

`/Users/devin/dsh-fleet46-runtime/build-manifest.json` names candidate `31fa71b4669701467269b310d760e99e69779a77` and built-at `2026-11-29T06:28:47.371348+00:00`. Both hashes and sizes verified exactly at `2026-11-29T06:36:17.330486Z`:

- `dsh`: sha256 `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16`, size 60176688
- `dsh-gpui`: sha256 `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b`, size 58968816

Machine record: `binary-verification.json`.

## Static oracle comparison: passing timing/generation semantics

These parts mechanically match the oracle and are not defects:

1. Interval validation/default: `main.rs:1831-1835` accepts `1..=2_147_483_646` and defaults to 500 ms.
2. First/second press identity includes session, turn, generation, and region: `stop_sequence.rs:96-101`.
3. The deadline comparison is inclusive: `stop_sequence.rs:101` (`now <= first.deadline`), matching oracle `stop-sequence.ts:41`.
4. Expiry invalidates stale timer generations and uses interval + 1 ms: `stop_sequence.rs:61-80,121-125`, matching oracle `stop-sequence.ts:49-50`.
5. The interval is reread on each press: `stop_sequence.rs:84`; host synchronization exists at `main.rs:7566`.
6. The lower session controller records `prompt_error` with `PromptOperation::Stop` when cancellation fails: `session.rs:625-630`.

These passes do not overcome the user-visible semantic defects below.

## Defect R1 — residual: invalidation/reset sources are missing

Exact candidate evidence:

- Production constructs the sequence with an empty release closure: `main.rs:6132-6135` (`Arc::new(|| {})`).
- `shortcut_key_down` routes non-Escape keys to normal shortcut dispatch without resetting the armed sequence: `main.rs:9312-9373`; oracle `stop-shortcut.ts:34` resets whenever `gesture.code !== 'Escape'`.
- Root pointer capture updates modality/popovers but never calls `stop_sequence.reset()`: `main.rs:20750-20756`.
- The only production reset call sites are inside Escape filtering/target-unavailable paths: `main.rs:9541,9549,9571,9624`.
- No focusin/blur/composition/modal-observer reset equivalent exists. Oracle installs these reset sources at `packages/client/shortcuts/src/client/dom.ts:95-101` and also resets capture/pending input at `dom.ts:37-62`.
- No turn/binding/pending-interaction watchers are installed after a first press; unlike oracle `stop-shortcut.ts:58-62`, nothing resets when a pending interaction appears and then disappears inside the interval.

Reproduction: during a live stream with composer focus, press Escape once, click inside the composer within 500 ms, then press Escape again within the original interval. Oracle `pointerdown` reset makes the second key only a new first press; GPUI has no pointer reset, so identical tuple state causes cancellation. Equivalently, type any ordinary non-Escape key between the two presses: oracle fixed input resets on that key, while GPUI leaves the first press armed. A lifecycle variant is: first Escape, a pending interaction appears and is resolved within 500 ms, then second Escape; oracle watchers invalidate the first press, GPUI still matches the stale tuple.

Fleet45 overlap: **residual**; the relevant blocks are byte-identical.

## Defect R2 — residual: non-Conversation shell focus can cancel; region identity is overbroad

Exact candidate evidence:

- Escape target resolution uses the active runtime session without any Conversation occurrence/region containment equivalent: `main.rs:9583-9609`.
- Only Terminal region is rejected: `main.rs:9546-9550`.
- Region identity collapses to integer `1` for composer and `2` for every other focus: `main.rs:9641-9648`.

Oracle evidence: `stop-shortcut.ts:37-44` requires actual target containment in a conversation occurrence and region, rejects approval/iframe/xterm/inert targets, and uses Element object identity at `stop-shortcut.ts:56`.

Reproduction: during a live stream, focus a sidebar/session-list or other shell control outside the Conversation and press Escape twice quickly. Oracle rejects because the target is outside Conversation; GPUI uses the active runtime session and matching scalar region `2`, so it cancels. Moving focus between two distinct non-composer shell controls also falsely preserves region identity.

Fleet45 overlap: **residual**.

## Defect R3 — residual: root capture routing preempts local menu/defaultPrevented arbitration

Exact candidate evidence:

- The shell installs `capture_key_down(Self::shortcut_key_down)`: `main.rs:20748`.
- Escape is routed immediately during capture: `main.rs:9326-9332`.
- Escape paths stop propagation, including valid target handling: `main.rs:9543,9573,9626,9659`.
- Composer menu Escape handling exists only in a normal child key handler: `input_bar.rs:843-851`.
- The shell-surface guard covers terminal shell menu/settings/sidebar/drawer, not composer command/reference menus: `main.rs:9507-9514`.
- There is no `defaultPrevented` equivalent in the GPUI fixed-input path.

Oracle evidence: fixed input runs after local handlers in the bubble-phase listener (`dom.ts:64-100`) and rejects/resets when `gesture.defaultPrevented` is true (`stop-shortcut.ts:34-36`). The composer editor consumes Escape when menu arbitration owns it and calls `event.preventDefault()`: `keymap.ts:299-307`.

Reproduction: during a live stream, open the composer slash/reference menu and press Escape twice quickly. Oracle local/menu handling consumes the first Escape, so no cancellation; GPUI capture sees both keys before the menu child handler and can arm/cancel while leaving menu arbitration bypassed.

Fleet45 overlap: **residual**.

## Defect R6 — residual: approval/question pending-interaction eligibility uses the wrong source

Exact candidate evidence:

- Target eligibility decodes the `inbox` projection and treats only `next_step` rows whose source kind is `user` as pending interaction: `main.rs:9587-9593`.
- `HubQueuedMessage::is_user_source` is a queue-row source test, not an approval/question pending-interaction service: `hub.rs:143-151`.

Oracle evidence: `stop-shortcut.ts:48-50` rejects the current turn when `uiSession.pendingInteractions.getSnapshot().get(sessionId) !== undefined`; `ui-session/src/client/index.ts:284-294` publishes that cross-domain pending-interaction map and `index.ts:398-417` registers domains. Oracle regression coverage explicitly requires an approval appearing/disappearing between presses to invalidate the first press (`stop-shortcut.client.spec.ts:124-139`).

Reproduction: during a live stream, press Escape once, cause an approval or user question to appear and then be answered within the sequence interval, then press Escape again with the same session/turn still running. Oracle invalidates the first press and the second only re-arms; GPUI never models that pending interaction in this target check, so the stale tuple can cancel. Independently, pressing Escape twice while such an approval/question is pending can cancel in GPUI even though oracle target resolution returns no turn.

Fleet45 overlap: **residual** (fleet45 originally isolated it as a new lane finding; at fleet46 it is now a carried-over residual defect).

## Defect R4 — residual: fixed `response.stop` registration and Esc Esc shortcut reference absent

Exact candidate evidence:

- `fixed_stop_shortcut()` exists with `id: "response.stop"` and keys `Esc`, `Esc`, but grep finds only its definition and no production caller: `apply.rs:394-405`, `fixed-stop-usage-grep.txt`.
- Production `create_registry` registers only `ui::fixed_commands(locale)`: `shortcuts.rs:249-266`.
- `fixed_commands` contains only `fixed.move`, `fixed.select`, `fixed.dismiss`: `fixed.rs:27-51`.

Oracle evidence: `apply.ts:289-296` registers `response.stop` with `keys: ['Esc','Esc']` and publishes those keys to the stop control.

Reproduction: open shortcut reference/conflict metadata or inspect stop-control shortcut metadata while streaming. Oracle exposes `response.stop`/`Esc Esc`; GPUI does not register it.

Fleet45 overlap: **residual**.

## Defect R5 — residual: cancellation failure is not surfaced in the oracle composer toast slot

Exact candidate evidence:

- Lower-level session cancellation records `prompt_error` with `PromptOperation::Stop`: `session.rs:625-630`.
- The shell hardcodes `InputBarFacts.toast` to `None`: `main.rs:19123`.
- `prompt_error` is not referenced anywhere in `main.rs` (mechanical check in `static-checks.json`), and cancellation failure is instead written to `runtime.error`: `main.rs:13723-13726`.

Oracle evidence: `skeleton/InputBar.tsx:131-140` watches `promptError` and shows either localized writer-held copy or `${error.message} (${error.code})` in the composer toast.

Reproduction: force session cancellation/subagent interruption failure while streaming, then use Stop or double-Escape. Oracle surfaces the failure in the composer toast; GPUI leaves composer toast absent and routes text to runtime/transcript error presentation.

Fleet45 overlap: **residual**.

## Runtime evidence

Runtime driver status is recorded in `runtime-actions.jsonl`, `runtime-status.json` (when written), `stop-trace-summary.json`, `session-analysis.json`, and screenshots if the serialized lock is acquired. The driver performs fair `mkdir /tmp/dsh46-runtime-lock` acquisition, never steals another lane's lock, launches only the verified fleet46 binary in an isolated home/project tree, drives live-streaming double-Escape timing and pointer-reset probes, kills the process tree, and releases the lock.

Runtime section updated after driver completion; see `result.json` for final status.
