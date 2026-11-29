# V21 validation report — central tip vs oracle

Primary measured central cutoff: `3d954b1bcd5e0428ca71844351f590311e529295` (`Run the GPUI web backend in the browser (milestone 1)`), which **does include** all four post-v20-cutoff inventory commits requested for first measurement: `a2c3095b9b`, `67472dc89f`, `39811b090d`, and `9033bc328d`. During finalization central advanced to `1c44337d4fe9bd3b65e972e6a89b9dfc9d1334a1`; I therefore also rebuilt that exact current tip and re-measured the surfaces changed by the six newer commits (`pluginManager/*`, slash skill rows, and plugins extraction). Clone: `127.0.0.1:3166`; oracle: TypeScript WebUI `127.0.0.1:3080`. Hosts launched with `DSH_INSTALL_DIR=/Users/devin/repos/deepseek-harness`. Validation lane edited no product code. Before push, central advanced again through `3bf5cb2ece` (GPUI-web hero milestone 2) and three session-fork seam commits ending at `df752ef585`; those do not touch the measured Leptos web inventory/skill paths, so I did not chase the target a second time. The live measurements below therefore mean exactly `1c44337d4f` when they say current tip.

Build identity:

- 3d full-matrix host (`v21-build-artifact-hashes.json`): 189,647,040 bytes sha256 `c29fb97fa0c0c5c64fe82a2033b05b054ebb941781ed02d152c14b057e50aa9e`; wasm 41,288,203 bytes sha256 `12e60bfe68fecdb36c73f2abaaaa32568bc24e8de9b6cd8526e54ebe0f2a75e9`; central rebuild reproducible.
- current-tip targeted host (`v21-current-build-artifact-hashes.json`): commit `1c44337d4f`, debug host 189,617,600 bytes sha256 `ff6f8afaec221a4a94336df3bb814de90755ac7809363d81921fa16ad825346f`; same wasm sha256/byte count. The client wasm inputs were unchanged by the post-cutoff commits, so the existing wasm artifact was repacked without recompiling.

## Verdict

**PARTIAL / NOT 100%.** At current central tip the biggest v20/v21 performance blocker is fixed: `listBundles` is now faster than oracle in this local measurement. Runtime plugin rows are also much cleaner semantically (`0` common-row field mismatches; no `fiberPhase` drift), but exact inventory parity still fails: 218 vs 220 rows, 4 normalized rows missing and 2 unexpected native-picker rows present, and the plugin-market bundle is incorrectly disabled/missing rows. Slash skill rows still flap away after initially appearing. The visual surfaces that were not touched by the post-cutoff commits remain strong: home hero visible geometry, shell chrome, context meter, automation extraction/CRUD, memory steady state, and plugin built-in rows are exact; plugins mechanical extraction has **0 reconciled real product deltas** after accounting for the oracle extractor nested-text artifact.

## Mandated matrix

| item | verdict | evidence |
|---|---|---|
| current-tip `listBundles` latency, oracle-ballpark | **PASS** | clone first 55.83ms / second 43.33ms; oracle first 734.19ms / second 144.47ms; ratios 0.08×/0.30× for the same 25-row surface (`v21-listbundles-timing-probe.json`). At the 3d cutoff this was still 112,342.63ms cold / 48,530.23ms warm, so `96a50956c6` is a dramatic improvement (`v21-tip3d-listbundles-timing-probe.json`). |
| current-tip `listBundles` rows/flags/order/descriptions | **PARTIAL** | count 25/25 and order exact, but one real bundle mismatch remains: `@deepseek-ai/dsh-experimental-plugin-market-bundle` is oracle `enabled:true`, clone `enabled:false`; its plugin-market rows are correspondingly absent/disabled in clone raw rows. `mismatchCount:1`, `rawFieldMismatchCount:2`, `orderMismatchCount:0` (`v21-listbundles-probe.json`). At 3d the projection was semantically exact (`v21-tip3d-listbundles-semantic-compare.json`), so this is a current-tip regression. |
| current-tip `listPlugins` 220 rows | **FAIL — closer semantically, still not exact** | oracle 220, clone 218, clone latency 27ms vs oracle 124ms, zero common-row field mismatches. Normalized missing 4: plugin-market host/UI plus native directory-picker host/UI entries `6c1b8a8b`/`7cbf2c61`; normalized extra 2: same native picker modules with clone entry IDs `604dcb3a`/`d79b7a8d` (`v21-listplugins-normalized-compare.json`). |
| post-v20 inventory commits at 3d cutoff | **MEASURED — meaningful but insufficient** | at 3d, rows improved from v20's 215 to 217: the two plugin-market rows appeared, while `include` and the two native-picker rows remained missing; 16 `fiberPhase` mismatches remained (`v21-tip3d-listplugins-normalized-compare.json`, `v21-listplugins-semantic-compare.json`). At current tip the include row and fiberPhase drift are fixed, but plugin-market rows regressed and native-picker IDs still differ. |
| slash cold-start skill-row stability at current tip | **FAIL** | 250ms probe: 10 rows including `dsh-doc` and `office`; 500/1200/2000/3300ms probes: only the same 8 command rows, with both skill rows absent. Because command rows remain visible, this is a real skill-row flap, not the earlier host-saturation empty-menu artifact (`v21-current-slash-startup-probe.json`). `1c44337d4f` does not fix the visible behavior in this measurement. |
| slash at 3d cutoff | **PARTIAL** | 250ms count 8 (skills absent), then 500/1200/2000ms count 10 (skills present). A 3300ms count-0 sample captured no composer rows while the 3d host was saturated by plugin-inventory work and is inconclusive (`v21-tip3d-slash-startup-probe.json`). |
| plugins zero-real-delta reconciliation | **PASS** | raw surface rows 4 light / 4 dark; unreconciled real product deltas 0; all four built-in description rects exact: x=444,w=896,h=18 at y=228/296/364/432 (`v21-plugins-reconciliation.json`, `v21-diff-plugins-{light,dark}.md`). Current-tip light extraction still has exactly those same 4 raw rows and no additional surface rows (`v21-current-diff-plugins-light.md`). |
| extractor nested-text fix effect | **PASS as tooling measurement** | `e816331586` was not in the 3d measured host but is in current central. With a DOM-eval click step, the fixed central extractor captures all 4 nested oracle description rows (`v21-oracle-plugins-nestedfix-light.json`: 317 elements, surface 138). Diffing that fixed oracle spec against the current clone plugins spec is **rc=0 with surface deltas 0**; only 35 shell/header noise rows remain (`v21-current-diff-plugins-nestedfix-light.md`). This confirms the phantom rows were extractor-only. |
| home hero | **PASS visible geometry; structural caveat remains** | after normalizing live workspace-user prefix state, first width 167.11/167.11, second x 644.41/644.41, residual x delta 0, gaps 4/4. Oracle still has 3 intermediate zero-width children vs clone 0 (`v21-home-spacing-probe.json`). Raw home extraction warns state mismatch (29% landmark overlap), so its 3 surface rows are not chaseable product evidence. |
| shell chrome | **PASS** | selected session nested title/travel geometry and sidebar bottom More leaf geometry match oracle (`v21-shell-chrome-probe.json`). |
| context meter | **PASS** | usage `{uncachedInputTokens:15314,outputTokens:2962,cacheReadTokens:84640,cacheWriteTokens:0}`; clone footer projects/renders `103K tok·Cache hit 84.7%` plus `9 turns 9 steps·81 tok/s` (`v21-completed-turn-probe.json`). |
| automation extraction rc=0 | **PASS** | automation rc=0 in both themes with surface deltas 0/0; 35 shell/header rows are segregated state noise (`v21-diff-automation-{light,dark}.md`, `extract-clone-driver.out`). |
| automation CRUD | **PASS** | created row visible; catalog row found active; pauseOk true; deleteOk true; absent after delete; no browser panics (`v21-automation-crud-probe.json`). |
| memory drift | **PASS** | first cold probe +2,144KiB warm-up (92,448→94,592KiB); repeat steady-state probe over 15 wasm fetches +48KiB (95,408→95,456KiB), matching v20's non-leak signal (`v21-memory-probe-first.json`, `v21-memory-probe-second.json`). |
| `cargo fmt --all -- --check` | **FAIL** | exit 1; `rust/apps/dsh-gpui-web/src/bin/dsh-gpui-web-build.rs` is not rustfmt-clean (`fmt.log`). |
| wasm check | **PASS at 3d cutoff** | `cargo check -p dsh-client-web --target wasm32-unknown-unknown --no-default-features` exit 0 (`check-wasm.exit`). The 3d→1c delta did not touch this client path; not rerun after the later post-measurement central advance. |
| gpui check | **PASS at 3d cutoff** | `cargo check -p dsh-gpui` exit 0 (`check-gpui.exit`). The 3d→1c delta did not touch this crate path; not rerun after the later post-measurement central advance. |
| focused plugin-inventory test at current tip | **PASS** | `cargo test -p dsh-app-web --lib plugin_inventory -- --nocapture` exit 0, 2 passed: `composition_inventory_matches_oracle_shape_counts` and `plugin_inventory_and_manager_endpoints_return_composed_catalog` (`test-plugin-inventory.log`). Note the unit expectation is static-shape coverage; the live current-tip host still has the row/enablement mismatches above. |

## Performance finding at the 3d cutoff

Before `96a50956c6`, `sample` during a clone `listBundles` call showed the hot synchronous chain `PluginManager::list_bundles` → `declared_rows` → `inventory_entries` → `LoaderPluginInventoryFacade::plugin_inventory` → `PluginPackages::meta_of` → `resolve_resource` → `ResolutionRouter::resolve_esm` → `parent_routes_url_snapshot` (`v21-host-cpu-sample.txt`). That explains the 3d ~265–283× oracle latency. The current-tip composed-catalog path removes that blocker in the live measurement.

## Plugins extraction interpretation

At the 3d cutoff the oracle extractor omitted nested localized text inside built-in plugin rows. Consequently both themes reported exactly four apparent surface rows:

1. `Set Subagent recursion depth, count, and models.`
2. `Choose the providers web search and web fetch use.`
3. `Control how the Agent dispatches tool calls.`
4. `Limit how long each command may run and how much it may output.`

Direct DOM comparison proves those rows exist in oracle and clone with exactly equal geometry. They must not be treated as product deltas. Current-tip clone plugins extraction still produces exactly those same four raw rows when diffed against the pre-fix oracle spec and no additional real surface rows. After re-extracting oracle with the landed nested-text fix, the light plugins diff is mechanically clean: rc=0, surface deltas 0, shell/header noise 35 (`v21-current-diff-plugins-nestedfix-light.md`).

## Remaining cross-crate needs

1. `rust/apps/web` / backend inventory owner: exact live inventory is still wrong at current central despite fast composed-catalog serving — restore plugin-market host/UI rows and bundle `enabled:true`, and reconcile native directory-picker entry IDs (`6c1b8a8b`/`7cbf2c61` oracle vs `604dcb3a`/`d79b7a8d` clone). Zero common-row metadata/fiber mismatches are a real improvement to preserve.
2. Composer/skills owner: cold slash rows remain unstable at current central; `dsh-doc`/`office` appear at 250ms then disappear by 500ms and remain absent through 3300ms.
3. `rust/crates/client/web`: preserve exact home visible geometry while adding oracle's 3 zero-width intermediate row children if 100% structural parity is required.
4. GPUI-web owner: run rustfmt on `rust/apps/dsh-gpui-web/src/bin/dsh-gpui-web-build.rs`.
5. UI-spec tooling owner: central extractor text/xy click steps remain fragile in oracle navigation; use a DOM-eval click or fix selector/text clicking before relying on the nested-text fix as a clean mechanical gate.

## Artifacts

`/Users/devin/repos/dsh-vm5-worktrees/v21-artifacts/` retains evidence JSONs, diff reports, key screenshots, logs, hashes, and probe scripts. Large regenerable web-dist/host bulk is pruned after evidence capture; the final scan found no unredacted credential-like strings in retained artifacts.
