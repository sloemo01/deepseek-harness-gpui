# Stats projection wiring lane

Branch `vm3rem2/stats-projection-wiring`, worktree `/Users/devin/dsh2-lane-stats-projection-wiring`, commit `99ae1184728fd78692029e2625771856c7535d5e`, baseline `7e08ea26f5`.

## Confirmed defects

- SP-001/SP-002 production wiring remained absent at baseline: the native StatsPills and ContextMeter implementations existed, but `rust/apps/dsh-gpui/src/main.rs` had no production projection state, composer-dock render, or live projection consumption.
- SP-003/PS-004 remained present at the production seam: `SessionProjectionRuntime::register_ready_units` excluded the token-meter units and `session/control` was not opened by the GPUI transport, so even host-published projections could not reach the composer. The crate dependency direction makes direct registration from `session-projection` impossible, so the correct seam is an explicit token-meter composition adapter.
- SP-004 unit semantics are substantially implemented in the current baseline (`token_usage`, `pressure`, `breakdown` folds and replay tests exist); no semantic fold rewrite was made.

## Fixes

- `rust/apps/dsh-gpui/src/remote.rs`: added reconnecting `NativeSessionControl` for `session/control`, validates baseline ordering, resets/reconnects through `ClientSessions::handle_connected`, and applies every baseline/projection frame through `handle_control_frame`.
- `rust/apps/dsh-gpui/src/main.rs`: stores projection values in `ChatRuntime`, polls the retained Session projection store, starts/owns the control stream, wires StatsPills into the composer dock using `sessionStats`/`tokenUsage` and the `ui-chat.performanceUsage` setting, and wires ContextMeter using `contextPressure`/`contextBreakdown`, including close-on-unavailable and reset on session switch.
- `rust/crates/llm/token-meter/src/lib.rs`: added `register_token_meter_projections`, a composition adapter that registers the three canonical token-meter units on a `SessionProjectionRuntime` without creating the forbidden crate dependency cycle.

Important line anchors after the commit: GPUI state/polling at main.rs:182,256,322,339; composer projection consumption at main.rs:5521-5533; context projection update at main.rs:5844-5853; control startup at main.rs:6200; transport at remote.rs:544-657; registration adapter at token-meter/src/lib.rs:23.

## Validation

- `git diff --check` passed before commit.
- `rustfmt --edition 2024` successfully parsed and formatted all three touched Rust files.
- Focused `cargo check -p dsh-gpui` and `cargo check -p dsh-llm-token-meter` were attempted with `CARGO_TARGET_DIR=/tmp/dsh2-stats-projection-wiring-target`; both were environment-blocked by shared-VM disk exhaustion (`No space left on device`, os error 28) before reaching a crate typecheck result. The target directory was removed after each attempt and is absent at completion.
- No broad full-repo build was run.

## Residual risks / blockers

- Type-level validation is incomplete because the shared VM had only about 100-700 MiB free and cargo dependency checking exhausted it. The changes are committed locally but should receive focused cargo check/test in the orchestrator integration lane.
- Rust Web backend projection publication remains a residual centrally owned seam: `rust/apps/web/src/backend.rs` still emits empty follow projections and lacks `session/projections`/`session/control`; implementing that requires composition of host-side projection runtimes/session storage beyond this lane's safe GPUI/token-meter wiring scope.
- Production host composition still must call `register_token_meter_projections` alongside `register_ready_units` when the central runtime composition owner is implemented.
