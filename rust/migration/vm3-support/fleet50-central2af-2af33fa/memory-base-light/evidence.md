# fleet50 memory-base-light evidence

Candidate commit: `2af33fae601a4cfcadca2582fa313f4737286564`  
Runtime binary build time: `2026-11-29T08:54:13.563823+00:00`  
Launch time: `2026-11-29T08:57:46.371Z`  
Backend ready: `True` at `2026-11-29T08:58:05.919Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370 | 2026-11-29T08:54:13.434853+00:00 | True |
| dsh-gpui | 80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f | 2026-11-29T08:54:13.474275+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T08:57:56.671Z elapsed=10299ms total=933.3 MiB shell=82.8 MiB descendants=850.5 MiB processes=4 |
| quiescent first | 2026-11-29T08:58:36.759Z elapsed=50387ms total=359.8 MiB shell=92.5 MiB descendants=267.3 MiB processes=3 |
| quiescent last | 2026-11-29T08:59:35.774Z elapsed=109402ms total=359.8 MiB shell=92.5 MiB descendants=267.3 MiB processes=3 |
| light-use peak | 2026-11-29T08:59:39.348Z elapsed=112975ms total=371.3 MiB shell=104.0 MiB descendants=267.3 MiB processes=3 |
| light-use final | 2026-11-29T09:00:22.283Z elapsed=155910ms total=320.3 MiB shell=104.0 MiB descendants=216.3 MiB processes=3 |

Timing events (UTC): `{"light_use_composer_screenshot": "2026-11-29T08:59:43Z", "light_use_driving_start": "2026-11-29T08:59:36Z", "light_use_end_screenshot": "2026-11-29T08:59:47Z", "lock_acquired": "2026-11-29T08:57:45.646Z", "lock_released": "2026-11-29T09:00:30.805Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 4856 | 4847 | 82.8 | dsh-gpui | /Users/devin/dsh-fleet50-runtime/dsh-gpui |
| 4917 | 4856 | 14.7 | dsh | /Users/devin/dsh-fleet50-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh50-memlight-profile/home/.dsh/profiles/desktop |
| 4926 | 4917 | 204.0 | node | node /tmp/dsh50-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh50-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payloa |
| 5390 | 4926 | 631.8 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-addon-requir |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 4856 | 4847 | 92.5 | dsh-gpui | /Users/devin/dsh-fleet50-runtime/dsh-gpui |
| 4917 | 4856 | 62.3 | dsh | /Users/devin/dsh-fleet50-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh50-memlight-profile/home/.dsh/profiles/desktop |
| 8476 | 4917 | 205.0 | node | node --experimental-loader /tmp/dsh50-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:rea |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 4856 | 4847 | 104.0 | dsh-gpui | /Users/devin/dsh-fleet50-runtime/dsh-gpui |
| 4917 | 4856 | 62.3 | dsh | /Users/devin/dsh-fleet50-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh50-memlight-profile/home/.dsh/profiles/desktop |
| 8476 | 4917 | 154.0 | node | node --experimental-loader /tmp/dsh50-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from 'node:rea |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained Ready |
| whole_app_rss_base_under_150mib | FAIL | quiescent peak 359.8 MiB vs 150 MiB budget; final 359.8 MiB; breakdown {'dsh-gpui': 92.5, 'dsh-host': 62.3, 'node-worker': 205.0} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 371.3 MiB vs 150 MiB budget; final 320.3 MiB |
| quiescent_growth_under_16mib | PASS | 0.0 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| boot_transient_peak | FAIL | startup peak 933.3 MiB at 2026-11-29T08:57:56.671Z (10299ms); npm/materializer evidence rows=10; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same whole-app base/light-use RSS budget failure is visible at exact candidate; fleet45 artifacts themselves are stale/parallel-baseline evidence |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: quiescent final `313.6` MiB, light-use peak `314.0` MiB, startup peak `910.5` MiB. fleet45 artifacts are a stale/parallel baseline because fleet45 commit `94dca89161d346718661593dcac0d0b06be36273` is not an ancestor of the exact candidate; all verdicts above come from exact candidate runtime/source evidence in this directory.

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot steady/light-use process-tree RSS remains above the 150 MiB budget (quiescent final 359.8 MiB, light-use peak 371.3 MiB)
  - Evidence: analysis.json quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - Reproduction: Run acquire_and_run.py. It verifies the fleet50 manifest, serializes /tmp/dsh50-runtime-lock, launches /Users/devin/dsh-fleet50-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, then samples external process-tree RSS with memory_gate.py.
  - fleet45 comparison: fleet45 quiescent final 313.6 MiB and light peak 314.0 MiB; candidate quiescent final 359.8 MiB and light peak 371.3 MiB. Candidate steady breakdown {'dsh-gpui': 92.5, 'dsh-host': 62.3, 'node-worker': 205.0}.
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node work (startup peak 933.3 MiB at 2026-11-29T08:57:56.671Z / 10299ms; legacy payload 737448 KiB; npm/materializer evidence rows 10)
  - Evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; candidate startup peak 933.3 MiB, npm evidence rows 10, legacy payload 737448 KiB. Candidate source still defaults materialization/bridge execution to PATH node/npm and lacks the fleet45 metadata-worker retirement block.

## Runtime/payload footprint

`profile-size.txt` after the run (isolated profile was then removed):

```
isolated_profile_kib=1025604
dsh_home_kib=737652
legacy_payload_kib=737448
npm_cache_kib=287948
legacy_payload_files=32759

```

Payload completion report `legacy-payload-complete.json`: key `0fbfbaab0731e7a9442e6a3a`, packages=614, externals=59, scannedFiles=1306, compiledFiles=2612, missing=0.

## Oracle and exact-source comparison

- Product target: exact candidate `README.md:20` sets base/light-use below 150 MiB RSS; `README.md:57` says release compliance still must be measured. Memory target: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` sets `DEFAULT_TOTAL_RSS_BUDGET_MIB=150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB=16.0`.
- Harness semantics: exact candidate `rust/migration/validation/README.md:32-37` uses real `dsh-gpui`/`dsh`, whole process tree `ps` RSS, base/light-use enforcement, and release binaries.
- Candidate materialization: exact candidate `rust/apps/dsh/src/runtime_boot.rs:423-431` defaults to `node` on PATH for legacy payload materialization; `runtime_boot.rs:1057-1066` invokes materialization during boot; `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-147` invokes `npm install ... typescript@...` when TypeScript is absent and lines `383-389` invoke PATH npm for external runtime dependencies.
- Candidate bridge: exact candidate `rust/apps/dsh/src/runtime_boot.rs:1000-1010` constructs the Node compatibility bridge and `1099-1103` uses it for profile composition/boot. The post-boot region `1198-1234` contains no metadata-worker retirement call.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,118,125,126,127` states bundled runtime/self-contained packaging requirements, no system Node/pnpm dependency, complete production dependency payload, and exclusive desktop package ownership. No oracle RSS benchmark was found; this comparison is contractual, not a performance oracle.
- Exact candidate `rust/migration/validation/memory-composition-audit.md:31-41` documents one reused Node worker with an idle floor around 40 MiB ps RSS on macOS arm64, and lines `101-110` identify structural migration/budget decisions rather than claiming a fix; this does not waive the harness ps-RSS budget.
- fleet45-to-candidate memory-file diff: `diff-fleet45-to-candidate-memory-files.txt`. fleet45 is not an ancestor of the candidate; see `source-refs.txt`.

## Commands, screenshots, and interference

CoreGraphics hover/click/key/typing events were injected during the light-use window; screenshots and hashes are recorded. Both screenshots visibly show the Preview Notice modal still open and the macOS menu bar still shows System Settings rather than the app, so composer activation/focused keyboard delivery is not proven. The memory verdict does not depend on deeper composer activation because base and modal-era light-use peaks already exceed 150 MiB.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. The runtime lock was `/tmp/dsh50-runtime-lock` and owner/pid was written inside while held. Unrelated fleet processes may exist outside the measured root; they are not summed because measurement selects only descendants of `shell_pid` `4856`.
