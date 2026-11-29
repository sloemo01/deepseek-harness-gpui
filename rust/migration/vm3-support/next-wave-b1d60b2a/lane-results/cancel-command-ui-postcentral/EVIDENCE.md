# cancel-command-ui-postcentral evidence

Lane branch/worktree: `vm3rem26/cancel-command-ui-postcentral` at `/Users/devin/dsh26-lane-cancel-command-ui-postcentral`; starting commit remained `923a1c3eb989033c26eb65bc87fecdb5573b8b0f` (uncommitted lane diff only). Central `1d8c061f81cdf3ddeff4b4a0a6ac49f5a0c783dc` was verified through the supplied merge evidence before edits; no central/vm4/vm5 files were duplicated or edited.

## Implemented oracle-derived UI/main-shell residuals

- `rust/crates/ui-prelude/src/composer_view.rs:121-157,183-198`: split menu-open ownership from Enter claiming; routed only oracle menu keys (`up/down/escape/tab`), mapped Shift+Tab to `tabBack`, stopped Home/End interception, blocked arbitration during IME composition, and emitted a menu-owned Enter key only when the owner computed a valid claim.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:600-678,805-811`: carried live menu-open state into the composer bridge and removed Home/End from owner fallback routing.
- `rust/apps/dsh-gpui/src/main.rs:801-873,21173-21216`: added `definitionId` to native command descriptors and mechanically ported exact-name-first `resolveCommand` behavior, with English/Chinese builtin aliases resolving by definition identity rather than display name; added focused unit coverage for exact shadowing and localized alias resolution.
- `rust/apps/dsh-gpui/src/main.rs:4150-4178,11276-11428`: slash Enter now resolves exact/alias descriptors, input-capable commands execute through their canonical command line even when typed through a localized alias, bare no-input commands execute detached through the command line path, no-input argument forms fall through as prompts, and attachment refusal/result semantics follow oracle ui-commands.
- `rust/apps/dsh-gpui/src/main.rs:11440-11505`: command/reference menus consume only oracle navigation keys, Escape and Shift+Tab close and remember dismissal, and Enter/Tab pick only routed highlighted rows.
- `rust/apps/dsh-gpui/src/main.rs:17830-17838`: Enter is claimed only for a valid highlighted command/reference row rather than merely because a menu is open.
- `rust/apps/dsh-gpui/src/main.rs:8462-8488`: active-turn double-Escape target construction now includes the available pending-human-interaction gate in addition to running/removed/non-continuable-subagent checks; existing session/turn/generation/region/deadline matching in `stop_sequence.rs` was preserved. Stop click wiring (`InputBarEvent::Stop` -> `stop_composer` -> `cancel_active_session`) was statically verified and left intact.

## Validation

Passed:

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-b1d60b2a/lane-results/cancel-command-ui-postcentral/target-lowdebug cargo check -p dsh-gpui
```

Result: `Finished dev profile [unoptimized] target(s) in 6.31s` after incremental correction. Warnings were pre-existing broad workspace warnings; no errors remained.

Static oracle-parity harness: `static-parity-checks.json`, all 15 checks true. It verifies exact-name-before-alias ordering, canonical claim rewrite, attachment error policy, independent menu-open gate, IME blocking, tabBack, no Home/End arbitration, valid-highlight Enter claim, pending-interaction cancel gate, stop target tuple matching, and Stop-click wiring.

Attempted but not completed:

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=.../target-lowdebug cargo test -p dsh-gpui native_command_resolution_tests --no-fail-fast
```

This was blocked by host disk exhaustion (`No space left on device`, 127 MiB free) while Cargo recompiled test dependency artifacts. The lane target directory was deleted afterward as required, freeing about 2 GiB. The cargo check above had already passed; the added unit tests are present but remain unexecuted because rerunning tests would recreate the prohibited multi-GiB target on a nearly full disk.

## Artifacts

- `cancel-command-ui.patch` — complete uncommitted lane diff.
- `static-parity-checks.json` — passing static parity harness results.
- `git-status.txt` — modified file list.
- Build target directory was deleted; no target artifacts remain.

## Residual risks

- No live GUI runtime was launched in this lane; verification is compile plus focused static parity as permitted by the lane wording.
- Pending-interaction gating uses the inbox user-source interaction projection available in the GPUI shell. If approval/plan-review pending interactions are later exposed separately, they should be ORed into the same gate without changing backend/upload/job/workspace code.
- Native focus-region approximation (`composer` vs non-composer) remains because GPUI capture routing has no browser DOM `closest()` target chain; session/turn/generation/deadline matching remains exact.
