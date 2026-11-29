# fleet60 memory-payload-node-attribution — evidence

Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (direct central `gpui-rust-rewrite` snapshot).

Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness — pass

- Manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json`: `candidate_commit` exactly `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, `built_at` `2026-11-29T15:20:18.665153+00:00` (`build-manifest.copy.json`).
- Verified before launch (`binary-prelaunch-verification.txt`) and independently in `binary-verification.json`: sha256, sizes, and mtimes match the manifest.
- Launch `2026-11-29T15:37:17.905986Z`; screenshot `2026-11-29T15:37:53.298866Z`; measurement end `2026-11-29T15:39:03.048781Z` — all after the binary build.
- `/Users/devin/dsh-central-baea` was detached at exactly the candidate when checked (`source-checkout-verification.txt`).

## Runtime serialization — pass

- Atomic mkdir lock `/tmp/dsh60-runtime-lock` was acquired by this lane only after waiting without stealing; owner/pid files were written inside it. It was released only after measurement termination and isolated-state deletion (`lock-wait.log`).

## Runtime measurement method

Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet60-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3 (`host-node-environment.json`). `screenshot-boot.png` records the booted window state.

## Runtime numbers at d6e23593, compared with fleet58 baseline at 725e33f2

| metric | fleet60 d6e23593 | fleet58 baseline 725e33f2 | verdict |
|---|---:|---:|---|
| process-tree peak RSS | 954656 KiB = **932.3 MiB** | 975.0 MiB | residual; delta -42.7 MiB |
| npm-install peak RSS | 645328 KiB = **630.2 MiB** | 672.7 MiB | residual |
| node-materializer peak RSS | 490912 KiB = **479.4 MiB** | 477.8 MiB | residual |
| tree steady/last RSS | 376512 KiB = **367.7 MiB** | 368.0 MiB | residual; delta -0.3 MiB |
| node worker steady RSS | 206928 KiB = **202.1 MiB** | 202.9 MiB | residual; delta -0.8 MiB |
| node worker share of steady tree | **55.0%** | 55.1% | residual |
| requested materializer entries | 171 | 171 | unchanged |
| payload report shape | {"compiledFiles": 2612, "externals": 59, "key": "fca1598b06715c9272f37d16", "missing": 0, "packages": 614, "scannedFiles": 1306} | {"compiledFiles": 2612, "externals": 59, "key": "d1d6fde956ba7769e3b77646", "missing": 0, "packages": 614, "scannedFiles": 1306} | shape identical; generation key changed |
| generated payload generation bytes/files | 639786787 bytes, 32625 files | 639786267 bytes, 32625 files | changed; delta 520 bytes |
| DSH_HOME logical bytes | 664345931 = **633.6 MiB** | 633.6 MiB | residual |
| isolated root logical bytes incl cold npm cache | 955936479 = **911.7 MiB** | 911.7 MiB | residual |
| node worker pids / simultaneous peak | 1 / 1 | 1 / 1 | no restart loop |
| final-45-sample idle growth | 48 KiB | 16 KiB | no meaningful leak signal |

`@deepseek-ai/dsh-client-remote-connection` remains absent from explicit admissions (`admission-diff.json`) but is still present in the materialized workspace package closure (`remote_connection_still_materialized_despite_admission_removal=true` in `result.json`).


Peak composition at `2026-11-29T15:37:27.287386Z`: dsh-gpui 84592 KiB + dsh-host 15488 KiB + node-materializer 209248 KiB + npm-install 645328 KiB = 954656 KiB (`analysis.json`, `rss-samples.jsonl`).

Independent same-fleet `memory-base-light` corroboration (`memory-base-light-corroboration.json`, not a substitute for this lane's measurement) also launched the exact fleet60 binary under the runtime lock and observed a 958.7 MiB startup peak with the same node-materializer/npm composition, payload key `fca1598b06715c9272f37d16`, 614 packages, 1,306 scanned files, 2,612 compiled files, 59 externals, and zero missing modules.

## Defects

### DEFECT-1 — high — fleet45 overlap: residual_mechanism_still_present_at_d6e23593

First-launch legacy payload materialization still uses system node/npm, peaks at 932.3 MiB process-tree RSS, and writes 633.6 MiB logical payload bytes into DSH_HOME (911.7 MiB logical cold isolated footprint including npm cache)

Reproduction: Launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE exactly as in exact-commands.txt and sample the process tree for 105 seconds.

Evidence: `analysis.json`, `rss-samples.jsonl`, `payload-summary.json`, `process-summary.json`, `static-oracle-comparison.md`, `static-source-excerpts.txt`.

### DEFECT-2 — high — fleet45 overlap: residual_at_d6e23593

Retained Node compatibility worker still dominates steady-state memory at 202.1 MiB (55.0% of a 367.7 MiB tree) with no heap bound

Reproduction: Same isolated launch; inspect samples after materialization completes. Worker pid(s) [54915] remain through measurement end.

Evidence: `analysis.json`, `rss-samples.jsonl`, `processes-seen.json`, `process-summary.json`, `admission-diff.json`, `static-oracle-comparison.md`.

### DEFECT-3 — medium — fleet45 overlap: new_in_fleet53_relative_to_fleet45_still_residual_at_d6e23593

Payload report transport still sends the complete report JSON over Node stdout instead of fleet45's small durable-file envelope

Reproduction: Compare exact candidate legacy-payload-materializer.mjs:347-350/:496 and profile_resolution.rs:323-330 with fleet45 runtime_boot.rs:388-408; static diff is sufficient.

Evidence: `static-oracle-comparison.md`, `static-source-excerpts.txt`, `fleet45-report-envelope-excerpt.txt`.

## Non-defect confirmations

- Accidental worker restart loop: pass_none_observed; observed pids [54915], simultaneous peak 1.
- Idle leak signal in final 45 samples: 48 KiB growth.
- Process-tree cleanup: pass; details in `launch-meta.json` and `post-cleanup-verification.txt`.
- Candidate memory remediation remains present for bridge serialization: 32 MiB frame cap and sanitized plain-data projections (`node_worker.rs:44-50`, `286-308`, `5465-5512`). That does not fix the lane defects.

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
| payload report stdout transport | fail_residual_from_fleet58_new_in_fleet53_vs_fleet45 |
| accidental worker restart loop | pass_none_observed |
| idle leak in final 45 samples | pass_no_meaningful_growth |
| process-tree cleanup | pass |
| second-launch cached payload runtime behavior | not_run |

## Oracle references

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127`
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`

See `static-oracle-comparison.md` for exact candidate file/line references and the fleet58/fleet45 delta.
