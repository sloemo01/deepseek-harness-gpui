#!/usr/bin/env python3
"""Generate exact-object oracle/candidate excerpts and mechanical comparisons for fleet60."""
import json, subprocess
from datetime import datetime, timezone
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/plugin-install-activate-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLER='/Users/devin/repos/deepseek-harness'
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def show(repo,commit,path): return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)
def numbered(text,start,end):
    ls=text.splitlines()
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(start,min(end,len(ls))+1))
def write(name,text): (ART/name).write_text(text.rstrip()+'\n')
def grep(args):
    p=subprocess.run(args,text=True,capture_output=True)
    return '$ '+' '.join(args)+'\n'+p.stdout+p.stderr+f'exit={p.returncode}\n'
oracle_mgr=show(ORACLER,ORACLE,'packages/boot/plugin-manager/src/index.ts')
oracle_bundles=show(ORACLER,ORACLE,'packages/util/official-bundles/src/bundles.ts')
rust_catalog=show(RUST,COMMIT,'rust/crates/util/official-bundles/src/units/u072b/mod.rs')
rust_ops=show(RUST,COMMIT,'rust/crates/boot/plugin-manager/src/units/u094c/operations.rs')
rust_cargo=show(RUST,COMMIT,'rust/apps/dsh-gpui/Cargo.toml')
# Focused exact oracle implementation evidence.
ranges=[(525,533,'optional wire classification'),(577-1,590,'optional/official row metadata context'),(663,724,'inspect/listVersions registry classification'),(746,807,'updateBundle prechecks/state'),(853,925,'checkRegistryUpdate/askRegistries'),(937,958,'setPluginEnabled overridden result'),(1000,1046,'Git transport/install registry attempts'),(1081,1118,'exact target and conditional activation'),(1133,1147,'cancel waits active result'),(1223,1238,'runPnpm output and activateNewBundles false'),(1278,1349,'enable validation, management protection, package publication')]
parts=[]
for a,b,title in ranges:
    parts.append(f'packages/boot/plugin-manager/src/index.ts:{a}-{b} {title}\n'+numbered(oracle_mgr,a,b))
write('oracle-plugin-manager-focused-excerpts.txt','\n\n'.join(parts))
# Additional oracle composition/config evidence.
additional=[]
for path,rs in [
 ('packages/experimental/plugin-market-bundle/cordis.patch.yml',[(1,12)]),
 ('packages/experimental/plugin-market-bundle/README.md',[(20,40)]),
 ('packages/client/ui-plugin-market/src/client/index.ts',[(45,70)]),
 ('packages/client/ui-plugin-manager/src/client/config-ledger.ts',[(52,95)]),
]:
    try: txt=show(ORACLER,ORACLE,path)
    except subprocess.CalledProcessError as e: txt=''
    for a,b in rs: additional.append(f'{path}:{a}-{b}\n'+numbered(txt,a,b))
write('oracle-additional-excerpts.txt','\n\n'.join(additional))
write('oracle-official-bundles-excerpt.txt','packages/util/official-bundles/src/bundles.ts:47-82\n'+numbered(oracle_bundles,47,82))
# Candidate exact excerpts not already emitted by static_validate60.
write('official-bundles-excerpt.txt','rust/crates/util/official-bundles/src/units/u072b/mod.rs:80-115,140-195\n'+numbered(rust_catalog,80,115)+'\n\n'+numbered(rust_catalog,140,195))
write('operations-excerpt.txt','rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:717-785,927-1034,1075-1100\n'+numbered(rust_ops,717,785)+'\n\n'+numbered(rust_ops,927,1034)+'\n\n'+numbered(rust_ops,1075,1100))
write('gpui-cargo-excerpt.txt','rust/apps/dsh-gpui/Cargo.toml:1-60\n'+numbered(rust_cargo,1,60))
# Oracle mechanical facts.
def find(txt,needle): return [i for i,l in enumerate(txt.splitlines(),1) if needle in l]
facts={
 'generated_at':utc(),'oracle_commit':ORACLE,'path':'packages/boot/plugin-manager/src/index.ts',
 'line_refs':{
  'optional_wire_uses_optional_bundles':find(oracle_mgr,'const optional = OPTIONAL_BUNDLES.includes'),
  'install_log_emit':find(oracle_mgr,"emit('plugin-manager/install-log'"),
  'install_state_emit':find(oracle_mgr,"emit('plugin-manager/install-state'"),
  'update_state_emit':find(oracle_mgr,"emit('plugin-manager/update-state'"),
  'control_phase_applying':find(oracle_mgr,"phase = 'applying'"),
  'cancel_waits_control_result':find(oracle_mgr,'await control.result'),
  'exact_dependency_delta':find(oracle_mgr,'Object.keys(after).filter'),
  'ambiguous_install_check':find(oracle_mgr,'ambiguous-install'),
  'service_run_pnpm_activate_new_bundles_false':find(oracle_mgr,'activateNewBundles: false'),
  'publish_and_reload':find(oracle_mgr,'publishAndReload'),
  'refresh_plugin_packages':find(oracle_mgr,'refreshPackages'),
  'management_required':find(oracle_mgr,"'management-required'"),
  'assert_bundle_platform':find(oracle_mgr,'assertBundlePlatform'),
  'evaluate_plugin_compatibility_enable':find(oracle_mgr,'evaluatePluginCompatibility'),
 },
 'counts':{k:oracle_mgr.count(k) for k in ['plugin-manager/install-log','plugin-manager/install-state','plugin-manager/update-state','activateNewBundles: false','publishAndReload','refreshPackages','onOutput']},
}
write('oracle-mechanical-facts.json',json.dumps(facts,indent=2))
# Candidate/oracle mechanical comparison, driven by static facts generated at exact candidate.
static=json.loads((ART/'static-evidence.json').read_text())
optional=json.loads((ART/'optional-bundle-eligibility.json').read_text())
C=static['counts']; L=static['line_refs']
comparison={'generated_at':utc(),'candidate_commit':COMMIT,'oracle_commit':ORACLE,'comparisons':[
 {'surface':'install output/log event','oracle':'plugin-manager/install-log emitted through runPnpm onOutput','oracle_fact':facts['counts']['plugin-manager/install-log'],'candidate':'PLUGIN_MANAGER_INSTALL_LOG_EVENT only declared; no manager on_output hookup','candidate_fact':{'install_log_occurrences':C['manager_install_log_event_occurrences'],'on_output_occurrences':C['manager_on_output_occurrences']},'oracle_compatible':False},
 {'surface':'cancel waits active result','oracle':'cancelInstall awaits control.result','oracle_fact':facts['line_refs']['cancel_waits_control_result'],'candidate':'synchronous cancel_install; applying true never assigned','candidate_fact':{'cancel_install_lines':L['manager_cancel_install'],'applying_true_occurrences':C['manager_applying_true_occurrences']},'oracle_compatible':False},
 {'surface':'exact install target','oracle':'exact dependency delta plus ambiguous-install refusal','oracle_fact':{'delta':facts['line_refs']['exact_dependency_delta'],'ambiguous':facts['line_refs']['ambiguous_install_check']},'candidate':'fallback dependencies.keys().last() and expected checks conditional','candidate_fact':{'fallback_lines':L['manager_dependency_last_fallback'],'expected_check_lines':L['operations_expected_check']},'oracle_compatible':False},
 {'surface':'service install does not activate when enabled false','oracle':'runPnpm always passes activateNewBundles:false','oracle_fact':facts['line_refs']['service_run_pnpm_activate_new_bundles_false'],'candidate':'operation autoactivates unless activate_new_bundles Some(false), but service never passes false on install','candidate_fact':{'autoactivation_condition':L['operations_autoactivation_condition'],'service_assignment_removal_only':L['manager_activate_new_bundles_assignment']},'oracle_compatible':False},
 {'surface':'optional wire classification','oracle':'optional uses only OPTIONAL_BUNDLES','oracle_fact':facts['line_refs']['optional_wire_uses_optional_bundles'],'candidate':'manager chains ON_DEMAND_BUNDLES into optional set','candidate_fact':L['manager_optional_chains_on_demand'],'oracle_compatible':False},
 {'surface':'optional catalog contents','oracle':optional['oracle_optional'],'candidate':optional['rust_optional'],'exact_match':optional['optional_exact_match'],'oracle_compatible':optional['optional_exact_match']},
 {'surface':'no-HMR package publication','oracle':'publishAndReload refreshes package resolution','oracle_fact':{'publishAndReload':facts['line_refs']['publish_and_reload'],'refreshPackages':facts['line_refs']['refresh_plugin_packages']},'candidate':'zero refresh/publish occurrences','candidate_fact':{'refresh_occurrences':C['manager_refresh_packages_occurrences'],'publish_occurrences':C['manager_publish_reload_occurrences']},'oracle_compatible':False},
]}
write('mechanical-oracle-comparison.json',json.dumps(comparison,indent=2))
# Exact candidate HMR registration greps.
sections=[]
cmds=[
 ['git','-C',RUST,'grep','-n','-e','@deepseek-ai/dsh-hmr',COMMIT,'--','rust/crates/boot/app-boot','rust/apps/dsh','rust/crates/boot/plugin-manager'],
 ['git','-C',RUST,'grep','-n','-e','dsh_boot_hmr::units::u100a::Hmr','-e','HMR_SERVICE',COMMIT,'--','rust/crates/boot/app-boot','rust/apps/dsh','rust/crates/boot/plugin-manager'],
 ['git','-C',RUST,'grep','-n','-e','hmr','-e','Hmr',COMMIT,'--','rust/crates/boot/app-boot/src/units/u093a/factories.rs'],
]
sections.extend(grep(c) for c in cmds)
write('hmr-registration-grep.txt','\n'.join(sections))
print(json.dumps({'status':'ok','generated_at':utc()},indent=2))
