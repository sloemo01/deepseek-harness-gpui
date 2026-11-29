# fleet57 lane plugin-install-activate-residual — evidence

Candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (pinned TypeScript/React oracle, repository HEAD verified during validation)  
Immediate baseline: fleet56-central7119-71192ad plugin-install-activate-residual, used only as the prior defect inventory; every verdict below was re-measured against exact `4265dcae` git objects.

## Method and freshness

1. Binary manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json` names candidate `4265dcaee0524760e053106a80a1dab890e3831f`, build_exit 0, built_at `2026-11-29T13:44:49.602918+00:00`. `binary-verification.json` records recomputed sha256/size/mtime for both `dsh` and `dsh-gpui`; both match the manifest exactly. Verification time: `2026-11-29T13:52:32.388093Z`.
2. Static inspection used `git show 4265dcaee0524760e053106a80a1dab890e3831f:path`, `git grep 4265dcaee0524760e053106a80a1dab890e3831f`, and blob object IDs. It did not inspect the mutable parent checkout as evidence.
3. Mechanical oracle comparison covers OPTIONAL_BUNDLES/ON_DEMAND_BUNDLES and exact oracle excerpts (`oracle-excerpts.txt`, `oracle-additional-excerpts.txt`).
4. Runtime serialization used `/tmp/dsh57-runtime-lock` through `acquire_and_run.py`; final state: **completed-fail**. Launch times: `{"host_a": "2026-11-29T14:04:45.870262Z", "host_b": "2026-11-29T14:05:02.251102Z"}`; ready times: `{"host_a": "2026-11-29T14:05:01.850311Z", "host_b": "2026-11-29T14:05:04.063045Z"}`; finished: `2026-11-29T14:05:04.202677Z`.

## Exact drift finding

Core defect-surface blobs are unchanged from fleet56: plugin manager manager.rs=True, operations.rs=True, GPUI plugin composition=True, official catalog=True. `defect-surface-diff-name-status.txt` shows no change anywhere under `rust/crates/boot/plugin-manager` or `rust/crates/client/ui-plugin-manager`.

The app-boot/runtime drift is unrelated to plugin management: the native remote-connection factory replaces that one legacy admission, Bash schema assertions/agent-plane sandbox/subagent service files change, and no hmr/Hmr factory appears. Evidence: `fleet56-to-candidate-drift.diff.txt` and `hmr-registration-grep.txt`. `@deepseek-ai/dsh-hmr` is still a legacy admission at `inventory.rs:431`; the only native HMR implementation is internal to `rust/crates/boot/hmr` and is not registered by app-boot factories.

## Runtime outcome

- Serialized lock acquired at 2026-11-29T14:04:45.559639Z and released after validation_exit=2 at 2026-11-29T14:05:08.930962Z; exact runtime probe artifacts are runtime-evidence.jsonl, runtime-analysis.json, runtime-summary.json, runtime-final-package.json, and runtime-final-cordis.patch.yml.txt.
- Probe verdicts: {"disable_bundle_write_persisted_after_relaunch": true, "install_enabled_false_left_unselected": false, "management_bundle_write_refused": false, "row_enable_write_persisted_after_relaunch": false}
- Decisive runtime confirmation: installBundle with options.enabled=false still left @fleet57-validation/empty-bundle selected in package.json and listBundles showed enabled=true immediately after install (PIM-011). After an explicit setBundleEnabled(false), the unselected state persisted across relaunch.
- Probe limitation: the zero-dependency profile fixture did not carry resolvable @deepseek-ai/dsh-base/@deepseek-ai/dsh-web-app package payloads, so listPlugins/row-enable was inconclusive and the management-bundle write did not reproduce the oracle management-required precondition cleanly. The observed management write did mutate package.json before later composition failure, but PAM-D3/PAM-D4 verdicts in this report rest on exact static source evidence rather than that contaminated runtime row.

## Verdict matrix

| case | classification | status | exact candidate ref |
|---|---|---|---|
| PIM-001 | residual | fail | rust/apps/dsh-gpui/Cargo.toml:41; rust/apps/dsh-gpui/src/plugin_manager.rs:485-486,2170; rust/crates/client/ui-plugin-manager/src/units/u153c/slots.rs:6-16 |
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

Additional matrix rows: PLUGIN-OPTIONAL-ELIGIBILITY remains fail because `optional_exact_match=False` with extras `['@deepseek-ai/dsh-client-ui-connectors', '@deepseek-ai/dsh-read-aloud-bundle']`; PLUGIN-PACKAGE-METADATA remains a positive static pass because the fleet56 package-owned metadata/artwork implementation is byte-identically present.

## Defect count and conclusion

Defect count: **19**. Status: **fail**.

19 defects at exact candidate 4265dcae: all 18 longstanding plugin install/activation defects remain residual and the fleet56 phantom-catalog defect persists as residual. The entire plugin-manager crate, GPUI Plugins composition, operations implementation, ui-plugin-manager, and official catalog are byte-identical to fleet56; post-fleet56 app-boot drift is remote-connection/Bash/agent-plane/subagent work and does not create the concrete HMR service or alter plugin-manager behavior. Discover composition, install log/progress/cancel semantics, target resolution, registry classification/update prechecks, HMR activation, management guards, enable-time validation, generic configuration visibility, package-resolution publication, on-demand optional reporting, and phantom read-aloud/connectors catalog entries remain oracle-incompatible. Runtime probe completed; it decisively confirmed the enabled=false autoactivation defect and durable explicit-disable persistence, while row-enable/management rows were harness-limited as documented.

## Artifact discipline

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied here. The directory contains JSON/text logs and small exact source excerpts only. Runtime temporary profiles are deleted by the probe; host logs copied back are capped by the probe. Exact commands and timestamps are in `COMMANDS_AND_TIMESTAMPS.txt`.
