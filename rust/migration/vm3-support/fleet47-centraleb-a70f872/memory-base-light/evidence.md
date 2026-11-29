# fleet47 memory-base-light evidence

Candidate commit: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Runtime binary build time: `2026-11-29T06:54:46.166035+00:00`  
Launch time: `2026-11-29T06:57:30Z`  
Backend ready: `True` at `2026-11-29T06:57:50Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | 7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0 | 2026-11-29T06:54:45.939715+00:00 | True |
| dsh-gpui | 4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d | 2026-11-29T06:54:46.046031+00:00 | True |

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T06:57:41Z elapsed=11360ms total=943.4 MiB shell=82.4 MiB descendants=861.0 MiB processes=4 |
| quiescent first | 2026-11-29T06:58:20Z elapsed=50382ms total=324.4 MiB shell=92.2 MiB descendants=232.2 MiB processes=3 |
| quiescent last | 2026-11-29T06:59:19Z elapsed=109274ms total=324.4 MiB shell=92.2 MiB descendants=232.2 MiB processes=3 |
| light-use peak | 2026-11-29T06:59:24Z elapsed=114357ms total=324.9 MiB shell=92.7 MiB descendants=232.2 MiB processes=3 |
| light-use final | 2026-11-29T07:00:05Z elapsed=155698ms total=285.0 MiB shell=92.7 MiB descendants=192.3 MiB processes=3 |

Timing events (UTC): `{"light_use_composer_screenshot": "2026-11-29T06:59:25Z", "light_use_driving_start": "2026-11-29T06:59:20Z", "light_use_end_screenshot": "2026-11-29T06:59:30Z", "lock_acquired": "2026-11-29T06:57:30Z", "lock_released": "2026-11-29T07:00:12Z"}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 33231 | 33219 | 82.4 | dsh-gpui | /Users/devin/dsh-fleet47-runtime/dsh-gpui |
| 33251 | 33231 | 14.7 | dsh | /Users/devin/dsh-fleet47-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh47-memlight-profile/home/.dsh/profiles/desktop |
| 33261 | 33251 | 203.3 | node | node /tmp/dsh47-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh47-memlight-profile/home/.dsh/legacy-plugin-payload/leg |
| 33800 | 33261 | 643.0 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2 ipaddr.js@2.5.0 negotiator@1.1.0 node-ad |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 33231 | 33219 | 92.2 | dsh-gpui | /Users/devin/dsh-fleet47-runtime/dsh-gpui |
| 33251 | 33231 | 61.7 | dsh | /Users/devin/dsh-fleet47-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh47-memlight-profile/home/.dsh/profiles/desktop |
| 37346 | 33251 | 170.5 | node | node --experimental-loader /tmp/dsh47-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from |

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 33231 | 33219 | 92.7 | dsh-gpui | /Users/devin/dsh-fleet47-runtime/dsh-gpui |
| 33251 | 33231 | 61.7 | dsh | /Users/devin/dsh-fleet47-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh47-memlight-profile/home/.dsh/profiles/desktop |
| 37346 | 33251 | 130.5 | node | node --experimental-loader /tmp/dsh47-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=module -e \012import { createInterface } from |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries and manifest candidate commit exact |
| backend_ready | PASS | desktop backend log contained Ready |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 324.4 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 92.2, 'dsh-host': 61.7, 'node-worker': 170.5} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 324.9 MiB vs 150 MiB budget; final 285.0 MiB |
| quiescent_growth_under_16mib | PASS | 0.0 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| boot_transient_peak | FAIL | startup peak 943.4 MiB at 2026-11-29T06:57:41Z (11360ms); npm/materializer evidence rows=9; legacy_payload_kib=737448 |

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 | residual | same whole-app base/light-use RSS budget failure is visible at exact fleet47 candidate |
| MEM-BASE-2 | residual | runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists |

fleet45 baseline: quiescent final `313.6` MiB, light-use peak `314.0` MiB, startup peak `910.5` MiB. fleet45 artifacts were treated as potentially stale; all fleet47 verdicts above come from exact candidate runtime/source evidence in this directory.

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot steady/light-use process-tree RSS remains above the 150 MiB budget (quiescent final 324.4 MiB, light-use peak 324.9 MiB)
  - Evidence: analysis.json quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps
  - Reproduction: Run acquire-and-run.sh. It serializes /tmp/dsh47-runtime-lock, launches /Users/devin/dsh-fleet47-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build, then samples external process-tree RSS with memory_gate.py.
  - fleet45 comparison: fleet45 quiescent final 313.6 MiB and light peak 314.0 MiB; fleet47 candidate quiescent final 324.4 MiB and light peak 324.9 MiB. fleet47 steady breakdown {'dsh-gpui': 92.2, 'dsh-host': 61.7, 'node-worker': 170.5}.
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still performs legacy JavaScript payload/runtime Node work (startup peak 943.4 MiB at 2026-11-29T06:57:41Z / 11360ms; legacy payload 737448 KiB; npm/materializer evidence rows 9)
  - Evidence: analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.
  - fleet45 comparison: fleet45 startup peak 910.5 MiB, npm evidence rows 11, legacy payload 737448 KiB; fleet47 candidate startup peak 943.4 MiB, npm evidence rows 9, legacy payload 737448 KiB. Memory-relevant source files are effectively unchanged between fleet45 and fleet47 candidates except one runtime_boot.rs test-call argument insertion.

## Runtime/payload footprint

`profile-size.txt` after the run (isolated profile was then removed):

```
isolated_profile_kib=1034816
dsh_home_kib=737656
legacy_payload_kib=737448
npm_cache_kib=297152
legacy_payload_files=32759

```

Payload completion report `legacy-payload-complete.json`: key `024f7e82338391fd75e7c782`, packages=614, externals=59, scannedFiles=1306, compiledFiles=2612, missing=0.

## Oracle and exact-source comparison

- Memory target: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` sets `DEFAULT_TOTAL_RSS_BUDGET_MIB=150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB=16.0`.
- Harness semantics: exact candidate `rust/migration/validation/README.md:32-35` uses real `dsh-gpui`/`dsh`, whole process tree `ps` RSS, base/light-use enforcement.
- Candidate materialization: exact candidate `rust/apps/dsh/src/runtime_boot.rs:447-455` defaults to `node` on PATH for legacy payload materialization; `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-145` invokes `npm install ... typescript@...` when TypeScript is absent; lines 388-392 invoke PATH npm for external runtime dependencies.
- Candidate bridge: exact candidate `rust/apps/dsh/src/runtime_boot.rs:1018-1027` constructs a Node compatibility bridge; lines 1085-1123 materialize payload before bridge construction; lines 1237-1244 retire only metadata worker/log retained activations.
- Mechanical diff from fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` to this exact candidate for `runtime_boot.rs`, `legacy-payload-materializer.mjs`, `memory-rss-harness/src/lib.rs`, and validation README is limited to one added `None` argument in a runtime_boot.rs test call; production memory-relevant code and budgets are textually unchanged.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,125,127` states bundled runtime/self-contained packaging requirements and no system Node/pnpm dependency. No oracle RSS benchmark was found; this comparison is contractual, not a performance oracle.

## Commands, screenshots, and interference

Light-use interaction note: light-use screenshots are byte-identical and visual inspection shows the Preview Notice modal still open; scripted hover/click/typing events were delivered, but composer activation was constrained by the modal. The base RSS gate is measured independently of composer activation. Screenshot sha256 values: composer `699393d9b1de36f784f1fa25e09acbaba159606bd1dab5d33d147c547ee2d07d`, end `699393d9b1de36f784f1fa25e09acbaba159606bd1dab5d33d147c547ee2d07d`.

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. The runtime lock was `/tmp/dsh47-runtime-lock` and owner/pid was written inside while held. Unrelated fleet processes may exist outside the measured root; they are not summed because measurement selects only descendants of `shell_pid` `33231`.

## Post-run cleanup

`cleanup-verification.txt` confirms the isolated profile and temporary UI driver were removed, measured PIDs 33231/33251/37346 were absent, and this lane released `/tmp/dsh47-runtime-lock` at `2026-11-29T07:00:12Z`. A later lock owner observed afterward belongs to another lane and was not touched.

## Host platform

`host-platform.txt`: macOS 26.6.2, Darwin 25.6.0 arm64, VirtualMac2,1, 16 GiB RAM.

## Repository mutation check

`repository-cleanliness.txt` records clean `git status --short --branch` output for the parent Rust checkout, the exact-candidate integrated worktree, and the TypeScript oracle after validation. No product source was edited, committed, or pushed.
