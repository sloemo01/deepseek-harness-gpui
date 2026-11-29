# fleet52 memory-base-light evidence
Candidate commit: `c9ff5b7565c004d124b2c523119c712b01256938`  
Runtime binary build time: `2026-11-29T09:59:45.796335+00:00`  
Launch time: `2026-11-29T10:06:44Z`  
Backend ready: `True` at `2026-11-29T10:07:06Z`  
Status: **FAIL**
## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | 696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40 | 2026-11-29T09:59:45.547286+00:00 | True |
| dsh-gpui | a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746 | 2026-11-29T09:59:45.675407+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T10:06:56Z elapsed=12393ms total=944.8 MiB shell=83.0 MiB descendants=861.8 MiB processes=4 |
| quiescent first | 2026-11-29T10:07:35Z elapsed=50522ms total=364.0 MiB shell=92.8 MiB descendants=271.3 MiB processes=3 |
| quiescent last | 2026-11-29T10:08:34Z elapsed=109556ms total=364.1 MiB shell=92.8 MiB descendants=271.3 MiB processes=3 |
| quiescent peak | 2026-11-29T10:07:39Z elapsed=54595ms total=364.1 MiB shell=92.8 MiB descendants=271.3 MiB processes=3 |
| light-use peak | 2026-11-29T10:08:39Z elapsed=114651ms total=364.5 MiB shell=93.2 MiB descendants=271.3 MiB processes=3 |
| light-use final | 2026-11-29T10:09:20Z elapsed=156048ms total=302.3 MiB shell=93.2 MiB descendants=209.1 MiB processes=3 |

Timing events (UTC): `{"light_use_composer_screenshot": "2026-11-29T10:08:40Z", "light_use_driving_start": "2026-11-29T10:08:34Z", "light_use_end_screenshot": "2026-11-29T10:08:44Z", "lock_acquired": "2026-11-29T10:06:44Z", "lock_released": "2026-11-29T10:09:28Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 89482 | 89477 | 83.0 | dsh-gpui | /Users/devin/dsh-fleet52-runtime/dsh-gpui |
| 89488 | 89482 | 14.8 | dsh | /Users/devin/dsh-fleet52-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh52-memlight-profile/home/.dsh/profiles/desktop |
| 89495 | 89488 | 202.2 | node | node /tmp/dsh52-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh52-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payloa |
| 89606 | 89495 | 644.9 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-addon-requir |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 89482 | 89477 | 92.8 | dsh-gpui | /Users/devin/dsh-fleet52-runtime/dsh-gpui |
| 89488 | 89482 | 64.9 | dsh | /Users/devin/dsh-fleet52-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh52-memlight-profile/home/.dsh/profiles/desktop |
| 91199 | 89488 | 206.4 | node | node --import /tmp/dsh52-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 89482 | 89477 | 93.2 | dsh-gpui | /Users/devin/dsh-fleet52-runtime/dsh-gpui |
| 89488 | 89482 | 64.9 | dsh | /Users/devin/dsh-fleet52-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh52-memlight-profile/home/.dsh/profiles/desktop |
| 91199 | 89488 | 144.2 | node | node --import /tmp/dsh52-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:readline';\012im |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained backend Ready |
| boot_startup_peak_under_150mib | FAIL | startup peak 944.8 MiB at 2026-11-29T10:06:56Z (12393ms) vs 150 MiB budget |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 364.1 MiB and quiescent peak 364.1 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 92.8, 'dsh-host': 64.9, 'node-worker': 206.4} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 364.5 MiB vs 150 MiB budget; final 302.3 MiB |
| quiescent_growth_under_16mib | PASS | 0.1 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| no_legacy_npm_payload_boot_work | FAIL | npm/materializer evidence rows=32; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same 150 MiB whole-process-tree failure is directly measured at exact c9ff5b75 candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: startup peak `910.5` MiB, quiescent final `313.6` MiB, light-use peak `314.0` MiB. fleet45 artifacts were stale input only; all verdicts here come from exact c9ff5b75 runtime/source evidence in this directory.

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak 944.8 MiB, quiescent final 364.1 MiB, light-use peak 364.5 MiB)
  - Evidence: analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - Reproduction: Run acquire-and-run.sh. It serializes /tmp/dsh52-runtime-lock, launches /Users/devin/dsh-fleet52-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, quiescent final 313.6 MiB, light peak 314.0 MiB; c9ff5b75 startup peak 944.8 MiB, quiescent final 364.1 MiB, light peak 364.5 MiB. c9ff5b75 steady breakdown {'dsh-gpui': 92.8, 'dsh-host': 64.9, 'node-worker': 206.4}.

- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak 944.8 MiB at 2026-11-29T10:06:56Z / 12393ms; legacy payload 737448 KiB; npm/materializer evidence rows 32)
  - Evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; c9ff5b75 startup peak 944.8 MiB, npm/materializer evidence rows 32, legacy payload 737448 KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.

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

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists. Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 110,125,126-127 require independent/bundled runtimes, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. Exact candidate rust/apps/dsh/src/runtime_boot.rs lines 423-431 defaults legacy payload materialization to PATH node; lines 1067-1079 materialize legacy payload during profile boot; lines 1108-1119 construct a Node bridge/resolver; legacy-payload-materializer.mjs lines 136-145 and 383-389 invoke PATH npm. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 17-18 and validation README lines 30-36: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.

## Commands, screenshots, and interference

Light-use interaction note: hover/click/typing events were delivered, but both screenshots show the Preview Notice modal still open, so composer activation was constrained. Base/startup RSS fails independently, so the memory verdict does not depend on deeper composer activation.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. The runtime lock was `/tmp/dsh52-runtime-lock` and owner/pid was written inside while held. Unrelated fleet processes may exist outside the measured root; they are not summed because measurement selects only descendants of `shell_pid` `89482`.
