# V9 validation

Commands are run from `rust/` with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target` and `CARGO_BUILD_JOBS=2` unless noted.

## Passed

- `cargo fmt --all --check` — passed after the final edits.
- `git diff --check` — passed.
- `cargo test -p dsh-gpui composer_placeholder_tests -- --nocapture` — passed, 5/5:
  - `completed_session_reselection_uses_session_placeholder_before_replay`
  - `loading_session_with_unknown_blankness_does_not_use_hero_copy`
  - `restored_rows_keep_session_placeholder_even_if_blank_state_is_stale`
  - `genuinely_blank_new_session_keeps_hero_placeholder`
  - `live_nonblank_session_wins_during_reselection`
- `cargo test -p dsh-gpui recent_view_retention_survives_main_reference_release -- --nocapture` — passed, 1/1.
- `cargo test -p dsh-gpui session_list_projection_keeps_current_blank_visible_with_completed_same_title_row -- --nocapture` — passed, 1/1 with distinct recency values proving the current blank placeholder remains ordered before the completed row.
- Typed transcript preservation checks in the unmodified `dsh-client-ui-chat` crate:
  - `cargo test -p dsh-client-ui-chat steering_inbox_splice_control_is_not_a_transcript_surface_row -- --nocapture` — passed, 1/1.
  - `cargo test -p dsh-client-ui-chat assistant_rows_retain_fractional_stream_order_provider_and_request_metadata -- --nocapture` — passed, 1/1.

## Shared-target incident

The first final `cargo test ... && cargo check -p dsh-gpui` invocation did not reach the focused test because the shared target was concurrently invalidated and Cargo failed in an unrelated dependency with:

```text
error: extern location for serde_json does not exist: /Users/devin/repos/dsh-vm5-shared-target/debug/deps/libserde_json-d7b41537357f66c2.rmeta
```

This is the known shared-target cache race shape. No source edit was made for it; the command was narrowly retried unchanged as instructed.

## Final compile check

- `cargo check -p dsh-gpui` — passed (`dev` profile finished in 38.38s). The crate emits pre-existing dead-code/unused warnings; no errors.
