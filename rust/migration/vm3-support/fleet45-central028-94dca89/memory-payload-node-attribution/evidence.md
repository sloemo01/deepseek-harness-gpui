# fleet45 memory-payload-node-attribution — evidence

Candidate: 94dca89161d346718661593dcac0d0b06be36273 (central 028c2cb8 integration).
Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.

## Binary freshness (pass)

- Manifest `/Users/devin/dsh-fleet45-runtime/build-manifest.json`: candidate_commit 94dca89161d346718661593dcac0d0b06be36273, built_at 2026-11-29T06:01:22.763363+00:00.
- Verified sha256 of `dsh-gpui` = 5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f (matches manifest); mtime 2026-11-28T22:01:22 local. `dsh` sha256 e3ab2e75...73e also matches.
- Launch 2026-11-29T06:04:26.911Z, screenshot 06:05:03.077Z, measure end 06:06:12.801Z — all after binary build.

## Runtime serialization (pass)

- Atomic mkdir `/tmp/dsh45-runtime-lock` acquired 06:04:26Z after a 2m20s wait behind lane commands-goal-plan-permission-residual; never stolen; released 06:06:33Z after process-tree kill. Owner/pid files written inside. See lock-wait.log.

## Static comparison (exact candidate, mechanical)

`git diff 2675a9da...94dca8916 -- rust/apps/dsh rust/crates/cordis` is EMPTY (0 lines). Every file backing the fleet44 memory analysis — `runtime_boot.rs`, `legacy-payload-materializer.mjs` (md5 4d263d4618bad8369ae1544accfb0efc, identical across both candidates), `rust/crates/cordis/src/js_bridge/node_worker.rs` (md5 14677997b4cdc8ffdc96065d4176de93, identical), boot-plane `desktop_plane.rs`/`inventory.rs` — is byte-identical between the fleet44 and fleet45 candidates. The inter-candidate delta is GPUI client UI only (model picker, workspace title projection, central-028c2cb8 visual parity merge). `git grep` for `max-old-space-size`/`max_semi_space` at the candidate still has zero hits: no V8 heap bound. Full oracle comparison with file/line refs in static-oracle-comparison.md (oracle: apps/desktop/README.md:125-127, packages/boot/plugin-manager/src/official-install-target.ts:48-50 in /Users/devin/repos/deepseek-harness).

## Runtime numbers at 94dca8916 (vs fleet44 at 2675a9d)

| metric | fleet45 | fleet44 | verdict |
|---|---|---|---|
| tree peak RSS | 967968 KiB (945.3 MiB) | 950.2 MiB | residual, effectively unchanged |
| npm-install peak RSS | 663696 KiB (648.1 MiB) | 649.3 MiB | residual, unchanged |
| node-materializer peak RSS | 487696 KiB (476.3 MiB) | 461.6 MiB | residual, slightly worse |
| tree steady (last sample) | 312848 KiB (305.5 MiB) | 311.1 MiB | residual, 2.04x the 150 MiB budget |
| node worker steady RSS | 172336 KiB (168.3 MiB) | 170.3 MiB | residual, unchanged |
| node worker share of steady tree | 55.1% | 54.7% | residual |
| DSH_HOME logical bytes | 664346102 (633.6 MiB) | 664346102 | byte-identical, residual |
| legacy payload logical bytes | 664158493 | 664158493 | byte-identical |
| isolated root logical bytes (incl cold npm cache) | 955932474 (911.6 MiB) | 911.6 MiB | residual |
| npm cache logical bytes | 291586276 (278.1 MiB) | 278.1 MiB | residual |
| materializer requested entries | 129 | 129 | unchanged |
| node worker pids / simultaneous peak | 2 / 2 | 2 / 2 | unchanged designed metadata/activation split |
| final-45s idle growth | 16 KiB | 96 KiB | no leak signal, pass |
| worker restart loop | none observed | none | pass |

Peak composition at 06:04:41.878Z: npm-install 663696 KiB + node-materializer 208832 KiB (at that instant) + dsh-gpui 80288 + dsh-host 15152 — first-launch payload materialization with system node/npm still dominates boot memory.

## Defects

### DEFECT-1 (high, fleet44 overlap: residual — effectively unchanged)
First-launch legacy payload materialization still peaks at 945.3 MiB process-tree RSS and writes 633.6 MiB logical payload bytes into DSH_HOME (911.6 MiB logical cold isolated footprint including the npm cache). Byte-identical disk footprint to fleet44; materializer and boot code byte-identical at source. Reproduction: launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE per exact-commands.txt; sample process tree at 1s interval for 105s.

### DEFECT-2 (medium, fleet44 overlap: residual)
Retained Node compatibility worker still dominates steady-state memory: 168.3 MiB (55.1% of the 305.5 MiB steady tree), no heap bound (`git grep max-old-space-size` empty at candidate). Worker pid stable, no restart loop; the two-pid observation is the designed metadata/activation split (node_worker.rs:556-575), unchanged since fleet44.

## Non-defect confirmations
- No accidental worker restart loop: exactly 2 node worker pids across 100 samples, both long-lived.
- No idle leak: final 45s tree growth 16 KiB (noise).
- Process tree cleanup: all measured pids dead after SIGTERM; isolated profile and lock removed (post-cleanup-verification.txt).

## fleet44 classification at 94dca8916
- memory-attribution-D1-first-launch-payload: residual (unchanged mechanism, effectively unchanged numbers)
- memory-attribution-D2-node-worker-steady-memory: residual
- memory-attribution-D2-worker-replaced-once: unchanged (still fixed/designed split)
- memory-base-light-MEM-BASE-1-steady-tree-over-150: residual (305.5 MiB steady)
- memory-base-light-MEM-BASE-2-boot-install-explosion: residual unchanged
- second-launch cached payload: not run (out of time budget; same as fleet44)
