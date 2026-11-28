# memory-budget-validation lane

Baseline: clean central `7e08ea26f59d760bd27f63eba118d3a09d0a669a` (`/Users/devin/dsh-main-7e08`, read-only).  
Lane branch/worktree: `vm3rem2/memory-budget-validation` at `/Users/devin/dsh2-lane-memory-budget-validation`.  
Local fix commit: `fdfb1e567d4703237e85c2130ea70b6d258cb8fb` (`Cancel superseded desktop session transcript pollers`). Not pushed; no PR opened.

## Outcome

**Status: partial, with one isolated fix committed.**

- **WTB-002 confirmed and fixed.** At baseline, every `install_session_runtime` invocation installed another detached 100 ms transcript polling task. The task ended only when the whole runtime entity disappeared, not when the session was superseded, and neither initial nor polled transcript installation checked currency. See baseline `rust/apps/dsh-gpui/src/main.rs:263-330` and `evidence/static-inspection.md`.
- **PS-001 confirmed; not lane-fixable.** The desktop composition root still passes `NodeJsBridge` into profile activation and registers only plugin-manager factories natively; other product rows fall through to `RuntimeLegacyResolver` (`rust/apps/dsh/src/runtime_boot.rs:225-280`, `437-490`). A Node process was observed at runtime. Migrating product plugin factories/composition is centrally owned and was not duplicated here.
- **Sub-150 MiB acceptance is not validated.** The GPUI shell alone stabilized at about **94 MiB RSS** in the measured dev/unoptimized build, but the backend failed before session-open because required legacy TypeScript plugin entrypoints were absent. Session-open and long-transcript RSS could not be measured honestly in this environment.

## Exact RSS evidence

Measurement platform:

```text
darwin-arm64
Darwin ip-172-16-4-2.us-west-2.compute.internal 25.6.0
Darwin Kernel Version 25.6.0: Fri Jul 31 19:16:43 PDT 2026; root:xnu-12377.161.14~5/RELEASE_ARM64_VMAPPLE
macOS 26.6.2 (25G83), rustc/cargo 1.99.0
```

Build used for measurement:

```text
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo build -p dsh-gpui
dev profile [unoptimized], debuginfo stripped by CARGO_PROFILE_DEV_DEBUG=0
measured dsh-gpui SHA256 before the later no-behavior-change helper/test refactor:
8904cee67af2a0bbf4a1c90d5fb8f9ecdcf775a3439f2c7b547bc26d02dca71c
measured dsh host helper SHA256:
a74049b78e1c1efaf33d3eac19db2b0815d8119e9ac388c7ee61e154b6b3be0c
```

Desktop launch/idle run (`evidence/desktop-launch-oracle.summary.json` and `.jsonl`):

| phase/sample | exact RSS |
| --- | ---: |
| first sample at 67.554 ms | 0.547 MiB total (only `dsh-gpui`, still starting) |
| launch sample at 1,940.615 ms | 58.000 MiB total (only `dsh-gpui`; backend had already failed/exited by then) |
| first Node-bridge observation at 1,588.776 ms | 68.672 MiB total = `dsh-gpui` 49.547 + `dsh` host 18.734 + `node` 0.391 |
| idle sample at 9,980.964 ms | 93.984 MiB total (only `dsh-gpui` remained) |
| final pre-SIGTERM at 20,034.027 ms | 93.938 MiB total (only `dsh-gpui`) |
| peak | 94.062 MiB total |

Important interpretation: the backend never became ready, so these are **not passing base-desktop numbers**. They show that the measured unoptimized shell alone already consumes about 94 MiB. Separately, the direct Host boot attempt with the oracle runtime reached a process-tree peak of **61.719 MiB** (`dsh` 19.218 + `node` 42.5 at 7,863.868 ms; see `evidence/host-web-boot-oracle-rss.jsonl`) before failing. If those independently observed steady shell and failing boot process costs were additive, they would already exceed 150 MiB, but this arithmetic is not a valid simultaneous acceptance measurement.

The backend failure in the desktop run was exact and reproducible (`evidence/desktop-launch-oracle.stderr.log`): required entries including `agent-loop`, `connection`, `modules`, `tool-executor-native`, `web-runtime`, and `webserver` did not activate because their TypeScript `lib/index.js` entrypoints do not exist in the available oracle checkout. The same failure occurred with the source runtime; see `evidence/host-web-boot.stderr` and `evidence/host-web-boot-oracle.stderr`.

## RSS harness

`measure_desktop_rss.py` is the smallest harness produced by this lane. It:

- launches the real `dsh-gpui` binary with isolated `HOME`, `DSH_HOME`, instance, and project directories;
- uses `DSH_DESKTOP_HOST`, `DSH_DESKTOP_RUNTIME_DIR`, and `DSH_RUNTIME_DIR` explicitly;
- externally samples the complete process tree through macOS/Linux `ps` at a configurable interval;
- records JSONL per-process RSS plus summary launch/idle/backend/Node/peak samples;
- terminates the process group and removes isolated state by default.

Representative invocation used here:

```sh
python3 measure_desktop_rss.py \
  --binary /tmp/dsh2-memory-budget-validation-target/debug/dsh-gpui \
  --host-binary <built dsh> \
  --runtime-root /Users/devin/repos/deepseek-harness \
  --duration-ms 20000 --interval-ms 100 \
  --output-prefix evidence/desktop-launch-oracle
```

The desktop shell automatically attempts backend startup and initial session connection, so the same continuous sampler covers launch, idle, and session-open once the composition can boot. A long-transcript run still needs a valid bootable runtime plus a production-session corpus or driver; that could not be executed here because the legacy bridge runtime itself is incomplete. No fake transcript or copied product algorithm was substituted.

## Fix implemented

Commit `fdfb1e567d4703237e85c2130ea70b6d258cb8fb` changes only `rust/apps/dsh-gpui/src/main.rs`:

- adds a monotonically advancing `session_install_generation` to `ChatRuntime`;
- every install attempt, including reselecting the same session, receives a new generation;
- initial readiness installation is dropped if superseded;
- each 100 ms polling iteration first checks generation currency and exits when superseded, even if no new transcript revision ever arrives;
- transcript application and readiness errors are generation-checked so stale sessions cannot overwrite the active transcript/error surface;
- adds a focused unit regression proving same-session reselection supersedes the prior generation.

This does not duplicate first-wave `vm3rem/memory-transcript-boundedness`: inspection of that branch showed it bounds transcript row projection in `main.rs`/`transcript.rs` and leaves `install_session_runtime` unchanged.

## Validation run

All validation was run in the isolated lane worktree with `CARGO_TARGET_DIR=/tmp/dsh2-memory-budget-validation-target`; the target directory was removed afterward.

```text
rustfmt --edition 2024 --check rust/apps/dsh-gpui/src/main.rs
# passed

CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
CARGO_TARGET_DIR=/tmp/dsh2-memory-budget-validation-target \
cargo build -p dsh-gpui
# passed; see evidence/cargo-build-final.log

CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
CARGO_TARGET_DIR=/tmp/dsh2-memory-budget-validation-target \
cargo test -p dsh-gpui --bin dsh-gpui
# passed: 5 passed, 0 failed; see evidence/cargo-test-final.log
```

## Residual risks / blockers

1. **PS-001 remains open and centrally owned.** Native product plugin factories/composition must replace the production Node bridge before a native memory budget can be accepted.
2. **Session-open and long-transcript RSS are unmeasured.** The available source/oracle checkouts lack built TypeScript plugin `lib/index.js` entrypoints, so required entries fail before Host readiness.
3. **No release-build RSS evidence.** Shared VM disk pressure made a full release build plus backend build infeasible; measured numbers are exact for the documented dev/unoptimized stripped-debuginfo build only and must not be treated as acceptance evidence.
4. **Active long-transcript eviction remains a central seam.** `session.rs` has page machinery and `buffer_older`, while native `remote.rs:893-897` discards the shadow buffer because pages can be reread. Correct active-session eviction/projection semantics belong with the central session-controller/projection work and first-wave transcript bounding integration; this lane did not invent a parallel design.

## Artifact index

- `measure_desktop_rss.py` — reproducible process-tree RSS harness.
- `evidence/static-inspection.md` — line-level defect/composition evidence.
- `evidence/fix-commit.patch` — committed production diff.
- `evidence/cargo-build-final.log`, `evidence/cargo-test-final.log` — focused validation logs.
- `evidence/desktop-launch-oracle.{jsonl,summary.json,stderr.log}` — desktop process-tree RSS evidence.
- `evidence/host-web-boot*.jsonl/stderr/stdout` — direct Host boot attempts proving Node bridge usage and boot failure.
- `structured-output.json` — machine-readable lane result.
