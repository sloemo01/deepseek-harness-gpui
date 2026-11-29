# fleet44 memory-payload-node-attribution evidence

Lane: `memory-payload-node-attribution`  
Candidate validated: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`devin/vm3-central6eebbc-ui-validation` / central26c6 integration)  
Runtime manifest central commit: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`; validation head/candidate commit exact match.  
Oracle: `/Users/devin/repos/deepseek-harness` (TypeScript/React), clean at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` when read. Static candidate source: `git show 2675a9d...:<path>` plus the read-only exact build checkout `/Users/devin/dsh41-integrated-build` whose `HEAD` is the same candidate. No product source was edited.

## Runtime freshness and serialization

| fact | value |
|---|---|
| binary directory | `/Users/devin/dsh-fleet44-runtime` |
| manifest `built_at` | `2026-11-29T05:19:43.209565+00:00` |
| `dsh` sha256 | `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53` (exact manifest match) |
| `dsh-gpui` sha256 | `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` (exact manifest match) |
| `dsh` mtime | `2026-11-29T05:19:42.987199+00:00` manifest; local stat Nov 28 21:19:42 2026 |
| `dsh-gpui` mtime | `2026-11-29T05:19:43.028807+00:00` manifest; local stat Nov 28 21:19:43 2026 |
| runtime lock | `/tmp/dsh44-runtime-lock` acquired by atomic mkdir at `2026-11-29T05:26:37Z`, owner `memory-payload-node-attribution`, pid 36056; released after cleanup at `05:28:43Z` |
| launch | `2026-11-29T05:26:37.540142Z`, shell pid 36418 |
| backend Ready | observed in `gpui-stdout.log` before screenshot |
| screenshot | `2026-11-29T05:27:13.537562Z`, `screenshot-boot.png` |
| measurement end / terminate | `2026-11-29T05:28:23.436557Z` |
| lock held | `05:26:37Z`-`05:28:43Z` (`lock-wait.log`) |
| post-cleanup | `post-cleanup-verification.txt`: no rows for observed app pids; isolated `/tmp` profile deleted |

The isolated launch used a fresh `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE` under `/tmp/dsh44-memory-payload-node-attribution-profile` (exact environment in `launch-meta.json` and `exact-commands.txt`). This intentionally measures a cold first launch. The runtime resolved `sourceRoot` as `/Users/devin/dsh41-integrated-build`, verified as the exact candidate and read-only. The shell supervised the sibling exact-candidate `dsh` Host automatically.

## Measured timeline

Raw data: `rss-samples.jsonl` (99 1-second samples), `processes-seen.json`, `analysis.json`, `payload-summary.json`.

| elapsed | event / RSS attribution |
|---:|---|
| 0.225 s | tree 67.9 MiB: `dsh-gpui` 50.8 + Host 14.8 + node materializer 2.3 |
| 2.3 s | external npm installer appears |
| 17.541 s | **tree peak 950.2 MiB**: shell 82.1 + Host 14.8 + materializer 203.9 + npm 649.3 |
| 18.8 s | npm installer exits |
| 26.294 s | **node materializer peak 461.6 MiB** while compiling/copying after npm |
| 29.5 s | materializer exits; two bridge workers appear |
| 30.541 s | **bridge-worker aggregate peak 271.5 MiB** (pid 37818 at 154.9 + pid 37826 at 116.4 MiB) |
| 31.6 s | transient metadata worker pid 37818 is gone; activation worker pid 37826 remains at 170.3 MiB |
| 43-97 s | steady tree flat at ~311 MiB; final 45 s growth only +96 KiB |

Sampling caveat: 1-second process-tree RSS is a lower bound for sub-second transients and for any process that deliberately detached from the shell tree. No detached extra processes were observed in post-cleanup checks, but spike values should not be treated as microsecond-exact maxima.

`npm install` visible arguments began `npm install zod@4.6.6 @js-temporal/polyfill@0.5.1 rrule@2.8.1 ...`; full captured argv is in `processes-seen.json`. The very first small TypeScript bootstrap npm run may have completed between 1-second samples, so the captured npm peak is a lower bound for all npm child memory, but the total-tree peak includes whatever tree processes existed at each sample.

## Disk/payload results

Measured before deleting the isolated tree (`payload-summary.json`). These are logical file bytes summed with `lstat().st_size`, not `du` allocated-block measurements; allocated disk use may be higher because the payload contains tens of thousands of small files:

| location | logical bytes | logical MiB | files |
|---|---:|---:|---:|
| isolated root total | 955,932,556 | 911.6 | 34,004 |
| `$DSH_HOME` total | 664,346,102 | 633.6 | 32,784 |
| `$DSH_HOME/legacy-plugin-payload` | 664,158,493 | 633.4 | 32,772 |
| payload generation `024f7e82338391fd75e7c782` | 639,785,339 | 610.1 | 32,625 |
| payload `.build-tools` | 24,348,081 | 23.2 | 145 |
| cold isolated npm cache | 291,586,358 | 278.1 | 1,217 |

Materializer report:

- key `024f7e82338391fd75e7c782`
- 614 packages in the final report
- 354 `@deepseek-ai/*` workspace package names materialized, including 72 `dsh-client-*` packages
- 59 direct external dependency names, including `sherpa-onnx-node`, `sharp`, `node-pty`, `@xterm/addon-serialize`, `koffi`, MCP/OpenTelemetry packages, and others
- 1,306 source files scanned; 2,612 compiled output files written
- 0 missing modules

Materializer config:

- `sourceRoot`: `/Users/devin/dsh41-integrated-build`
- requested admitted entries: 129 (down from fleet40's 172)
- requested `dsh-client-*` entries: 24 (down from fleet40's 67)
- desktop-replaced rows are still present in the request list: `@deepseek-ai/dsh-api-session-controller`, `@deepseek-ai/dsh-api-job-controller`, `@deepseek-ai/dsh-typert-registry`, `@deepseek-ai/dsh-host-open-in-app`, and `@deepseek-ai/dsh-cordis-client-runner` all appear.

Even though requested entries narrowed, the final payload remains broad because the materializer walks the installation dependency closure. It still materializes 72 client packages despite the GPUI desktop surface not loading the browser client module graph.

## Steady-state memory attribution

At measurement end:

| process | RSS | share of tree |
|---|---:|---:|
| `dsh-gpui` | 88.6 MiB | 28.5% |
| `dsh` Host | 52.2 MiB | 16.8% |
| retained node compatibility worker | 170.3 MiB | **54.7%** |
| **process tree total** | **311.1 MiB** | **2.07× the 150 MiB product target** |

The retained worker pid 37826 was stable from its first appearance at 29.5 s through termination (about 75 s), with RSS constant at 174,384 KiB after warmup. The overall tree grew only 96 KiB over the final 45 s. No idle leak signal was observed.

## Worker restart / lifecycle observation

Two Node bridge pids appeared simultaneously after payload materialization:

- pid 37818: observed only at 29.5-30.5 s, peak 154.9 MiB, then gone by 31.6 s.
- pid 37826: observed continuously from 29.5 s through termination, steady 170.3 MiB.

This matches the candidate's intentional split between a stateless metadata worker and the activation worker rather than an uncontrolled restart loop. The metadata worker's retirement is explicit in `rust/apps/dsh/src/runtime_boot.rs:1237-1245`; worker slots, activation protection, idle reaping, and metadata routing are in `rust/crates/cordis/src/js_bridge/node_worker.rs:246-275,556-575,883-921`.

Positive change: no repeated worker respawn or leak was observed. Residual problem: the two workers still overlap at 271.5 MiB during boot, and the retained activation worker alone remains larger than the whole 150 MiB product budget.

## Static oracle comparison

Full details: `static-oracle-comparison.md`. Key mechanical points:

1. Oracle Desktop must run without system Node.js or pnpm (`apps/desktop/README.md:125`) and carries a complete production dependency tree in `app.asar/dsh`; only external plugins belong in profile package installation (`apps/desktop/README.md:126`).
2. Oracle CLI bundle resolution looks first in the dsh installation, with profile `node_modules` for out-of-tree plugins (`apps/cli/README.md:46`).
3. Oracle official source bundles expect prebuilt runtime files; missing built runtime is a checkout preparation error (`packages/boot/plugin-manager/src/official-install-target.ts:48-50`).
4. The candidate instead writes and executes `legacy-payload-materializer.mjs` on first boot (`rust/apps/dsh/src/runtime_boot.rs:410-455`), runs npm for TypeScript (`legacy-payload-materializer.mjs:136-147`) and all externals (`:386-392`), transpiles/copies source (`:420` onward), scans the installation-wide dependency closure (`:261-285`), and launches bare `node` workers (`runtime_boot.rs:1018-1027`, `node_worker.rs:278-283`).
5. No `--max-old-space-size` or semi-space heap bound exists in the candidate runtime paths; see `verification-commands.txt` for the empty exact `git grep` result.

This is a mechanical divergence, not a similarity judgment: the oracle contract puts core runtime preparation at build/package time; the candidate performs it in user state at first launch using system tools.

## Fleet40 overlap classification

| fleet40 finding | candidate verdict | evidence |
|---|---|---|
| memory-attribution D1: first-launch payload materialization peaked ~1.55 GB tree RSS / npm ~1.24 GB and wrote 720 MB | **residual, changed in shape**. Candidate tree peak is 950.2 MiB, npm peak 649.3 MiB, materializer peak 461.6 MiB, `$DSH_HOME` payload 633.6 MiB logical bytes, isolated cold-cache logical total 911.6 MiB. Compared with fleet40 memory-base-light's cleaner 952.5 MiB boot peak, the memory spike is essentially unchanged; compared with memory-attribution's aggregate measurement it is lower but still severe. | `analysis.json`, `payload-summary.json` |
| memory-base-light MEM-BASE-2: first-boot dependency installation transient ~952 MiB and ~1 GiB profile | **residual, effectively unchanged for memory; apparent modest logical-byte reduction**. Candidate peak 950.2 MiB; isolated root 911.6 MiB logical bytes including cold npm cache; `$DSH_HOME` payload 633.6 MiB logical bytes (not directly comparable to fleet40 du block measurements). | same |
| memory-attribution D2 / memory-base-light MEM-BASE-1: steady node worker 154-207 MiB dominates; tree 336 MiB vs 150 MiB budget | **residual**. Candidate worker 170.3 MiB, still in the fleet40 range and 54.7% of the 311.1 MiB tree; tree is 2.07× budget. Boot worker peak improved from 490 MiB to a 271.5 MiB two-worker aggregate, and the metadata/activation split is deliberate. | `analysis.json` |
| memory-attribution D2 worker replaced once during boot | **changed / partly fixed**. Exactly two bridge worker pids appeared, but this is now the designed metadata+activation slot split; the metadata worker retired within ~2 s and no further respawn/leak occurred. The residual is the memory cost/overlap, not an uncontrolled restart. | `rss-samples.jsonl`, static worker refs |
| fleet40 D3 preview notice modal | **not assessed / out of this lane's scope**. The screenshot still shows Preview Notice, but no dismissability test was performed. | `screenshot-boot.png` |
| fleet40 D4 transcript transient settlement | **not assessed / not relevant to this lane's node/payload attribution scope**. | static only in fleet40 |
| idle/quiescent growth | **pass**. final 45 s tree growth +96 KiB; retained worker flat. | `analysis.json` |
| process-tree cleanup | **pass**. post-run `ps` found none of the six observed pids; isolated payload/cache tree removed. | `post-cleanup-verification.txt` |

## Defects at exact candidate

### DEFECT-1 (high): first-launch runtime payload materialization still causes a ~950 MiB process-tree spike and writes ~634 MiB of logical file bytes into `$DSH_HOME` (911.6 MiB logical cold isolated footprint)

**Status:** residual from fleet40; memory shape changed, not fixed.

Reproduction:

1. Verify `/Users/devin/dsh-fleet44-runtime/dsh-gpui` sha256 against the candidate manifest.
2. Acquire `/tmp/dsh44-runtime-lock`.
3. Launch with fresh `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE` (exact env in `exact-commands.txt`).
4. Sample the process tree once per second.
5. Observe external npm installation and TypeScript compilation/copying inside the app tree. At 17.5 s the tree reaches 973,024 KiB (950.2 MiB); npm alone is 664,880 KiB (649.3 MiB), and the materializer later reaches 472,672 KiB (461.6 MiB).
6. Inspect `$DSH_HOME/legacy-plugin-payload` before cleanup: 664,158,493 logical bytes (633.4 MiB), with 614 reported packages, 1,306 scanned files, and 2,612 compiled outputs.

Why it matters: this is synchronous first-boot work using system `node`/`npm` and network/cache-dependent package installation. It directly contradicts the oracle/package-time distribution contract cited above and the native rewrite's memory-efficiency mandate (`rust/migration/fusion/oom-and-operational-issue-research.md:7`).

### DEFECT-2 (medium): the retained Node compatibility worker still dominates steady-state memory at 170.3 MiB and lacks a heap bound

**Status:** residual from fleet40; boot lifecycle improved but steady-state attribution unchanged.

Reproduction: same launch; after materialization completes and the transient metadata worker exits, sample the tree. At steady state the retained activation worker is 174,384 KiB (170.3 MiB), compared with shell 88.6 MiB and Host 52.2 MiB. It is 54.7% of the 311.1 MiB tree and alone exceeds the 150 MiB whole-app target. `git grep` finds no `--max-old-space-size`/semi-space bound in the runtime paths. The worker launches as bare `node --experimental-loader ... --input-type=module -e <worker>`.

Positive delta: the previous opaque boot-time replacement is now explainable as a separate metadata worker plus activation worker. The metadata worker retires promptly; no restart loop or idle leak was observed. This lifecycle improvement does not solve steady-state memory attribution.

## Pass/fail matrix

| check | result | evidence |
|---|---|---|
| manifest candidate exact / sha256 / mtime fresh | PASS | `verification-commands.txt`; built 05:19:43Z, launched 05:26:37Z |
| runtime serialization lock respected | PASS | `lock-wait.log`; atomic mkdir, no stolen lock, cleanup after process termination |
| first-launch npm/payload memory spike | **FAIL** | DEFECT-1; peak 950.2 MiB |
| first-launch payload disk impact | **FAIL** | DEFECT-1; 633.6 MiB logical `$DSH_HOME` bytes, 911.6 MiB logical cold isolated total |
| oracle package-time prepared-runtime parity | **FAIL** | static oracle comparison; runtime source scan/transpile/npm install |
| payload limited to live GPUI desktop rows | **FAIL** | 614 packages materialized incl. 72 client packages; desktop-replaced API rows remain in request entries |
| steady worker memory attribution / 150 MiB budget | **FAIL** | DEFECT-2; tree 311.1 MiB, worker 170.3 MiB |
| worker restart loop / accidental worker replacement | PASS (no loop) | two designed slots, metadata retired once, activation pid stable |
| idle leak over final 45 s | PASS | +96 KiB tree; node flat |
| process cleanup / artifact cleanup | PASS | zero observed pids afterward; isolated temp tree deleted after measurement (911.6 MiB logical file bytes before deletion) |
| second-launch cached-payload behavior | NOT RUN | isolated payload had to be deleted under disk constraints; no claim made |

## Artifact discipline / cleanup

No binaries, `node_modules`, payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied into the artifact directory. `rss-samples.jsonl`, small JSON summaries, scripts, one screenshot, and text evidence only. Artifact size about 1.5 MB. The isolated runtime tree was removed after measurements; `post-cleanup-verification.txt` confirms deletion and zero remaining measured processes.
