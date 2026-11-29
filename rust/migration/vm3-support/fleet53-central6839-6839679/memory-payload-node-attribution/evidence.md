# fleet53 memory-payload-node-attribution — evidence

Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f` (direct central `gpui-rust-rewrite` snapshot).
Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness — pass

- Manifest `/Users/devin/dsh-fleet53-runtime/build-manifest.json`: `candidate_commit` exactly `6839679c8d6163bd9a392e397c242a1b385b661f`, `built_at` `2026-11-29T10:56:56.692688+00:00` (`build-manifest.copy.json`).
- Verified before/again after launch in `binary-verification.json`:
  - `dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size 59119360, manifest match.
  - `dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size 59335328, manifest match.
- Launch `2026-11-29T11:01:18.736628Z`; screenshot `2026-11-29T11:01:54.418950Z`; measurement end `2026-11-29T11:03:04.318214Z` — all after the binary build.

## Runtime serialization — pass

- Atomic mkdir lock `/tmp/dsh53-runtime-lock` was acquired by this lane at `2026-11-29T11:01:18Z` after a 51-second wait and released at `2026-11-29T11:03:24Z` after process-tree termination and isolated-state deletion (`lock-wait.log`).
- Owner/pid files were written inside the lock. The lock was never stolen. A later occupant visible in post-cleanup verification belongs to another fleet lane and was not touched.

## Runtime measurement method

Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet53-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3. The measured Host argv was `/Users/devin/dsh-fleet53-runtime/dsh desktop-host /Users/devin/dsh-central-baea ...` (`process-summary.json`).

## Runtime numbers at 6839679c, compared with fleet45 at 94dca8916

| metric | fleet53 6839679c | fleet45 94dca8916 | verdict |
|---|---:|---:|---|
| process-tree peak RSS | 935216 KiB = **913.3 MiB** at 11:01:30.263Z | 945.3 MiB | residual; only 32.0 MiB lower |
| npm-install peak RSS | 625952 KiB = **611.3 MiB** | 648.1 MiB | residual, still dominant |
| node-materializer peak RSS | 489456 KiB = **478.0 MiB** | 476.3 MiB | residual, slightly worse |
| tree steady/last RSS | 371392 KiB = **362.7 MiB** | 305.5 MiB | worse by 57.2 MiB; 2.42x a 150 MiB budget |
| node worker steady RSS | 207072 KiB = **202.2 MiB** | 168.3 MiB | worse by 33.9 MiB |
| node worker share of steady tree | **55.8%** | 55.1% | residual/worsened |
| dsh-gpui steady RSS | 95584 KiB = 93.3 MiB | 85.0 MiB | worse |
| dsh-host steady RSS | 68736 KiB = 67.1 MiB | 52.2 MiB | worse |
| requested materializer entries | **172** | 129 | worse/broader by 43 |
| payload report shape | 614 packages, 1306 scanned files, 2612 compiled files, 59 externals, 0 missing | identical | unchanged |
| generated payload generation bytes/files | 639785339 bytes, 32625 files | 639785339 bytes, 32625 files | byte/file-count identical |
| DSH_HOME logical bytes | 664344304 = **633.6 MiB** | 664346102 = 633.6 MiB | residual/unchanged |
| legacy payload logical bytes | 664160033 = **633.4 MiB** | 664158493 = 633.4 MiB | residual/unchanged |
| isolated root logical bytes incl cold npm cache | 955934873 = **911.7 MiB** | 911.6 MiB | residual/unchanged |
| npm cache logical bytes | 291590569 = **278.1 MiB** | 278.1 MiB | residual/unchanged |
| node worker pids / simultaneous peak | 1 / 1 | 2 / 2 | changed design; no restart loop |
| final-45-sample idle growth | 272 KiB | 16 KiB | no meaningful leak signal |
| measured process cleanup | all observed pids dead | all dead | pass |

Peak composition at `2026-11-29T11:01:30.263227Z`: npm-install 625952 KiB + node-materializer 208832 KiB + dsh-gpui 85216 KiB + dsh-host 15216 KiB. First-launch payload materialization with system node/npm still dominates boot memory (`analysis.json`, `rss-samples.jsonl`).

## Defects

### DEFECT-1 — high — fleet45 overlap: residual, slightly lower RSS but unchanged disk/mechanism

First-launch legacy payload materialization still uses system `node`/`npm`, peaks at **913.3 MiB process-tree RSS**, and writes **633.6 MiB logical payload bytes into DSH_HOME** (**911.7 MiB logical cold isolated footprint including npm cache**). The generated payload generation is byte/file-count identical to fleet45 (639785339 bytes, 32625 files), and the report shape is identical (614 packages, 1306 scanned files, 2612 compiled files, 59 externals). The requested entry set broadened from 129 to 172, but the materializer still scans the installation-wide dependency closure, so the same entire payload is produced.

Reproduction: launch candidate `dsh-gpui` with fresh `HOME`/`DSH_HOME`/`DSH_DESKTOP_INSTANCE_DIR`/`NPM_CONFIG_CACHE` exactly as in `exact-commands.txt`; sample the process tree for 105 seconds.

Evidence: `analysis.json`, `rss-samples.jsonl`, `payload-summary.json`, `process-summary.json`, `static-oracle-comparison.md`, `static-source-excerpts.txt`.

### DEFECT-2 — high — fleet45 overlap: residual and worsened

The retained Node compatibility worker still dominates steady-state memory and has no heap bound: **202.2 MiB**, **55.8%** of the **362.7 MiB** steady process tree. This is 33.9 MiB worse than fleet45's worker and the steady tree is 57.2 MiB worse. Exact-candidate grep finds no `--max-old-space-size`/heap limit.

The regression is mechanically attributable at least in part to composition/lifecycle changes: the fleet45 desktop replacement plane is deleted, 43 `dsh-client-ui-*` rows were added to explicit legacy admissions (138→181 admissions; 129→172 measured materializer entries), and the candidate Node bridge removed the fleet45 metadata/activation split, metadata retirement, and idle reaping in favor of one persistent lazy worker. The one-pid observation is therefore a design change, not an improvement in memory footprint.

Reproduction: same launch; inspect samples after materialization completes. Worker pid 19854 is stable at 207072 KiB from 11:01:44 through measurement end.

Evidence: `analysis.json`, `rss-samples.jsonl`, `processes-seen.json`, `process-summary.json`, `admission-diff.json`, `static-oracle-comparison.md`.

### DEFECT-3 — medium — new at 6839679c: payload report transport regresses from small durable-file envelope to full stdout JSON

fleet45 explicitly avoided depending on a long Node stdout line: `runtime_boot.rs:388-408` read a small stdout envelope and then loaded the durable report file because macOS pipe delivery had truncated a 64 KiB line in `Command::output`. At candidate 6839679c, `legacy-payload-materializer.mjs:347-350` and `:496` print the complete report JSON to stdout on both cached and fresh paths, while `profile_resolution.rs:323-330` parses that stdout line directly and never reads the report-path envelope. This reintroduces unnecessary full-report serialization/buffering through Node stdout and Rust `Command::output` plus the previously documented pipe fragility. The measured first launch parsed successfully, so this is a source-proven robustness/memory regression rather than a boot failure in this run.

Reproduction: compare exact candidate source lines above with fleet45 `runtime_boot.rs:388-408`; or launch once to create a payload and inspect the materializer cache/fresh output protocol. Static diff is sufficient because the behavior is explicit in both source revisions.

Evidence: `static-oracle-comparison.md`, `static-source-excerpts.txt`.

## Non-defect confirmations

- No accidental worker restart loop: exactly one node-worker pid (19854) across 101 samples; simultaneous node-worker peak 1. This differs from fleet45's designed two-pid metadata/activation split because the candidate removed that split.
- No idle leak signal in the final 45 samples: tree growth 272 KiB, within noise.
- Process-tree cleanup: all observed pids (15883, 15912, 15921, 16214, 19854) dead in post-cleanup verification; isolated root deleted. The measurement script's immediate zombie check still saw shell pid 15883 after SIGTERM, but `launch-meta.json` records returncode -15 and later `kill(pid,0)` verification finds none alive (`post-cleanup-verification.txt`).
- Candidate memory remediation did land for bridge serialization: 32 MiB frame cap and sanitized plain-data projections are present (`node_worker.rs:44-50`, `249-301`, `5150-5197`). That addresses multi-GiB serialization explosions but does not fix the lane's npm/payload or steady-worker defects.

## Pass/fail matrix

| check | result |
|---|---|
| binary freshness and hash/mtime match | pass |
| runtime lock serialization | pass |
| exact-source static inspection | pass |
| first-launch payload memory spike | fail — 913.3 MiB tree peak |
| first-launch payload disk footprint | fail — 633.6 MiB DSH_HOME logical, 911.7 MiB isolated incl npm cache |
| oracle prepared-runtime/system-node parity | fail — system node/npm and runtime compilation/install remain |
| payload scoped only to live GPUI rows | fail — installation-wide closure; admissions/entries broadened |
| steady Node memory attribution | fail — 202.2 MiB worker, 55.8% of 362.7 MiB tree, no heap bound |
| payload report stdout transport | fail — new full-report stdout regression |
| accidental worker restart loop | pass — none observed |
| idle leak in final 45 samples | pass — no meaningful growth |
| process-tree cleanup | pass |
| second-launch cached payload runtime behavior | not run |

## Oracle references

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127`: bundled Node/pnpm, complete core production tree, no shared executable state.
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`: installation bundles first; profile `node_modules` only for out-of-tree plugins.
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`: missing built runtime is a checkout preparation error.

See `static-oracle-comparison.md` for exact candidate file/line references and the fleet45 delta.
