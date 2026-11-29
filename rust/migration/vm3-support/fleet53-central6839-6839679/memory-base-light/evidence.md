# fleet53 memory-base-light evidence
Candidate commit: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Runtime binary build time: `2026-11-29T10:56:56.692688+00:00`  
Launch time: `2026-11-29T11:03:24Z`  
Backend ready: `True` at `2026-11-29T11:03:48Z`  
Status: **FAIL**
## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0 | 2026-11-29T10:56:56.448925+00:00 | True |
| dsh-gpui | c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed | 2026-11-29T10:56:56.553267+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T11:03:37Z elapsed=12512ms total=957.6 MiB shell=83.2 MiB descendants=874.3 MiB processes=4 |
| quiescent first | 2026-11-29T11:03:57Z elapsed=33242ms total=370.0 MiB shell=93.4 MiB descendants=276.6 MiB processes=3 |
| quiescent last | 2026-11-29T11:04:26Z elapsed=61973ms total=370.1 MiB shell=93.5 MiB descendants=276.7 MiB processes=3 |
| quiescent peak | 2026-11-29T11:03:59Z elapsed=35278ms total=370.1 MiB shell=93.4 MiB descendants=276.7 MiB processes=3 |
| light-use pre-interference peak | 2026-11-29T11:04:28Z elapsed=64021ms total=370.3 MiB shell=93.7 MiB descendants=276.7 MiB processes=3 |
| light-use peak | 2026-11-29T11:04:48Z elapsed=84151ms total=370.4 MiB shell=93.7 MiB descendants=276.7 MiB processes=3 |
| light-use final | 2026-11-29T11:04:58Z elapsed=93435ms total=370.4 MiB shell=93.7 MiB descendants=276.7 MiB processes=3 |

Timing events (UTC): `{"light_use_composer_screenshot": "2026-11-29T11:04:32Z", "light_use_driving_start": "2026-11-29T11:04:27Z", "light_use_end_screenshot": "2026-11-29T11:04:36Z", "lock_acquired": "2026-11-29T11:03:24Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 46889 | 46881 | 83.2 | dsh-gpui | /Users/devin/dsh-fleet53-runtime/dsh-gpui |
| 46907 | 46889 | 14.9 | dsh | /Users/devin/dsh-fleet53-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh53-memlight-profile/home/.dsh/profiles/desktop |
| 46915 | 46907 | 204.1 | node | node /tmp/dsh53-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh53-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payloa |
| 47098 | 46915 | 655.4 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-addon-requir |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 46889 | 46881 | 93.5 | dsh-gpui | /Users/devin/dsh-fleet53-runtime/dsh-gpui |
| 46907 | 46889 | 67.0 | dsh | /Users/devin/dsh-fleet53-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh53-memlight-profile/home/.dsh/profiles/desktop |
| 48321 | 46907 | 209.6 | node | node --import /tmp/dsh53-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 46889 | 46881 | 93.7 | dsh-gpui | /Users/devin/dsh-fleet53-runtime/dsh-gpui |
| 46907 | 46889 | 67.1 | dsh | /Users/devin/dsh-fleet53-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh53-memlight-profile/home/.dsh/profiles/desktop |
| 48321 | 46907 | 209.6 | node | node --import /tmp/dsh53-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained backend Ready |
| boot_startup_peak_under_150mib | FAIL | startup peak 957.6 MiB at 2026-11-29T11:03:37Z (12512ms) vs 150 MiB budget |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 370.1 MiB and quiescent peak 370.1 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 93.5, 'dsh-host': 67.0, 'node-worker': 209.6} |
| whole_app_rss_light_use_pre_interference_under_150mib | FAIL | pre-interference light-use peak 370.3 MiB at 2026-11-29T11:04:28Z vs 150 MiB budget |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 370.4 MiB vs 150 MiB budget; final 370.4 MiB |
| quiescent_growth_under_16mib | PASS | 0.1 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| no_legacy_npm_payload_boot_work | FAIL | npm/materializer evidence rows=36; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same 150 MiB whole-process-tree failure is directly measured at exact 6839679c candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: startup peak `910.5` MiB, quiescent final `313.6` MiB, light-use peak `314.0` MiB. fleet45 artifacts were stale input only; all verdicts here come from exact 6839679c runtime/source evidence in this directory.

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak 957.6 MiB, quiescent final 370.1 MiB, light-use peak 370.4 MiB)
  - Evidence: analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - Reproduction: Run acquire-and-run.sh. It serializes /tmp/dsh53-runtime-lock, launches /Users/devin/dsh-fleet53-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, quiescent final 313.6 MiB, light peak 314.0 MiB; 6839679c startup peak 957.6 MiB, quiescent final 370.1 MiB, light peak 370.4 MiB. 6839679c steady breakdown {'dsh-gpui': 93.5, 'dsh-host': 67.0, 'node-worker': 209.6}.

- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak 957.6 MiB at 2026-11-29T11:03:37Z / 12512ms; legacy payload 737448 KiB; npm/materializer evidence rows 36)
  - Evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; 6839679c startup peak 957.6 MiB, npm/materializer evidence rows 36, legacy payload 737448 KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.

## Runtime/payload footprint

`profile-size.txt` after the run (isolated profile was then removed):

```
isolated_profile_kib=1025604
dsh_home_kib=737652
legacy_payload_kib=737448
npm_cache_kib=287948
legacy_payload_files=32759

```

Payload completion report `legacy-payload-complete.json`: `{"compiledFiles": 2612, "externals": 59, "key": "0fbfbaab0731e7a9442e6a3a", "missing": 0, "packages": 614, "scannedFiles": 1306}`.

## Oracle and exact-source comparison

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists. Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 110,125,126-127 require independent/bundled runtimes, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. Exact candidate rust/apps/cli/src/profile_resolution.rs lines 24-41 collect admitted legacy entries and invoke materialize_legacy_payload during profile boot; lines 275-316 default legacy payload materialization to PATH node; lines 65-73 construct/register the Node bridge and RuntimeLegacyResolver; rust/apps/cli/src/legacy-payload-materializer.mjs lines 136-145 and 383-389 invoke PATH npm. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 17-18 and validation README lines 30-36: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.

## Commands, screenshots, and interference

Light-use interaction note: automated hover/click/typing events were delivered during the light-use measurement, but the automated screenshots are byte-identical and show no deeper composer activation. The supplemental coordinate-check screenshot was post-measurement context only. Base/startup/light-use RSS fail by a wide margin independently of deeper composer activation.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. The runtime lock was `/tmp/dsh53-runtime-lock` and owner/pid was written inside while held. Unrelated fleet processes may exist outside the measured root; they are not summed because measurement selects only descendants of `shell_pid` `46889`.

### Lock/interference addendum

Machine-readable interference detail is in `interference-lock-observation.json`. This lane acquired `/tmp/dsh53-runtime-lock` at `2026-11-29T11:03:24Z`. An orphaned fleet53 `dsh-gpui`/`dsh` tree was already present before launch (`pre-existing-dsh-processes.txt`) and was not counted. Separately, `right-sidebar-start-cards-residual` artifacts record a foreign lock acquisition/launch at `2026-11-29T11:04:47Z`, during the final 11 seconds of this lane's light-use sample window. That violates strict fleet serialization outside this lane. It does not explain the failure: foreign processes are outside the measured descendant tree, the quiescent base failure was already 370.0-370.1 MiB before the foreign launch, and the Node worker alone was 209.6 MiB.

`light-use-manual-composer.png` (`61c3ed9c993b296725c6998195c5df1ef206f22c21303d14d64ee252270bcf81`) is post-measurement context showing that a corrected coordinate click reached the workspace/composer surface; it is not part of the RSS measurement.
