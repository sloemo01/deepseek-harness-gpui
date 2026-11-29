# fleet54 memory-payload-node-attribution — evidence

Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (direct central `gpui-rust-rewrite` snapshot).
Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness — pass

- Manifest `/Users/devin/dsh-fleet54-runtime/build-manifest.json`: `candidate_commit` exactly `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, `built_at` `2026-11-29T11:33:17.537254+00:00` (`build-manifest.copy.json`).
- Verified before launch (`binary-prelaunch-verification.txt`) and independently after launch in `binary-verification.json`:
  - `dsh` sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size 59126688, manifest match.
  - `dsh-gpui` sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size 59442784, manifest match.
  - both mtimes `2026-11-29T11:33:17` as recorded in the manifest.
- Launch `2026-11-29T11:33:59.847857Z`; screenshot `2026-11-29T11:34:35.603927Z`; measurement end `2026-11-29T11:35:45.381350Z` — all after the binary build.
- `/Users/devin/dsh-central-baea`, the source checkout discovered by the candidate launcher, was detached at exactly `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` when checked (`source-checkout-verification.txt`).

## Runtime serialization — pass

- Atomic mkdir lock `/tmp/dsh54-runtime-lock` was acquired by this lane at `2026-11-29T11:33:59Z` and released at `2026-11-29T11:36:04Z` after process-tree termination and isolated-state deletion (`lock-wait.log`).
- Owner/pid files were written inside the lock. The lock was never stolen. A later occupant (`right-sidebar-start-cards-residual`) acquired it only after this lane's cleanup end and was not touched.

## Runtime measurement method

Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet54-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3 (`host-node-environment.json`). The measured Host argv was `/Users/devin/dsh-fleet54-runtime/dsh desktop-host /Users/devin/dsh-central-baea ...` (`process-summary.json`). `screenshot-boot.png` confirms the GPUI window reached the preview notice.

## Runtime numbers at 4e9cc501, compared with fleet53 at 6839679c

| metric | fleet54 4e9cc501 | fleet53 6839679c | verdict |
|---|---:|---:|---|
| process-tree peak RSS | 988544 KiB = **965.4 MiB** at 11:34:14.417Z | 913.3 MiB | residual; measured 52.1 MiB worse |
| npm-install peak RSS | 678336 KiB = **662.4 MiB** | 611.3 MiB | residual, still dominant; measured 51.2 MiB worse |
| node-materializer peak RSS | 488864 KiB = **477.4 MiB** | 478.0 MiB | residual, essentially unchanged |
| tree steady/last RSS | 370928 KiB = **362.2 MiB** | 362.7 MiB | residual/unchanged; 2.41x a 150 MiB budget |
| node worker steady RSS | 207680 KiB = **202.8 MiB** | 202.2 MiB | residual/worsened by 0.6 MiB |
| node worker share of steady tree | **56.0%** | 55.8% | residual/worsened |
| dsh-gpui steady RSS | 94912 KiB = 92.7 MiB | 93.3 MiB | unchanged within noise |
| dsh-host steady RSS | 68336 KiB = 66.7 MiB | 67.1 MiB | unchanged within noise |
| requested materializer entries | **172** | 172 | unchanged |
| payload report shape | 614 packages, 1306 scanned files, 2612 compiled files, 59 externals, 0 missing | identical | unchanged |
| generated payload generation bytes/files | 639785339 bytes, 32625 files | 639785339 bytes, 32625 files | byte/file-count identical |
| DSH_HOME logical bytes | 664344380 = **633.6 MiB** | 664344304 = 633.6 MiB | residual/unchanged |
| legacy payload logical bytes | 664160033 = **633.4 MiB** | 664160033 = 633.4 MiB | byte-identical |
| isolated root logical bytes incl cold npm cache | 955934959 = **911.7 MiB** | 955934873 = 911.7 MiB | residual/unchanged |
| npm cache logical bytes | 291590579 = **278.1 MiB** | 291590569 = 278.1 MiB | residual/unchanged |
| node worker pids / simultaneous peak | 1 / 1 | 1 / 1 | unchanged; no restart loop |
| final-45-sample idle growth | 0 KiB | 272 KiB | no meaningful leak signal |
| measured process cleanup | all observed pids dead | all dead | pass |

Peak composition at `2026-11-29T11:34:14.417287Z`: npm-install 678336 KiB + node-materializer 210080 KiB + dsh-gpui 84864 KiB + dsh-host 15264 KiB = 988544 KiB. First-launch payload materialization with system node/npm still dominates boot memory (`analysis.json`, `rss-samples.jsonl`).

The npm/memory increase versus fleet53 is a measured runtime worsening, not a claim that the materializer source changed: the materializer/profile-resolution/inventory files are byte-identical between the two candidates (`static-source-identity.json`).

## Defects

### DEFECT-1 — high — fleet45 overlap: residual; measured RSS worsened versus fleet53, disk/mechanism unchanged

First-launch legacy payload materialization still uses system `node`/`npm`, peaks at **965.4 MiB process-tree RSS**, and writes **633.6 MiB logical payload bytes into DSH_HOME** (**911.7 MiB logical cold isolated footprint including npm cache**). The generated payload generation is byte/file-count identical to fleet53 (639785339 bytes, 32625 files), and the report shape is identical (614 packages, 1306 scanned files, 2612 compiled files, 59 externals). The requested entry set remains 172. The materializer still scans the installation-wide dependency closure, so the entire payload is produced even though GPUI only surfaces a subset live.

Reproduction: launch candidate `dsh-gpui` with fresh `HOME`/`DSH_HOME`/`DSH_DESKTOP_INSTANCE_DIR`/`NPM_CONFIG_CACHE` exactly as in `exact-commands.txt`; sample the process tree for 105 seconds.

Evidence: `analysis.json`, `rss-samples.jsonl`, `payload-summary.json`, `process-summary.json`, `static-oracle-comparison.md`, `static-source-excerpts.txt`.

### DEFECT-2 — high — fleet45 overlap: residual and still worse than fleet45

The retained Node compatibility worker still dominates steady-state memory and has no heap bound: **202.8 MiB**, **56.0%** of the **362.2 MiB** steady process tree. Versus fleet45 this remains about 34.5 MiB worse for the worker and 56.7 MiB worse for the steady tree. Exact-candidate grep finds no `--max-old-space-size`/heap limit.

The composition/lifecycle regression context is unchanged: the fleet45 desktop replacement plane remains absent, explicit legacy admissions remain broadened by 43 client-ui rows versus fleet45, and the candidate keeps one lazy worker in `worker: Mutex<Option<WorkerProcess>>` (`node_worker.rs:104-117`) with shutdown at bridge shutdown (`node_worker.rs:1281-1294`) rather than fleet45's metadata/activation split and idle reaping. The post-fleet53 native agent-plane sharing/scoped-reference work did not alter this lane-relevant topology or measured footprint.

Reproduction: same launch; inspect samples after materialization completes. Worker pid 1190 is stable at 207680 KiB through measurement end.

Evidence: `analysis.json`, `rss-samples.jsonl`, `processes-seen.json`, `process-summary.json`, `admission-diff.json`, `static-oracle-comparison.md`.

### DEFECT-3 — medium — new in fleet53 relative to fleet45, still residual/stale at 4e9cc501: full payload report JSON returns over stdout

fleet45 explicitly avoided depending on a long Node stdout line: it read a small stdout envelope and then loaded the durable report file because macOS pipe delivery had truncated a 64 KiB line in `Command::output`. At candidate 4e9cc501, `legacy-payload-materializer.mjs:347-350` and `:496` print the complete report JSON to stdout on both cached and fresh paths, while `profile_resolution.rs:323-330` parses that stdout line directly and never reads the report-path envelope. This remains unnecessary full-report serialization/buffering through Node stdout and Rust `Command::output` plus the previously documented pipe fragility. The measured first launch parsed successfully, so this is a source-proven robustness/memory regression rather than a boot failure in this run.

Reproduction: compare exact candidate source lines above with fleet45 `runtime_boot.rs:388-408`; or launch once to create a payload and inspect the materializer cache/fresh output protocol. Static diff is sufficient because the behavior is explicit in both source revisions.

Evidence: `static-oracle-comparison.md`, `static-source-excerpts.txt`.

## Non-defect confirmations

- No accidental worker restart loop: exactly one node-worker pid (1190) across 101 samples; simultaneous node-worker peak 1.
- No idle leak signal in the final 45 samples: tree growth 0 KiB.
- Process-tree cleanup: all observed pids (1190, 92878, 92887, 92894, 92901, 92985) dead in explicit post-release verification; isolated root deleted (`post-cleanup-verification.txt`). The measurement script's immediate zombie check still saw shell pid 92878 after SIGTERM, but `launch-meta.json` records returncode -15 and later `kill(pid,0)` verification finds none alive.
- Candidate memory remediation remains present for bridge serialization: 32 MiB frame cap and sanitized plain-data projections (`node_worker.rs:44-50`, `276-301`, `5303-5360`). That addresses multi-GiB serialization explosions but does not fix the lane's npm/payload or steady-worker defects.

## Pass/fail matrix

| check | result |
|---|---|
| binary freshness and hash/mtime match | pass |
| runtime lock serialization | pass |
| exact-source static inspection | pass |
| first-launch payload memory spike | fail — 965.4 MiB tree peak |
| first-launch payload disk footprint | fail — 633.6 MiB DSH_HOME logical, 911.7 MiB isolated incl npm cache |
| oracle prepared-runtime/system-node parity | fail — system node/npm and runtime compilation/install remain |
| payload scoped only to live GPUI rows | fail — installation-wide closure; 172 requested entries and 614-package report |
| steady Node memory attribution | fail — 202.8 MiB worker, 56.0% of 362.2 MiB tree, no heap bound |
| payload report stdout transport | fail — fleet53 stdout regression remains |
| accidental worker restart loop | pass — none observed |
| idle leak in final 45 samples | pass — no growth |
| process-tree cleanup | pass |
| second-launch cached payload runtime behavior | not run |

## Oracle references

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127`: bundled Node/pnpm, complete core production tree, no shared executable state.
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`: installation bundles first; profile `node_modules` only for out-of-tree plugins.
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`: missing built runtime is a checkout preparation error.

See `static-oracle-comparison.md` for exact candidate file/line references and the fleet53/fleet45 delta.
