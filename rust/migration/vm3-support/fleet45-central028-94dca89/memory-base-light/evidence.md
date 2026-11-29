# fleet45 memory-base-light evidence

Candidate commit: `94dca89161d346718661593dcac0d0b06be36273`  
Runtime binary build time: `2026-11-29T06:01:22.763363+00:00`  
Launch time: `2026-11-29T06:06:39Z`  
Backend ready: `True` at `2026-11-29T06:06:59Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e | 2026-11-29T06:01:22.555485+00:00 | True |
| dsh-gpui | 5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f | 2026-11-29T06:01:22.634499+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T06:06:50Z elapsed=11600ms total=910.5 MiB shell=82.2 MiB descendants=828.2 MiB processes=4 |
| quiescent first | 2026-11-29T06:07:29Z elapsed=50389ms total=313.4 MiB shell=88.9 MiB descendants=224.5 MiB processes=3 |
| quiescent last | 2026-11-29T06:08:29Z elapsed=110057ms total=313.6 MiB shell=89.1 MiB descendants=224.5 MiB processes=3 |
| light-use peak | 2026-11-29T06:08:34Z elapsed=115245ms total=314.0 MiB shell=89.5 MiB descendants=224.5 MiB processes=3 |
| light-use final | 2026-11-29T06:09:15Z elapsed=156255ms total=273.9 MiB shell=89.5 MiB descendants=184.5 MiB processes=3 |

Timing events (UTC): `{"light_use_composer_screenshot": "2026-11-29T06:08:35Z", "light_use_driving_start": "2026-11-29T06:08:29Z", "light_use_end_screenshot": "2026-11-29T06:08:39Z", "lock_acquired": "2026-11-29T06:06:39Z", "lock_released": "2026-11-29T06:09:26Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 64790 | 64787 | 82.2 | dsh-gpui | /Users/devin/dsh-fleet45-runtime/dsh-gpui |
| 64803 | 64790 | 14.8 | dsh | /Users/devin/dsh-fleet45-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh45-memlight-profile/home/.dsh/profiles/desktop |
| 64810 | 64803 | 204.0 | node | node /tmp/dsh45-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh45-memlight-profile/home/.dsh/legacy-plugin-payload/leg |
| 64986 | 64810 | 609.4 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-ad |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 64790 | 64787 | 89.1 | dsh-gpui | /Users/devin/dsh-fleet45-runtime/dsh-gpui |
| 64803 | 64790 | 52.0 | dsh | /Users/devin/dsh-fleet45-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh45-memlight-profile/home/.dsh/profiles/desktop |
| 66834 | 64803 | 172.5 | node | node --experimental-loader /tmp/dsh45-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 64790 | 64787 | 89.5 | dsh-gpui | /Users/devin/dsh-fleet45-runtime/dsh-gpui |
| 64803 | 64790 | 52.0 | dsh | /Users/devin/dsh-fleet45-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh45-memlight-profile/home/.dsh/profiles/desktop |
| 66834 | 64803 | 132.5 | node | node --experimental-loader /tmp/dsh45-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained Ready |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 313.6 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 89.1, 'dsh-host': 52.0, 'node-worker': 172.5} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 314.0 MiB vs 150 MiB budget; final 273.9 MiB |
| quiescent_growth_under_16mib | PASS | 0.2 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| boot_transient_peak | FAIL | startup peak 910.5 MiB at 2026-11-29T06:06:50Z (11600ms); npm/materializer evidence rows=11; legacy_payload_kib=737448 |

## fleet44 defect classification

| fleet44 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same whole-app base/light-use RSS budget failure is visible at exact fleet45 candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet44 baseline: quiescent final `314.4` MiB, light-use peak `314.9` MiB, startup peak `924.6` MiB. fleet44 artifacts were treated as potentially stale; all fleet45 verdicts above come from exact candidate runtime/source evidence in this directory.

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot steady/light-use process-tree RSS remains above the 150 MiB budget (quiescent final 313.6 MiB, light-use peak 314.0 MiB)
  - Evidence: analysis.json quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - Reproduction: Run acquire-and-run.sh. It serializes /tmp/dsh45-runtime-lock, launches /Users/devin/dsh-fleet45-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build, then samples external process-tree RSS with memory_gate.py.
  - fleet44 comparison: fleet44 quiescent final 314.4 MiB and light peak 314.9 MiB; fleet45 candidate quiescent final 313.6 MiB and light peak 314.0 MiB. fleet45 steady breakdown {'dsh-gpui': 89.1, 'dsh-host': 52.0, 'node-worker': 172.5}.
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node work (startup peak 910.5 MiB at 2026-11-29T06:06:50Z / 11600ms; legacy payload 737448 KiB; npm/materializer evidence rows 11)
  - Evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - fleet44 comparison: fleet44 startup peak 924.6 MiB, npm evidence rows 12, legacy payload 737448 KiB; fleet45 candidate startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB. Memory-relevant source files are textually unchanged between fleet44 and fleet45 candidates.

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
- Mechanical diff from fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` to this exact candidate for `runtime_boot.rs`, `legacy-payload-materializer.mjs`, and `memory-rss-harness/src/lib.rs` is empty.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,125,127` states bundled runtime/self-contained packaging requirements and no system Node/pnpm dependency. No oracle RSS benchmark was found; this comparison is contractual, not a performance oracle.

## Commands, screenshots, and interference

Light-use interaction note: both screenshots have sha256 `c118ecb94c2a4423480f1c41a76c032082479251ee9c31c956ebbf44307d6d2e` and are byte-identical; they show the Preview Notice modal still open, so hover/click/typing events were delivered but composer activation was constrained. Base RSS fails independently, so the memory verdict does not depend on deeper composer activation.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. The runtime lock was `/tmp/dsh45-runtime-lock` and owner/pid was written inside while held. Unrelated fleet processes may exist outside the measured root; they are not summed because measurement selects only descendants of `shell_pid` `64790`.
