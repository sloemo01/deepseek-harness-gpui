# fleet56 lane plugin-install-activate-residual — evidence

Candidate: `71192adb8480ad4c6102f808a241edc620829e61` (direct central `gpui-rust-rewrite` snapshot)
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (pinned TS/React oracle, = origin/master, unchanged since fleet55)
Baseline: fleet55-central973e-973e205 plugin-install-activate-residual (18 residual defects + 1 partial positive)

## Method

1. Binary freshness: `/Users/devin/dsh-fleet56-runtime/build-manifest.json` candidate_commit == 71192adb, build_exit 0, built_at 2026-11-29T13:05:31Z. sha256 of `dsh` and `dsh-gpui` re-computed and matched the manifest exactly (`binary-verification.json`).
2. Exact-object static inspection: all evidence greps ran against `git show 71192adb…:path` blobs, never the mutable parent checkout. Blob hashes at 973e2052 vs 71192adb compared per file (`file-drift.json`).
3. Mechanical oracle comparison of bundle catalogs (`optional-bundle-eligibility.json`).

## Key drift finding

The fleet55→candidate delta over every defect-surface file is narrow:

- **Byte-identical** (same git object): `rust/apps/dsh-gpui/src/plugin_manager.rs`, `rust/crates/boot/plugin-manager/src/units/u094c/operations.rs`, `rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs`, `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`, `rust/crates/boot/app-boot/src/units/u093a/mod.rs`, `rust/apps/dsh/src/runtime_boot.rs`, `rust/crates/client/ui-plugin-manager/src/units/u153c/slots.rs`.
- **Changed**: `manager.rs` (+46 lines, additive only: package-owned display metadata in `list_bundles` at 589-660 plus its unit test at 2664-2702), `util/official-bundles/mod.rs` (+5 catalog lines), `ui-plugin-manager` page_view/page_model/presentation (embedded data-image artwork decoding + catalog ranking lines). None of these hunks touch install progress/log/cancel, target resolution, registry classification, update prechecks, HMR activation, management guards, validation, configuration ledger, or package-resolution publication.

## Verdicts per defect (all re-measured at 71192adb; see defects.json/pass-fail-matrix.json)

| case | surface | verdict |
|---|---|---|
| PIM-001 | Discover tab composition | residual — gpui file byte-identical, zero plugin-market refs |
| PIM-002 | Install log/progress events | residual — INSTALL_LOG_EVENT only declared (manager.rs:1914), no on_output |
| PIM-003 | Cancellation state machine | residual — applying:false only (1105), sync cancel_install (1325) |
| PIM-004 | Git/tarball target resolution | residual — dependencies.keys().last() fallback at 1208 |
| PIM-005 | Registry inspection classification | residual — continue-discard at 938, "no registry names" at 984 |
| PIM-006 | Removal lifecycle/publication | residual — no refresh_packages symbol anywhere |
| PIM-007 | listVersions classification | residual — installed_from written (1242/1452) never read in list_versions |
| PIM-008 | Update target precheck | residual — no inspect/declaration precheck before mutation |
| PIM-009 | Update progress/recovery | residual — UPDATE_STATE_EVENT only declared (1916), zero emit sites |
| PIM-010 | Git spec-host preflight | residual — choose_git_transport defined/exported, never invoked |
| PIM-011 | enabled=false autoactivation | residual — activate_new_bundles only set false for removal (1450) |
| PAM-D1 | Live HMR activation | residual — inventory.rs:435 legacy hmr admission, no native factory |
| PAM-D2 | Truthful overridden result | residual — zero ChangeApplication::Overridden occurrences |
| PAM-D3 | Management bundle protection | residual — set_bundle_enabled (992-1017) persists without guard; the 1032 ManagementRequired check is plugin-level inside set_plugin_enabled and predates fleet55 |
| PAM-D4 | Enable-time validation | residual — persist_bundle_selection unchanged, no platform/compat/patch validation |
| PAM-D5 | Plugin-contributed config visibility | residual — ConfigLedger::default at gpui 485, hard-coded mappings; new artwork changes are presentation-only |
| PAM-D6 | Package-resolution publication | residual — apply_reload unchanged, no publish step |
| PIM-012 | On-demand optional misreport | residual — optional wire boolean at 596 still fed by ON_DEMAND-chained set (2102-2106) |
| PIM-013 | Phantom catalog entries | **new** — read-aloud-bundle/client-ui-connectors in catalog but no backing package in candidate tree or pinned oracle |

## Changed since fleet55

- PLUGIN-OPTIONAL-ELIGIBILITY: fleet55's exact match **regressed** — rust OPTIONAL_BUNDLES now has 2 extra entries vs pinned oracle (see PIM-013); ON_DEMAND arrays still exactly match.
- PLUGIN-PACKAGE-METADATA: positive post-fleet55 change — list_bundles resolves package-owned locale title/description and base64 icon data-urls (manager.rs:589-660 + test 2664-2702), ui-plugin-manager decodes embedded artwork (page_view.rs:619-668). Presentation/metadata only; does not intersect defect surfaces.

## Runtime

Runtime endpoint validation uses the serialized mkdir lock `/tmp/dsh56-runtime-lock` via `acquire-and-run.sh` → `runtime_validate.py` (adapted from fleet55, same probe set: install enabled=false persistence across relaunch, registry/inspect/bundle listing). Lock acquisition state and any runtime JSON evidence are recorded in this directory; see result.json `runtime` block for the final state.

## Artifact discipline

No binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state copied. Temp extraction limited to /tmp/f56-manager.rs + /tmp/f55-manager.rs (small text blobs), removed at completion. Runtime temp profiles live under /tmp/dsh55-plugin-runtime-* / dsh56 equivalents and are cleaned by the validation script / at completion.
