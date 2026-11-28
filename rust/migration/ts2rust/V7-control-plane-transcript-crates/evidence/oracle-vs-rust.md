# V7 control-plane transcript crates: oracle-vs-Rust evidence

Base: `6934a9d0afe8eb6e07c87ba70f8709463ca88ac4`
Oracle root: `/Users/devin/repos/deepseek-harness/packages`
Scope rule observed: only `rust/crates/client/{ui-chat,ui-tool,ui-approval,ui-user-questions,ui-plan,ui-message-feedback}/**` plus this evidence directory were edited. No app-shell, browser-shell, conversation, ui-prelude, sidebar, or settings files were edited.

## Reproduced pre-fix mismatches

### 1. Message-feedback seeding was not one shared browser promise

Oracle contract:

- `packages/client/ui-message-feedback/src/client/controller.ts:134-141`: `refresh()` returns `this.loadPromise` while one list read is in flight.
- `controller.ts:146-149`: `resync()` is queued through `mutate(..., { seed: false })` so reconnect reads cannot overtake queued mutations.
- `controller.ts:263-284`: every mutation serializes through `operationTail`; the queued closure checks disposal before seeding, awaits `ensure()`, then checks disposal again before reaching the wire.

Pre-fix Rust mismatch in `rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs`:

- `refresh()` used a mutex around each whole list call rather than sharing the in-flight read result. Concurrent cold callers therefore created successive list generations.
- `rate()` and `retract()` called `ensure()` before taking `operation_tail`, so a second caller could seed outside the mutation serialization domain. A stale duplicate list response could overwrite the first committed mutation before the second mutation read its compare-and-set version.
- The first disposal check happened before joining the mutation queue rather than inside the queued operation.

Executable pre-fix reproduction command:

```sh
CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 \
  cargo test -p dsh-client-ui-message-feedback \
  units::u125c::controller::tests::concurrent_cold_mutations_share_one_seed_and_serialize_versions \
  -- --exact --nocapture
```

Observed pre-fix failure:

```text
thread 'units::u125c::controller::tests::concurrent_cold_mutations_share_one_seed_and_serialize_versions' panicked at
crates/client/ui-message-feedback/src/units/u125c/controller.rs:496:9:
assertion `left == right` failed: the second mutation must compare against the version committed by the first
  left: [None, None]
 right: [None, Some("v1")]
```

That ordering is the oracle violation, not merely a test artifact: both mutations compare against absence because the unsynchronized second seed generation can overwrite the first committed item before the second mutation reaches the wire.

### 2. Approval cancellation was not expressible

Oracle contract:

- `packages/client/ui-approval/src/client/contract/slots.ts:117-133`: `ApprovalPresentationRequest.signal` is an `AbortSignal`; construction registers a once listener, an already-aborted signal settles immediately, and `finish` removes the listener before settlement.
- `slots.ts:135-177`: answer, delegation sentinel, abort, answerability, and already-settled failure are distinct exactly-once transitions.

Pre-fix Rust mismatch: `ApprovalPresentationRequest` in `rust/crates/client/ui-approval/src/units/u124a/pending.rs` had no `signal` member and no abort-listener type. The oracle cancellation scenario therefore could not even be represented in the reusable Rust contract; this was a compile-time surface absence rather than a behavior-only divergence.

### 3. Approval keyboard handling lost oracle consumption ordering

Oracle contract in `packages/client/ui-approval/src/client/ApprovalCard.tsx:40-51`:

1. ignore default-prevented/outside-focus/editable-origin events;
2. accept only `Enter`/`Escape`;
3. ignore Enter from activation targets;
4. ignore chorded keys;
5. call `preventDefault()` and `stopPropagation()`;
6. only then suppress repeat/composition/keyCode-229 answers.

Pre-fix Rust mismatch in `rust/crates/client/ui-approval/src/units/u124a/card.rs`:

- the pure decision helper returned `None` for repeat/composition as one undifferentiated negative result, so the GPUI adapter did not consume those keys;
- the key literals were lower-case GPUI names rather than browser-exact `Enter`/`Escape` in the toolkit-neutral contract;
- editable/activation/composition facts were not modeled as an explicit lowerable event contract.

## Implemented exact-clone behavior

### Message feedback

`rust/crates/client/ui-message-feedback/src/units/u125c/controller.rs` now implements:

- `SharedLoad` generation state at lines 82-88 and `load_future()` at lines 169-229: concurrent callers share one `Shared<BoxFuture>` read generation, matching the browser `loadPromise`; an independent task drives the shared future so dropping one Rust caller cannot strand other observers.
- `finish_load_generation()` at lines 231-243: only the owning generation clears the active slot, so a later reconnect starts a fresh generation.
- `resync()` at lines 247-250: the read is queued behind prior mutations.
- `rate()` at lines 254-294 and `retract()` at lines 298-340: both take the operation mutex first, check disposal inside the queued operation, seed through `ensure()`, recheck disposal after the seed await, then observe and compare-and-set the latest committed version.
- `publish_with()` at lines 371-390 now always commits the authoritative view even after disposal, while disposal still clears listeners; this matches the oracle distinction that an already-admitted in-flight wire mutation can settle its view, whereas fresh post-disposal work is refused. The disposal test asserts that the first committed item remains visible in the snapshot.
- `surface.rs` line 26 widens only the required `'static` generic bound needed by the independently driven shared future.

Focused tests now cover:

- `controller.rs:504` `concurrent_refresh_calls_share_one_wire_generation`
- `controller.rs:527` `concurrent_cold_mutations_share_one_seed_and_serialize_versions`
- `controller.rs:589` `disposal_while_a_mutation_is_queued_refuses_that_mutation_before_the_wire`

### Approval cancellation

`rust/crates/client/ui-approval/src/units/u124a/pending.rs` now implements:

- `ApprovalAbortSignal` at lines 19-80: single-shot abortion, immediate listener firing after prior abortion, listener removal, and reason propagation.
- RAII `ApprovalAbortRegistration` at lines 82-92.
- `ApprovalPresentationRequest.signal` at lines 110-118.
- `PendingApproval::new` at lines 165-199 wires the signal during construction, including already-aborted immediate settlement.
- `finish()` at lines 230-240 drops the registration before exactly-once settlement.
- `mod.rs` exports the new contract types for reusable adapters.

Focused tests cover already-aborted construction, late exactly-once abortion, listener unregistration before answer settlement, delegation, and duplicate settlement.

### Approval keyboard model

`rust/crates/client/ui-approval/src/units/u124a/card.rs` now implements:

- `ApprovalKeyboardEvent` at lines 29-72 as an explicit toolkit-neutral lowering of browser facts: default prevention, focus containment, editable/activation ancestry, modifiers, repeat, composition state, native composition, and keyCode 229.
- `ApprovalKeyboardEffect` at lines 78-85 and `approval_keyboard_effect()` at lines 88-118. `Consume` is distinct from `Ignore` and `Answer`, preserving the oracle's prevent/stop-before-IME ordering.
- `browser_key()` at lines 129-135 normalizes GPUI lower-case key names to browser key literals at the adapter boundary.
- the GPUI handler at lines 510-534 prevents default and stops propagation for both `Consume` and `Answer`, but only dispatches an answer for `Answer`.

Focused tests cover allow/reject mapping, every rejection fact, Escape on activation targets, and consumed repeat/IME keys that do not answer.

## Existing broader owned-surface evidence inspected

The following owned implementations already existed in the base and were retained; this lane did not rewrite them without a reproduced mismatch:

- reasoning expansion/completed-paragraph projection: `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:108`
- typed turn errors: `rust/crates/client/ui-chat/src/units/u116c/turn_error.rs:14-32`
- retry row state/matching: `rust/crates/client/ui-chat/src/units/u116c/retry.rs:15-66`
- max-token continuation rows: `rust/crates/client/ui-chat/src/units/u116c/turn_max_tokens.rs:12-61`
- exact token/cache-hit presentation: `rust/crates/client/ui-chat/src/units/u116c/token_format.rs:40-123`
- user-question waterfall/countdown/answer contract: `rust/crates/client/ui-user-questions/src/units/u123c/contract.rs` (enumerations beginning at lines 59, 115, 166, 223, 457, 474, 507, 527) plus `reply.rs`
- plan review identity/store/chip behavior: `rust/crates/client/ui-plan/src/units/u146b/behavior.rs:15-57` and `view.rs`
- reusable tool cards/details/assembly/input-output models: `rust/crates/client/ui-tool/src/units/u127a/` (`ask.rs`, `assembly.rs`, `cards.rs`, `details.rs`, `render.rs`, `row.rs`, `types.rs`; about 8,107 lines)
- feedback dialog/action state: `rust/crates/client/ui-message-feedback/src/units/u125c/dialog.rs:11-112`

## Validation evidence

Commands run in this worktree with the required shared target settings:

```sh
CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 \
  cargo fmt -p dsh-client-ui-message-feedback -p dsh-client-ui-approval

CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 \
  cargo test -p dsh-client-ui-message-feedback -p dsh-client-ui-approval --lib
```

Final focused test result:

```text
dsh-client-ui-approval: 8 passed; 0 failed
dsh-client-ui-message-feedback: 3 passed; 0 failed
```

All six owned crates were also checked:

```sh
CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 \
  cargo check \
  -p dsh-client-ui-chat \
  -p dsh-client-ui-tool \
  -p dsh-client-ui-approval \
  -p dsh-client-ui-user-questions \
  -p dsh-client-ui-plan \
  -p dsh-client-ui-message-feedback
```

Result: finished successfully in dev profile. Existing warnings remain in pre-owned dependency/worktree code, including `ui-conversation`, `ui-primitives`, `ui-chat`, and `ui-user-questions`; no new warnings were emitted for the edited approval or feedback crates in the final test run.

## Remaining exactness gaps and deliberate non-edits

1. **GPUI approval key facts are not fully lowered.** The pure browser-exact model now exists, but the GPUI adapter currently receives only key/modifiers/repeat. It still defaults editable-target, activation-target, compositionstart/end, native-composing, and keyCode facts because the current GPUI key event path does not expose all of those facts in one place. A near-term host adapter must populate them rather than weakening the model.
2. **Approval warning chrome is not fully exact.** The Rust card still uses the GPUI tooltip path (`card.rs` `warning_tag`) rather than the oracle's hover/focus portal/menu-surface interaction and exact aria wiring.
3. **Approval abort signal is UI-thread-local.** It uses `Rc`/`RefCell`, matching the single-threaded presentation object, so cross-thread transport adapters must marshal cancellation onto the UI ownership plane before constructing `ApprovalPresentationRequest`.
4. **Tool-card breadth is inherited, not newly proven.** `u127a` is broad and compile-checked, but this lane did not complete a fresh oracle-by-oracle audit of every specialized card/tree/detail/input/output/diff/copy/action visual state.
5. **Question composer/card and plan-mode visual mounting remain crate seams.** The contracts and reusable views are owned here; shell mounting is deliberately out of scope and was not edited.
6. **Reasoning/retry/max-token/status/elapsed/token rows are compile-checked and inspected but not visually screenshotted in this lane.** No central browser running/stop/usage implementation was duplicated.
7. **Shared cargo target contention** caused intermittent “Blocking waiting for file lock on build directory” delays because the mandated target directory is shared with concurrent lanes. The final validation commands completed without code errors.
