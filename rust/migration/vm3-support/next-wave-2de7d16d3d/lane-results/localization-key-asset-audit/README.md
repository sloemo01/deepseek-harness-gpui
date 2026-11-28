# Localization key/asset audit lane

Lane: `localization-key-asset-audit` / VM3X-035  
Branch: `vm3rem/localization-key-asset-audit`  
Worktree: `/Users/devin/dsh-lane-localization-key-asset-audit`  
Original central baseline: `2de7d16d3d` (`/Users/devin/dsh-main-2de7`)  
Post-vm4 central baseline recheck: `3e49246a50` (`/Users/devin/dsh-main-3e492`)  
Final branch base: `3e49246a50`, one local commit ahead at `a8aa28ef`

## Verdict by defect

| ID | Current-baseline verdict | Lane action |
| --- | --- | --- |
| SMP-001 | **Confirmed at both `2de7d16d3d` and `3e49246a50`**. `rust/apps/dsh-gpui/src/main.rs` requested nonexistent `version.label`; legacy `u158a` also used `developerTools.label`, camel-case `desktopChannel.*`, `version.label`, and `hostRelease.body`, none of which exist in the 65-key settings catalog. | Fixed invalid references, switched the app row to the oracle-shaped `render_current_version_row`, interpolated `general.currentVersion`, and added a static unit regression test for literal catalog keys. |
| SMP-022 | **Not present / already fixed**. The current French theme table includes all three exact font-description strings. | No production change. `python3 rust/crates/client/ui-theme/scripts/check_locale_parity.py` passes with `25 keys across 8 locales`. |
| PS-011 | **Partially present at both baselines**. `ui-core/src/locale/generated.rs` and `ui-prelude/src/generated/locales.rs` were byte-identical 2,843,070-byte files (sha256 `201607ed0f95e1b07c1e723be20c8a3d911d25a898d4975185717689f7f78fc2`). The registered ui-deliverables icon/metrics duplicate paths are already absent. | Made `dsh-client-ui-core` the single locale-table owner, changed the ui-prelude generated locale file to a narrow compatibility re-export, updated the generator to write canonical rows to ui-core, and extended asset-parity validation to compare both outputs without writing outside scratch. |
| PS-014 | **Partially present at both baselines**. `u115a/locales.rs` already projects canonical rows, but `u115a/locale_data.rs` remained an intentionally empty orphan compatibility file and was not declared by `u115a/mod.rs`. | Replaced it with explicit narrow re-exports of the eight canonical `dsh-client-ui-core::chat::locale_data` tables and declared the module. |

## Confirmed pre-fix evidence

Original baseline evidence is in `preflight-evidence.txt`; post-merge baseline evidence is in `postmerge-baseline-evidence.json`. Key examples:

- `/Users/devin/dsh-main-3e492/rust/apps/dsh-gpui/src/main.rs:4774`: `settings_shell::copy(locale, "version.label")`.
- `/Users/devin/dsh-main-3e492/rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:491`: `developerTools.label`.
- `/Users/devin/dsh-main-3e492/rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:568`: `desktopChannel.label`.
- `/Users/devin/dsh-main-3e492/rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:589`: `version.label`.
- `/Users/devin/dsh-main-3e492/rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:644`: `hostRelease.body`.
- `/Users/devin/dsh-main-3e492/rust/crates/client/ui-settings-general/src/units/u158a/locales.rs` defines 65 keys, including `general.currentVersion`, but none of those legacy spellings.
- `/Users/devin/dsh-main-3e492/rust/crates/client/ui-core/src/locale/generated.rs` and `/Users/devin/dsh-main-3e492/rust/crates/ui-prelude/src/generated/locales.rs` were exact same-size/same-hash duplicates.
- `/Users/devin/dsh-main-3e492/rust/crates/client/ui-chat/src/units/u115a/locale_data.rs` was the one-line empty compatibility file: `//! Moved to dsh-client-ui-core::chat; this module intentionally remains empty.`

## Fix contents

Commit: `a8aa28ef Fix localization keys and deduplicate locale assets` (local only; not pushed).

Production files changed:

1. `rust/apps/dsh-gpui/src/main.rs:4773` — uses `dsh_client_ui_settings_general::units::u158b::views::render_current_version_row(...)`, matching oracle `CurrentVersionRow.tsx` behavior (`general.currentVersion` with `{version}` interpolation).
2. `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs` — corrects legacy keys and uses `general.currentVersion`; adds `literal_copy_keys_exist_in_the_settings_catalog` at line 695.
3. `rust/crates/client/ui-core/src/locale/mod.rs:9` — exposes canonical generated `MESSAGES`/`NAMESPACES` as data re-exports while keeping the generated module itself private.
4. `rust/crates/ui-prelude/src/generated/locales.rs` — now a 183-byte compatibility re-export instead of a second 2.8 MB copy.
5. `rust/crates/ui-prelude/src/lib.rs:10` and `rust/crates/ui-prelude/tools/gen_assets.py` — expose the compatibility module and make generation write canonical rows to ui-core while regenerating the narrow prelude re-export.
6. `rust/migration/validation/asset-parity/src/main.rs` — scratch-generates the core locale output and validates both the canonical core table and prelude compatibility file.
7. `rust/crates/client/ui-chat/src/units/u115a/locale_data.rs` and `mod.rs` — explicit narrow compatibility re-export, no copied message content.

The complete diff is in `fix.patch`; exact post-fix line references are in `line-evidence.txt`.

## Validation summary

See `validation-log.md` for command-by-command evidence. Highlights:

- `cargo test -p dsh-client-ui-core --lib`: **90 passed**.
- `cargo test -p dsh-client-ui-settings-general --lib`: **30 passed**, including the new static locale-key test.
- `cargo test -p dsh-ui-prelude --lib`: **14 passed** before the final visibility-only adjustment; ui-prelude then compiled successfully as a dependency after that adjustment.
- `dsh-client-ui-chat` compiled and both `u115a::locale` tests passed in the aggregate run. The aggregate run had two unrelated pre-existing failures in untouched `u116c` modules.
- `cargo check` in `rust/migration/validation/asset-parity`: **passed**.
- Post-rebase theme parity gate: **passed**.
- Post-rebase static scan (`postrebase-fix-static.json`): no missing direct settings keys, no legacy literals, no generated locale duplication, and the chat compatibility module is declared.
- Branch rebased cleanly onto `origin/gpui-rust-rewrite` at `3e49246a50`.

## Residual risks / blockers

- Full workspace validation was not run because of shared VM disk pressure; broad GPUI compilation repeatedly hit `No space left on device`. Build artifacts were removed afterward as instructed.
- Real end-to-end locale extraction/regeneration was not run because neither the rewrite checkout nor the read-only TypeScript oracle checkout currently has compiled `packages/client/*/lib/types` JavaScript. A mocked extraction run validated Python syntax, canonical output placement, and byte-identical compatibility re-export generation.
- The two `u116c` chat test failures are outside this lane and were not caused by touched files; they remain for their owning lane.

## Post-rebase validation `2e24373669`

Post-rebase onto 2e24373669: `cargo test -p dsh-client-ui-core --lib` passed 90/90 tests; rebase clean and no overlap with vm4 wave-3 changed files.
