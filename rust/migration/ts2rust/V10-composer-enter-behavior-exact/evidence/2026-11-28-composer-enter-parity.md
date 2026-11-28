# V10 composer Enter behavior parity evidence

Base: `79f9f666bd07bdb561e93df4d15481bf9028ec9e`
Branch: `vm5-visual10/V10-composer-enter-behavior-exact`
Oracle root: `/Users/devin/repos/deepseek-harness`

## Oracle comparison

Mechanical oracle points read from the TypeScript implementation:

- `packages/client/ui-conversation/src/client/input/editor/keymap.ts`: conflicting Alt/AltGraph/Ctrl+Meta/Shift+Ctrl-or-Meta chords are consumed without `preventDefault`; plain Shift+Enter passes to the native newline even during IME composition; composition state, legacy `keyCode === 229`, and the ten millisecond post-`compositionend` window consume Enter without submitting or inserting a newline; overlay/menu arbitration precedes submit; key repeat cannot machine-gun submissions; Ctrl or Meta is the accelerated submit chord.
- `packages/client/ui-conversation/src/client/input/submission-policy.ts`: outside a running steer-capable session every gesture is `queue`; plain Enter uses the `busyEnter` preference only while running and steer-capable; the accelerated chord selects the opposite mode.
- `packages/client/ui-conversation/src/client/input/editor/view-binding.ts`: locked or machine-busy composers cannot submit; an accelerated empty-draft Enter first tries whole-queue steering; pending uploads show the hold notice before delivery-mode resolution.
- `packages/client/ui-conversation/src/client/input/hub.ts`: whole-queue steering walks authoritative `next-turn` rows in FIFO order, awaits every `updateQueue(..., steer)`, stops silently for `session/steer-unavailable` and `session/queue-item-not-found`, and reports other failures with localized `queue.steerFailed` copy.
- `packages/client/ui-conversation/tests/input-bar.client.spec.tsx`: whitespace-only drafts are empty; attachment-only drafts can submit; command-menu arbitration blocks Enter and whole-queue steering; draft content outranks the queue; one-shot/non-continuable subagents cannot steer; Stop stays primary in the oracle's running/blocked states.

## Root causes fixed in this lane

1. The native `Draft` composition state ended exactly at `compositionend`; it did not preserve the oracle's ten millisecond Safari guard, so a composition-closing Enter delivered just after `compositionend` could submit. `rust/crates/client/ui-core/src/composer/draft_state.rs` now records composition completion and exposes `composition_guard`/`composition_guard_at`; `rust/crates/ui-prelude/src/composer_view.rs` uses that guard for Enter.
2. `rust/apps/dsh-gpui/src/main.rs` submitted `draft.trim()`, losing edge whitespace that the oracle preserves in the exact editor snapshot. It now uses trim only for emptiness detection and submits the untrimmed draft.
3. The direct native composer had no empty-draft accelerated whole-queue steering. It now reads the inbox projection transiently at the keypress, filters malformed rows at the wire/projection boundary through `decode_inbox_projection`, and performs FIFO `QueueAction::Steer` calls with oracle convergence/error behavior.
4. The direct native composer's default `can_submit` gate was draft-emptiness rather than the oracle lock/machine-phase gate. GPUI wiring now supplies a live machine-freeze gate while keeping whitespace/empty rejection in the shell/input-machine layer.
5. Most busy/queue/menu/upload/blocked behavior already existed in the platform-neutral `SubmitMachine`, keymap model, and `InputBar` derivation, but the state matrix was under-tested. Regression coverage now pins it explicitly.

## Regression coverage added

- `draft_state.rs`: ten millisecond post-composition guard, including cancelled/empty marked compositions.
- `input_machine.rs`: whitespace-only drafts remain no-op; attachment-only whitespace drafts can submit; frozen sending phase ignores subsequent Enter.
- `keymap.rs`: post-composition timing, legacy keyCode 229, Shift+Enter during composition, menu arbitration precedence, Ctrl/Meta acceleration, cannot-submit gate, and conflicting modifiers.
- `input_bar.rs`: running/non-running and continuable/non-continuable busy-mode matrix, preference versus accelerated inverse, machine-busy/blocked editability, upload hold, command-menu whole-queue gate, whitespace/attachment emptiness, and stop-as-primary derivation.
- `hub.rs`: typed inbox projection keeps only rows with durable string ids and object sources and drops malformed wire rows; whole-queue steering is tested for FIFO order, silent convergence stop codes, and one localized failure notice.
- `main.rs`: exact nonempty draft text is preserved while whitespace-only drafts remain empty.

## Validation

Commands are run with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2` where Cargo is involved.

- `cargo fmt --all --check`: PASS.
- `cargo test -p dsh-client-ui-core composer`: PASS, 24 passed / 0 failed.
- `cargo test -p dsh-client-ui-conversation`: PASS, 141 passed / 0 failed. One intermediate lane-test expectation was corrected before this final run: menu state withholds the empty-draft whole-queue gesture but does not change accelerated nonempty-draft delivery inversion.
- `cargo check -p dsh-client-ui-conversation`: PASS after forcing Cargo to rebuild the lane-local `dsh-client-ui-core` metadata; the shared target had supplied stale pre-edit metadata. The same crate also compiled successfully as a dependency of the final ui-chat check.
- `cargo check -p dsh-client-ui-chat`: PASS.
- `cargo check -p dsh-gpui`: PASS.
- `cargo test -p dsh-client-ui-conversation units::u121b::hub::tests::queue_steering_is_fifo_and_convergence_or_failure_stops_exactly`: PASS, 1 passed / 0 failed, after the final hub extraction. This run compiled the updated conversation crate; the test output showed 141 pre-existing tests filtered out, making the current focused test one of 142 conversation unit tests.
- Shared-target note: another lane and the target guard were active during validation. Two intermediate Cargo runs failed with missing `.rmeta` / stale metadata caused by artifact pruning and cross-lane replacement, not Rust diagnostics; the passing results above are the clean lane results. The ui-chat and GPUI checks passed before the final behavior-preserving hub extraction; the final extraction itself was compiled and regression-tested through the focused conversation command above. Further fresh Cargo validation was paused by an explicit shared-target freeze request.

## Native integration status and remaining gaps

Implemented in native GPUI where reachable: busy Enter preference delivery modes, exact draft payload, empty accelerated FIFO queue steering, machine-freeze submit gate, and IME post-composition Enter protection. The settings row and existing square stop/cancel/double-Escape integrations were not changed.

The direct GPUI composer still does not mount the oracle's slash/typeahead menu, attachment/upload intake surface, or conversation composer-block overlay registry. Those behaviors are implemented and regression-tested in the platform-neutral conversation/input crates (`enter_claimed`, command-menu facts, upload holds, blocked editability), but they cannot be honestly claimed as live end-to-end native UI behavior in this lane. No web files were edited because that composition belongs to another lane.

No screenshot is attached: the changed behavior is keyboard/state-machine behavior requiring an authenticated live session and IME/input-method events; static rendering would not evidence the transitions.
