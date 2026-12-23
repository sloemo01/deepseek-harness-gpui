# Validation log

Commands run from `rust/` with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2`.

## Passed

```text
cargo check -p dsh-client-web --target wasm32-unknown-unknown
Finished `dev` profile [unoptimized] target(s) in 4.64s
WASM_EXIT:0
```

```text
cargo test -p dsh-client-web browser_settings --lib --quiet
running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 117 filtered out
SETTINGS_EXIT:0
```

```text
cargo test -p dsh-client-web browser_geometry --lib --quiet
running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 117 filtered out
EXIT:0
```

```text
cargo test -p dsh-client-web sidebar_renderer_escapes_titles_and_preserves_rows --lib --quiet
running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 119 filtered out
EXIT:0
```

Additional static checks:

```text
python3 -m json.tool rust/crates/client/web/src/shell_copy.json: ok
python3 -m json.tool rust/migration/ts2rust/V4-web-shell-continuation/evidence/geometry-settings-contract.json: ok
browser_shell.css brace balance: 0
git diff --check: ok
```

## Full native crate result

```text
cargo test -p dsh-client-web --lib --quiet
running 120 tests
119 passed; 1 failed
failure: webclient::composition::tests::queue_and_feedback_overlay_use_native_render_bindings
error: ["slot \"conversation.chat.node\" is not declared (a parent entry's children table must declare it)"]
EXIT:101
```

That failure is outside the edited browser first-run shell path. It is an existing composition-order defect in the native/static webclient test assembly: the interaction declarations occupy `conversation.chat.node` without first installing the chat feature declaration. It is recorded here rather than masked. The focused geometry, settings-contract, static-renderer, and wasm checks above pass.
