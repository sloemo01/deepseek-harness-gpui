# fleet58 memory-base-light evidence
Candidate commit: `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Runtime binary build time: `2026-11-29T14:26:27.184922+00:00`  
Launch time: `2026-11-29T14:28:15Z`  
Backend ready: `True` at `2026-11-29T14:28:33Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | 2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd | 2026-11-29T14:26:26.971022+00:00 | True |
| dsh-gpui | fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda | 2026-11-29T14:26:27.045220+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T14:28:26Z elapsed=10294ms total=954.0 MiB shell=82.6 MiB descendants=871.4 MiB processes=4 |
| quiescent first | 2026-11-29T14:28:49Z elapsed=33086ms total=389.1 MiB shell=94.0 MiB descendants=295.0 MiB processes=3 |
| quiescent last | 2026-11-29T14:29:17Z elapsed=61649ms total=389.1 MiB shell=94.0 MiB descendants=295.0 MiB processes=3 |
| quiescent peak | 2026-11-29T14:28:49Z elapsed=33086ms total=389.1 MiB shell=94.0 MiB descendants=295.0 MiB processes=3 |
| light-use peak | 2026-11-29T14:29:24Z elapsed=68293ms total=389.6 MiB shell=94.5 MiB descendants=295.0 MiB processes=3 |
| light-use final | 2026-11-29T14:29:48Z elapsed=92866ms total=389.6 MiB shell=94.6 MiB descendants=295.0 MiB processes=3 |

Timing events (UTC): `{"gate_finished": "2026-11-29T14:29:51Z", "isolated_profile_removed": "2026-11-29T14:29:55Z", "light_use_composer_screenshot": "2026-11-29T14:29:23Z", "light_use_driving_start": "2026-11-29T14:29:18Z", "light_use_end_screenshot": "2026-11-29T14:29:28Z", "lock_acquired": "2026-11-29T14:28:15Z", "lock_released_by_lane": "2026-11-29T14:29:55Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 44798 | 44795 | 82.6 | dsh-gpui | `/Users/devin/dsh-fleet58-runtime/dsh-gpui` |
| 44800 | 44798 | 15.0 | dsh | `/Users/devin/dsh-fleet58-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh58-memlight-profile/home/.dsh/profiles/desktop` |
| 44807 | 44800 | 203.7 | node | `node /tmp/dsh58-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh58-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payloa` |
| 45029 | 44807 | 652.7 | npm | `npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 node-addon-require-builtin@0.1.10 yaml@2.9.0 semver@7.8.5 resolve.ex` |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 44798 | 44795 | 94.0 | dsh-gpui | `/Users/devin/dsh-fleet58-runtime/dsh-gpui` |
| 44800 | 44798 | 70.5 | dsh | `/Users/devin/dsh-fleet58-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh58-memlight-profile/home/.dsh/profiles/desktop` |
| 45975 | 44800 | 224.5 | node | `node --import /tmp/dsh58-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im` |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 44798 | 44795 | 94.6 | dsh-gpui | `/Users/devin/dsh-fleet58-runtime/dsh-gpui` |
| 44800 | 44798 | 70.5 | dsh | `/Users/devin/dsh-fleet58-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh58-memlight-profile/home/.dsh/profiles/desktop` |
| 45975 | 44800 | 224.5 | node | `node --import /tmp/dsh58-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im` |


## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained backend Ready |
| boot_startup_peak_under_150mib | FAIL | startup peak 954.0 MiB at 2026-11-29T14:28:26Z (10294ms) vs 150 MiB budget |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 389.1 MiB and quiescent peak 389.1 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 94.0, 'dsh-host': 70.5, 'node-worker': 224.5} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 389.6 MiB vs 150 MiB budget; final 389.6 MiB |
| quiescent_growth_under_16mib | PASS | 0.0 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| no_legacy_npm_payload_boot_work | FAIL | npm/materializer evidence rows=24; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same 150 MiB whole-process-tree failure is directly measured at exact 725e33f2 candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: startup peak `910.5` MiB, quiescent final `313.6` MiB, light-use peak `314.0` MiB. fleet45/fleet57 artifacts were comparative input only; verdicts here come from exact 725e33f2 runtime/source evidence in this directory.

## fleet57 immediate-baseline comparison

| fleet57 defect | classification | change | exact comparison |
|---|---|---|---|
| MEM-BASE-1 | residual | changed magnitude | startup peak 972.2→954.0 MiB; quiescent final 377.1→389.1 MiB; light-use peak 377.6→389.6 MiB at exact 725e33f2 |
| MEM-BASE-2 | residual | same materialization path; implementation blobs byte-identical | npm/materializer rows 28→24; fleet57 legacy payload 737448 KiB→current 737448 KiB; candidate-vs-fleet57-static-diff.txt records byte-identical memory-relevant implementation blobs |

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak 954.0 MiB, quiescent final 389.1 MiB, light-use peak 389.6 MiB)
  - reproduction: Run lock-runner.py. It serializes /tmp/dsh58-runtime-lock, launches /Users/devin/dsh-fleet58-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.
  - evidence: analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - fleet45 overlap: residual; comparison: fleet45 startup peak 910.5 MiB, quiescent final 313.6 MiB, light peak 314.0 MiB; 725e33f2 startup peak 954.0 MiB, quiescent final 389.1 MiB, light peak 389.6 MiB. 725e33f2 steady breakdown {'dsh-gpui': 94.0, 'dsh-host': 70.5, 'node-worker': 224.5}.
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak 954.0 MiB at 2026-11-29T14:28:26Z / 10294ms; legacy payload 737448 KiB; npm/materializer evidence rows 24)
  - reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - fleet45 overlap: residual; comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; 725e33f2 startup peak 954.0 MiB, npm/materializer evidence rows 24, legacy payload 737448 KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.

## Static and oracle comparison

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists (oracle-search.txt). Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 124-127 require release identity, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. Exact candidate rust/apps/cli/src/profile_resolution.rs lines 24-41 collect admitted legacy entries and invoke materialize_legacy_payload during profile boot; lines 65-73 construct/register the Node bridge and RuntimeLegacyResolver; lines 275-316 default legacy payload materialization to PATH node; rust/apps/cli/src/legacy-payload-materializer.mjs lines 136-147 and 383-389 invoke PATH/default npm. candidate-vs-fleet57-static-diff.txt records that the profile-resolution/materializer/memory-harness blobs are byte-identical to immediate fleet57 candidate 4265dcae. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 1-7 and 17-18 plus validation README lines 30-37: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.

## Commands, screenshots, serialization, and interference

Automated hover-grid, click, and typing events were delivered during the light-use window. The two light-use screenshots are byte-identical and show the Preview Notice modal still foregrounded; composer text insertion/deeper UI activation is not confirmed, so interaction depth is limited to focus/navigation/input-event delivery rather than an agent run. Base/startup/light-use process-tree RSS is measured independently of model/API availability.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. Runtime serialization used /tmp/dsh58-runtime-lock. The lane waited for existing owners without stealing their locks, acquired the mkdir lock before launch, wrote lane/pid owner files inside it, held it through measurement and teardown, and released it only after memory_gate.py terminated the owned process tree. pre-existing-dsh-processes.txt records processes visible before launch. Measurement sums only descendants of this lane shell_pid; foreign fleet processes outside that tree are not counted. Lock acquire/release timestamps are in lock-wait.log and timestamps.log. Measured shell pid: `44798`.
