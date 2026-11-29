# fleet58 memory-payload-node-attribution — evidence

Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (direct central `gpui-rust-rewrite` snapshot).

Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness — pass

- Manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json`: `candidate_commit` exactly `725e33f29b3c3e336fa9aade145c7de68d95701b`, `built_at` `2026-11-29T14:26:27.184922+00:00` (`build-manifest.copy.json`).
- Verified before launch (`binary-prelaunch-verification.txt`) and independently in `binary-verification.json`: sha256, sizes, and mtimes match the manifest.
- Launch `2026-11-29T14:38:38.266862Z`; screenshot `2026-11-29T14:39:13.975632Z`; measurement end `2026-11-29T14:40:24.009043Z` — all after the binary build.
- `/Users/devin/dsh-central-baea` was detached at exactly the candidate when checked (`source-checkout-verification.txt`).

## Runtime serialization — pass

- Atomic mkdir lock `/tmp/dsh58-runtime-lock` was acquired by this lane only after waiting without stealing; owner/pid files were written inside it. It was released only after measurement termination and isolated-state deletion (`lock-wait.log`).

## Runtime measurement method

Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet58-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3 (`host-node-environment.json`). `screenshot-boot.png` confirms whether the GPUI window reached boot.

## Runtime numbers at 725e33f2, compared with fleet57 baseline at 4265dcae

| metric | fleet58 725e33f2 | fleet57 baseline 4265dcae | verdict |
|---|---:|---:|---|
| process-tree peak RSS | 998448 KiB = **975.0 MiB** | 968.2 MiB | residual; delta 6.8 MiB |
| npm-install peak RSS | 688800 KiB = **672.7 MiB** | 665.4 MiB | residual |
| node-materializer peak RSS | 489296 KiB = **477.8 MiB** | 458.2 MiB | residual |
| tree steady/last RSS | 376880 KiB = **368.0 MiB** | 371.0 MiB | residual; delta -3.0 MiB |
| node worker steady RSS | 207728 KiB = **202.9 MiB** | 205.2 MiB | residual; delta -2.3 MiB |
| node worker share of steady tree | **55.1%** | 55.3% | residual |
| requested materializer entries | 171 | 171 | unchanged |
| payload report shape | {"compiledFiles": 2612, "externals": 59, "key": "d1d6fde956ba7769e3b77646", "missing": 0, "packages": 614, "scannedFiles": 1306} | {"compiledFiles": 2612, "externals": 59, "key": "d1d6fde956ba7769e3b77646", "missing": 0, "packages": 614, "scannedFiles": 1306} | shape and generation key identical |
| generated payload generation bytes/files | 639786267 bytes, 32625 files | 639786267 bytes, 32625 files | identical |
| DSH_HOME logical bytes | 664345410 = **633.6 MiB** | 633.6 MiB | residual |
| isolated root logical bytes incl cold npm cache | 955935965 = **911.7 MiB** | 911.7 MiB | residual |
| node worker pids / simultaneous peak | 1 / 1 | 1 / 1 | no restart loop |
| final-45-sample idle growth | 16 KiB | 16 KiB | no meaningful leak signal |

`@deepseek-ai/dsh-client-remote-connection` remains absent from explicit admissions (`admission-diff.json`) but is still present in the materialized workspace package closure (`remote_connection_still_materialized_despite_admission_removal=true` in `result.json`). The payload key and generation bytes are exactly the fleet57 values because the TypeScript package inputs did not change (`payload-summary.json`).


Peak composition at `2026-11-29T14:38:47.639621Z`: dsh-gpui 84880 KiB + dsh-host 15472 KiB + node-materializer 209296 KiB + npm-install 688800 KiB = 998448 KiB (`analysis.json`, `rss-samples.jsonl`).

## Defects

### DEFECT-1 — high — fleet45 overlap: residual_mechanism_still_present_at_725e33f2

First-launch legacy payload materialization still uses system node/npm, peaks at 975.0 MiB process-tree RSS, and writes 633.6 MiB logical payload bytes into DSH_HOME (911.7 MiB logical cold isolated footprint including npm cache)

Reproduction: Launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE exactly as in exact-commands.txt and sample the process tree for 105 seconds.

Evidence: `analysis.json`, `rss-samples.jsonl`, `payload-summary.json`, `process-summary.json`, `static-oracle-comparison.md`, `static-source-excerpts.txt`.

### DEFECT-2 — high — fleet45 overlap: residual_still_worse_than_fleet45

Retained Node compatibility worker still dominates steady-state memory at 202.9 MiB (55.1% of a 368.0 MiB tree) with no heap bound

Reproduction: Same isolated launch; inspect samples after materialization completes. Worker pid(s) [53148] remain through measurement end.

Evidence: `analysis.json`, `rss-samples.jsonl`, `processes-seen.json`, `process-summary.json`, `admission-diff.json`, `static-oracle-comparison.md`.

### DEFECT-3 — medium — fleet45 overlap: new_in_fleet53_relative_to_fleet45_still_residual_at_725e33f2

Payload report transport still sends the complete report JSON over Node stdout instead of fleet45's small durable-file envelope

Reproduction: Compare exact candidate legacy-payload-materializer.mjs:347-350/:496 and profile_resolution.rs:323-330 with fleet45 runtime_boot.rs:388-408; static diff is sufficient.

Evidence: `static-oracle-comparison.md`, `static-source-excerpts.txt`, `fleet45-report-envelope-excerpt.txt`.

## Non-defect confirmations

- Accidental worker restart loop: pass_none_observed; observed pids [53148], simultaneous peak 1.
- Idle leak signal in final 45 samples: 16 KiB growth.
- Process-tree cleanup: pass; details in `launch-meta.json` and `post-cleanup-verification.txt`.
- Candidate memory remediation remains present for bridge serialization: 32 MiB frame cap and sanitized plain-data projections (`node_worker.rs:44-50`, `286-308`, `5460-5510`). That does not fix the lane defects.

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
| payload report stdout transport | fail_residual_from_fleet57_new_in_fleet53_vs_fleet45 |
| accidental worker restart loop | pass_none_observed |
| idle leak in final 45 samples | pass_no_meaningful_growth |
| process-tree cleanup | pass |
| second-launch cached payload runtime behavior | not_run |

## Oracle references

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127`
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`

See `static-oracle-comparison.md` for exact candidate file/line references and the fleet57/fleet45 delta.
