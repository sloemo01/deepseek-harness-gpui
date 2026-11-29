# fleet55 memory-payload-node-attribution — evidence

Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (direct central `gpui-rust-rewrite` snapshot).

Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness — pass

- Manifest `/Users/devin/dsh-fleet55-runtime/build-manifest.json`: `candidate_commit` exactly `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, `built_at` `2026-11-29T12:16:25.255056+00:00` (`build-manifest.copy.json`).
- Verified before launch (`binary-prelaunch-verification.txt`) and independently in `binary-verification.json`: both sha256 and sizes match the manifest.
- Launch `2026-11-29T12:26:09.550190Z`; screenshot `2026-11-29T12:26:45.077065Z`; measurement end `2026-11-29T12:27:54.839386Z` — all after the binary build.
- `/Users/devin/dsh-central-baea` was detached at exactly the candidate when checked (`source-checkout-verification.txt`).

## Runtime serialization — pass

- Atomic mkdir lock `/tmp/dsh55-runtime-lock` was acquired by this lane at `2026-11-29T12:26:09Z` only after waiting without stealing; owner/pid files were written inside it. It was released at `2026-11-29T12:28:14Z` only after measurement termination and isolated-state deletion (`lock-wait.log`).

## Runtime measurement method

Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet55-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3 (`host-node-environment.json`). `screenshot-boot.png` confirms the GPUI window reached the preview notice/boot surface.

## Runtime numbers at 973e2052, compared with fleet54 at 4e9cc501

| metric | fleet55 973e2052 | fleet54 4e9cc501 | verdict |
|---|---:|---:|---|
| process-tree peak RSS | 965648 KiB = **943.0 MiB** | 965.4 MiB | residual; delta -22.4 MiB |
| npm-install peak RSS | 655760 KiB = **640.4 MiB** | 662.4 MiB | residual |
| node-materializer peak RSS | 489376 KiB = **477.9 MiB** | 477.4 MiB | residual |
| tree steady/last RSS | 377392 KiB = **368.5 MiB** | 362.2 MiB | residual; delta 6.3 MiB |
| node worker steady RSS | 211552 KiB = **206.6 MiB** | 202.8 MiB | residual; delta 3.8 MiB |
| node worker share of steady tree | **56.1%** | 56.0% | residual |
| requested materializer entries | 172 | 172 | unchanged |
| payload report shape | {"compiledFiles": 2612, "externals": 59, "key": "0fbfbaab0731e7a9442e6a3a", "missing": 0, "packages": 614, "scannedFiles": 1306} | {"compiledFiles": 2612, "externals": 59, "key": "0fbfbaab0731e7a9442e6a3a", "missing": 0, "packages": 614, "scannedFiles": 1306} | identical |
| generated payload generation bytes/files | 639785339 bytes, 32625 files | 639785339 bytes, 32625 files | identical |
| DSH_HOME logical bytes | 664344527 = **633.6 MiB** | 633.6 MiB | residual |
| isolated root logical bytes incl cold npm cache | 955935085 = **911.7 MiB** | 911.7 MiB | residual |
| node worker pids / simultaneous peak | 1 / 1 | 1 / 1 | no restart loop |
| final-45-sample idle growth | -4064 KiB | 0 KiB | no meaningful leak signal |

Peak composition at `2026-11-29T12:26:18.957973Z`: dsh-gpui 85312 KiB + dsh-host 15632 KiB + node-materializer 208944 KiB + npm-install 655760 KiB = 965648 KiB (`analysis.json`, `rss-samples.jsonl`).

## Defects

### DEFECT-1 — high — fleet45 overlap: residual_mechanism_unchanged_disk_identical_peak_approximately_fleet45

First-launch legacy payload materialization still uses system node/npm, peaks at 943.0 MiB process-tree RSS, and writes 633.6 MiB logical payload bytes into DSH_HOME (911.7 MiB logical cold isolated footprint including npm cache)

Reproduction: Launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE exactly as in exact-commands.txt and sample the process tree for 105 seconds.

Evidence: `analysis.json`, `rss-samples.jsonl`, `payload-summary.json`, `process-summary.json`, `static-oracle-comparison.md`, `static-source-excerpts.txt`.

### DEFECT-2 — high — fleet45 overlap: residual_and_worse_than_fleet45_worker_plus_38_3_mib

Retained Node compatibility worker still dominates steady-state memory at 206.6 MiB (56.1% of a 368.5 MiB tree) with no heap bound

Reproduction: Same isolated launch; inspect samples after materialization completes. Worker pid(s) [62556] remain through measurement end.

Evidence: `analysis.json`, `rss-samples.jsonl`, `processes-seen.json`, `process-summary.json`, `admission-diff.json`, `static-oracle-comparison.md`.

### DEFECT-3 — medium — fleet45 overlap: new_in_fleet53_relative_to_fleet45_still_residual_at_973e2052

Payload report transport still sends the complete report JSON over Node stdout instead of fleet45's small durable-file envelope

Reproduction: Compare exact candidate legacy-payload-materializer.mjs:347-350/:496 and profile_resolution.rs:323-330 with fleet45 runtime_boot.rs:388-408; static diff is sufficient.

Evidence: `static-oracle-comparison.md`, `static-source-excerpts.txt`.

## Non-defect confirmations

- Accidental worker restart loop: pass_none_observed; observed pids [62556], simultaneous peak 1.
- Idle leak signal in final 45 samples: -4064 KiB growth.
- Process-tree cleanup: pass; details in `launch-meta.json` and `post-cleanup-verification.txt` when present.
- Candidate memory remediation remains present for bridge serialization: 32 MiB frame cap and sanitized plain-data projections (`node_worker.rs:44-50`, `276-301`, `5303-5360`). That does not fix the lane defects.

## Pass/fail matrix

| check | result |
|---|---|
| binary freshness and hash/mtime match | pass |
| runtime lock serialization | pass |
| exact-source static inspection | pass |
| first-launch payload memory spike | fail |
| first-launch payload disk footprint | fail |
| oracle prepared-runtime/system-node parity | fail |
| payload scoped only to live GPUI rows | fail |
| steady Node memory attribution | fail |
| payload report stdout transport | fail_residual_from_fleet54_new_in_fleet53_vs_fleet45 |
| accidental worker restart loop | pass_none_observed |
| idle leak in final 45 samples | pass_no_meaningful_growth |
| process-tree cleanup | pass |
| second-launch cached payload runtime behavior | not_run |

## Oracle references

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127`
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`

See `static-oracle-comparison.md` for exact candidate file/line references and the fleet54/fleet45 delta.
