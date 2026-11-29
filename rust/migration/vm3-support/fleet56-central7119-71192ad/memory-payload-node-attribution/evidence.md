# fleet56 memory-payload-node-attribution — evidence

Candidate: `71192adb8480ad4c6102f808a241edc620829e61` (direct central `gpui-rust-rewrite` snapshot).

Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness — pass

- Manifest `/Users/devin/dsh-fleet56-runtime/build-manifest.json`: `candidate_commit` exactly `71192adb8480ad4c6102f808a241edc620829e61`, `built_at` `2026-11-29T13:05:31.842708+00:00` (`build-manifest.copy.json`).
- Verified before launch (`binary-prelaunch-verification.txt`) and independently in `binary-verification.json`: both sha256 and sizes match the manifest.
- Launch `2026-11-29T13:12:07.144755Z`; screenshot `2026-11-29T13:12:42.506408Z`; measurement end `2026-11-29T13:13:52.362963Z` — all after the binary build.
- `/Users/devin/dsh-central-baea` was detached at exactly the candidate when checked (`source-checkout-verification.txt`).

## Runtime serialization — pass

- Atomic mkdir lock `/tmp/dsh56-runtime-lock` was acquired by this lane only after waiting without stealing; owner/pid files were written inside it. It was released only after measurement termination and isolated-state deletion (`lock-wait.log`).

## Runtime measurement method

Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet56-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3 (`host-node-environment.json`). `screenshot-boot.png` confirms the GPUI window reached the preview notice/boot surface.

## Runtime numbers at 71192adb, compared with fleet55 baseline at 973e2052

| metric | fleet56 71192adb | fleet55 baseline 973e2052 | verdict |
|---|---:|---:|---|
| process-tree peak RSS | 944240 KiB = **922.1 MiB** | 943.0 MiB | residual; delta -20.9 MiB |
| npm-install peak RSS | 649120 KiB = **633.9 MiB** | 640.4 MiB | residual |
| node-materializer peak RSS | 490656 KiB = **479.2 MiB** | 477.9 MiB | residual |
| tree steady/last RSS | 378544 KiB = **369.7 MiB** | 368.5 MiB | residual; delta 1.1 MiB |
| node worker steady RSS | 207936 KiB = **203.1 MiB** | 206.6 MiB | residual; delta -3.5 MiB |
| node worker share of steady tree | **54.9%** | 56.1% | residual |
| requested materializer entries | 172 | 172 | unchanged |
| payload report shape | {"compiledFiles": 2612, "externals": 59, "key": "0fbfbaab0731e7a9442e6a3a", "missing": 0, "packages": 614, "scannedFiles": 1306} | {"compiledFiles": 2612, "externals": 59, "key": "0fbfbaab0731e7a9442e6a3a", "missing": 0, "packages": 614, "scannedFiles": 1306} | identical |
| generated payload generation bytes/files | 639785339 bytes, 32625 files | 639785339 bytes, 32625 files | identical |
| DSH_HOME logical bytes | 664344524 = **633.6 MiB** | 633.6 MiB | residual |
| isolated root logical bytes incl cold npm cache | 955935435 = **911.7 MiB** | 911.7 MiB | residual |
| node worker pids / simultaneous peak | 1 / 1 | 1 / 1 | no restart loop |
| final-45-sample idle growth | 0 KiB | -4064 KiB | no meaningful leak signal |

Peak composition at `2026-11-29T13:12:18.421784Z`: dsh-gpui 85376 KiB + dsh-host 15664 KiB + node-materializer 194080 KiB + npm-install 649120 KiB = 944240 KiB (`analysis.json`, `rss-samples.jsonl`).

## Defects

### DEFECT-1 — high — fleet45 overlap: residual_mechanism_unchanged_from_fleet55_still_present_at_71192adb

First-launch legacy payload materialization still uses system node/npm, peaks at 922.1 MiB process-tree RSS, and writes 633.6 MiB logical payload bytes into DSH_HOME (911.7 MiB logical cold isolated footprint including npm cache)

Reproduction: Launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE exactly as in exact-commands.txt and sample the process tree for 105 seconds.

Evidence: `analysis.json`, `rss-samples.jsonl`, `payload-summary.json`, `process-summary.json`, `static-oracle-comparison.md`, `static-source-excerpts.txt`.

### DEFECT-2 — high — fleet45 overlap: residual_still_worse_than_fleet45

Retained Node compatibility worker still dominates steady-state memory at 203.1 MiB (54.9% of a 369.7 MiB tree) with no heap bound

Reproduction: Same isolated launch; inspect samples after materialization completes. Worker pid(s) [42290] remain through measurement end.

Evidence: `analysis.json`, `rss-samples.jsonl`, `processes-seen.json`, `process-summary.json`, `admission-diff.json`, `static-oracle-comparison.md`.

### DEFECT-3 — medium — fleet45 overlap: new_in_fleet53_relative_to_fleet45_still_residual_at_71192adb

Payload report transport still sends the complete report JSON over Node stdout instead of fleet45's small durable-file envelope

Reproduction: Compare exact candidate legacy-payload-materializer.mjs:347-350/:496 and profile_resolution.rs:323-330 with fleet45 runtime_boot.rs:388-408; static diff is sufficient.

Evidence: `static-oracle-comparison.md`, `static-source-excerpts.txt`.

## Non-defect confirmations

- Accidental worker restart loop: pass_none_observed; observed pids [42290], simultaneous peak 1.
- Idle leak signal in final 45 samples: 0 KiB growth.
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
| payload report stdout transport | fail_residual_from_fleet55_new_in_fleet53_vs_fleet45 |
| accidental worker restart loop | pass_none_observed |
| idle leak in final 45 samples | pass_no_meaningful_growth |
| process-tree cleanup | pass |
| second-launch cached payload runtime behavior | not_run |

## Oracle references

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127`
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`

See `static-oracle-comparison.md` for exact candidate file/line references and the fleet55/fleet45 delta.
