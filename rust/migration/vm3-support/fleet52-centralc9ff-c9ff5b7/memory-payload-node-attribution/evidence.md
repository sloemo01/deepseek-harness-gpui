# fleet52 memory-payload-node-attribution — evidence

Candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (direct central `gpui-rust-rewrite` snapshot).  
Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.  
Status: **FAIL** — both fleet45 memory/payload defect classes are still residual at the exact candidate. Worker duplication/restart behavior remains fixed, and the short boot-only idle-growth check passes.

## Binary freshness, provenance, and runtime serialization (PASS)

- Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json`: `candidate_commit` exactly `c9ff5b7565c004d124b2c523119c712b01256938`, `built_at` `2026-11-29T09:59:45.796335+00:00`, `build_exit` 0, target dir `/tmp/dshcentralrel-target`.
- Launched only `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, exact manifest match; size 59,335,840 bytes, exact match. `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, exact match. See `binary-verification.json`.
- Recorded binary mtimes are in the same build minute but not byte-identical to the manifest's mtime strings (`dsh-gpui` file mtime `2026-11-29T09:58:59Z` local conversion versus manifest `09:59:45.675407+00:00`). Because the path, size, commit, and sha256 all exactly match the fresh manifest, the binary was accepted; the delta is recorded rather than hidden.
- Runtime source worktree `/Users/devin/dsh-central-baea` was exactly the candidate and clean when checked after the run (`runtime-worktree-verification.txt`). The host command captured in `processes-seen.json` uses that exact install root.
- Lock `/tmp/dsh52-runtime-lock`: waiter started `2026-11-29T10:02:18Z`, acquired fairly at `2026-11-29T10:04:17Z` by lane pid 34099, owner/pid written, held through measurement and cleanup, released at `2026-11-29T10:06:24Z`. The lock visible afterward belongs to another lane (`stop-click-cancel-residual`) and was not touched. See `lock-wait.log` and `post-cleanup-verification.txt`.
- Launch `2026-11-29T10:04:17.969989Z`; backend log `dsh-gpui: backend Ready` in `gpui-stdout.log`; screenshot `2026-11-29T10:04:53.741899Z` (`screenshot-boot.png` shows the GPUI window and Preview Notice); measurement end `2026-11-29T10:06:03.196818Z`.

## Mechanical exact-source/oracle comparison

Static candidate evidence was read with `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` from `/Users/devin/repos/deepseek-harness-gpui`, never from the mutable parent working tree. Exact line-numbered excerpts are in `static-source-excerpts.txt`; hashes/counts are machine-readable in `static-analysis.json`; the fleet51-to-candidate diff is `static-diff-43a8-to-c9ff.txt`.

TypeScript oracle checkout `/Users/devin/repos/deepseek-harness`, HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean when read:

- `apps/desktop/README.md:125`: the application “must run without a system Node.js or pnpm installation”; runtime package operations use bundled runtime/package-manager pieces.
- `apps/desktop/README.md:126`: core installation at startup is rejected because it adds work even when offline; `app.asar/dsh` carries a complete production dependency tree and profiles install only external plugins.
- `apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `packages/boot/plugin-manager/src/official-install-target.ts:48-50`: an official bundle's built runtime must already exist; absence is a checkout preparation error, not runtime bootstrap work.
- `vendor/loader/src/config/tree.ts:243-261` and `vendor/loader/src/config/entry.ts:263-275`: the oracle loader uses in-process module `import()` and mounts the imported plugin into the same Context/registry. It has no persistent compatibility Node subprocess as the normal activation topology.

Exact candidate mechanism:

- `rust/apps/dsh/src/runtime_boot.rs:386-471` still writes `legacy-payload-materializer.mjs` plus config below `$DSH_HOME/legacy-plugin-payload` and synchronously spawns `DSH_NODE_EXECUTABLE` or bare `node` (`runtime_boot.rs:423-431`) whenever the install root looks like a source checkout.
- `rust/apps/dsh/src/runtime_boot.rs:1066-1075` collects admitted legacy names and invokes materialization during profile boot.
- `legacy-payload-materializer.mjs:136-147` runs `npm install ... typescript@...` into `.build-tools` when TypeScript is absent.
- `legacy-payload-materializer.mjs:236-246` scans requested entries, but `legacy-payload-materializer.mjs:256-285` also walks the whole installation package dependency closure. Requested-row scoping therefore does not bound disk/network/memory cost.
- `legacy-payload-materializer.mjs:383-389` runs a second PATH `npm install --omit=dev --ignore-scripts --no-audit --no-fund ...` for external dependencies inside a temporary payload tree.
- `legacy-payload-materializer.mjs:417-496` transpiles/copies package source, writes outputs, installs external packages, and writes the payload report.
- `rust/apps/dsh/src/runtime_boot.rs:1009-1018` constructs the persistent Node compatibility bridge, again defaulting to bare `node`; c9ff uses `--import`/`registerHooks` rather than the older experimental loader flag, but that is a resolution-mechanism change, not memory remediation.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:102-115` still has one process-lifetime `Mutex<Option<WorkerProcess>>`; `node_worker.rs:185-214` spawns bare configured Node with no heap flags; `node_worker.rs:379-392` lazily creates/reuses it; `node_worker.rs:1201-1211` shuts it down only at bridge shutdown/transport retirement. Exact-candidate grep across the relevant Rust app/bridge scopes found **zero** `max-old-space-size`, `max_semi_space`, or semi-space heap-bound hits (`static-analysis.json`).
- `rust/migration/validation/memory-rss-harness/src/lib.rs:7,17-18` sets the candidate's own whole-app budget at 150 MiB total RSS and 16 MiB quiescent growth.

Material c9ff comparison versus the immediate fleet51 candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`:

- `legacy-payload-materializer.mjs`, `inventory.rs`, and `desktop.rs` are byte-identical; `desktop_plane.rs` remains absent.
- Explicit legacy admissions remain **177** (versus 134 at fleet45); runtime requested materializer entries remain **172** (versus 129 at fleet45). The 43-row `dsh-client-ui-*` expansion after deletion of the GPUI desktop replacement plane is unchanged.
- `runtime_boot.rs` and `node_worker.rs` changed, but the materialization trigger, bare-node defaults, lack of heap bound, single worker topology, and memory budget did not.
- c9ff does include worker activation/disposer correctness edits. Those are relevant to long-session disposal semantics, but they do not alter the measured cold-boot topology or steady RSS in this lane.

## Runtime measurements at exact candidate

Raw samples: `rss-samples.jsonl`; grouped analysis: `analysis.json`; derived comparison: `runtime-metrics.json`; payload details: `payload-summary.json`; processes/commands: `processes-seen.json`.

| metric | fleet45 94dca891 | fleet51 43a8b500 | fleet52 c9ff5b75 | verdict |
|---|---:|---:|---:|---|
| process-tree peak RSS | 945.3 MiB | 964.6 MiB | **913.3 MiB** | lower than prior measurements but still about 6.1× the 150 MiB budget; defect residual |
| npm-install peak RSS | 648.1 MiB | 662.8 MiB | **611.1 MiB** | still dominant cold-boot spike |
| node-materializer peak RSS | 476.3 MiB | 477.0 MiB | **477.0 MiB** | unchanged scale |
| steady tree RSS (last sample) | 305.5 MiB | 362.3 MiB | **370.4 MiB** | residual and worse; 2.47× budget |
| node worker steady RSS | 168.3 MiB | 205.5 MiB | **206.9 MiB** | residual and slightly worse |
| node worker share of steady tree | 55.1% | 56.7% | **55.9%** | still dominant |
| dsh-gpui steady RSS | about 89.1 MiB | 92.9 MiB | **98.4 MiB** | worse |
| dsh host steady RSS | about 52.0 MiB | 63.9 MiB | **65.1 MiB** | materially unchanged/worse than fleet45 |
| requested legacy entries | 129 | 172 | **172** | expansion unchanged |
| payload report package count | 614 | 614 | **614** | unchanged |
| scanned / compiled files | 1306 / 2612 | 1306 / 2612 | **1306 / 2612** | unchanged |
| external dependencies | 59 | 59 | **59** | unchanged |
| `$DSH_HOME` logical bytes | 664,346,102 (633.6 MiB) | 664,343,945 (633.6 MiB) | **664,344,302 (633.6 MiB)** | residual |
| legacy payload logical bytes | 664,158,493 | 664,160,031 | **664,160,033 (633.4 MiB)** | residual |
| isolated root logical bytes incl cold npm cache | 955,932,474 (911.6 MiB) | 955,934,363 (911.7 MiB) | **955,934,946 (911.7 MiB)** | residual |
| npm cache logical bytes | 291,586,276 (278.1 MiB) | 291,590,418 (278.1 MiB) | **291,590,644 (278.1 MiB)** | residual |
| node worker pids / simultaneous peak | 2 / 2 | 1 / 1 | **1 / 1** | duplication fix persists |
| final 45s idle tree growth | 16 KiB | 0 KiB | **5,392 KiB (5.27 MiB)** | PASS under 16 MiB budget; see note below |
| worker restart loop | none accidental | none | **none** | PASS |

Peak composition at `2026-11-29T10:04:32.650650Z` (elapsed about 14.7s):

- `dsh-gpui` pid 60757: 85,024 KiB
- `dsh` desktop host pid 60763: 15,104 KiB
- node materializer pid 60770: 209,264 KiB at that instant; class peak 488,400 KiB / 477.0 MiB
- npm install pid 60992: 625,808 KiB / 611.1 MiB
- total: **935,200 KiB / 913.3 MiB**

Steady composition at final sample `2026-11-29T10:06:02.183323Z`:

- `dsh-gpui`: 100,768 KiB / 98.4 MiB
- `dsh` host: 66,688 KiB / 65.1 MiB
- single persistent node worker pid 65193: 211,872 KiB / 206.9 MiB
- total: **379,328 KiB / 370.4 MiB**

The captured cold-boot commands are direct evidence: pid 60770 is bare `node .../legacy-payload-materializer.mjs ...`; pid 60992 is `npm install` with 59 external dependency specs; pid 65193 is bare `node --import .../legacy-runtime-resolution-loader.mjs --input-type=module -e <embedded worker script>` with no heap bound. The one `other` process was transient `osascript` for a Documents-path query, not Node payload memory.

## Defects

### DEFECT-1 — first-launch legacy payload materialization remains a large system-node/npm boot spike and disk materialization (P1; fleet45 overlap: **residual**)

Fresh isolated launch still synchronously materializes the legacy JavaScript payload with system `node` and PATH `npm` before ready. It peaked at **913.3 MiB process-tree RSS** and wrote **633.6 MiB logical bytes** into `$DSH_HOME` (**911.7 MiB** isolated cold footprint including npm cache). The generated payload still contains 614 packages, 59 external dependency specs, 1,306 scanned files, and 2,612 compiled outputs. This contradicts the oracle distribution contract at `apps/desktop/README.md:125-126`, `apps/cli/README.md:46`, and `official-install-target.ts:48-50`: the core runtime should be prepared/bundled, not source-scanned, transpiled, and npm-installed into user state on first launch.

The peak is lower than fleet45/fleet51 measurements, but the mechanism, disk footprint, admission count, package count, and closure scan are materially unchanged. This is therefore residual, not fixed.

Reproduction: run `run_measurement_locked.sh` exactly as recorded in `exact-commands.txt` with fresh `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; inspect `rss-samples.jsonl`, `processes-seen.json`, and `payload-summary.json`.

### DEFECT-2 — steady-state memory remains far above budget and the retained Node worker still dominates (P1; fleet45 overlap: **residual and worse**)

After boot, the tree stayed at **370.4 MiB**, 2.47× the exact candidate's own 150 MiB whole-app budget (`memory-rss-harness/src/lib.rs:7,17-18`). The single persistent Node compatibility worker alone retained **206.9 MiB**, 55.9% of the tree; host plus shell add another 163.5 MiB. There is still no `--max-old-space-size` or semi-space bound, no idle reaper, and no metadata/activation split retirement; the worker is simply process-lifetime until bridge shutdown/transport failure. Central c9ff's disposer correctness edits do not change this cold-boot topology.

Reproduction: same `run_measurement_locked.sh`; compare final rows in `rss-samples.jsonl` and class totals in `analysis.json`/`runtime-metrics.json` with the 150 MiB budget.

## Changed/fixed/non-defect confirmations

- **Worker duplication/restart loop: fixed and still fixed.** Exactly one node-worker pid (65193) existed; simultaneous node-worker peak was 1; it first appeared at `2026-11-29T10:04:44.104592Z` and persisted through termination. No accidental restart loop was observed.
- **Boot-only idle leak check: PASS, with an observation.** Final 45s growth was 5,392 KiB / 5.27 MiB, under the 16 MiB budget. Almost all of it was a single step in `dsh-gpui` from 95,392 to 100,768 KiB at about elapsed 91.5s, after which RSS stayed flat; the node worker delta was exactly 0 KiB. This is not counted as a leak defect in this short measurement, but longer soak coverage remains necessary.
- **Process cleanup: PASS after reaping.** `post-cleanup-verification.txt` shows no measured pid rows and no isolated root. The measurement script initially still saw shell pid 60757 as a zombie/child-reaping artifact immediately after SIGKILL, but later direct `ps` verification was empty for every measured pid.
- **Backend ready: PASS.** `gpui-stdout.log` reached `dsh-gpui: backend Ready`; screenshot confirms the app window.
- **Cached second launch: not run.** This lane held the shared lock for one cold-boot measurement only.
- **Long session/tool-use leak behavior: not measured.** The disposal-related c9ff worker edits require interaction/session coverage outside this boot-only lane.

## Pass/fail matrix

| check | result | evidence |
|---|---|---|
| manifest candidate exact, build successful, binary sha256/size match | PASS | `binary-verification.json` |
| runtime serialization lock acquired/released without stealing | PASS | `lock-wait.log`, `post-cleanup-verification.txt` |
| exact candidate static source used | PASS | `static-analysis.json`, `static-source-excerpts.txt` |
| oracle mechanical comparison recorded with file/line refs | PASS | `oracle-excerpts.txt` |
| backend ready / GPUI visible | PASS | `gpui-stdout.log`, `screenshot-boot.png` |
| first-launch payload avoids system node/npm and runtime core installation | **FAIL** | oracle refs; `runtime_boot.rs:423-431`; runtime pids 60770/60992 |
| first-launch peak within 150 MiB whole-app budget | **FAIL** | 913.3 MiB peak in `analysis.json` |
| first-launch payload disk avoids large user-state materialization | **FAIL** | 633.6 MiB `$DSH_HOME`, 911.7 MiB isolated cold footprint |
| payload cost bounded to requested/live rows | **FAIL** | full install dependency closure at materializer lines 256-285; 614 packages versus 172 requested entries |
| steady whole-app memory within 150 MiB budget | **FAIL** | 370.4 MiB final |
| no unbounded dominant Node worker | **FAIL** | 206.9 MiB persistent worker; zero heap-bound hits |
| no worker restart loop / duplicate simultaneous workers | PASS | `analysis.json` worker_restart_observation |
| boot-only idle growth under 16 MiB budget | PASS | 5.27 MiB final-45s growth |
| measured process tree and temp state cleaned | PASS | `post-cleanup-verification.txt` |

## Artifact index

- `result.json` — machine-readable verdict and defect classifications
- `runtime-metrics.json`, `analysis.json`, `rss-samples.jsonl`, `processes-seen.json` — memory attribution
- `payload-summary.json` — payload/disk evidence
- `static-analysis.json`, `static-source-excerpts.txt`, `static-diff-43a8-to-c9ff.txt`, `oracle-excerpts.txt` — exact candidate/oracle comparison inputs
- `binary-verification.json`, `binary-verification.txt`, `runtime-worktree-verification.txt`, `launch-meta.json`, `timestamps.log`, `lock-wait.log` — freshness/timing/serialization
- `gpui-stdout.log`, `screenshot-boot.png` — runtime proof
- `post-cleanup-verification.txt` — process/temp cleanup proof
- `exact-commands.txt`, `run_measurement_locked.sh`, `measure_memory.py`, `analyze_memory.py` — reproduction
