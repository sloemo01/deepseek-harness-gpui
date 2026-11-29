# fleet48 memory-base-light evidence

Candidate commit: `95f4830e7a686e3877023d3e25579d64674e42f2`  
Runtime binary build time: `2026-11-29T07:45:08.856644+00:00`  
Launch time: `2026-11-29T07:48:45Z`  
Backend ready: `True` at `2026-11-29T07:49:04Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | 8294dee292fa0578279caace3dfc3ca32d2c30cd87c34f406c63872b3214260d | 2026-11-29T07:45:08.672550+00:00 | True |
| dsh-gpui | 3badb930e7f08847752624f4c18cf145c6b66ebcb6b93257a557f3762c90c8f7 | 2026-11-29T07:45:08.751821+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T07:48:55Z elapsed=10289ms total=941.3 MiB shell=82.6 MiB descendants=858.7 MiB processes=4 |
| quiescent first | 2026-11-29T07:49:36Z elapsed=50408ms total=320.5 MiB shell=92.5 MiB descendants=228.0 MiB processes=3 |
| quiescent last | 2026-11-29T07:50:34Z elapsed=109352ms total=320.5 MiB shell=92.5 MiB descendants=228.0 MiB processes=3 |
| light-use peak | 2026-11-29T07:50:40Z elapsed=114454ms total=320.8 MiB shell=92.9 MiB descendants=228.0 MiB processes=3 |
| light-use final | 2026-11-29T07:51:21Z elapsed=155803ms total=287.5 MiB shell=92.9 MiB descendants=194.6 MiB processes=3 |

Timing events (UTC): `{"light_use_composer_screenshot": "2026-11-29T07:50:41Z", "light_use_driving_start": "2026-11-29T07:50:35Z", "light_use_end_screenshot": "2026-11-29T07:50:45Z", "lock_acquired": "2026-11-29T07:48:45Z", "lock_released": "2026-11-29T07:51:29Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 88244 | 88231 | 82.6 | dsh-gpui | /Users/devin/dsh-fleet48-runtime/dsh-gpui |
| 88284 | 88244 | 15.0 | dsh | /Users/devin/dsh-fleet48-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh48-memlight-profile/home/.dsh/profiles/desktop |
| 88299 | 88284 | 203.7 | node | node /tmp/dsh48-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh48-memlight-profile/home/.dsh/legacy-plugin-payload/leg |
| 88953 | 88299 | 640.0 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-ad |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 88244 | 88231 | 92.5 | dsh-gpui | /Users/devin/dsh-fleet48-runtime/dsh-gpui |
| 88284 | 88244 | 62.4 | dsh | /Users/devin/dsh-fleet48-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh48-memlight-profile/home/.dsh/profiles/desktop |
| 94860 | 88284 | 165.6 | node | node --experimental-loader /tmp/dsh48-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 88244 | 88231 | 92.9 | dsh-gpui | /Users/devin/dsh-fleet48-runtime/dsh-gpui |
| 88284 | 88244 | 62.4 | dsh | /Users/devin/dsh-fleet48-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh48-memlight-profile/home/.dsh/profiles/desktop |
| 94860 | 88284 | 132.2 | node | node --experimental-loader /tmp/dsh48-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained Ready |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 320.5 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 92.5, 'dsh-host': 62.4, 'node-worker': 165.6} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 320.8 MiB vs 150 MiB budget; final 287.5 MiB |
| quiescent_growth_under_16mib | PASS | 0.0 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| boot_transient_peak | FAIL | startup peak 941.3 MiB at 2026-11-29T07:48:55Z (10289ms); npm/materializer evidence rows=10; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same whole-app base/light-use RSS budget failure is visible at exact fleet48 candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: quiescent final `313.6` MiB, light-use peak `314.0` MiB, startup peak `910.5` MiB. fleet45 artifacts were treated as potentially stale; all fleet48 verdicts above come from exact candidate runtime/source evidence in this directory.

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot steady/light-use process-tree RSS remains above the 150 MiB budget (quiescent final 320.5 MiB, light-use peak 320.8 MiB)
  - Evidence: analysis.json quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - Reproduction: Run acquire-and-run.sh. It serializes /tmp/dsh48-runtime-lock, launches /Users/devin/dsh-fleet48-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build, then samples external process-tree RSS with memory_gate.py.
  - fleet45 comparison: fleet45 quiescent final 313.6 MiB and light peak 314.0 MiB; fleet48 candidate quiescent final 320.5 MiB and light peak 320.8 MiB. fleet45 steady breakdown {'dsh-gpui': 92.5, 'dsh-host': 62.4, 'node-worker': 165.6}.
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node work (startup peak 941.3 MiB at 2026-11-29T07:48:55Z / 10289ms; legacy payload 737448 KiB; npm/materializer evidence rows 10)
  - Evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; fleet48 candidate startup peak 941.3 MiB, npm evidence rows 10, legacy payload 737448 KiB. legacy-payload-materializer.mjs and memory-rss-harness/src/lib.rs are textually unchanged; runtime_boot.rs changed only in compatibility record shape/test adaptation, not memory-relevant behavior.

## Runtime/payload footprint

`profile-size.txt` after the run (isolated profile was then removed):

```
isolated_profile_kib=1025608
dsh_home_kib=737656
legacy_payload_kib=737448
npm_cache_kib=287944
legacy_payload_files=32759

```

Payload completion report `legacy-payload-complete.json`: key `024f7e82338391fd75e7c782`, packages=614, externals=59, scannedFiles=1306, compiledFiles=2612, missing=0.

## Oracle and exact-source comparison

- Memory target: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` sets `DEFAULT_TOTAL_RSS_BUDGET_MIB=150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB=16.0`.
- Harness semantics: exact candidate `rust/migration/validation/README.md:32-35` uses real `dsh-gpui`/`dsh`, whole process tree `ps` RSS, base/light-use enforcement.
- Candidate materialization: exact candidate `rust/apps/dsh/src/runtime_boot.rs:447-455` defaults to `node` on PATH for legacy payload materialization; `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-145` invokes `npm install ... typescript@...` when TypeScript is absent; lines 388-392 invoke PATH npm for external runtime dependencies.
- Candidate bridge: exact candidate `rust/apps/dsh/src/runtime_boot.rs:1018-1027` constructs a Node compatibility bridge; lines 1085-1123 materialize payload before bridge construction; lines 1237-1244 retire only metadata worker/log retained activations.
- Mechanical fleet45→candidate comparison: `legacy-payload-materializer.mjs` and `memory-rss-harness/src/lib.rs` are textually identical; `runtime_boot.rs` changed only in `ActivationKind::Legacy` record-shape/test adaptation (`base_url`/`None`), leaving the memory-relevant materialization and bridge behavior unchanged. Hashes are in static-source-comparison.json.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,125,127` states bundled runtime/self-contained packaging requirements and no system Node/pnpm dependency. No oracle RSS benchmark was found; this comparison is contractual, not a performance oracle.

## Commands, screenshots, and interference

Light-use interaction note: light-use screenshots are byte-identical (sha256 8acd5f49249c6a7288205962891e0d0015c6dad36d0ed83c30310f0fc3442684); hover/click/typing events were delivered, but visual activation may have been constrained. The base RSS verdict is independent of deeper composer activation.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. The runtime lock was `/tmp/dsh48-runtime-lock` and owner/pid was written inside while held. Unrelated fleet processes may exist outside the measured root; they are not summed because measurement selects only descendants of `shell_pid` `88244`.
