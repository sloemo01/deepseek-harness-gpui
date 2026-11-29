#!/usr/bin/env python3
"""Build fleet60 defect/pass-fail artifacts from mechanically checked exact-object facts."""
import json
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/plugin-install-activate-residual')
PREV=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/plugin-install-activate-residual')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
PREVCOMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
facts=json.loads((ART/'static-evidence.json').read_text())
drift=json.loads((ART/'file-drift.json').read_text())
optional=json.loads((ART/'optional-bundle-eligibility.json').read_text())
prev_defs=json.loads((PREV/'defects.json').read_text())
prev_matrix=json.loads((PREV/'pass-fail-matrix.json').read_text())
L=facts['line_refs']; C=facts['counts']
identical_manager=next(x['byte_identical_to_previous'] for x in drift['files'] if x['path'].endswith('u094b/manager.rs'))
identical_gpui=next(x['byte_identical_to_previous'] for x in drift['files'] if x['path']=='rust/apps/dsh-gpui/src/plugin_manager.rs')
identical_ops=next(x['byte_identical_to_previous'] for x in drift['files'] if x['path'].endswith('u094c/operations.rs'))
identical_catalog=next(x['byte_identical_to_previous'] for x in drift['files'] if x['path'].endswith('u072b/mod.rs'))

evidence={
'PIM-001':f"Re-measured at {COMMIT[:8]}: GPUI plugin_manager.rs is byte-identical to fleet58 ({identical_gpui}); it still constructs ConfigLedger::default at line {L['gpui_configledger_default'][0]} and tabs: Vec::new() at {L['gpui_tabs_vec_new'][0]}, passes that empty vector at {L['gpui_tabs_passed_to_page'][0]}, and exact grep finds no self.tabs mutation beyond that read. The only plugin-market hits are catalog ranking strings in ui-plugin-manager, not a Discover tab composition. Oracle contributes plugins.tab through plugin-market-bundle.",
'PIM-002':f"Re-measured at {COMMIT[:8]}: manager.rs is byte-identical to fleet58 ({identical_manager}); PLUGIN_MANAGER_INSTALL_LOG_EVENT occurs {C['manager_install_log_event_occurrences']} time, only its declaration at line {L['manager_install_log_declaration'][0]}; manager.rs has zero on_output occurrences. operation_options at {L['manager_operation_options'][0]} therefore never connects operations.rs output callbacks to plugin-manager/install-log, unlike oracle runPnpm index.ts:1223-1238.",
'PIM-003':f"Re-measured at {COMMIT[:8]}: applying:false remains the only assignment (line {L['manager_applying_false'][0]}; applying:true count {C['manager_applying_true_occurrences']}); cancel_install is synchronous pub fn at {L['manager_cancel_install'][0]} and immediately returns Cancelled/TooLate/NotRunning instead of awaiting the active result as oracle index.ts:1139-1147 does.",
'PIM-004':f"Re-measured at {COMMIT[:8]}: install target fallback remains dependencies.keys().last() at manager.rs:{L['manager_dependency_last_fallback'][0]}; operations.rs is byte-identical to fleet58 ({identical_ops}) and validates options.expected only inside conditional blocks at lines {L['operations_expected_check']}, with no unconditional exactly-one dependency-delta check for git/tarball installs. Oracle index.ts:1081-1090 derives and validates the installed target before applying it.",
'PIM-005':f"Re-measured at {COMMIT[:8]}: registry inspect still discards transport errors with continue at manager.rs:{L['manager_inspect_discard_continue'][0]} and ends in not-found reason 'no registry names' at {L['manager_no_registry_names'][0]}; oracle askRegistries classifies not-found/network/unknown with per-registry attempts at index.ts:897-925.",
'PIM-006':f"Re-measured at {COMMIT[:8]}: manager.rs contains zero refresh_packages/refreshPackages and zero publish_and_reload/publishAndReload occurrences. apply_reload at {L['manager_apply_reload'][0]} either calls HMR or merely validates composed rows; because production HMR is absent (PAM-D1), startup-only removal cannot publish refreshed package resolution like oracle index.ts:1186 and 1326-1349.",
'PIM-007':f"Re-measured at {COMMIT[:8]}: installed_from is written around lines {L['manager_installed_from_writes']} but list_versions starting at {L['manager_list_versions'][0]} never reads it; detail lookup failure still breaks at 1611-1614 rather than classifying/refusing through the oracle's registryFor/askRegistries flow at index.ts:688-724 and 883-925.",
'PIM-008':f"Re-measured at {COMMIT[:8]}: update_bundle begins at {facts['update_body']['start_line']}; exact-body scan finds contains_view_profile_package={facts['update_body']['contains_view_profile_package']}. Registry updates proceed to remove/install without the oracle checkRegistryUpdate precheck that verifies existence, bundle declaration, and compatibility before mutation at index.ts:853-875.",
'PIM-009':f"Re-measured at {COMMIT[:8]}: PLUGIN_MANAGER_UPDATE_STATE_EVENT occurs {C['manager_update_state_event_occurrences']} time, only declaration line {L['manager_update_state_declaration'][0]}; update body contains no update-state emission and no Git host unreachable precheck (scan booleans false), unlike oracle update-state announcements and gitHostUnreachable at index.ts:746-807.",
'PIM-010':"Re-measured at "+COMMIT[:8]+": exact git grep for choose_git_transport finds only the definition git_transport.rs:52 and re-export u094a/mod.rs:25; there are zero invocations in manager.rs or operations.rs. Oracle checks GitHub connectivity and chooses transport before pnpm at index.ts:1000-1046.",
'PIM-011':f"Re-measured at {COMMIT[:8]}: install_bundle prepares package_options at 1123-1125 with cancellation/expected only; the sole activate_new_bundles=false assignment remains removal-only at manager.rs:{L['manager_activate_new_bundles_assignment'][0]}. operations.rs:{L['operations_autoactivation_condition'][0]} autoactivates on successful add unless Some(false), while oracle service pnpm always passes activateNewBundles:false at index.ts:1234.",
'PAM-D1':f"Re-measured at {COMMIT[:8]}: inventory.rs and factories.rs are byte-identical to the fleet58 baseline; @deepseek-ai/dsh-hmr remains only a legacy admission at inventory.rs:{L['inventory_hmr_legacy_admission'][0]}. factories.rs still has zero hmr/Hmr occurrences, so no native factory provides dsh_boot_hmr::Hmr even though plugin-manager looks for that concrete service at manager.rs:2295-2311. The post-fleet58 defect-surface drift is permission/runtime-context and approval bridging in agent_plane_bridge.rs plus sandbox factory/runtime_boot wiring; relevant-candidate-diff.txt contains no hmr/Hmr or plugin-manager change and does not intersect plugin activation.",
'PAM-D2':f"Re-measured at {COMMIT[:8]}: ChangeApplication::Overridden occurrence count in manager.rs is {C['manager_overridden_occurrences']}; set_plugin_enabled at {L['manager_set_plugin_enabled'][0]} writes/reloads/emits/returns without rereading the row and reporting overridden, unlike oracle index.ts:937-946.",
'PAM-D3':f"Re-measured at {COMMIT[:8]}: set_bundle_enabled at {L['manager_set_bundle_enabled'][0]} goes directly to persist_bundle_selection/apply_reload with no management-bundle refusal. The only ManagementRequired failure is plugin-level inside set_plugin_enabled at line {L['manager_management_required'][0]}, while oracle selectBundle refuses disabling a bundle protecting plugin-manager/hmr before persistence at index.ts:1291-1317.",
'PAM-D4':f"Re-measured at {COMMIT[:8]}: persist_bundle_selection at {L['manager_persist_bundle_selection'][0]} still validates only that a bundle patch exists/readable before writing; it lacks oracle enable-time assertBundlePlatform, evaluatePluginCompatibility, and composed-row validation at index.ts:1278-1289.",
'PAM-D5':f"Re-measured at {COMMIT[:8]}: GPUI composition is byte-identical to fleet58 ({identical_gpui}); it uses ConfigLedger::default at {L['gpui_configledger_default'][0]} and manually rebuilds four hard-coded official cards at {L['gpui_rebuild_official_items'][0]}. Although a generic ConfigLedgerSource exists in the ui-plugin-manager crate, GPUI has {C['gpui_configledger_source_occurrences']} uses of it, so plugin-contributed plugins.item/plugins.bundle.config/plugins.row.config/settings.section registrations remain invisible.",
'PAM-D6':f"Re-measured at {COMMIT[:8]}: refresh_packages/publish_and_reload counts are zero; apply_reload at {L['manager_apply_reload'][0]} validates composition only when no concrete HMR exists. Oracle publishAndReload explicitly refreshes pluginPackages for no-HMR profiles before reload at index.ts:1326-1349.",
'PIM-012':f"Re-measured at {COMMIT[:8]}: catalog blob is byte-identical to fleet58 ({identical_catalog}); manager.rs still assigns wire optional from config.optional_bundles at 596 and chains ON_DEMAND_BUNDLES into that set at {L['manager_optional_chains_on_demand'][0]}. Oracle uses only OPTIONAL_BUNDLES at index.ts:529, so both on-demand rows remain incorrectly optional:true.",
'PIM-013':f"Re-measured at {COMMIT[:8]}: phantom entries persist. OPTIONAL_BUNDLES differs from pinned oracle by {optional['rust_optional_minus_oracle']}; exact candidate grep finds read-aloud/connectors only in rust catalog/presentation/web references and no package hit under packages/. optional_exact_match={optional['optional_exact_match']}.",
}

defs=[]
for old in prev_defs:
    d={k:old[k] for k in ['id','severity','surface','classification','fleet45_overlap','reproduction','oracle_ref','candidate_ref'] if k in old}
    d['classification']='residual'
    d['evidence']=evidence[old['id']]
    d['reverification']=evidence[old['id']]
    d['reverified_commit']=COMMIT
    if old['id']=='PAM-D1':
        d['candidate_ref']='rust/crates/boot/app-boot/src/units/u093a/inventory.rs:431-433; rust/crates/boot/app-boot/src/units/u093a/factories.rs (zero hmr/Hmr occurrences); rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2295-2311'
    if old['id']=='PIM-013':
        d['fleet45_overlap']='new'
    defs.append(d)

matrix=[]
for d in defs:
    matrix.append({'case':d['id'],'surface':d['surface'],'status':'fail','classification':d['classification'],'fleet45_overlap':d['fleet45_overlap'],'oracle_ref':d['oracle_ref'],'candidate_ref':d['candidate_ref'],'evidence':d['evidence']})
# Non-defect surface rows from the prior matrix, updated rather than counted as defects.
matrix.append({'case':'PLUGIN-OPTIONAL-ELIGIBILITY','surface':'shipped OPTIONAL_BUNDLES eligibility (partial oracle eligibility repair)','status':'fail','classification':'residual','fleet45_overlap':'stale','oracle_ref':'packages/util/official-bundles/src/bundles.ts:58-82; packages/boot/plugin-manager/src/index.ts:525-533','candidate_ref':'rust/crates/util/official-bundles/src/units/u072b/mod.rs:84-108','evidence':f"Still mismatched at {COMMIT[:8]}: rust OPTIONAL_BUNDLES has extras {optional['rust_optional_minus_oracle']} versus pinned oracle {ORACLE[:8]}; ON_DEMAND exact match={optional['on_demand_exact_match']}, but on-demand rows are still folded into wire optional (PIM-012)."})
matrix.append({'case':'PLUGIN-PACKAGE-METADATA','surface':'package-owned display metadata (title/description/icon) for shipped bundles in listBundles','status':'pass-static','classification':'residual-positive','fleet45_overlap':'new','oracle_ref':'packages/boot/plugin-manager/src/index.ts (readBundles meta population); packages/util/official-bundles/src/bundles.ts:51-56','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:589-660,2664-2702; rust/crates/client/ui-plugin-manager/src/units/u151a/page_view.rs:619-668','evidence':f"Positive prior change remains present at {COMMIT[:8]} because manager.rs/page_view.rs blobs are byte-identical: list_bundles resolves package-owned locale/icon metadata for shipped bundles missing meta, and the native page decodes embedded data-image artwork. This does not intersect the defect surfaces above."})
summary={'generated_at':utc(),'candidate_commit':COMMIT,'previous_commit':PREVCOMMIT,'oracle_commit':ORACLE,'defect_count':len(defs),'byte_identical_core_surfaces':{'manager':identical_manager,'gpui':identical_gpui,'operations':identical_ops,'catalog':identical_catalog},'notes':['All defect entries were re-measured against exact git objects at the candidate; fleet58 artifacts were used only as the baseline defect inventory.','app-boot/runtime drift was inspected at exact candidate: relevant drift is permission/runtime-context and approval bridging in agent_plane_bridge.rs plus sandbox factory/runtime_boot wiring; no hmr/Hmr factory or plugin-manager behavior changed.']}
(ART/'defects.json').write_text(json.dumps(defs,indent=2,ensure_ascii=False)+'\n')
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')
(ART/'static-matrix-summary.json').write_text(json.dumps(summary,indent=2,ensure_ascii=False)+'\n')
print(json.dumps(summary,indent=2))
