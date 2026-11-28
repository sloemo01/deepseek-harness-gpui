# V7 composer/input crate evidence — command-chip seats, Enter effects, promptError

Date: 2026-03-05  
Lane branch: `vm5-visual7/V7-composer-input-crates`  
Oracle root: `/Users/devin/repos/deepseek-harness/packages`  
Rust worktree: `/Users/devin/repos/dsh-vm5-visual7-worktrees/V7-composer-input-crates`

## Oracle facts used as the contract

1. Command chips are legal only in the leading inline seat. In
   `packages/client/ui-conversation/src/client/input/editor/command-chip-node.tsx:134-155`,
   `$releaseChip` replaces a displaced chip with `$createTextNode(chip.getTextContent())`;
   `registerCommandChipSeat` applies that transform when the chip has a previous
   sibling or when its paragraph has a previous sibling. `CommandChipNode.getTextContent()`
   is the trimmed claim token (`token.trimEnd()`).
2. Enter submission is not primary-button enablement. In
   `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:143-164`,
   `canSubmit` is only `!locked && !machineBusy`; an empty-draft accelerated Enter
   first calls `keyboard.steerQueue()` when `canSteerQueue`; pending uploads then
   show `uploadsHeldText`; only otherwise does `keyboard.submit(resolveSubmitMode(...), 'enter')` run.
3. The InputBar drop gate in
   `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:277` includes
   `addFiles !== undefined` in addition to upload permission, subagent continuability,
   lock, and machine-busy state.
4. Retry continuation in `InputBar.tsx:377-380` includes `retry !== undefined` in
   addition to retryable failure, empty plain input, history availability, queue
   emptiness, and submission state.
5. Prompt failures in `InputBar.tsx:124-141` are re-announced as transient toasts:
   `session/writer-held` uses locale key `error.sessionInUse`; session/subagent
   attachment-invalid failures use `attachmentErrorText(error.details.reason)`;
   all other failures render exactly `${error.message} (${error.code})`.

## Pre-fix Rust mismatch

Before this change:

- `rust/crates/client/ui-conversation/src/units/u121b/runtime.rs` projected a
  command claim only when the command node happened to be node index zero, but it
  did not transform a displaced node into literal token text. A user could type
  before `/goal` and retain the serialized command claim rather than obtaining
  ordinary text.
- `rust/crates/client/ui-conversation/src/units/u125b/editor_model.rs` had the
  same defect in the flat native editor facade.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs` suppressed
  Enter submission when `primary_disabled` was true. That conflated button state
  with the editor keymap contract and skipped the oracle's steer-queue/upload-held
  effects. It also had no live owner arbitration input for menu/typeahead Enter
  claims even though `ComposerInput` already exposed `set_enter_arbitration`.
- `InputBarFacts` represented retryable failure and upload permission but not the
  owner capabilities `retry !== undefined` and `addFiles !== undefined`, so the
  neutral primary/drop gates were too permissive.
- There was no reusable promptError surface mapping in the composer crate.

## Implemented Rust behavior

### Command-chip seat enforcement and selection

`rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:504` implements
`normalize_command_chip_seat` from the central structured-node replacement path.
The normalization:

- preserves only a command node at inline node index zero;
- converts every later command node to its trimmed literal token;
- merges the released token with adjacent plain text through the existing text-node path;
- reports each release in pre-transform detect coordinates;
- remaps the caret across released atoms so a terminal insertion of `/goal ` ends at
  detect offset 10 in `say /goal `, while text inserted before a chip remains at the
  pre-chip boundary.

Focused tests at `runtime.rs:921` and `runtime.rs:935` cover both displacement after
typing before the chip and immediate release of an inline insertion, including the
terminal caret.

`rust/crates/client/ui-conversation/src/units/u125b/editor_model.rs:477` implements
the same seat release for the flat facade and performs the same UTF-16 selection
remapping. Focused tests at `editor_model.rs:859` and `editor_model.rs:884`
cover plain projection, claim release, and terminal caret movement.

### InputBar derivation and Enter arbitration

`InputBarFacts` in `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:51`
now carries:

- `retry_available` for the oracle `retry !== undefined` capability;
- `file_intake_available` for the oracle `addFiles !== undefined` capability;
- `enter_claimed` as the owner-computed trigger/menu arbitration result;
- `uploads_held_text` as exact localized upload-hold copy.

`derive_input_bar` now includes `retry_available` in `primary_retries`
(`input_bar.rs:180`) and `file_intake_available` in `can_accept_drop`
(`input_bar.rs:243`).

`enter_submission_effect` (`input_bar.rs:433`) is a pure reusable model of the
oracle keymap effect ordering: editable gate, accelerated empty-draft queue steering,
pending-upload explanation, then queue/steer/accelerated resolution. The GPUI
`InputBar` constructor now wires `ComposerInput::set_can_submit` to live editable
state and `set_enter_arbitration` to `enter_claimed`; the submit subscription emits
`SteerQueue`, `UploadsHeld(text)`, or `Submit` without consulting
`primary_disabled` (`input_bar.rs:524-558`). The central browser/session backend
still owns actual cancellation, steering, upload state, and submission; these are
neutral events only.

Focused tests cover upload ordering, queue steering, retry capability, and drop
capability at `input_bar.rs:1061-1100`.

### promptError surface

`rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs` adds the
neutral `PromptErrorSurface`/`PromptOperation` model and `prompt_error_text`.
It exactly preserves the oracle's three-way mapping:

1. writer-held -> locale-owned `error.sessionInUse` recovery copy;
2. session/subagent attachment-invalid -> existing localized
   `attachment_error_text` reason mapping;
3. all other failures -> `message (code)`.

The module is exported through `u119c/mod.rs`. It is deliberately a surface mapper,
not a second owner of session failure state.

## Validation run

Commands run in this worktree:

```sh
rustfmt --edition 2024 --check \
  rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs \
  rust/crates/client/ui-conversation/src/units/u119c/mod.rs \
  rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs \
  rust/crates/client/ui-conversation/src/units/u121b/runtime.rs \
  rust/crates/client/ui-conversation/src/units/u125b/editor_model.rs

CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 \
  cargo check -p dsh-client-ui-conversation --lib

CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 \
  cargo test -p dsh-client-ui-conversation --lib
```

Results after the final edit:

- rustfmt: pass (files were first formatted with `rustfmt --edition 2024`).
- `cargo check -p dsh-client-ui-conversation --lib`: pass. Existing unrelated
  warnings remain in shared/ui-primitives and pre-existing conversation modules.
- `cargo test -p dsh-client-ui-conversation --lib`: pass, 135 passed / 0 failed.
  The new coverage includes:
  - `u121b::runtime::tests::displaced_command_chip_releases_to_literal_token`
  - `u121b::runtime::tests::inline_command_chip_immediately_releases_to_literal_token`
  - `u125b::editor_model::tests::displaced_command_releases_to_plain_token_text`
  - `u125b::editor_model::tests::inline_command_release_moves_terminal_caret_across_expanded_token`
  - `u119c::input_bar::tests::enter_effect_orders_steering_uploads_and_submission_like_oracle`
  - `u119c::input_bar::tests::retry_and_drop_require_their_owner_capabilities`
  - three `u119c::prompt_error` mapping tests

An earlier shared-target attempt was blocked briefly by another lane's target lock.
A later test compile exposed only the new tests' incorrect `CommandClaim` fixture
shape; the fixtures were corrected to use `CommandClaim::new` with a no-op submit
closure. No cargo clean or private target was used.

## Remaining gaps / non-claims

- This lane did not mount slash/typeahead UI inside `InputBar`; `enter_claimed` is
  the reusable owner-facing arbitration input, not a completed typeahead assembly.
  `ui-input-trigger` already owns the neutral detector/menu reducer and remains the
  place to close that integration gap.
- `prompt_error_text` is the reusable exact copy mapper. App/session wiring that
  observes `Session.promptError`, re-announces once on remount, and displays the
  toast remains outside this crate-focused lane.
- Upload pending/held semantics are modeled at the neutral InputBar event level;
  the attachment lane's indeterminate browser CSS animation is not yet reproduced
  as a GPUI animation.
- Native `ui-input-trigger` offsets remain documented as native byte-oriented
  adaptation in places, while composer document coordinates are UTF-16. Any
  cross-crate conversion seam must preserve the oracle's UTF-16 observable contract.
- No central backend cancellation, queue mutation, upload transaction, or session
  failure ownership was duplicated in these crates.
