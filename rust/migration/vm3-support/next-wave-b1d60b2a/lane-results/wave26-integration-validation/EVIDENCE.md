# wave26-integration-validation evidence

Lane: `wave26-integration-validation`
Branch: `vm3rem26/wave26-integration-validation`
Integrated/pushed head: `93fbcdf13e5acf07d9afcc1c5343293f495083da`
Worktree: `/Users/devin/dsh26-lane-wave26-integration-validation`
Baseline: `923a1c3eb989033c26eb65bc87fecdb5573b8b0f`
Central merged forward: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite` still points at this commit after the push)

## Integrated lane inputs

All required lane commits are ancestors of the pushed head:

- `c835821de4773c718df86e53f1a9a4a05b96f9fb` — `vm3rem26/memory-b1d-native-reduction` (partial lane validation preserved; not treated as complete)
- `3a4fc0a7901094df0c008c5a00e183ee40b9a8bd` — `vm3rem26/workspace-ownership-relaunch`
- `0950a7e75bb391be9ca0d668b0d05157a92a95e5` — `vm3rem26/upload-jobs-backend-composition`
- `f1a5064462d316b815614320cc30647980059e1c` — `vm3rem26/cancel-command-ui-postcentral` (corrected real cancel head; the stale `923a1c3eb` structured-output head was not used)

Merge commits before central merge-forward:

- `2d79a91cb` memory lane merge
- `c090dac21` workspace lane merge
- `f1131961a` upload/jobs lane merge
- `139889a3c` cancel lane merge

Central merge-forward: `1deeb47ee` merged `b94d86436` into the integrated lane set. The only conflict was the end-of-file test-module adjacency in `rust/apps/dsh-gpui/src/main.rs`; resolution preserved both the lane `native_command_resolution_tests` module (now around line 21655) and central `transcript_turn_process_tests` module (now around line 21701). Final formatting commit: `93fbcdf13` (`cargo fmt` only; no manual semantic edit).

## Central/oracle verification

Central delta after the integration merge-base `1d8c061f81` touched only these Rust files: `rust/apps/dsh-gpui/src/launch.rs`, `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs`, `rust/crates/client/web/src/browser_app.rs`, and `rust/crates/client/web/src/browser_settings.rs`. Those changes are launch env forwarding, native transcript process-row ordering, browser transcript ordering/settings, and file-sidebar context-menu positioning; they do not implement the lane-owned workspace restore, upload/jobs composition, attachment-local memory reduction, or cancel/command routing. No central/vm4/vm5 implementation was copied or duplicated.

Mechanical oracle anchors checked in `/Users/devin/repos/deepseek-harness`:

- Command identity/routing: `packages/interaction/commands/src/builtin.ts:43` exports `resolveCommand`; `packages/client/ui-commands/src/client/directory.ts:58` resolves commands through it.
- Workspace selection persistence/restoration: `packages/client/ui-workspace/src/client/navigation.ts:176` persists `dsh.sessions.current`; `:288` is `restoreBlank`; `:492` restores workspace blank sessions through it.
- Upload receipt admission: `packages/client/file-upload/src/index.ts:97`, `:194`, `:206`, and `:231` define resolver registration, receipt resolution, prompt binding, and retirement; `packages/api/session-controller/src/commands.ts:344`, `:374`, and `:508` consume those seams.
- Background jobs: `packages/jobs/jobs-local/README.md:12`, `:28`, `:67`, and `:121` define in-process jobs, `dsh-tool-jobs` controller completion notices, controller-required start failures, and model-facing controls.
- Attachments: `packages/attachment/attachment/src/index.ts:116` and `:277` define `saveImages`/`readImageRequest`; `packages/attachment/attachment/README.md:75` and `:77` define ordered durable admission and request-image variant semantics.

## Integrated implementation markers verified in final head

- Memory/attachment: `rust/crates/boot/app-boot/src/units/u093a/factories.rs:22-23` imports the native local attachment store; `:1863` has the native activation test hook; `rust/crates/attachment/attachment/src/units/u009a/store.rs` and `rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs` carry the lane changes.
- Workspace restore/ownership: `rust/apps/dsh-gpui/src/main.rs:1152-1170` implements the `dsh.sessions.current` snapshot store; `:2180` documents oracle `restoreBlank`; `rust/crates/api/session-controller/src/units/u002/agent.rs:306`, `:325`, and `:465` implement raced-live-agent handling; `rust/crates/api/session-controller/src/units/u002/live.rs:1774` is the ownership race regression test.
- Upload/jobs: `rust/apps/web/src/backend.rs:76-79` imports file-upload host types; `:118` imports jobs-local; `:2733` stores composed file uploads; `:2909` implements the jobs registry facade; `:4729`, `:4751`, and `:4779` expose jobs routes; `:8533` contains the composed background bash test.
- Cancel/commands: `rust/apps/dsh-gpui/src/main.rs:824` and `:856` implement definition-id command identity and oracle-style resolution; `:4395` handles composer Escape events; `:19856` documents the deliberate absence of keymap Escape; `rust/crates/ui-prelude/src/composer_view.rs:23` and `:162` bridge composer Escape; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:646-647` forwards it as `InputBarEvent::Escape`.
- Central preservation: `rust/crates/client/web/src/browser_app.rs:6030` and `:12389` retain central oracle transcript ordering; `rust/apps/dsh-gpui/src/launch.rs:193` retains central DSH env forwarding; `rust/apps/dsh-gpui/src/main.rs:21701` retains central transcript process tests.

## Validation performed in this integration worktree

- `git diff --check`: PASS, exit 0; log `diff-check.log`, exit file `diff-check.exit`. Because the final tree was clean, committed-range checks were also run: `git diff --check 923a1c3eb989033c26eb65bc87fecdb5573b8b0f..HEAD` PASS (`diff-check-baseline.log`/`.exit`) and `git diff --check b94d86436aaa20a324f00ddacd43788c1bc2ffb0..HEAD` PASS (`diff-check-central.log`/`.exit`).
- `(cd rust && cargo fmt --check)`: PASS, exit 0 after committing rustfmt-only normalization; log `fmt-check.log`, exit file `fmt-check.exit`.
- `(cd rust && CARGO_TARGET_DIR=/tmp/dsh-wave26-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo check -p dsh-gpui -p dsh -p dsh-app-web)`: PASS, exit 0 in 1m18s; log `cargo-check.log`, exit file `cargo-check.exit`. The log contains warnings but no errors.
- Target cleanup: `/tmp/dsh-wave26-target` deleted; `rust/target` absent/deleted. Root `target` also absent/deleted.
- Push: normal non-force push created `origin/vm3rem26/wave26-integration-validation` at `93fbcdf13e5acf07d9afcc1c5343293f495083da`; no central edit, PR creation, or force-push.

## Residual defects / risks carried forward

- Memory lane remains partial: the <150 MiB memory objective remains unmet; no exact post-b1d runtime RSS/activation-list measurement was produced; transparent worker hibernation remains unsafe; request-image variant generation is still absent from the canonical Rust AttachmentStore seam.
- No live GUI/runtime relaunch, screenshot, session ownership, upload, background-job, slash Enter, or double-Escape runtime validation was performed in this integration lane.
- Workspace lane GPUI startup unit tests are committed but were not executed here; the prior lane was interrupted by disk pressure.
- Upload/jobs lane residual remains: direct BrowserBackend composition does not fully reproduce tool-jobs completion-notice/system-prompt event wiring; the raw streaming `/api/session/uploadFileBinary` HTTP route is not separately mounted.
- Cargo check passes with warnings (223 lines beginning with `warning` in the 2572-line log); these were not newly triaged in this integration pass.
