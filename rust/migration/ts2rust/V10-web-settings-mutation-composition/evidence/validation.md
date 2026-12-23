# Validation log

Working tree/branch: `vm5-visual10/V10-web-settings-mutation-composition`; exact reporting base `79f9f666bd07bdb561e93df4d15481bf9028ec9e`.

Commands run with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2` where cargo compilation was involved:

| Command | Result |
|---|---|
| `cargo fmt --all` | exit 0 (formatting applied) |
| `cargo fmt --all --check` | exit 0 after final formatting |
| `cargo test -p dsh-client-web --lib webclient::settings::tests::` | exit 0, **10 passed / 0 failed** (`settings_mutate_wire_shape_is_object_shaped_and_revision_fenced`, readback/revision reuse, invalid-readback recovery, failed-write recovery, memory budget, credential derivation, modal escaping, catalog budget, generated request shape) |
| `cargo check -p dsh-app-web` | exit 0 (warnings only; warnings are pre-existing broad app/native deprecation and unused-code warnings) |
| `cargo check -p dsh-client-web --target wasm32-unknown-unknown --no-default-features` | exit 0 after final source. Shared-target contention initially produced cache-race `E0463` failures before crate checking; once the concurrent lanes restored the missing artifacts, the final wasm check compiled `dsh-client-web` successfully. One real Leptos closure capture diagnostic was found and fixed during final validation. |

Static evidence:

- `mutation-wire-fixture.json` captures the exact object-shaped wire body asserted by the focused test: `ns`, array of `{op,path,value}` operations, and `expectedRevision`.
- The focused tests execute the transport host fixture and validate FIFO readback installation/revision chaining, invalid-readback rejection plus recovery describe, and failed-write recovery describe.
- `git diff --check` reports no whitespace errors.
- Runtime browser/API-key evidence was impossible as described in `remaining-gaps.md`; no screenshot is included because launching a reliable WASM browser artifact remained impractical on the contended shared VM; compile-time wasm validation passed after the P0 freeze window.

Host-only note: `cargo test ... --no-default-features` is not a valid validation mode for this crate because unrelated pre-existing host-only migration units depend on default host feature types; the required wasm validation uses `--no-default-features`, while focused host tests were run with the crate's normal test feature set.
