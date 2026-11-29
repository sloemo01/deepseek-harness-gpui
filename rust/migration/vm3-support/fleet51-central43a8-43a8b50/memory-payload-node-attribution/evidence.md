# fleet51 memory-payload-node-attribution — evidence

Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (direct central `gpui-rust-rewrite` snapshot).  
Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.  
Status: **FAIL** — two fleet45 memory/payload defects remain residual; steady-state Node/worker memory is materially worse even though worker duplication/restart behavior improved.

## Binary freshness and runtime serialization (PASS)

- Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json`: `candidate_commit` exactly `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, `built_at` `2026-11-29T09:24:01.185045+00:00`, `build_exit` 0.
- Launched binary `/Users/devin/dsh-fleet51-runtime/dsh-gpui`: sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, exact manifest match; size 59,335,840 bytes; copied mtime `Nov 29 01:24:01 2026` local (= 09:24:01 UTC). `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, exact match. See `binary-verification.txt`.
- Runtime source install root used by the child was `/Users/devin/dsh-central-baea`; its HEAD was exactly the candidate when verified. The actual host command is in `processes-seen.json`.
- Lock: waiter started `2026-11-29T09:27:19Z`; acquired `/tmp/dsh51-runtime-lock` fairly at `2026-11-29T09:29:34Z`; owner/pid written; released after measurement cleanup at `09:31:38Z`. Never stolen. See `lock-wait.log`.
- Launch `2026-11-29T09:29:34.029723Z`; backend log `dsh-gpui: backend Ready` in `gpui-stdout.log`; screenshot `2026-11-29T09:30:10.019665Z` (`screenshot-boot.png` shows the GPUI app and Preview Notice); measurement end `2026-11-29T09:31:19.427945Z`.
- Post cleanup at `2026-11-29T09:32:37Z`: none of measured pids 6456/6475/6483/6798/9912 existed; isolated root removed. The measurement script's immediate zombie check still saw shell pid 6456 before final reaping, but `post-cleanup-verification.txt` confirms all rows empty. Our lock was released; a later lock owner visible in that file belongs to another lane and was not touched.

## Mechanical exact-source/oracle comparison

Static candidate evidence was read with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>` from `/Users/devin/repos/deepseek-harness-gpui`, not from the mutable parent working tree. Exact excerpts are in `static-source-excerpts.txt`; machine-readable hashes/counts are in `static-analysis.json`.

TypeScript oracle checkout `/Users/devin/repos/deepseek-harness`, HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean when read):

- `apps/desktop/README.md:125`: the application “must run without a system Node.js or pnpm installation”; dsh runs under bundled Electron/Node and package operations use bundled pnpm.
- `apps/desktop/README.md:126`: core installation at startup is rejected because it adds work even when offline; `app.asar/dsh` carries a complete production dependency tree and profiles install only external plugins.
- `apps/desktop/README.md:127`: CLI/Desktop do not share executable packages, activation, lockfiles, or `node_modules`.
- `apps/cli/README.md:46`: bundles resolve from the dsh installation first; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official bundle's built runtime must already exist; absence is a checkout preparation error, not runtime bootstrap work.

Exact candidate mechanism:

- `rust/apps/dsh/src/runtime_boot.rs:390-470` still writes `legacy-payload-materializer.mjs` plus config under `$DSH_HOME/legacy-plugin-payload` and spawns `DSH_NODE_EXECUTABLE` or bare `node` (`runtime_boot.rs:423-431`) synchronously for materialization.
- `legacy-payload-materializer.mjs:136-147` runs PATH `npm install ... typescript@...` into `.build-tools` when TypeScript is absent.
- `legacy-payload-materializer.mjs:236-246` scans requested entries, but `legacy-payload-materializer.mjs:256-285` *also* scans the whole installation package dependency closure. Rows excluded at admission therefore do not bound disk/network cost.
- `legacy-payload-materializer.mjs:383-389` runs a second PATH `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for external dependencies inside a temporary payload tree.
- `legacy-payload-materializer.mjs:417-496` transpiles scanned TypeScript, writes each output under both `lib/` and `lib/types/`, copies package source/assets, installs external packages, and writes the payload report.
- `rust/apps/dsh/src/runtime_boot.rs:1000-1009` builds the persistent Node compatibility bridge, again defaulting to bare `node` with an experimental resolution loader. Exact-candidate grep for `max-old-space-size|max_semi_space` across `rust/apps/dsh`, `rust/crates/cordis/src/js_bridge`, and `rust/apps/dsh-gpui` has **zero hits**.
- `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` sets the product memory gate at 150 MiB total RSS and 16 MiB quiescent growth.

Material central43a8 changes versus fleet45 `94dca89161d346718661593dcac0d0b06be36273`:

- `rust/crates/boot/app-boot/src/units/u093a/desktop_plane.rs` is deleted; `RuntimeBootOptions.desktop_surface` and both desktop replacement registration calls were removed from `runtime_boot.rs`/`desktop.rs` (`static-source-excerpts.txt`, diff name-status in `static-analysis.json`).
- Explicit legacy admissions rose mechanically from 134 to 177; all 43 additions are `dsh-client-ui-*` rows and none were removed. Runtime requested materializer entries rose from fleet45's 129 to **172** here (`legacy-payload-materializer.config.json`). Payload package count stayed 614 because the materializer already walks the whole installation dependency closure.
- The Node bridge is substantially rewritten. It now has one `worker: Mutex<Option<WorkerProcess>>` (`node_worker.rs:102-115`) rather than the fleet45 metadata/activation split; `spawn_worker` is at `node_worker.rs:185-214`; activation is multiplexed through that worker at `node_worker.rs:764-834`; shutdown is at `node_worker.rs:1199-1210`.
- Central memory hardening is real but insufficient here: `node_worker.rs:44-50` caps one bridge frame at 32 MiB, `node_worker.rs:241-250` treats an overlong frame as transport failure, and `node_worker.rs:4864-4905` bounds serialized object expansion to 16,384 nodes and collapses non-plain service object graphs. Those changes bound pathological serialization growth, but they do not cap normal V8 heap or reduce the boot payload/admission set.

## Runtime measurements at exact candidate

Full raw samples: `rss-samples.jsonl`; grouped analysis: `analysis.json`; payload details: `payload-summary.json`, `legacy-payload-complete.json`, `legacy-payload-materializer.config.json`.

| metric | fleet45 94dca891 | fleet51 43a8b500 | delta / verdict |
|---|---:|---:|---|
| process-tree peak RSS | 967,968 KiB (945.3 MiB) | **987,776 KiB (964.6 MiB)** | +19.3 MiB; residual and worse |
| npm-install peak RSS | 663,696 KiB (648.1 MiB) | **678,752 KiB (662.8 MiB)** | +14.7 MiB; residual and worse |
| node-materializer peak RSS | 487,696 KiB (476.3 MiB) | **488,464 KiB (477.0 MiB)** | +0.7 MiB; residual |
| steady tree RSS (last sample) | 312,848 KiB (305.5 MiB) | **371,008 KiB (362.3 MiB)** | +56.8 MiB; regression, 2.42× 150 MiB budget |
| node worker steady RSS | 172,336 KiB (168.3 MiB) | **210,416 KiB (205.5 MiB)** | +37.2 MiB; regression |
| node worker share of steady tree | 55.1% | **56.7%** | still dominant |
| dsh-gpui steady RSS | about 89.1 MiB in memory-base lane | **95,168 KiB (92.9 MiB)** | worse |
| dsh host steady RSS | about 52.0 MiB in memory-base lane | **65,424 KiB (63.9 MiB)** | worse |
| requested legacy entries | 129 | **172** | +43; regression after desktop row filtering removal |
| payload report package count | 614 | **614** | unchanged |
| scanned / compiled files | 1306 / 2612 | **1306 / 2612** | unchanged |
| external dependencies | 59 | **59** | unchanged |
| `$DSH_HOME` logical bytes | 664,346,102 (633.6 MiB) | **664,343,945 (633.6 MiB)** | byte-level essentially unchanged |
| legacy payload logical bytes | 664,158,493 | **664,160,031 (633.4 MiB)** | +1,538 bytes; unchanged scale |
| isolated root logical bytes incl cold npm cache | 955,932,474 (911.6 MiB) | **955,934,363 (911.7 MiB)** | residual |
| npm cache logical bytes | 291,586,276 (278.1 MiB) | **291,590,418 (278.1 MiB)** | residual |
| node worker pids / simultaneous peak | 2 / 2 | **1 / 1** | changed; duplicate-worker observation fixed |
| final 45s idle tree growth | 16 KiB | **0 KiB** | PASS, no idle leak signal |
| worker restart loop | none | **none** | PASS |

Peak composition at `2026-11-29T09:29:43.419243Z` (elapsed 9.389s):

- `dsh-gpui` pid 6456: 85,152 KiB
- `dsh` desktop host pid 6475: 15,040 KiB
- node materializer pid 6483: 208,832 KiB
- npm install pid 6798: 678,752 KiB
- total: **987,776 KiB / 964.6 MiB**

Steady composition at last sample `2026-11-29T09:31:19` approximates:

- `dsh-gpui`: 95,168 KiB
- `dsh` host: 65,424 KiB
- single persistent node worker pid 9912: 210,416 KiB
- total: **371,008 KiB / 362.3 MiB**

The npm child command captured in `processes-seen.json` includes 59 external installs (`zod`, `@js-temporal/polyfill`, `rrule`, `@vscode/ripgrep`, `sharp`, `sherpa-onnx-node`, etc.). The bridge worker command is bare `node --experimental-loader ... --input-type=module -e <very large embedded worker script>` with no heap bound.

## Defects

### DEFECT-1 — first-launch legacy payload materialization remains a large system-node/npm boot spike and disk materialization (P1; fleet45 overlap: **residual, slightly worse**)

Fresh isolated launch still synchronously materializes the legacy JavaScript payload with system `node` and PATH `npm` before the product is ready. It peaked at **964.6 MiB process-tree RSS** and wrote **633.6 MiB logical bytes** into `$DSH_HOME` (**911.7 MiB** isolated cold footprint including npm cache). The generated payload still contains 614 packages, 59 external dependency specs, 1,306 scanned files, and 2,612 compiled outputs. This directly contradicts the oracle distribution contract at `apps/desktop/README.md:125-126` and `official-install-target.ts:48-50`: the core runtime should be prepared and bundled, not source-scanned/compiled/npm-installed into user state on first launch.

Reproduction: run `run_measurement_locked.sh` exactly as recorded in `exact-commands.txt` with fresh `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; inspect `rss-samples.jsonl`, `processes-seen.json`, and `payload-summary.json`.

### DEFECT-2 — steady-state memory remains far above budget and the retained Node worker regressed (P1; fleet45 overlap: **residual and worse**)

After boot, the tree stayed at **362.3 MiB**, 2.42× the exact candidate's own 150 MiB whole-app budget (`memory-rss-harness/src/lib.rs:17-18`). The single persistent Node compatibility worker alone retained **205.5 MiB**, 56.7% of the tree; host plus shell add another 156.8 MiB. There is still no `--max-old-space-size`/semi-space bound. Central's serialization/frame hardening did not reduce the steady footprint; the removal of GPUI desktop row replacement plus 43 re-admitted `dsh-client-ui-*` rows coincided with requested entries increasing 129 → 172 and worker RSS increasing 168.3 → 205.5 MiB.

Reproduction: same `run_measurement_locked.sh`; compare final rows in `rss-samples.jsonl` and class totals in `analysis.json` with the 150 MiB budget.

## Changed/fixed/non-defect confirmations

- **Worker duplication/restart loop: fixed/changed.** Exactly one node-worker pid (9912) existed, simultaneous node-worker peak was 1, and it lived from first appearance at `09:29:49.562940Z` through measurement termination. fleet45 had two long-lived workers by design; central now uses one multiplexed worker.
- **Idle leak: PASS in this 105s boot-only measurement.** Final 45s tree growth was exactly 0 KiB. This does not prove longer session/tool-use safety.
- **Process cleanup: PASS after reaping.** All measured pids were absent in `post-cleanup-verification.txt`; isolated temp root was removed.
- **Payload report transport risk changed but not counted as a defect here.** central43a8 removed fleet45's small-stdout-envelope/durable-report reader and again prints/parses the complete report as one stdout line. The compact report JSON in this run is 133,810 bytes (>2× 64 KiB), yet boot reached Ready, so the prior macOS truncation failure did **not** reproduce in this single first-launch measurement. Treat as a static reliability regression risk requiring a dedicated repeated first/second-launch lane, not as a validated memory defect in this lane.
- **Cached second launch: not run.** This lane kept the serialized lock for one cold-boot measurement only; no stale artifacts or payload caches were retained.

## Pass/fail matrix

| check | result | evidence |
|---|---|---|
| manifest candidate exact and binary sha256 match | PASS | `build-manifest.json`, `binary-verification.txt` |
| runtime serialization lock acquired/released without stealing | PASS | `lock-wait.log` |
| backend ready / GPUI visible | PASS | `gpui-stdout.log`, `screenshot-boot.png` |
| first-launch payload avoids system node/npm and runtime core installation | **FAIL** | oracle refs above; `runtime_boot.rs:390-470`; runtime pids 6483/6798 |
| first-launch peak within 150 MiB whole-app budget | **FAIL** | 964.6 MiB peak in `analysis.json` |
| steady whole-app memory within 150 MiB budget | **FAIL** | 362.3 MiB final in `analysis.json` |
| no unbounded dominant Node worker | **FAIL** | 205.5 MiB persistent worker; zero heap-bound grep hits |
| no worker restart loop / duplicate simultaneous workers | PASS | `analysis.json` worker_restart_observation |
| no boot-only idle growth leak over final 45s | PASS | final45_growth_kb 0 |
| measured process tree and temp state cleaned | PASS | `post-cleanup-verification.txt` |

## Artifact index

- `result.json` — machine-readable verdict and defect classifications
- `analysis.json`, `rss-samples.jsonl`, `processes-seen.json` — memory attribution
- `payload-summary.json`, `legacy-payload-complete.json`, `legacy-payload-materializer.config.json` — payload/disk evidence
- `static-analysis.json`, `static-source-excerpts.txt` — exact candidate/oracle comparison inputs
- `binary-verification.txt`, `launch-meta.json`, `timestamps.log`, `lock-wait.log` — freshness/timing/serialization
- `gpui-stdout.log`, `screenshot-boot.png` — runtime proof
- `exact-commands.txt`, `run_measurement_locked.sh`, `measure_memory.py`, `analyze_memory.py` — reproduction
