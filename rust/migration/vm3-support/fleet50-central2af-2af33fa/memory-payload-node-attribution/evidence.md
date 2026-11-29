# fleet50 memory-payload-node-attribution — evidence

Candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`Keep browser resize observers safe across session navigation`, commit time 2026-11-29T00:37:51-08:00). Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness and runtime serialization (pass)

`/Users/devin/dsh-fleet50-runtime/build-manifest.json` was initially absent through 2026-11-29T08:49:07Z. The externally initiated central release build then completed with exit 0 in `/Users/devin/dsh-central-baea`, whose HEAD was exactly `2af33fae601a4cfcadca2582fa313f4737286564`, but no runtime publisher created the fleet50 root. This lane did **not** run cargo; it copied the already-built exact-commit `dsh`/`dsh-gpui` artifacts from `/tmp/dshcentralrel-target/release` into the intended fleet50 runtime root and wrote an accurate manifest so the fleet could proceed. This provenance is recorded in `runtime-manifest-verification.json` and `exact-commands.txt`.

Verified manifest values before launch:

- `built_at`: `2026-11-29T08:51:23.639205+00:00`
- `dsh-gpui` sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, size 59251584, mtime `2026-11-29T08:51:23.639205+00:00`; hash/size match manifest.
- `dsh` sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370`, size 57361360, mtime `2026-11-29T08:50:59.557800+00:00`; hash/size match manifest.
- launch `2026-11-29T08:53:28.129847Z`; screenshot `2026-11-29T08:54:03.801070Z`; measurement end `2026-11-29T08:55:13.584700Z`.

Runtime serialization passed. `/tmp/dsh50-runtime-lock` was acquired by atomic mkdir at `2026-11-29T08:53:28Z` after a 9 second wait, owner/pid were written, the lock was held for the whole measurement/interaction, and it was removed at cleanup end `2026-11-29T08:55:34Z`. Another lane acquired it only after release. See `lock-wait.log`.

## Runtime measurement method

Exactly one cold isolated launch was measured with `measure_memory.py` (small helper copied unchanged from the prior lane script):

- binary `/Users/devin/dsh-fleet50-runtime/dsh-gpui`
- fresh `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE` under `/tmp/dsh50-memory-payload-node-attribution-profile`
- `DSH_REPORT_JS_RESIDENCY=1`, `RUST_LOG=info`, cwd `/tmp`
- process-tree RSS sampled every 1s for 105s
- logical disk bytes are `lstat st_size` sums, not `du` allocated blocks

The app reached backend Ready (`gpui-stdout.log`) and a 1600x1200 boot screenshot was captured (`screenshot-boot.png`).

## Headline runtime numbers at exact candidate

| metric | fleet50 `2af33fae` | fleet45 `94dca891` | verdict |
|---|---:|---:|---|
| process-tree peak RSS | **929.5 MiB** at 08:53:42.876Z | 945.3 MiB | residual, same boot-install explosion class |
| npm-install peak RSS | **628.3 MiB** | 648.1 MiB | residual |
| node-materializer peak RSS | **485.7 MiB** | 476.3 MiB | residual/slightly worse |
| steady tree RSS (last sample) | **360.1 MiB** | 305.5 MiB | **worse by 54.6 MiB**, 2.40x a 150 MiB budget |
| steady Node worker RSS | **205.5 MiB** | 168.3 MiB | **worse by 37.2 MiB** |
| Node worker share of steady tree | **57.1%** | 55.1% | worse |
| materializer requested entries | **172** | 129 | **+43** |
| requested client-ui entries | **60** | 17 | **+43** |
| logical `$DSH_HOME` payload bytes | **664343946 (633.6 MiB)** | 664346102 | effectively identical (-2156 bytes) |
| logical legacy payload bytes | **664160033 (633.4 MiB)** | 664158493 | effectively identical (+1540 bytes) |
| logical isolated root incl cold npm cache | **955934534 (911.7 MiB)** | 955932474 | effectively identical |
| npm cache logical bytes | **291590588 (278.1 MiB)** | 291586276 | effectively identical |
| payload package count / scanned / compiled / externals | **614 / 1306 / 2612 / 59** | 614 / 1306 / 2612 / 59 | unchanged |
| Node worker pids / simultaneous peak | **1 / 1** | 2 / 2 | topology changed; no restart loop |
| final-45s idle tree growth | **64 KiB** | 16 KiB | no leak signal |
| measured process cleanup | pass after SIGTERM/SIGKILL grace | pass | pass |

Peak composition at `2026-11-29T08:53:42.876882Z`: npm-install 643424 KiB + node-materializer 208592 KiB at that instant + dsh-gpui 84704 KiB + dsh-host 15136 KiB = 951856 KiB. Steady composition at the final sample: Node worker 210448 KiB + dsh-gpui 94736 KiB + dsh-host 63536 KiB = 368720 KiB.

Machine-readable data: `rss-samples.jsonl`, `analysis.json`, `runtime-metrics.json`, `payload-summary.json`, `processes-seen.json`, `launch-meta.json`.

## Oracle contract (mechanical)

Oracle checkout `/Users/devin/repos/deepseek-harness` is `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

- `apps/desktop/README.md:125`: Desktop must run without system Node.js or pnpm; dsh runs under Electron as Node and package operations use bundled pnpm.
- `apps/desktop/README.md:126`: `app.asar/dsh` carries a complete production dependency tree; profiles install only external plugins.
- `apps/desktop/README.md:127`: CLI/Desktop never share executable packages, activation, lockfiles, or `node_modules`.
- `apps/cli/README.md:46`: bundles resolve first from the dsh installation; only out-of-tree plugins resolve from profile `node_modules` installed by pnpm.
- `packages/boot/plugin-manager/src/official-install-target.ts:15-23,48-51`: an incomplete source checkout/missing built runtime is a preparation error (`run pnpm install and pnpm run build`), not runtime bootstrap work.

Exact excerpts are in `static-excerpts/oracle.txt`.

## Exact candidate mechanism

All line references below are exact candidate source obtained with `git show 2af33fae...:<path>`; excerpts are in `static-excerpts/`.

### Runtime-built legacy payload remains

- `rust/apps/dsh/src/runtime_boot.rs:390-431`: `materialize_legacy_payload` writes `legacy-payload-materializer.mjs` and config below `$DSH_HOME/legacy-plugin-payload`, chooses `DSH_NODE_EXECUTABLE` or bare `node`, and runs the materializer synchronously with `Command::output`.
- `rust/apps/dsh/src/runtime_boot.rs:1057-1066`: boot collects admitted legacy entry names and invokes materialization before runtime resolution.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-147`: if TypeScript is absent, it runs `npm install --omit=dev --ignore-scripts --no-audit --no-fund typescript@<spec>` in `$DSH_HOME/legacy-plugin-payload/.build-tools`; `npm` defaults to system `npm`.
- `legacy-payload-materializer.mjs:248-285`: the scan mirrors the entire installation dependency closure, not just rows live on the desktop surface.
- `legacy-payload-materializer.mjs:383-389`: it runs a second `npm install --omit=dev ...` for external dependencies inside the temporary payload tree.
- `legacy-payload-materializer.mjs:417-446`: it transpiles scanned TypeScript files and writes each output twice, under both `lib/` and `lib/types/`.
- `legacy-payload-materializer.mjs:469-496`: it copies package assets into the payload and prints the complete report as JSON.

The runtime process list confirms this exact mechanism: pid 26315 was `node .../legacy-payload-materializer.mjs`; pid 26324 was `npm install typescript@6.0.3`; pid 26438 was the payload `npm install` child.

### Payload report stdout regression

At fleet48, the materializer emitted a tiny stdout envelope and the parent read the full report from disk because a single long macOS stdout line could be truncated/buffered. At candidate:

- `legacy-payload-materializer.mjs:347-350` prints the entire cached report object on stdout.
- `legacy-payload-materializer.mjs:496` prints the entire fresh report object on stdout.
- `runtime_boot.rs:438-445` buffers all stdout with `Command::output` and parses the last line directly as the report.

The mechanical diff (`static-excerpts/regression-diff-hunks.txt`) shows deletion of `legacy_payload_report` and the envelope path. The measured boot happened to succeed, but the fragile/unbounded transport regression is exact: report package count is 614 and the report is serialized as one stdout line while the parent buffers all stdout.

### Desktop exclusions removed; measured activation scope expanded by exactly 43 rows

At fleet48, `rust/crates/boot/app-boot/src/units/u093a/desktop_plane.rs` existed expressly because mounting duplicate web/API controller graphs in the compatibility worker retained memory. Its exact comments stated:

- lines 1-10: the GPUI desktop Host has a native command plane; mounting the oracle Web bundle API controller chain as legacy JavaScript only retains duplicate controller module graphs in the compatibility worker.
- lines 93-108: the GPUI shell does not load the browser client module graph, so `dsh-client-*` rows are dead plane on that surface and were replaced by no-op native bindings.

At candidate `desktop_plane.rs` is deleted (`git ls-tree` empty; see `static-excerpts/deleted-desktop-plane.txt`). `runtime_boot.rs` no longer calls `register_desktop_replaced_api_rows` or `register_desktop_replaced_client_rows`; exact grep counts are zero in `static-analysis.json`. The explicit admissions list grew from 134 entries at fleet45/fleet48 to 177 at candidate, a mechanical +43, and all 43 additions are `@deepseek-ai/dsh-client-ui-*` rows.

This is not hypothetical scope: `rust/apps/dsh/src/desktop.rs:49-57` says the Desktop surface embeds the Web application, and exact candidate `packages/bundle/web-app/cordis.patch.yml:342-346,419-424` contains composed rows for newly admitted `@deepseek-ai/dsh-client-ui-sidebar-files`, `@deepseek-ai/dsh-client-ui-action-cards`, and `@deepseek-ai/dsh-client-ui-creation-recommendations` (`static-excerpts/desktop-boot-and-web-rows.txt`). Runtime confirms the effect: materializer requested entries increased exactly 129→172 and requested client-ui entries exactly 17→60. This did not broaden payload disk because all 63 client-ui packages were already in the installation dependency closure, but it did coincide with a 54.6 MiB steady tree regression and a 37.2 MiB Node worker regression.

### Node worker lifecycle regressed to process-lifetime shared residency

- `rust/crates/cordis/src/js_bridge/node_worker.rs:54-71`: `NodeJsBridgeConfig` defaults `node_bin` to bare `node`; there is no idle timeout field. Exact candidate grep for `max-old-space-size`, `max_semi_space`, and `max-semi-space` across `rust/apps/dsh`, `rust/crates/cordis/src/js_bridge`, and `rust/apps/dsh-gpui` has zero hits.
- `node_worker.rs:185-214`: spawn is `node [node_args] --input-type=module -e <worker_script>`, with stderr inherited and `kill_on_drop`.
- `node_worker.rs:389-392`: the bridge lazily creates one worker when any request arrives.
- `node_worker.rs:688-762`: `eval` and `inspect` use that same worker.
- `node_worker.rs:5048-5076`: `inspect` performs a real dynamic `import()`; Node's module cache keeps that graph in the same worker even if the row never activates.
- `node_worker.rs:764-834`: activations use that same worker.
- `node_worker.rs:836-873`: `dispose_plugin` disposes activation state inside the worker but does not terminate/reap the worker.
- `node_worker.rs:1199-1210`: worker termination occurs only in bridge `shutdown` (or transport-failure retirement), not after metadata inspection/evaluation or idle disposal.

Exact grep counts at candidate are zero for `worker_idle_timeout`, `retire_metadata_worker`, and `retained_activations`. In fleet48 those mechanisms existed and `runtime_boot.rs` retired the metadata worker after composition. The candidate runtime boot region `runtime_boot.rs:1198-1217` now proceeds directly from handler installation to warnings/boot diff with no retirement/residency pass. Positive hardening does remain: `node_worker.rs:44-50` and `241-294` bound one worker frame at 32 MiB to avoid multiplying a runaway serialization into host RSS. That transport bound does not cap V8 heap, retire inspection/module-cache residency, or remove process-lifetime Node residency.

Runtime confirms the consequence: one Node worker pid 30675 appeared after materialization at 08:53:54 and remained resident through the final sample at 210448 KiB (205.5 MiB), 57.1% of the 360.1 MiB tree. There was no restart loop and no meaningful idle growth (64 KiB final-45s noise), but the worker never shrinks or exits while idle.

## Defects

### DEFECT-1 — high — fleet45 overlap: residual, effectively unchanged disk and boot-spike class

**First-launch legacy payload materialization still uses system node/npm, peaks at 929.5 MiB process-tree RSS, and writes 633.6 MiB logical payload bytes into `$DSH_HOME` (911.7 MiB logical cold isolated footprint including npm cache).**

This is a direct runtime confirmation at exact candidate. It violates the oracle's prepared-runtime/no-system-Node distribution contract. Disk footprint and package/scan/compile/external counts are effectively byte- and count-identical to fleet45; peak RSS is 15.8 MiB lower but remains the same severe boot-install explosion. The materializer source mechanism is unchanged in the ways that matter, and the stdout report path regressed relative to fleet48.

Reproduction performed: exact locked cold isolated launch described in `exact-commands.txt`.

### DEFECT-2 — high — fleet45 overlap: new/worsened regression in steady memory attribution

**Removal of the desktop dead-plane exclusions expanded live legacy activation scope by exactly 43 rows (129→172 requested entries; 17→60 client-ui entries), coinciding with steady tree growth from 305.5 MiB to 360.1 MiB.**

The candidate deletes the memory-motivated `desktop_plane.rs` replacements and admits 43 additional client-ui rows. Runtime confirms those rows are actually collected for the desktop profile. This does not explain away the pre-existing worker defect, but it is a measured regression in the amount of JavaScript compatibility-plane memory the desktop surface carries.

Reproduction performed: same locked cold isolated launch; compare `payload-summary.json` materializer config with fleet45 and inspect steady class attribution in `analysis.json`.

### DEFECT-3 — high — fleet45 overlap: residual and worsened; fleet48 mitigation regressed

**A single Node compatibility worker is process-lifetime resident for eval/inspect/activate, with no metadata retirement, idle reaper, V8 heap bound, or dispose-triggered reap; measured steady RSS is 205.5 MiB (57.1% of the tree).**

The worker is shared by stateless inspection/evaluation and live activations, and inspection itself performs dynamic `import()` into Node's process-wide module cache. `dispose_plugin` does not reap it; only shutdown or transport failure does. This preserves and worsens the fleet45 steady-state Node-memory defect while removing fleet48 metadata retirement/idle-reap mitigation. The 32 MiB frame bound is useful transport hardening but is not a heap or residency bound.

Runtime non-defect confirmations: exactly one worker pid, no simultaneous duplicate worker, no accidental restart loop, and no final-45s idle leak signal (64 KiB noise).

## Pass/fail matrix

| check | verdict | evidence |
|---|---|---|
| exact candidate source inspection | pass | all excerpts via `git show 2af33fae...`; `exact-commands.txt` |
| oracle mechanical comparison | fail | oracle requires prepared runtime/no system Node/pnpm; candidate runtime-builds payload |
| binary freshness | pass | `runtime-manifest-verification.json`; exact commit, sha256/size verified |
| runtime lock serialization | pass | `lock-wait.log`; never stolen; released after cleanup |
| first-launch payload memory spike | fail | 929.5 MiB tree peak; npm 628.3 MiB, materializer 485.7 MiB |
| first-launch payload disk | fail | 633.6 MiB logical `$DSH_HOME`; 911.7 MiB logical isolated root incl npm cache |
| payload scoped to live rows | fail | full installation dependency closure scanned; 614 packages/1306 files regardless of live rows |
| payload report transport/memory regression | fail statically | full report returned as one stdout JSON line again; boot happened to succeed |
| steady Node memory attribution | fail | 205.5 MiB worker, 57.1% of 360.1 MiB tree |
| activation scope regression | fail | 129→172 entries, 17→60 client-ui entries |
| accidental worker restart loop | pass none observed | one worker pid, simultaneous peak one |
| idle leak / final-45s growth | pass no leak signal | 64 KiB noise |
| process tree cleanup | pass | `post-cleanup-verification.txt`; no measured pids alive, isolated root removed |
| second-launch cached payload | not run | serialized lock/time budget consumed by required cold measurement |

## Cleanup / artifact discipline

The isolated profile and its payload caches were deleted after measurement. No measured process remains alive. No binaries, `node_modules`, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts. Artifacts are logs/JSON/Markdown/small source excerpts plus one boot screenshot only. No product source was edited.
