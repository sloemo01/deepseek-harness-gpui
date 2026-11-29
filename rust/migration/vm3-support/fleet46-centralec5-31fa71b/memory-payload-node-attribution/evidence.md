# fleet46 memory-payload-node-attribution — exact candidate 31fa71b4669701467269b310d760e99e69779a77

## Verdict: FAIL — both fleet45 defects residual, effectively unchanged

## Runtime freshness and serialization
- Binary: `/Users/devin/dsh-fleet46-runtime/dsh-gpui`, sha256 `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b` — matches `/Users/devin/dsh-fleet46-runtime/build-manifest.json`, whose `candidate_commit` is exactly `31fa71b4669701467269b310d760e99e69779a77`.
- binary_built_at: 2026-11-29T06:28:47.371348+00:00 (manifest); file mtime Nov 28 22:28:47 local.
- Lock: acquired `/tmp/dsh46-runtime-lock` at 2026-11-29T06:38:03Z after a 2m49s queue wait (never stolen; owner/pid written inside), released after measurement+analysis at ~06:40:05Z. Other lanes held it before/after — serialized correctly.
- launch_at 2026-11-29T06:38:03.961Z, screenshot_at 06:38:39.352Z, measure_end_at 06:39:49.871Z.
- Isolated first-launch env: fresh HOME / DSH_HOME / DSH_DESKTOP_INSTANCE_DIR / NPM_CONFIG_CACHE under `/tmp/dsh46-memory-payload-node-attribution-profile` (deleted in cleanup; verified absent).

## Measured numbers (fleet46 vs fleet45 in parentheses)
- Process-tree PEAK RSS: 1,003,632 KiB = 980.1 MiB (945.3 MiB) at 06:38:21Z, during npm/materialization — residual, marginally worse within noise.
- Process-tree STEADY RSS: 309,312 KiB = 302.1 MiB (305.5 MiB) = 2.01x the 150 MiB budget.
- Retained node-worker steady RSS: 164,688 KiB = 160.8 MiB (168.3 MiB) = 53.2% of the steady tree.
- node-materializer peak 481.4 MiB (476.3); npm-install peak 678.7 MiB (648.1).
- DSH_HOME logical payload bytes: 664,346,102 — BYTE-IDENTICAL to fleet45. legacy-plugin-payload tree: 664,158,493 bytes / 32,772 files — byte-identical. npm cache: 291,586,349 (+73 bytes vs fleet45). Isolated root total: 955,932,547 logical bytes.
- Materializer config: sourceRoot `/Users/devin/dsh41-integrated-build`, installationPackage `@deepseek-ai/dsh`, entry_count 129 (same as fleet45).
- Payload report: key 024f7e82338391fd75e7c782, 614 packages, 1306 scanned files, 2612 compiled files, 59 externals, 0 missing.
- Node worker pids [23309, 23324], simultaneous peak 2 — same designed metadata/activation split as fleet45; NO accidental restart loop.
- Final-45s idle growth: 32 KiB — no leak signal.
- Process-tree cleanup: every observed pid verified exited; zero leftovers attributable to this lane.

## Why residual is mechanical, not hand-waved
- `git diff 94dca8916 31fa71b46 -- rust/apps/dsh rust/crates/cordis` is EMPTY; md5s of runtime_boot.rs, legacy-payload-materializer.mjs, node_worker.rs, inventory.rs, desktop_plane.rs are identical between the fleet45 and fleet46 candidates (see static-oracle-comparison.md).
- No `max-old-space-size`/heap bound anywhere in the runtime node paths at exact candidate.
- The inter-candidate delta (53 files) is confined to client UI, llm streaming, session-title — none of it touches payload, npm, or the node worker.
- Byte-identical on-disk payload (664,346,102 bytes both fleets) is direct behavioral confirmation.

## Defects
### DEFECT-1 (high, fleet45 residual): first-launch legacy payload materialization still peaks at 980.1 MiB tree RSS and writes 633.6 MiB logical payload into DSH_HOME (911.7 MiB logical cold isolated footprint incl npm cache)
Reproduction: launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE and sample the process tree; exact env/commands in exact-commands.txt. Oracle contradiction: apps/desktop/README.md requires running without system Node/pnpm and forbids core installation at startup; packages/boot/plugin-manager/src/official-install-target.ts:48-50 treats a missing built runtime as a checkout preparation error, not a runtime bootstrap.
### DEFECT-2 (medium, fleet45 residual): retained Node compatibility worker dominates steady-state memory at 160.8 MiB (53.2% of a 302.1 MiB tree) with no heap bound
Same reproduction; steady worker RSS 164,688 KiB. Structural: node_worker.rs spawns bare `node` with no `--max-old-space-size`; the 15s idle reap does not apply while activations remain live.

## Pass/fail matrix
- binary_freshness: pass
- runtime_lock_serialization: pass
- first_launch_payload_memory_spike: fail
- first_launch_payload_disk: fail
- oracle_prepared_runtime_parity: fail
- payload_scoped_to_live_gpui_rows: fail (129 entries incl. desktop-replaced rows; installation-wide closure)
- steady_node_memory_attribution: fail
- accidental_worker_restart_loop: pass_none_observed
- idle_leak_final45: pass_no_growth_signal (32 KiB)
- process_tree_cleanup: pass
- second_launch_cached_payload: not_run

## Caveats
- Build checkout `/Users/devin/dsh41-integrated-build` currently sits at aa92bf50, a strict descendant of the candidate; the delta is 17 rust client-UI files only, zero payload/materializer/inventory/node inputs, so memory attribution is unaffected. Materializer inputs it reads (TS packages tree) are unchanged.
- `remaining_after_cleanup` in launch-meta.json lists shell pid 17919 because the SIGTERM reaping race is checked before the zombie clears; `shell_returncode: -15` and post-hoc `os.kill(pid,0)` enumeration of all 20+ observed pids confirm NONE remain alive.
