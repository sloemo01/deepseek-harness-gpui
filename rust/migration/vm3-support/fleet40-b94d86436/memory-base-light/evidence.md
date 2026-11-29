# Lane memory-base-light — evidence (FINAL)

- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (origin/gpui-rust-rewrite)
- Static analysis started: 2026-11-29T03:38Z
- TypeScript oracle checkout: /Users/devin/repos/deepseek-harness
- Rust source read-only via `git show <commit>:<path>` — no branch switch, no edits, no cargo build in this lane.

## Target and oracle references

| Item | Reference | Content |
|---|---|---|
| Product memory target | rust/migration/fusion/oom-and-operational-issue-research.md:7 (at b94d86436) | Nehal 2026-11-28: base/light-use app targeted below **150 MiB RSS**, no uncontrolled/hidden growth; validation must include base-app RSS, quiescent growth, process-tree cleanup |
| Harness budget constants | rust/migration/validation/memory-rss-harness/src/lib.rs:17-18 | `DEFAULT_TOTAL_RSS_BUDGET_MIB = 150.0`, `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB = 16.0`; lib.rs:7 — the 150 MiB product budget is whole-app RSS via process boundaries |
| Harness measurement scope | memory-rss-harness/src/lib.rs:291-294 (run_gate doc) | "the real desktop base/light-use boot: single-instance shell launch, supervised Host startup, profile/workspace initialization, idle settling, then process-tree teardown" |
| Prior debug baseline | rust/migration/ts2rust/V9-memory-efficiency-validation/evidence/memory-efficiency-validation.md:45-47,54,70 | debug build peak total 183.3 MiB, quiescent ~178.6-178.8 MiB (shell 102.3 + descendants 76.5), FAIL vs 150 in debug; **release measurement was the standing unresolved gap** — this lane closes it |
| Prior explosion fix context | rust/migration/validation/memory-boot-explosion.md:6,111-112 | mandate: shell process tree under 150 MiB, no idle growth across 5 min quiescent; post-fix wave-14 measurement peak 317 MiB boot ramp / 242 MiB steady (shell 103, host 59, node worker ~80) with ~99 legacy plugins — over budget at that earlier composition |
| TS oracle: agent retained heap | benchmarks/session-open/session-open.bench.ts:75-77 | EXPECTED_AGENT_RETAINED_HEAP_MB = 26.1 (fresh-process retained heap after agent resume, 127,400-event session) |
| TS oracle: terminal retained | benchmarks/terminal-io/terminal-io.bench.ts:27 | MAX_RETAINED_HEAP_BYTES = 16 MiB for 5 MiB output into a 4 MiB window |
| TS oracle: streaming fold retained | benchmarks/conversation-fold/conversation-fold.bench.client.ts:68-69 | EXPECTED_STREAMING_RETAINED_MB = 16 |
| TS oracle: corpus peak RSS | benchmarks/session-corpus/session-corpus.bench.ts:68-74 | recorded Node peak RSS 742.7/1197.8/745.1 MiB for list/search/fork of 1,000-3,000 session corpora — oracle baseline shape, not a Rust budget |

Oracle comparison note: the TypeScript oracle application is a Node/Electron-class runtime whose
fresh boot process tree (V8 + Chromium/Electron or browser renderer) carries a structurally higher
floor; no oracle bench budgets a whole-app fresh-boot RSS. The 150 MiB base/light-use target is a
product mandate for the native rewrite (fusion doc line 7), stricter than anything the oracle meets.
Oracle numbers above are retained-heap/workload baselines for feature-level comparison, not boot-RSS
oracles. Pass/fail here is therefore measured against the documented product budget mechanically.

## Runtime measurement (fresh release binary) — FINAL

Binary verification (all exact matches to /Users/devin/dsh-fleet40-runtime/build-manifest.json):

| binary | sha256 | mtime (UTC) |
|---|---|---|
| dsh-gpui | c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a | 2026-11-29T03:47:29Z |
| dsh | 88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0 | 2026-11-29T03:47:08Z |

- build manifest central_commit: b94d86436aaa20a324f00ddacd43788c1bc2ffb0 (exact), build profile release, build finished 2026-11-29T03:47:29Z (8m55s cargo build)
- measurement launch: 2026-11-29T04:21:45Z (34 min after build; zero staleness — no newer central commit exists)
- method: python replication of `memory-rss-harness` (this lane may not cargo-build): isolated HOME + fresh `DSH_DESKTOP_INSTANCE_DIR`, supervised `DSH_DESKTOP_HOST=dsh`, `ps`-based process-tree RSS every 1-2s; scripts: `memory_gate.py`, `run-validation.sh`, `acquire-and-run.sh`; raw data: `measure-raw.json` (59 base + 48 light-use samples)
- UI lock /tmp/dsh40-ui-lock held 04:20:34Z-04:25Z (timestamps.log), released after measurement
- screenshots: light-use-composer.png (04:23:23Z), light-use-end.png (04:23:29Z)

### Measured results

| signal | value | budget | verdict |
|---|---|---|---|
| backend ready | yes | yes | PASS |
| quiescent steady total RSS | ~336 MiB (shell dsh-gpui 87.7 + host dsh 51.2 + node bridge worker 197.6) | 150 MiB | **FAIL** |
| light-use peak total RSS | 336.7 MiB — identical to quiescent level, declining to 290 MiB at end (node GC: 197.6 -> 150.9) | 150 MiB | **FAIL** |
| quiescent growth over 60s | +0.6 MiB | 16 MiB | PASS |
| boot transient peak | **952.5 MiB at 13.9s** — first-run npm/addon installs in the process tree | n/a (documented) | **FAIL finding** |
| process-tree cleanup | 0 remaining processes after SIGTERM | 0 | PASS |

### Boot transient detail (defect MEM-BASE-2)

Startup sample at 13,892 ms, 4 processes, total 952.5 MiB:
- dsh-gpui 80.9 MiB
- dsh host 14.8 MiB
- node 207.1 MiB
- `npm install typescript@6.0.3` 155.5 MiB (startup sample at 1,128 ms)
- `addon-serialize@0.14.0 sherpa-onnx-node@1.13.8` install process 649.6 MiB

The fresh profile dir reached **1.0 GiB** of node_modules payload during first boot (measured with du before cleanup; deleted after the run per fleet disk constraints). sherpa-onnx is the SenseVoice speech-to-text experimental plugin dependency (rust/crates/experimental/speech-to-text-sensevoice/src/units/u077b/mod.rs:478).

### Defects

**MEM-BASE-1 (P1): steady-state base/light-use RSS 336 MiB = 2.24x the 150 MiB product budget.**
The node JS-bridge worker alone (~150-198 MiB) exceeds the entire whole-app budget. The wave-14
memory-boot-explosion validation measured 242 MiB steady with fewer legacy plugins activating;
wave-26+ composition is heavier. Reproduction: launch release dsh-gpui + dsh with a fresh instance
dir, sample process tree after backend Ready. Light use adds no measurable memory — the failure is
the base composition itself, not growth.

**MEM-BASE-2 (P1): first-boot dependency installation transient ~952 MiB and ~1 GiB profile payload.**
npm/typescript/sherpa-onnx install children run inside the app process tree during boot. On
memory/disk-constrained machines this is a boot failure mode and contradicts the "insanely
memory-efficient" product goal; the installs are also network-dependent synchronous boot work.
Positive notes: the transient settles (steady 336 MiB), quiescent growth is flat (+0.6 MiB/60s),
and process-tree teardown is exact.

### Oracle comparison (mechanical)

No TypeScript-oracle fresh-boot whole-app RSS oracle exists: the oracle is a Node/Electron-class
runtime whose floor structurally exceeds 150 MiB, and no oracle benchmark budgets whole-app boot
RSS. The 150 MiB target is a product mandate for the native rewrite documented in
rust/migration/fusion/oom-and-operational-issue-research.md:7 — the verdict above is measured
mechanically against that documented budget, exactly as the in-tree memory-rss-harness gate does
(budget constants memory-rss-harness/src/lib.rs:17-18). Feature-level retained-heap oracle
baselines (table above) confirm the oracle expects tight per-feature bounds but do not govern boot
RSS. This measurement closes the standing release-build gap flagged in V9 memory-efficiency
validation line 70 — release is NOT compliant: 336 MiB steady vs debug's 178.8 MiB, the increase
being wave-composition plugin activation inside the node worker.

### Light-use fidelity note

Light-use driving was best-effort coordinate-based (window frontmost-verified at geometry
160,190 1280x820): hover sweeps, center click, composer typing, sidebar clicks. Keystroke/click
delivery to the composer surface was not screenshot-verified against an oracle (interference from
concurrent lanes and the soft time budget); the memory-relevant fact is that light use produced no
RSS growth beyond quiescent levels, so the verdict does not depend on interaction depth.

