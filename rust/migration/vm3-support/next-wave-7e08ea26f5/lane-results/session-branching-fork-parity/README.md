# session-branching-fork-parity (WTB-001)

Status: **fix-committed** in local lane branch `vm3rem2/session-branching-fork-parity` at commit `1a8243451059c35b0bd7993a6e1eedcc588e5e73` (`1a824345 Wire native completed-turn session branching`).

Isolation: production edits were made only in `/Users/devin/dsh2-lane-session-branching-fork-parity`, created from clean central `7e08ea26f59d760bd27f63eba118d3a09d0a669a`. The central checkout, oracle checkout, canonical checkout, and first-wave `vm3rem/*` branches were not edited, merged, rebased, cherry-picked, or copied. No push or PR was created.

## Verification result

The old WTB-001 defect was still present at central `7e08ea26f5`: the GPUI shell used only `browser_rows_within` plus the simplified `render_row`, while `Row::TurnTail` rendered as static text and the existing `session/fork` transport had no transcript caller. The migrated rich tail renderer (`u116b`) and durable-event tail derivation (`u116c`) existed but were not connected to production GPUI rendering.

Lower-layer parity was verified rather than assumed:

- Host boundary validation, inclusive fork seeding, parent source, inherited event count, workspace attach, and coded failures are already implemented in `rust/crates/api/session-controller/src/units/u002/commands.rs:418-535`.
- Completed-prefix fallback selection is already implemented in `rust/crates/api/session-controller/src/units/u002/history.rs:262-278`.
- Cold migration refusal is already implemented in `rust/crates/api/session-controller/src/units/u003/host.rs:340-360`; this lane did not duplicate vm4-owned persistence migration internals.
- Client `increaseTitle` behavior, collision avoidance, child rename failure propagation, and `on_created` ordering are already implemented in `rust/crates/api/session-controller/src/units/u003/service.rs:639-693` and `:941-970`.
- Core fork seeds copy the inclusive event prefix, append `session/end-seed`, close open tool/step/turn state as forked, and mark the child header seeded with parent lineage in `rust/crates/core/session/src/units/u023a/mod.rs:332-386`; existing focused coverage at `:906-933` passed.
- Client placeholder behavior intentionally matches the TypeScript oracle: both initially omit parent metadata and rely on the Host list projection to fill it. This is not a Rust-only lineage defect.

## Production fix

Files changed:

1. `rust/apps/dsh-gpui/src/main.rs`
   - Converts durable runtime entries, including append/replace surface metadata, into the `u116c` event shape at `:220-248`.
   - Caches derived completed-turn tail rows when runtime entries are replaced at `:279-284`.
   - Counts tail-row assistant text in transcript residency accounting at `:647-673`.
   - Adds `fork_active_session_at` at `:3048-3097`: calls `ClientSessions::fork` with the exact durable `atSeq`, passes `increase_title=true`, leaves the source view intact with a visible error on failure, installs the child runtime on success, and selects/publishes the child session in the workspace.
   - Merges tail rows into browser rows at `:5730-5745`.
   - Renders `Row::TurnTail` through the migrated rich `render_turn_tail_node` at `:5762-5812`, wiring clipboard copy and the branch callback. Branch availability comes from the tail bridge's `branch_unavailable` plus `has_later_chat_node`; the action remains present but inert/explanatory when unavailable, matching the oracle tri-state behavior.

2. `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
   - Adds `merge_browser_tail_rows` at `:175-203`. Browser rows use scaled fractional-transcript coordinates, so only the row anchor is scaled; `TurnTailChatData.seq` remains the exact unscaled durable sequence sent to the Host.
   - Adds focused coverage at `:617-652` proving the scaled display anchor and unscaled fork boundary remain distinct.

## Validation evidence

Commands run in `/Users/devin/dsh2-lane-session-branching-fork-parity/rust` with `CARGO_TARGET_DIR=/tmp/dsh2-session-branching-fork-parity-target` unless noted:

- `rustfmt --edition 2024 apps/dsh-gpui/src/main.rs crates/client/ui-chat/src/units/u115a/transcript.rs` — passed.
- `cargo check -p dsh-gpui` — passed; final log copied to `check-final.log` (artifact copy of `/tmp/dsh2-session-branching-fork-parity-check-final.log`). Warnings are pre-existing dead-code/style warnings; no errors.
- `cargo check -p dsh-client-ui-chat --tests` — passed; final log copied to `testcheck2.log`. This typechecks the new unit test without requiring a full native test link on the constrained shared VM.
- `cargo test -p dsh-core-session --lib fork -- --nocapture` — passed: `fork_closes_open_turn_and_repair_closes_unanswered_calls`, 1 passed, 27 filtered out; log copied to `core-test.log`.
- `git diff --check` before commit and `git diff --check HEAD^ HEAD` after commit — passed.
- Full patch/evidence: `commit.patch`.

The required target directory `/tmp/dsh2-session-branching-fork-parity-target` was removed after validation. Removal was verified with `test ! -e /tmp/dsh2-session-branching-fork-parity-target`.

## Residual seams / non-duplicated overlap

- `session/fork` access hiding is still only approximated by service availability. The TypeScript oracle uses the Session-scoped remote-access hook (`useAccess('session/fork')`). The Rust repository has pure workspace menu access models, but no production GPUI Session remote-access snapshot seam was present at this baseline. Implementing that authorization projection is a centrally owned remote-access/liveshare seam, not a transcript-local parallel architecture; Host authorization still rejects unauthorized calls.
- Product analytics (`branch_session_click`) is not emitted. The Rust product-analytics crate exists, but this baseline's GPUI shell has no live fail-closed analytics policy/dispatcher integration. Wiring one directly would bypass the owning policy seam.
- Detailed usage expansion remains disabled (`detailed_usage=false`) because stats/usage projection wiring is owned by the separate stats lane. The branch/copy/clock tail presentation needed for WTB-001 is active; no dead usage button is shown.
- The newly added merge unit test is typechecked but was not executed because running the native `dsh-client-ui-chat` test binary requires codegen/linking the large GPUI dependency graph and the shared VM repeatedly reached zero free disk. Production code and test code both typecheck; the smaller core persistence fork test was executed and passed.

## Commit

```text
branch: vm3rem2/session-branching-fork-parity
commit: 1a8243451059c35b0bd7993a6e1eedcc588e5e73
base:   7e08ea26f59d760bd27f63eba118d3a09d0a669a
```
