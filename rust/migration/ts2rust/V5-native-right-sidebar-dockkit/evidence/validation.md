# V5 validation record

Commands run from the isolated worktree with the required shared target settings.

## Passed

1. `rustfmt --edition 2024 --check apps/dsh-gpui/src/main.rs` — passed after `cargo fmt --package dsh-gpui`.
2. `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 cargo check -p dsh-gpui` — passed, `dev` profile, 2m 34s. The final output reported only pre-existing warnings and no errors.

## Shared-target incidents encountered

- The first baseline check failed with missing shared-target `serde_json`/`uuid` rmeta files and missing compiled crates (`dsh_ui_prelude`, `tokio_tungstenite`). No `cargo clean` was run. A subsequent unchanged retry rebuilt the missing artifacts and reached the application crate.
- Several checks blocked on the shared-target build lock because other isolated lanes were compiling in the same target directory. They were left running/waited on rather than killed or cleaned.

## Screenshot status

No reliable original-vs-Rust screenshots were captured in this lane because the shared-target builds were serialized behind other lanes and the lane's time budget was exhausted. The evidence therefore uses exact geometry, copy, state-transition, and DOM-equivalent id comparison in `comparison-notes.md`.
