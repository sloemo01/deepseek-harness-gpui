# centralb1d merge validation evidence

## Result

- Branch: `vm3rem26/centralb1d-merge-validation`
- Final head: `923a1c3eb989033c26eb65bc87fecdb5573b8b0f`
- Pushed remote lane head: `923a1c3eb989033c26eb65bc87fecdb5573b8b0f`
- Exact validation baseline: `93a23c028cfdd120f3513a1848efc233f51ff0d1`
- Exact merged central: `1d8c061f81cdf3ddeff4b4a0a6ac49f5a0c783dc` (`origin/gpui-rust-rewrite`, newer than the initially supplied `b1d60b2a476c57b6fa7c35c6e64c0a6c6868d3ed`)
- Worktree: `/Users/devin/dsh26-lane-centralb1d-merge-validation`
- Final worktree status: clean

`git log --first-parent` begins `923a1c3eb 9c8e65efb 93a23c028 ...`. The first central merge began from `afb143099` before the exact baseline gap was detected; because force-push is forbidden, this was corrected forward-only by merging `93a23c028` and adding `9c8e65efb`, an unchanged-tree DAG reparent whose first parent is the exact baseline. No central branch was edited and no force-push occurred.

## Merge resolution

Conflicted files in the first central merge:

1. `rust/apps/dsh/src/runtime_boot.rs` — retained the central subagent/agent-plane bridge installation and preserved the wave25 boot/memory fixes: desktop replacement rows, durable legacy-payload report reads, metadata-worker retirement, and retained-activation diagnostics.
2. `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs` — resolved exactly to central. Final check: the file is identical to central (`view_exactly_central=yes`).
3. `rust/crates/cordis/src/js_bridge/node_worker.rs` — retained the central host-service handler, agent mirror events, web upgrade socket tunnel, and LLM adapter expansion while preserving the wave25 memory architecture: separate activation/metadata workers, idle reaping, activation reservation/disposal accounting, native first-party eval fast path, and bounded activation-log retention.

The exact wave25 baseline merge added no conflicts. The subsequent `1d8c061f81` central merge also produced no textual conflicts; its vm4 webserver/upgrade and js-bridge changes were inspected against the wave25 worker split before validation.

Preservation spot checks in `final-facts.txt`:

- `native_eval_file=present`
- `worker_memory_markers=present`
- `runtime_memory_markers=present`
- `composer_escape_bridge=present`
- `command_handlers=present`
- `central_upgrade_llm=present`
- `view_exactly_central=yes`

## Validation commands

All validation was run in `/Users/devin/dsh26-lane-centralb1d-merge-validation` or its `rust/` subdirectory.

- `cargo fmt --all -- --check` — exit 0 (`fmt-check-1d8.log`)
- `git diff --check 93a23c028cfdd120f3513a1848efc233f51ff0d1 HEAD` — exit 0 (`diff-check-1d8.log`)
- `CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-b1d60b2a/lane-results/centralb1d-merge-validation/target-lowdebug cargo check -p dsh-gpui -p dsh -p dsh-app-web` — exit 0 (`cargo-check-1d8.log`)
- Embedded node worker script extraction plus `node --check worker-script-check.mjs` — exit 0 (`worker-script-check.log`)

Cargo check completed with warnings only. The temporary low-debug target directory reached about 2.4 GiB in the first run and was deleted after each use; final fact `target_dir_present=1` means the path does not exist.

## Remaining inherited runtime residuals

This lane was compile/merge validation only; it did not rerun the 74-screenshot runtime matrix or prove the previously listed residuals. The inherited residuals therefore remain open: memory residency, relaunch/auto-selection and session ownership behavior, active-turn double-Escape cancellation, slash Enter runtime behavior, desktop FileUploads composition, live background-job control, and the incomplete command execution matrix.
