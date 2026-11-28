# OOM and memory benchmark design for the native Rust/GPUI rewrite

This lane provides a collision-free validation harness design, deterministic fixture generator, process-tree memory sampler, machine-readable acceptance thresholds, and result validator. It intentionally does **not** edit production migration units or compile the workspace.

## Verified inputs

- Cross-session ownership is explicit: implementation scopes are fully owned, while OOM/performance validation is safe disjoint support work (`rust/migration/vm3-support/ownership/dsh-ownership-report.md`, lines 3-6).
- The migration research concludes that replacing V8 does not bound growth in history, catalogs, or connection lifetime, and calls for memory ceilings, byte-level flow control, supervised child lifetimes, and interrupted-session recovery as release criteria (`rust/migration/fusion/oom-and-operational-issue-research.md`, lines 3-7).
- Its highest-risk classes are host/request retention, persistence/search startup, renderer/idle work, stream backpressure, and process ownership (`oom-and-operational-issue-research.md`, lines 22-30).
- Research P0/P1 acceptance inputs and numeric thresholds are explicitly proposed rather than measured Rust results, require release builds, fixed-seed synthetic fixtures, mock providers, real process/UI/storage boundaries, and calibration on named macOS, Windows, and Linux runners (`oom-and-operational-issue-research.md`, lines 84-97).
- TypeScript benchmark oracles supply comparison shapes, not automatic native budgets:
  - Browser history: 240 turns and a paced 120-delta continuation (`benchmarks/long-session-browser/synthetic-history.ts`, lines 9-21).
  - Large released-v0 session: 127,400 events, five fresh samples, and a separate 128 MiB constrained-heap check (`benchmarks/session-open/session-open.bench.ts`, lines 34-41).
  - Corpus scale: 1,000-session search/fork and 3,000-session list corpora (`benchmarks/session-corpus/session-corpus.bench.ts`, lines 23-35); its measured Node peak-RSS expectations are 750/1,200/750 MiB (`session-corpus.bench.ts`, lines 68-74), so they are oracle baselines rather than Rust limits.
  - Compact-record scaling: 200 replies with 500,000 deltas compacted into 1,600 records (`benchmarks/conversation-fold/conversation-fold.bench.client.ts`, lines 16-49); live stream retained memory uses a 16 MiB expectation (`conversation-fold.bench.client.ts`, lines 57-69).
  - Terminal output: 5 MiB into a 4 MiB retained window with a 16 MiB retained-heap budget (`benchmarks/terminal-io/terminal-io.bench.ts`, lines 17-27).
- Current target crates still expose migration compatibility layout; for example `rust/crates/compaction/compaction/src/lib.rs` lines 1-7 says implementation ownership is split by generated unit directories. This lane therefore defines a black-box adapter contract rather than depending on unstable Rust internals.

## Files

- `acceptance-thresholds.json` — proposed machine-readable scenario inputs, hard thresholds, semantic gates, and diagnostics.
- `workload-matrix.csv` — compact coverage matrix for long sessions, large transcripts, tool output, attachments, streaming, compaction, persistence, UI, and process trees.
- `adapter-contract.json` — implementation-neutral adapter invocation, report schema, and runner expectations.
- `scripts/generate_fixture.py` — deterministic fixture generator with `quick` and `qualification` scales.
- `scripts/memory_sampler.py` — macOS/Linux reference process-tree RSS sampler and timeout enforcement wrapper.
- `scripts/validate_results.py` — schema, sample-count, numeric-threshold, and boolean semantic-gate validator.

## Scenario set

| Scenario | Primary acceptance signal | Coverage |
| --- | --- | --- |
| `long-session-soak` | Host peak RSS ≤ 768 MiB; idle RSS growth from 125k to 250k events ≤ 64 MiB | 250k events, 50 idle sessions, 500 mock requests, multi-MiB tool output, eviction/reopen correctness |
| `cold-corpus-rebuild` | scratch/in-flight decode ≤ 64 MiB; healthy first-page p95 ≤ 2 s | 1 GiB decoded corpus, invalidation, concurrent indexing, oversized/corrupt input, write failure |
| `gpui-transcript-media` | UI RSS growth ≤ 128 MiB; input-to-visible p95 ≤ 50 ms | tall code, bursty deltas, images, multiple views, hidden terminals, view failure recovery |
| `stream-backpressure` | ≤ 2 MiB queued per peer; ≤ 16 MiB aggregate; cancel release ≤ 1 s | 10 MiB/s stream, non-reading heartbeat peer, healthy peer, detach/reconnect and frame edge cases |
| `process-shutdown-recovery` | quit deadline ≤ 5 s; zero live owned descendants/direct unreaped children | shell/PTY/LSP/MCP/native-worker tree ownership and restart recovery |
| `compaction-cancel-resume` | Host peak RSS ≤ 768 MiB plus exact checkpoint/resume semantics | failed summaries, reset/cancel, checkpoint-write failure, no silent model-input truncation |
| `spill-terminal-attachments` | terminal retained memory ≤ 16 MiB; caps enforced | 5 MiB terminal output, 64 MiB paste, twelve 4 MiB attachments, spill-full and cancellation cases |
| `idle-pressure-observability` | quiescent Host CPU < 2% of one core | idle views, missing roots, structured/redacted OOM versus timeout diagnostics |

Direct thresholds are marked `fusion` in `acceptance-thresholds.json`. The terminal 16 MiB value is marked oracle-derived. Scenario inputs that fill coverage gaps, such as attachment count/size and the 100 MiB qualification stream, are lane proposals rather than verified oracle requirements.

## How to run once an implementation adapter exists

The adapter is owned by the relevant implementation/integration lane. It must follow `adapter-contract.json`; this lane does not provide production adapters.

```sh
BASE=rust/migration/vm3-support/oom-memory-benchmark
python3 "$BASE/scripts/generate_fixture.py" \
  --scenario long-session-soak --scale quick --output /tmp/dsh-oom-fixture

# Repeat three times with fresh adapter processes and private roots for real evidence.
python3 "$BASE/scripts/memory_sampler.py" \
  --output /tmp/dsh-oom-memory.jsonl --timeout-ms 600000 -- \
  /path/to/native-adapter \
  --scenario long-session-soak \
  --fixture-root /tmp/dsh-oom-fixture \
  --report /tmp/dsh-oom-report.json \
  --sample-index 0

python3 "$BASE/scripts/validate_results.py" /tmp/dsh-oom-report.json --json
```

Use `--scale qualification` for acceptance evidence. `quick` is only a harness smoke scale. The validator normally requires three independent samples; `--allow-quick` exists only to test harness plumbing.

## Required measurement model

1. **Fresh release-build process trees.** No debug build, development watcher, reused storage root, or ambient user data.
2. **External RSS evidence.** Record Host and UI process trees separately. `memory_sampler.py` is the reference macOS/Linux implementation; it samples process-group/tree RSS through `ps` and enforces timeout kill of the adapter process group.
3. **Internal byte accounting.** RSS alone cannot distinguish codec, socket, expanded-frame, provider-request, and UI-cache retention. Adapters must report the diagnostics named in `acceptance-thresholds.json`.
4. **Semantic correctness.** Passing memory limits by dropping durable events, truncating model-visible input, losing attachments, or corrupting checkpoint/cursor ordering is a failure. Boolean gates are mandatory, not informational.
5. **Negative/control evidence.** The retain-all control in `long-session-soak` must exceed the retention ceiling; otherwise the benchmark is not sensitive enough.
6. **Fault containment.** Corrupt records, spill-full, oversized frames, view crashes, and containment failures must produce typed, distinct diagnostics. Missing metrics count as failure.

## Facts versus inference

Verified facts are limited to the cited research and TypeScript benchmark source. No Rust/GPUI measurement was made in this lane, and no claim is made that the current native implementation passes or fails any scenario. All numeric thresholds remain `proposed-pre-calibration` even when copied directly from the fusion research. The adapter contract, fixture schema, compaction-specific scenario, attachment sizes, and stream duration are validation design proposals.

## Known limits

- `scripts/generate_fixture.py` emits implementation-neutral stimulus files, not DSH session logs. Adapters must translate them through production APIs; treating them as session logs would invalidate the comparison.
- The generator's `qualification` corpus intentionally writes large files (notably the 1 GiB decoded corpus). Generate outside timed endpoints and use a private disposable disk location.
- `memory_sampler.py` currently supports macOS/Linux `ps`. Windows adapters must provide equivalent process-tree RSS JSONL using platform-native APIs before Windows evidence can be accepted.
- Process-group sampling can miss a process that escapes into a new session/group before first observation. The `process-shutdown-recovery` scenario therefore also requires explicit owned-descendant and unrelated-control checks.
- RSS is noisy and includes shared memory attribution artifacts. Use medians across three fresh samples and keep the semantic/byte diagnostics; do not time-scale memory numbers.
