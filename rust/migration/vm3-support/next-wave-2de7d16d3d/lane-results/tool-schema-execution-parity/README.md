# Tool schema / execution parity lane

Lane branch: `vm3rem/tool-schema-execution-parity`  
Lane worktree: `/Users/devin/dsh-lane-tool-schema-execution-parity`  
Commit: `abefaad6ecbba9919f9e25990bf31b46dc15be31` (`abefaad6 Fix ask-user tool error contract parity`)  
Status: `fix-committed`; not pushed, no PR opened.

## Scope and method

Compared three read-only trees plus the isolated lane worktree:

- Oracle TypeScript: `/Users/devin/repos/deepseek-harness`
- Current central main: `/Users/devin/dsh-main-2de7` at `2de7d16d3d19438955e0dcc1b713f49cf266c4b7`
- vm4 backend branch: `/Users/devin/dsh-vm4-9a2c28a3` at `9a2c28a32f5573dcb0fc010488c2c97266f7355d`
- Lane base: `origin/gpui-rust-rewrite` = `2de7d16d3d19438955e0dcc1b713f49cf266c4b7`

Static verification was followed by a focused runnable regression check in the lane crate. I did not assume the old register was still accurate: `vocabulary-scan.json` is a fresh scan of both current trees.

## PS-002 verification: shadow tool wire vocabulary

Confirmed still present in current main:

- `/Users/devin/dsh-main-2de7/rust/crates/core/src/lib.rs:212-234` defines `dsh_core::tools::ToolSchema` with `input_schema` and a simplified `ToolResult { output, is_error }`.
- Oracle `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/types.ts:517-528` defines canonical model-facing `ToolSchema` as `deferLoading?: true`, `name`, `description`, and `parameters`; there is no `input_schema` field.
- Oracle `/Users/devin/repos/deepseek-harness/packages/core/tools/src/contracts.ts:339-364` defines the execution-local discriminated `ToolExecutionResult` with `value`, `content`, `error`, `meta`, `additionalContexts`, and `concludesTurn`, not the simplified shadow result shape.
- `/Users/devin/dsh-main-2de7/rust/crates/fs/fs/src/units/u113a/tool_facade.rs:3` re-exports the shadow `dsh_core::tools::ToolSchema`; shell and web tools construct `input_schema` through it.
- `/Users/devin/dsh-main-2de7/rust/crates/core/tools/src/units/u022b/contracts.rs:154-163` has the right field names but is a second local `ToolSchema`, and main `dsh-core-tools` has no `dsh-llm-llm` dependency.

vm4 backend state:

- `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/core/src/lib.rs:212` goes straight from `agent` to `session`; the shadow `tools` module is removed.
- `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/core/tools/src/units/u022b/contracts.rs:22-27` reuses `ContentBlock` and `ToolSchema` from `dsh-llm-llm` instead of defining another schema type.
- `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/fs/fs/src/units/u113a/tool_facade.rs:3` re-exports the LLM `ToolSchema`, and lines `74-88` add `canonical_tool_schema(...)`, which requires a JSON object for `parameters`.
- vm4 updates bash, persistent bash, web fetch, and web search to use that helper rather than `input_schema`.

Conclusion: PS-002 is real on main, but the structural remediation is vm4-owned backend work. I did not duplicate it in the lane branch.

Residual vm4 integration note, not fixed here: vm4 currently imports `dsh_llm_llm::units::u085a::ToolSchema` while `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/llm/llm/src/units/u085b/mod.rs:1-5` identifies `u085b` as the canonical LLM data plane and `u085a` as legacy serializer/compatibility vocabulary. The serialized shape is the same in both units (`parameters`, `deferLoading`), but the ownership-plane choice should be reviewed during vm4 merge. This cannot be fixed independently on main because main's core-tools does not yet bind to either LLM unit.

## PS-003 verification: execution consumer duplication and canonical adapters

Confirmed still present in current main:

- todo reproduces `ToolArgsError` / `ToolContextUnavailableError` locally in `/Users/devin/dsh-main-2de7/rust/crates/todo/tool-todo/src/units/u026c/errors.rs` and uses local registry/projection facades in `u026c/facade.rs`.
- present reproduces Harness/tool errors in `/Users/devin/dsh-main-2de7/rust/crates/deliverables/tool-present/src/units/u022b/errors.rs` and keeps neighboring-service facades.
- ask-user keeps local execution/error/registry facades in `/Users/devin/dsh-main-2de7/rust/crates/interaction/tool-ask-user/src/units/u008c/facade.rs`.
- timeout-policy still documents the canonical tool runtime as unavailable in `/Users/devin/dsh-main-2de7/rust/crates/guard/timeout-policy/src/units/u042a/policy.rs`.

vm4 backend state:

- `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/core/tools/src/units/u022a/mod.rs:1-7` is now explicitly the canonical registration adapter over the `u022b` execution pipeline.
- todo re-exports canonical core-tool error types at `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/todo/tool-todo/src/units/u026c/errors.rs:3-10` and uses canonical registration/types in `u026c/facade.rs:1-10`.
- present re-exports canonical core-tool errors at `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/deliverables/tool-present/src/units/u022b/errors.rs:3-11` and adds a canonical adapter at `u022b/facades.rs:93-101`.
- ask-user adds `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/interaction/tool-ask-user/src/units/u008c/canonical.rs:1-31`, converting legacy behavior onto canonical `define_tool` and canonical error types.
- timeout-policy adds `/Users/devin/dsh-vm4-9a2c28a3/rust/crates/guard/timeout-policy/src/units/u042a/canonical.rs:1-34`, binding timeout enforcement to the canonical execute waterfall.

Conclusion: PS-003 is real on main; most structural remediation is vm4-owned. One small consumer-contract defect remains independent of that backend refactor and is fixed here.

## Confirmed isolated defect fixed in this lane

The ask-user legacy facade's error `Display` strings did not match the canonical core-tool contract:

- Main had `invalid tool arguments: ...` at `/Users/devin/dsh-main-2de7/rust/crates/interaction/tool-ask-user/src/units/u008c/facade.rs:120`.
- Main had `tool context unavailable: ...` at `/Users/devin/dsh-main-2de7/rust/crates/interaction/tool-ask-user/src/units/u008c/facade.rs:133`.
- Oracle `ToolArgsError` uses exactly `invalid arguments: ${violations.join('; ')}` (`packages/core/tools/src/schema.ts:461-470`).
- Oracle `ToolContextUnavailableError` uses the caller-supplied message verbatim (`packages/core/tools/src/contracts.ts:316-324`).
- The same wrong prefixes remain in vm4's unmodified legacy facade, so this lane fix is additive and does not duplicate vm4's canonical adapter work.

Fix committed in the lane branch:

- `/Users/devin/dsh-lane-tool-schema-execution-parity/rust/crates/interaction/tool-ask-user/src/units/u008c/facade.rs:118-134`
  - `ToolArgsError` now displays `invalid arguments: first; second`-style messages.
  - `ToolContextUnavailableError` now displays its message verbatim.
- `/Users/devin/dsh-lane-tool-schema-execution-parity/rust/crates/interaction/tool-ask-user/src/units/u008c/tests.rs:449-460`
  - adds `facade_error_messages_match_core_tool_contract` regression coverage.

## Runnable reproduction and validation

Reproduction before the production fix:

```text
cd /Users/devin/dsh-lane-tool-schema-execution-parity/rust
cargo test -p dsh-interaction-tool-ask-user facade_error_messages_match_core_tool_contract
```

Failed as expected:

```text
left:  "invalid tool arguments: first; second"
right: "invalid arguments: first; second"
```

Validation after the fix:

```text
cd /Users/devin/dsh-lane-tool-schema-execution-parity/rust
cargo fmt --package dsh-interaction-tool-ask-user
cargo fmt --check -p dsh-interaction-tool-ask-user
cargo test -p dsh-interaction-tool-ask-user
```

Results:

- `cargo fmt --check`: passed with no output.
- `cargo test -p dsh-interaction-tool-ask-user`: 24 passed, 0 failed; doc-tests 0 passed/0 failed.
- Final test output is in `cargo-test-final.log`.
- The pre-existing warning `field question_ids is never read` in test support remains unchanged.

Note: `cargo test ... -- --exact` initially selected zero tests because the filter omitted the full Rust test path; the non-`--exact` focused filter reproduced the failure. This was a test invocation nuance, not a product issue.

## Files changed

Only these production/test files were changed and committed in the isolated lane worktree:

- `rust/crates/interaction/tool-ask-user/src/units/u008c/facade.rs`
- `rust/crates/interaction/tool-ask-user/src/units/u008c/tests.rs`

No files were edited in `/Users/devin/dsh-main-2de7`, `/Users/devin/dsh-vm4-9a2c28a3`, or `/Users/devin/repos/deepseek-harness`.

## Operational note

The shared VM disk reached 100% while copying validation evidence. I removed only generated Cargo build output under the lane worktree (`cargo clean` in `/Users/devin/dsh-lane-tool-schema-execution-parity/rust`); no source files were deleted. This restored enough space for artifacts. Because cleanup happened after validation, the exact test output is preserved in `cargo-test-final.log` and the committed source diff remains available in git.

## Post-merge baseline validation

Rebased `vm3rem/tool-schema-execution-parity` onto central baseline `3e49246a50`. Focused validation `cargo test -p dsh-interaction-tool-ask-user` passed 24/24 tests plus doc-tests. Post-rebase fix commit: `f0fe16d90ebd9fab0c82029e877ca09275466a76`.

## Post-rebase validation `2e24373669`

Post-rebase onto 2e24373669: `cargo test -p dsh-interaction-tool-ask-user --lib` passed 24/24 tests; rebase clean and no overlap with vm4 wave-3 changed files.
