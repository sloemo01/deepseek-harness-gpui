# Validation log

## Runnable checks that passed

1. Pre-rebase checkout at original central base `2de7d16d3d`:
   `env CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false cargo test -p dsh-client-ui-core --lib`
   Result: `90 passed; 0 failed`.
2. Pre-rebase checkout at original central base `2de7d16d3d`:
   `env CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false cargo test -p dsh-client-ui-settings-general --lib`
   Result: `30 passed; 0 failed`, including `units::u158a::tests::literal_copy_keys_exist_in_the_settings_catalog`.
3. Pre-rebase checkout at original central base `2de7d16d3d`:
   `env CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false cargo test -p dsh-ui-prelude --lib`
   Result: `14 passed; 0 failed`. This run preceded the final visibility-only `pub mod generated` adjustment; `dsh-ui-prelude` subsequently compiled successfully as a dependency after that adjustment.
4. Pre-rebase checkout at original central base `2de7d16d3d`:
   `env CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false cargo test -p dsh-client-ui-settings-general -p dsh-client-ui-chat -p dsh-ui-prelude --lib`
   Compiled `dsh-client-ui-chat`; chat locale tests passed:
   - `units::u115a::locale::tests::substitutions_use_braced_names ... ok`
   - `units::u115a::locale::tests::all_source_locales_expose_the_complete_key_set ... ok`
   The aggregate chat crate run had 213 passes and 2 failures in unrelated pre-existing `u116c` tests (`process_scroll::uncapped_body_resets_edges_and_initial_position`, `process_activity::string_arrays_join_and_objects_are_empty`). Those modules were not touched.
5. Pre-rebase checkout at original central base `2de7d16d3d`, focused validation crate:
   `cd rust/migration/validation/asset-parity && env CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false CARGO_TARGET_DIR=/tmp/dsh-asset-parity-target cargo check`
   Result: passed.
6. Post-rebase checkout at `3e49246a50` plus lane commit:
   `python3 - <<'PY' ... compile(gen_assets.py) ... PY`
   Result: `rust/crates/ui-prelude/tools/gen_assets.py: python syntax ok`.
7. Post-rebase checkout at `3e49246a50` plus lane commit:
   `python3 rust/crates/client/ui-theme/scripts/check_locale_parity.py`
   Result: `locale parity ok: 25 keys across 8 locales`.
8. Post-rebase mocked generator execution with extractor output stubbed and both output paths redirected to a temporary directory:
   Result: `mocked gen_locales ok: canonical rows written to core path; prelude compatibility output byte-identical`.
9. Post-rebase static locale/asset scan:
   see `postrebase-fix-static.json`; no missing settings keys or legacy invalid literals, locale generated files no longer duplicate, and chat compatibility re-export is declared.
10. `git diff --check origin/gpui-rust-rewrite..HEAD`
   Result: no whitespace errors.
11. `git rebase origin/gpui-rust-rewrite`
   Result: clean rebase onto `3e49246a50`; branch is one commit ahead.

## Constraints / not run

- Full workspace builds were intentionally not run. Shared VM disk pressure repeatedly caused `No space left on device` during GPUI dependency compilation. Package-scoped tests were run with `CARGO_PROFILE_DEV_DEBUG=0` and without incremental compilation where possible.
- `rust/target` and `/tmp/dsh-asset-parity-target` were removed after validation as instructed.
- The TypeScript oracle checkout did not have compiled `packages/client/*/lib/types` JavaScript, so real end-to-end locale extraction/regeneration was not executed without a broad TypeScript build. A mocked extraction run validated Python syntax, canonical output placement, and the exact generated compatibility re-export shape.
