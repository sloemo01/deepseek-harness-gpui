# Validation evidence

Commands run in `/Users/devin/repos/dsh-vm5-visual12-worktrees/V12-browser-interactive-transcript-controls/rust` with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2`:

```text
cargo test -p dsh-client-ui-core interaction --lib
  PASS: 6 passed; 0 failed
  covered exact remote-event frame validation, approval keyboard ordering/IME sentinel,
  plan-review narrowing, draft answer encoding, custom Enter/IME behavior, and existing
  interaction/feedback projection test selection.

cargo fmt --all --check
  PASS after formatting (FMT_FINAL_OK)

cargo check -p dsh-client-web --target wasm32-unknown-unknown --no-default-features
  PASS (final incremental check: Finished dev profile in 8.36s)

cargo check -p dsh-app-web
  PASS (Finished dev profile; pre-existing warnings in unrelated backend/native surfaces)
```

Shared-target lock waits occurred because other local cargo jobs were active; checks were retried narrowly, without cleaning or using a private target.

Runtime browser automation evidence was not captured. See `oracle-comparison.md` for remaining behavioral gaps.
