# fleet44 memory-base-light evidence

Candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`  
Runtime binary build time: `2026-11-29T05:19:43.209565+00:00`  
Launch time: `2026-11-29T05:40:26Z`  
Backend ready: `True` at `2026-11-29T05:40:48Z`  
Status: **FAIL**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
| dsh | a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53 | 2026-11-29T05:19:42.987199+00:00 | True |
| dsh-gpui | da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8 | 2026-11-29T05:19:43.028807+00:00 | True |

## Exact RSS samples

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | 2026-11-29T05:40:39Z elapsed=12596ms total=924.6 MiB shell=82.2 MiB descendants=842.4 MiB processes=4 |
| quiescent first | 2026-11-29T05:41:16Z elapsed=50278ms total=314.4 MiB shell=88.7 MiB descendants=225.7 MiB processes=3 |
| quiescent last | 2026-11-29T05:42:16Z elapsed=109954ms total=314.4 MiB shell=88.7 MiB descendants=225.7 MiB processes=3 |
| light-use peak | 2026-11-29T05:42:21Z elapsed=115098ms total=314.9 MiB shell=89.1 MiB descendants=225.7 MiB processes=3 |
| light-use final | 2026-11-29T05:43:02Z elapsed=155514ms total=274.7 MiB shell=89.1 MiB descendants=185.6 MiB processes=3 |

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 86091 | 86088 | 82.2 | dsh-gpui | /Users/devin/dsh-fleet44-runtime/dsh-gpui |
| 86100 | 86091 | 14.8 | dsh | /Users/devin/dsh-fleet44-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh44-memlight-profile/home/. |
| 86109 | 86100 | 203.8 | node | node /tmp/dsh44-memlight-profile/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.mjs /tmp/dsh44-memlight-pro |
| 86146 | 86109 | 623.8 | npm | npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 mime-types@3.0.2 @vscode/ripgrep@1.18.0 compression@1.8.2  |

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
| 86091 | 86088 | 88.7 | dsh-gpui | /Users/devin/dsh-fleet44-runtime/dsh-gpui |
| 86100 | 86091 | 52.1 | dsh | /Users/devin/dsh-fleet44-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh44-memlight-profile/home/. |
| 86320 | 86100 | 173.6 | node | node --experimental-loader /tmp/dsh44-memlight-profile/home/.dsh/legacy-runtime-resolution-loader.mjs --input-type=modul |

## Pass/fail matrix

| check | result | detail |
|---|---|---|
| binaries_exist_and_match_manifest | PASS | sha256 exact match for both runtime binaries |
| backend_ready | PASS | desktop backend log contained Ready |
| whole_app_rss_base_under_150mib | FAIL | quiescent final 314.4 MiB vs 150 MiB budget; breakdown {'dsh-gpui': 88.7, 'dsh-host': 52.1, 'node-worker': 173.6} |
| whole_app_rss_light_use_under_150mib | FAIL | light-use peak 314.9 MiB vs 150 MiB budget; final 274.7 MiB |
| quiescent_growth_under_16mib | PASS | 0.0 MiB growth from first to last quiescent sample |
| process_tree_cleanup | PASS | 0 remaining processes after SIGTERM teardown |
| boot_transient_peak | FAIL | startup peak 924.6 MiB at 2026-11-29T05:40:39Z (12596ms); npm/materializer evidence rows=12; legacy_payload_kib=737448 |

## Fleet40 defect classification

| fleet40 defect | classification | reason |
|---|---|---|
| MEM-BASE-1 / memory-attribution D2 | residual | same whole-app steady memory budget failure remains visible in exact candidate process tree |
| MEM-BASE-2 / memory-attribution D1 | residual | runtime npm/legacy payload materialization path remains in exact candidate source and fresh-profile evidence |
| memory-attribution D3 | residual-evidence-partial-out-of-scope | both light-use screenshots show the same Preview Notice modal with no visible dismiss control; Escape behavior was not retested in this memory lane, but the modal constrained composer interaction |
| memory-attribution D4 | out-of-scope-for-this-lane | assistant-match settlement retention issue belongs to memory-attribution lane, not base/light-use RSS |

## Defects

- **MEM-BASE-1** (P1, residual): Fresh-boot steady/light-use RSS remains above the 150 MiB budget (quiescent final 314.4 MiB, light-use peak 314.9 MiB)
  - Evidence: analysis.json quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples
  - Reproduction: Run acquire-and-run.sh, which serializes /tmp/dsh44-runtime-lock then launches /Users/devin/dsh-fleet44-runtime/dsh-gpui with isolated HOME and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build; measure external process-tree RSS with memory_gate.py.
- **MEM-BASE-2** (P1, residual): Fresh-profile boot still materializes legacy JavaScript payload through runtime Node/npm work (startup peak 924.6 MiB at 2026-11-29T05:40:39Z / 12596ms; legacy payload directory 737448 KiB)
  - Evidence: analysis.json npm_or_payload_process_evidence, startup_peak; profile-size.txt; legacy-payload-materializer.config.json/legacy-payload-complete.json when present
  - Reproduction: Use a completely fresh isolated HOME as in run-validation.sh and inspect startup samples/process commands plus payload directory sizes before cleanup.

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
- Candidate materialization: exact candidate `rust/apps/dsh/src/runtime_boot.rs:447-455` defaults to `node` on PATH for legacy payload materialization; `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-145` invokes `npm install ... typescript@...` when TypeScript is absent.
- Candidate worker mitigation: exact candidate `rust/crates/cordis/src/js_bridge/node_worker.rs:66-73` documents idle reaping because resident workers pin tens of MiB; this shows the intended mitigation, but the measured resident activation worker still determines the whole-app 150 MiB result.
- Oracle contract: TypeScript oracle `apps/desktop/README.md:116,125,127` requires runtime self-containment/no system Node or pnpm dependency and exclusive owned package-manager state. There is no TypeScript oracle fresh-boot whole-app RSS benchmark because the oracle is Electron/Node-class, so RSS was evaluated mechanically against the Rust product memory target, not by similarity.
- Small exact source excerpts are in `source-excerpts.txt`; oracle/reference grep output is in `source-refs.txt`.

## Timing and interaction evidence

`timestamps.log` contains run start, shell pid detection, light-use driving start/end, screenshot times, gate finish, and isolated-profile cleanup. Screenshots: `light-use-composer.png`, `light-use-end.png`. Window geometry: `window-geometry.txt`. Lock serialization: `lock-wait.log` plus `acquire-and-run.sh`. Both screenshots show the Preview Notice modal still open; hover/click/typing events were delivered to the application window, but composer activation was constrained. This does not weaken the base-memory failure because quiescent RSS itself was 314.4 MiB before any driving.

## Reproduction

1. Verify `/Users/devin/dsh-fleet44-runtime/build-manifest.json` candidate commit `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and binary sha256 values.
2. Acquire `/tmp/dsh44-runtime-lock` using `acquire-and-run.sh` (never steal another lane's lock).
3. The script runs `run-validation.sh`, launching `/Users/devin/dsh-fleet44-runtime/dsh-gpui` with fresh isolated `HOME=/tmp/dsh44-memlight-profile/home`, `DSH_DESKTOP_HOST=/Users/devin/dsh-fleet44-runtime/dsh`, and `DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build`.
4. `memory_gate.py` samples `ps -axo pid=,ppid=,rss=,command=` every 1s startup/1.5s light-use and 2s quiescent, stores exact UTC timestamps and per-process rows in `measure-raw.json`, then SIGTERMs the root and audits cleanup.
5. `analyze_memory.py` produces `analysis.json`; this file is generated by `finalize.py`.

## Artifact discipline

No binaries, target directories, node_modules, payload caches, or isolated runtime state were copied here. Payload config/report small JSON files may be present as evidence; the large isolated profile itself was removed. Temporary `/tmp/dsh44-memlight-profile` was deleted by `run-validation.sh`; `/tmp/dsh44-memlight-ui-driver` was removed after analysis by the validation wrapper/finalizer.
