# fleet58 lane plugin-install-activate-residual — evidence

Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (pinned TypeScript/React oracle, repository HEAD verified during validation)  
Immediate baseline: fleet57-central4265-4265dca plugin-install-activate-residual, used only as the prior defect inventory; every verdict below was re-measured against exact `725e33f2` git objects.

## Method and freshness

1. Binary manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json` names candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, build_exit 0, built_at `2026-11-29T14:26:27.184922+00:00`. `binary-verification.json` records recomputed sha256/size/mtime for both `dsh` and `dsh-gpui`; both match the manifest exactly. Verification time: `2026-11-29T14:30:12.244280Z`.
2. Static inspection used `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:path`, `git grep 725e33f29b3c3e336fa9aade145c7de68d95701b`, and blob object IDs. It did not inspect the mutable parent checkout as evidence.
3. Mechanical oracle comparison covers OPTIONAL_BUNDLES/ON_DEMAND_BUNDLES and exact oracle excerpts (`oracle-excerpts.txt`, `oracle-additional-excerpts.txt`, `oracle-official-bundles-excerpt.txt`).
4. Runtime serialization used `/tmp/dsh58-runtime-lock` through `acquire_and_run.py`; final state: **completed-fail**. Lock acquired: `2026-11-29T14:34:46.434018Z`; validation exit/release: `2` / `2026-11-29T14:35:10.906733Z`. Launch times: `{"host_a": "2026-11-29T14:34:46.837630Z", "host_b": "2026-11-29T14:35:03.239439Z"}`; ready times: `{"host_a": "2026-11-29T14:35:02.823915Z", "host_b": "2026-11-29T14:35:04.916492Z"}`; finished: `2026-11-29T14:35:05.055007Z`. Screenshot time: empty because this lane uses the desktop-host API probe rather than browser/GUI screenshot automation.

## Exact drift finding

Core defect-surface blobs are unchanged from the immediate fleet57 candidate: plugin manager manager.rs=true, operations.rs=true, GPUI plugin composition=true, official catalog=true. `fleet57-to-candidate-rust-diff-name-status.txt` records the post-fleet57 feature drift; `defect-surface-diff-name-status.txt` shows no change anywhere under `rust/crates/boot/plugin-manager` or `rust/crates/client/ui-plugin-manager`.

The only post-fleet57 defect-surface app-boot/runtime drift is unrelated DeepSeek auth bridging (`relevant-candidate-diff.txt`, `appboot-drift-diff.txt`). `hmr-registration-grep.txt` shows `@deepseek-ai/dsh-hmr` remains only a legacy admission at `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:431`; no app-boot factory creates/registers the concrete `dsh_boot_hmr::Hmr` service consumed by plugin-manager at `manager.rs:2295-2311`.

## Runtime outcome

- Serialized lock acquired at 2026-11-29T14:34:46.434018Z and released after validation_exit=2 at 2026-11-29T14:35:10.906733Z; exact runtime probe artifacts are runtime-evidence.jsonl, runtime-analysis.json, runtime-summary.json, runtime-final-package.json, and runtime-final-cordis.patch.yml.txt.
- Probe verdicts: {"disable_bundle_write_persisted_after_relaunch": true, "install_enabled_false_left_unselected": false, "management_bundle_write_refused": false, "row_enable_write_persisted_after_relaunch": false}
- Decisive runtime confirmation: installBundle with options.enabled=false still left @fleet58-validation/empty-bundle selected in package.json and listBundles showed enabled=true immediately after install (PIM-011). After an explicit setBundleEnabled(false), the selection write was removed from package.json and that unselected state persisted across relaunch; the apply/reload result itself failed only because the minimal fixture profile lacked official package payloads.
- Runtime corroboration: the install result was application=restart-required with restartReason=no-hmr, confirming that the shipped desktop-host profile still has no live HMR activation path (PAM-D1/PAM-D6).
- Probe limitation: the zero-dependency profile fixture did not carry resolvable @deepseek-ai/dsh-base/@deepseek-ai/dsh-web-app package payloads, so listPlugins/row-enable was inconclusive and the management-bundle write did not reproduce the oracle management-required precondition cleanly. PAM-D3/PAM-D4 verdicts in this report rest on exact static source evidence rather than that contaminated runtime row.

## Verdict matrix

| case | classification | status | exact candidate ref |
|---|---|---|---|
| PIM-001 | residual | fail | rust/apps/dsh-gpui/Cargo.toml:12-48 (dependency list has dsh-client-ui-plugin-manager but no dsh-client-ui-plugin-market); rust/apps/dsh-gpui/src/plugin_manager.rs:485-486,2170; rust/crates/client/ui-plugin-manager/src/units/u153c/slots.rs:6-16 |
| PIM-002 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1096-1099,1138-1149,1914 |
| PIM-003 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1100-1115,1325-1345 |
| PIM-004 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1183-1215; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:927-1034 |
| PIM-005 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:913-990 |
| PIM-006 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1367-1488 |
| PIM-007 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1242,1452-1463,1495-1660 |
| PIM-008 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1694-1796 |
| PIM-009 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1654-1871,1916 |
| PIM-010 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1078-1180; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:52 |
| PIM-011 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1124,1450; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:717-785,1079-1096 |
| PAM-D1 | residual | fail | rust/crates/boot/app-boot/src/units/u093a/inventory.rs:431-433; rust/crates/boot/app-boot/src/units/u093a/factories.rs (zero hmr/Hmr occurrences); rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2295-2311 |
| PAM-D2 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1019-1076 |
| PAM-D3 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:992-1017 |
| PAM-D4 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:226-270,992-1017 |
| PAM-D5 | residual | fail | rust/apps/dsh-gpui/src/plugin_manager.rs:485,777-827,1406-1510 |
| PAM-D6 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1984-2025,2315-2330 |
| PIM-012 | residual | fail | rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:596,2102-2106; rust/crates/util/official-bundles/src/units/u072b/mod.rs:84-108 |
| PIM-013 | residual | fail | rust/crates/util/official-bundles/src/units/u072b/mod.rs:95,104,148,176,189; rust/crates/client/ui-plugin-manager/src/units/u151a/page_model.rs:40; rust/crates/client/ui-plugin-manager/src/units/u153b/presentation.rs:74,87 |

Additional matrix rows: PLUGIN-OPTIONAL-ELIGIBILITY remains fail because `optional_exact_match=false` with extras `['@deepseek-ai/dsh-client-ui-connectors', '@deepseek-ai/dsh-read-aloud-bundle']`; PLUGIN-PACKAGE-METADATA remains a positive static pass because the prior package-owned metadata/artwork implementation is byte-identically present.

## Defect count and conclusion

Defect count: **19**. Status: **fail**.

19 defects at exact candidate 725e33f2: all 18 longstanding plugin install/activation defects remain residual and the phantom-catalog defect persists as residual. The entire plugin-manager implementation, GPUI Plugins composition, operations implementation, ui-plugin-manager, and official catalog are byte-identical to the immediate fleet57 candidate; the only post-fleet57 defect-surface app-boot/runtime drift is DeepSeek auth bridging and does not create the concrete HMR service or alter plugin-manager behavior. Discover composition, install log/progress/cancel semantics, target resolution, registry classification/update prechecks, HMR activation, management guards, enable-time validation, generic configuration visibility, package-resolution publication, on-demand optional reporting, and phantom read-aloud/connectors catalog entries remain oracle-incompatible. Runtime probe completed; it decisively confirmed the enabled=false autoactivation defect and durable explicit-disable persistence, while row-enable/management rows were harness-limited as documented.

## Artifact discipline

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied here. The directory contains JSON/text logs and small exact source excerpts only. Runtime temporary profiles are deleted by the probe; host logs copied back are capped by the probe. Exact commands and timestamps are in `COMMANDS_AND_TIMESTAMPS.txt`.
