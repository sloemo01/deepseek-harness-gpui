# fleet57 memory-payload-node-attribution — evidence

Candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (direct central `gpui-rust-rewrite` snapshot).

Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness — pass

- Manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json`: `candidate_commit` exactly `4265dcaee0524760e053106a80a1dab890e3831f`, `built_at` `2026-11-29T13:44:49.602918+00:00` (`build-manifest.copy.json`).
- Verified before launch (`binary-prelaunch-verification.txt`) and independently in `binary-verification.json`: sha256, sizes, and mtimes match the manifest.
- Launch `2026-11-29T13:52:22.487067Z`; screenshot `2026-11-29T13:52:58.010024Z`; measurement end `2026-11-29T13:54:08.105936Z` — all after the binary build.
- `/Users/devin/dsh-central-baea` was detached at exactly the candidate when checked (`source-checkout-verification.txt`).

## Runtime serialization — pass

- Atomic mkdir lock `/tmp/dsh57-runtime-lock` was acquired by this lane only after waiting without stealing; owner/pid files were written inside it. It was released only after measurement termination and isolated-state deletion (`lock-wait.log`). An earlier waiter from this same lane was terminated before acquisition solely to correct the recorded launch path; it never owned the lock.

## Runtime measurement method

Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet57-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3 (`host-node-environment.json`). `screenshot-boot.png` confirms whether the GPUI window reached boot.

## Runtime numbers at 4265dcae, compared with fleet56 baseline at 71192adb

| metric | fleet57 4265dcae | fleet56 baseline 71192adb | verdict |
|---|---:|---:|---|
| process-tree peak RSS | 991488 KiB = **968.2 MiB** | 922.1 MiB | residual; delta 46.1 MiB |
| npm-install peak RSS | 681328 KiB = **665.4 MiB** | 633.9 MiB | residual |
| node-materializer peak RSS | 469232 KiB = **458.2 MiB** | 479.2 MiB | residual |
| tree steady/last RSS | 379904 KiB = **371.0 MiB** | 369.7 MiB | residual; delta 1.3 MiB |
| node worker steady RSS | 210112 KiB = **205.2 MiB** | 203.1 MiB | residual; delta 2.1 MiB |
| node worker share of steady tree | **55.3%** | 54.9% | residual |
| requested materializer entries | 171 | 172 | changed |
| payload report shape | {"compiledFiles": 2612, "externals": 59, "key": "d1d6fde956ba7769e3b77646", "missing": 0, "packages": 614, "scannedFiles": 1306} | {"compiledFiles": 2612, "externals": 59, "key": "0fbfbaab0731e7a9442e6a3a", "missing": 0, "packages": 614, "scannedFiles": 1306} | shape identical; generation key changed |
| generated payload generation bytes/files | 639786267 bytes, 32625 files | 639785339 bytes, 32625 files | changed |
| DSH_HOME logical bytes | 664345411 = **633.6 MiB** | 633.6 MiB | residual |
| isolated root logical bytes incl cold npm cache | 955935969 = **911.7 MiB** | 911.7 MiB | residual |
| node worker pids / simultaneous peak | 1 / 1 | 1 / 1 | no restart loop |
| final-45-sample idle growth | 16 KiB | 0 KiB | no meaningful leak signal |

Peak composition at `2026-11-29T13:52:32.966147Z`: dsh-gpui 85104 KiB + dsh-host 15536 KiB + node-materializer 209520 KiB + npm-install 681328 KiB = 991488 KiB (`analysis.json`, `rss-samples.jsonl`).

The one removed explicit admission did not remove that package from the payload: `@deepseek-ai/dsh-client-remote-connection` is absent from the 171 runtime `entries`, but still appears in the materialized report's workspace package list because the materializer scans the installation-wide dependency closure (`payload-summary.json`; static mechanism `legacy-payload-materializer.mjs:261-285`). The generation key changed to `d1d6fde956ba7769e3b77646`, while report shape remained 614 packages / 1306 scanned files / 2612 compiled files / 59 externals / 0 missing.

## Defects

### DEFECT-1 — high — fleet45 overlap: residual_mechanism_still_present_at_4265dcae_despite_one_admission_removal

First-launch legacy payload materialization still uses system node/npm, peaks at 968.2 MiB process-tree RSS, and writes 633.6 MiB logical payload bytes into DSH_HOME (911.7 MiB logical cold isolated footprint including npm cache)

Reproduction: Launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE exactly as in exact-commands.txt and sample the process tree for 105 seconds.

Evidence: `analysis.json`, `rss-samples.jsonl`, `payload-summary.json`, `process-summary.json`, `static-oracle-comparison.md`, `static-source-excerpts.txt`.

### DEFECT-2 — high — fleet45 overlap: residual_still_worse_than_fleet45

Retained Node compatibility worker still dominates steady-state memory at 205.2 MiB (55.3% of a 371.0 MiB tree) with no heap bound

Reproduction: Same isolated launch; inspect samples after materialization completes. Worker pid(s) [70666] remain through measurement end.

Evidence: `analysis.json`, `rss-samples.jsonl`, `processes-seen.json`, `process-summary.json`, `admission-diff.json`, `static-oracle-comparison.md`.

### DEFECT-3 — medium — fleet45 overlap: new_in_fleet53_relative_to_fleet45_still_residual_at_4265dcae

Payload report transport still sends the complete report JSON over Node stdout instead of fleet45's small durable-file envelope

Reproduction: Compare exact candidate legacy-payload-materializer.mjs:347-350/:496 and profile_resolution.rs:323-330 with fleet45 runtime_boot.rs:388-408; static diff is sufficient.

Evidence: `static-oracle-comparison.md`, `static-source-excerpts.txt`.

## Non-defect confirmations

- Accidental worker restart loop: pass_none_observed; observed pids [70666], simultaneous peak 1.
- Idle leak signal in final 45 samples: 16 KiB growth.
- Process-tree cleanup: pass; details in `launch-meta.json` and `post-cleanup-verification.txt` when present.
- Candidate memory remediation remains present for bridge serialization: 32 MiB frame cap and sanitized plain-data projections (`node_worker.rs:44-50`, `276-301`, `5337-5395`). That does not fix the lane defects.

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
| payload report stdout transport | fail_residual_from_fleet56_new_in_fleet53_vs_fleet45 |
| accidental worker restart loop | pass_none_observed |
| idle leak in final 45 samples | pass_no_meaningful_growth |
| process-tree cleanup | pass |
| second-launch cached payload runtime behavior | not_run |

## Oracle references

- `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127`
- `/Users/devin/repos/deepseek-harness/apps/cli/README.md:46`
- `/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50`

See `static-oracle-comparison.md` for exact candidate file/line references and the fleet56/fleet45 delta.
