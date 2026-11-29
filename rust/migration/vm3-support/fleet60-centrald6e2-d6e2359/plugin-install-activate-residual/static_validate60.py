#!/usr/bin/env python3
"""Exact-object static validation for fleet60 plugin-install-activate-residual."""
import hashlib
import json
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/plugin-install-activate-residual')
RUST_REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
PREVIOUS = '725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
MANIFEST = Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def git(repo, *args):
    return subprocess.check_output(['git','-C',repo,*args], text=True, stderr=subprocess.STDOUT)

def show(repo, commit, path):
    return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'], text=True, stderr=subprocess.STDOUT)

def object_id(repo, commit, path):
    try:
        return subprocess.check_output(['git','-C',repo,'rev-parse','-q','--verify',f'{commit}:{path}'], text=True, stderr=subprocess.DEVNULL).strip()
    except subprocess.CalledProcessError:
        return None

def lines(text):
    return text.splitlines()

def find_lines(text, needle):
    return [i for i,line in enumerate(lines(text),1) if needle in line]

def count(text, needle):
    return text.count(needle)

def grep_commit(patterns, paths):
    cmd = ['git','-C',RUST_REPO,'grep','-n']
    for pattern in patterns:
        cmd += ['-e',pattern]
    cmd += [COMMIT,'--'] + paths
    proc = subprocess.run(cmd, text=True, capture_output=True)
    return {'command':' '.join(cmd), 'exit':proc.returncode, 'stdout':proc.stdout, 'stderr':proc.stderr}

def extract_const_array(text, name):
    m = re.search(r'(?:pub\s+)?(?:export\s+)?const\s+'+re.escape(name)+r'\s*:[^=]*=\s*(?:&)?\[(.*?)\n\s*\]', text, re.S)
    if not m:
        return None
    return re.findall(r'["\']([^"\']+)["\']', m.group(1))

def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024), b''):
            h.update(chunk)
    return h.hexdigest()

paths = [
'rust/apps/dsh-gpui/src/plugin_manager.rs',
'rust/apps/dsh-gpui/Cargo.toml',
'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',
'rust/crates/boot/plugin-manager/src/units/u094c/operations.rs',
'rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs',
'rust/crates/boot/plugin-manager/src/units/u094a/mod.rs',
'rust/crates/boot/app-boot/src/units/u093a/inventory.rs',
'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
'rust/crates/boot/app-boot/src/units/u093a/mod.rs',
'rust/apps/dsh/src/runtime_boot.rs',
'rust/crates/client/ui-plugin-manager/src/units/u153c/slots.rs',
'rust/crates/client/ui-plugin-manager/src/units/u153a/config_ledger.rs',
'rust/crates/util/official-bundles/src/units/u072b/mod.rs',
'rust/crates/client/ui-plugin-manager/src/units/u151a/page_view.rs',
'rust/crates/client/ui-plugin-manager/src/units/u151a/page_model.rs',
'rust/crates/client/ui-plugin-manager/src/units/u153b/presentation.rs',
]
texts = {p: show(RUST_REPO, COMMIT, p) for p in paths if object_id(RUST_REPO, COMMIT, p)}
manager = texts['rust/crates/boot/plugin-manager/src/units/u094b/manager.rs']
operations = texts['rust/crates/boot/plugin-manager/src/units/u094c/operations.rs']
gpui = texts['rust/apps/dsh-gpui/src/plugin_manager.rs']
inventory = texts['rust/crates/boot/app-boot/src/units/u093a/inventory.rs']
factories = texts['rust/crates/boot/app-boot/src/units/u093a/factories.rs']
catalog_rust = texts['rust/crates/util/official-bundles/src/units/u072b/mod.rs']
oracle_bundles = show(ORACLE_REPO, ORACLE, 'packages/util/official-bundles/src/bundles.ts')
oracle_manager = show(ORACLE_REPO, ORACLE, 'packages/boot/plugin-manager/src/index.ts')

file_drift=[]
for p in paths:
    old=object_id(RUST_REPO,PREVIOUS,p)
    new=object_id(RUST_REPO,COMMIT,p)
    file_drift.append({'path':p,'fleet58_blob':old,'candidate_blob':new,'byte_identical_to_previous':old==new and new is not None})

# Exact line/occurrence facts. These are the mechanical predicates behind each verdict.
facts={
 'generated_at':utc(),
 'candidate_commit':COMMIT,
 'previous_commit':PREVIOUS,
 'oracle_commit':ORACLE,
 'line_refs':{
   'gpui_configledger_default':find_lines(gpui,'ledger: ConfigLedger::default()'),
   'gpui_tabs_vec_new':find_lines(gpui,'tabs: Vec::new()'),
   'gpui_tabs_passed_to_page':find_lines(gpui,'tabs: &self.tabs'),
   'gpui_rebuild_official_items':find_lines(gpui,'fn rebuild_official_items'),
   'manager_operation_options':find_lines(manager,'fn operation_options'),
   'manager_install_log_declaration':find_lines(manager,'PLUGIN_MANAGER_INSTALL_LOG_EVENT'),
   'manager_update_state_declaration':find_lines(manager,'PLUGIN_MANAGER_UPDATE_STATE_EVENT'),
   'manager_install_state_emit':find_lines(manager,'PLUGIN_MANAGER_INSTALL_STATE_EVENT'),
   'manager_applying_false':find_lines(manager,'applying: false'),
   'manager_cancel_install':find_lines(manager,'pub fn cancel_install'),
   'manager_dependency_last_fallback':find_lines(manager,'dependencies.keys().last()'),
   'manager_inspect_discard_continue':find_lines(manager,'let Ok(answer) = answer else { continue };'),
   'manager_no_registry_names':find_lines(manager,'no registry names'),
   'manager_installed_from_writes':find_lines(manager,'installed_from.lock()'),
   'manager_list_versions':find_lines(manager,'pub async fn list_versions'),
   'manager_update_bundle':find_lines(manager,'pub async fn update_bundle'),
   'manager_activate_new_bundles_assignment':find_lines(manager,'activate_new_bundles = Some(false)'),
   'manager_set_bundle_enabled':find_lines(manager,'pub async fn set_bundle_enabled'),
   'manager_set_plugin_enabled':find_lines(manager,'pub async fn set_plugin_enabled'),
   'manager_management_required':find_lines(manager,'ManagementErrorCode::ManagementRequired'),
   'manager_persist_bundle_selection':find_lines(manager,'fn persist_bundle_selection'),
   'manager_apply_reload':find_lines(manager,'async fn apply_reload'),
   'manager_optional_chains_on_demand':find_lines(manager,'.chain(dsh_util_official_bundles::units::u072b::ON_DEMAND_BUNDLES)'),
   'operations_expected_check':find_lines(operations,'if let Some(expected) = &options.expected'),
   'operations_autoactivation_condition':find_lines(operations,'options.activate_new_bundles != Some(false)'),
   'inventory_hmr_legacy_admission':find_lines(inventory,'name: "@deepseek-ai/dsh-hmr"'),
   'catalog_read_aloud':find_lines(catalog_rust,'dsh-read-aloud-bundle'),
   'catalog_connectors':find_lines(catalog_rust,'dsh-client-ui-connectors'),
 },
 'counts':{
   'manager_install_log_event_occurrences':count(manager,'PLUGIN_MANAGER_INSTALL_LOG_EVENT'),
   'manager_update_state_event_occurrences':count(manager,'PLUGIN_MANAGER_UPDATE_STATE_EVENT'),
   'manager_on_output_occurrences':count(manager,'on_output'),
   'manager_applying_true_occurrences':count(manager,'applying: true'),
   'manager_control_result_occurrences':count(manager,'control.result'),
   'manager_overridden_occurrences':count(manager,'ChangeApplication::Overridden'),
   'manager_refresh_packages_occurrences':count(manager,'refresh_packages')+count(manager,'refreshPackages'),
   'manager_publish_reload_occurrences':count(manager,'publish_and_reload')+count(manager,'publishAndReload'),
   'gpui_configledger_source_occurrences':count(gpui,'ConfigLedgerSource'),
   'gpui_tabledger_occurrences':count(gpui,'TabLedger'),
   'factories_hmr_occurrences':count(factories,'hmr')+count(factories,'Hmr'),
   'catalog_read_aloud_occurrences':count(catalog_rust,'dsh-read-aloud-bundle'),
   'catalog_connectors_occurrences':count(catalog_rust,'dsh-client-ui-connectors'),
 },
 'greps':{
   'choose_git_transport_all_rust':grep_commit(['choose_git_transport'],['rust']),
   'plugin_market_gpui_ui':grep_commit(['plugin_market','PluginMarket','plugin-market'],['rust/apps/dsh-gpui','rust/crates/client/ui-plugin-manager']),
   'phantom_names_all_candidate':grep_commit(['read-aloud-bundle','client-ui-connectors'],['.']),
 },
}

# Update-body precheck facts: no registry inspect in the candidate update body before mutation.
update_start=find_lines(manager,'pub async fn update_bundle')[0]
update_end=find_lines(manager,'/// Read a bundle')[0] if find_lines(manager,'/// Read a bundle') else len(lines(manager))
update_body='\n'.join(lines(manager)[update_start-1:update_end-1])
facts['update_body']={'start_line':update_start,'contains_view_profile_package':'view_profile_package' in update_body,'contains_git_host_unreachable':'git_host' in update_body and 'unreachable' in update_body,'contains_update_state_emit':'PLUGIN_MANAGER_UPDATE_STATE_EVENT' in update_body}

# Optional/on-demand mechanical oracle comparison.
rust_optional=extract_const_array(catalog_rust,'OPTIONAL_BUNDLES')
rust_ondemand=extract_const_array(catalog_rust,'ON_DEMAND_BUNDLES')
oracle_optional=extract_const_array(oracle_bundles,'OPTIONAL_BUNDLES')
oracle_ondemand=extract_const_array(oracle_bundles,'ON_DEMAND_BUNDLES')
optional_report={
 'generated_at':utc(),'candidate_commit':COMMIT,'oracle_commit':ORACLE,
 'rust_optional':rust_optional,'oracle_optional':oracle_optional,
 'optional_exact_match':rust_optional==oracle_optional,
 'rust_optional_minus_oracle':sorted(set(rust_optional or [])-set(oracle_optional or [])),
 'oracle_optional_minus_rust':sorted(set(oracle_optional or [])-set(rust_optional or [])),
 'rust_on_demand':rust_ondemand,'oracle_on_demand':oracle_ondemand,
 'on_demand_exact_match':rust_ondemand==oracle_ondemand,
 'rust_wire_optional_includes_on_demand_at_lines':facts['line_refs']['manager_optional_chains_on_demand'],
}
# Backing package evidence: exact-name grep hits are only catalog/presentation/browser references, never package.json.
phantom=[]
for name in ['@deepseek-ai/dsh-read-aloud-bundle','@deepseek-ai/dsh-client-ui-connectors']:
    proc=subprocess.run(['git','-C',RUST_REPO,'grep','-n','-e',name,COMMIT,'--','packages'],text=True,capture_output=True)
    phantom.append({'name':name,'candidate_packages_grep_exit':proc.returncode,'candidate_packages_hits':proc.stdout})
optional_report['phantom_package_checks']=phantom

# Binary freshness, independent of whether the serialized runtime lock is acquired.
binary_facts={'verified_at':utc(),'manifest_path':str(MANIFEST)}
try:
    manifest=json.loads(MANIFEST.read_text())
    binary_facts.update({'manifest_candidate_commit':manifest.get('candidate_commit'),'manifest_built_at':manifest.get('built_at'),'build_exit':manifest.get('build_exit'),'exact_candidate':manifest.get('candidate_commit')==COMMIT,'binaries':{}})
    for key in ('dsh','dsh-gpui'):
        p=Path('/Users/devin/dsh-fleet60-runtime')/key
        st=p.stat()
        binary_facts['binaries'][key]={'path':str(p),'actual_sha256':sha256(p),'actual_size':st.st_size,'actual_mtime_epoch':st.st_mtime,'manifest':manifest.get('files',{}).get(key,{}),'manifest_match':manifest.get('files',{}).get(key,{}).get('sha256')==sha256(p) and manifest.get('files',{}).get(key,{}).get('size')==st.st_size}
except Exception as e:
    binary_facts['error']=repr(e)

# Small exact source excerpts used in evidence.
excerpts=[]
def excerpt(path,start,end):
    ls=lines(texts[path])
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(start,min(end,len(ls))+1))
excerpts.append(('manager-install-target.txt','rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',excerpt('rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',1095,1220)))
excerpts.append(('manager-enable-cancel.txt','rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',excerpt('rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',991,1076)+'\n\n'+excerpt('rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',1324,1343)))
excerpts.append(('manager-registry-update.txt','rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',excerpt('rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',910,990)+'\n\n'+excerpt('rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',1494,1653)+'\n\n'+excerpt('rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',1654,1871)))
excerpts.append(('gpui-composition.txt','rust/apps/dsh-gpui/src/plugin_manager.rs',excerpt('rust/apps/dsh-gpui/src/plugin_manager.rs',480,500)+'\n\n'+excerpt('rust/apps/dsh-gpui/src/plugin_manager.rs',777,827)+'\n\n'+excerpt('rust/apps/dsh-gpui/src/plugin_manager.rs',2160,2175)))
excerpts.append(('inventory-hmr.txt','rust/crates/boot/app-boot/src/units/u093a/inventory.rs',excerpt('rust/crates/boot/app-boot/src/units/u093a/inventory.rs',426,434)))
for filename,path,text in excerpts:
    (ART/filename).write_text(text+'\n')

(ART/'file-drift.json').write_text(json.dumps({'generated_at':utc(),'candidate_commit':COMMIT,'previous_commit':PREVIOUS,'files':file_drift},indent=2)+'\n')
(ART/'static-evidence.json').write_text(json.dumps(facts,indent=2)+'\n')
(ART/'optional-bundle-eligibility.json').write_text(json.dumps(optional_report,indent=2)+'\n')
(ART/'binary-verification.json').write_text(json.dumps(binary_facts,indent=2)+'\n')
# Preserve compact oracle evidence with exact lines.
oracle_excerpt='\n\n'.join([
 'packages/boot/plugin-manager/src/index.ts:688-724 listVersions\n'+ '\n'.join(f'{i}: {lines(oracle_manager)[i-1]}' for i in range(688,725)),
 'packages/boot/plugin-manager/src/index.ts:746-807 updateBundle\n'+ '\n'.join(f'{i}: {lines(oracle_manager)[i-1]}' for i in range(746,808)),
 'packages/boot/plugin-manager/src/index.ts:937-946 setPluginEnabled\n'+ '\n'.join(f'{i}: {lines(oracle_manager)[i-1]}' for i in range(937,947)),
 'packages/boot/plugin-manager/src/index.ts:1223-1238 runPnpm\n'+ '\n'.join(f'{i}: {lines(oracle_manager)[i-1]}' for i in range(1223,1239)),
 'packages/boot/plugin-manager/src/index.ts:1278-1349 select/protect/refresh/publish\n'+ '\n'.join(f'{i}: {lines(oracle_manager)[i-1]}' for i in range(1278,1350)),
])
(ART/'oracle-excerpts.txt').write_text(oracle_excerpt+'\n')
print(json.dumps({'status':'ok','artifacts':str(ART),'optional_exact_match':optional_report['optional_exact_match'],'binary_exact':binary_facts.get('exact_candidate')},indent=2))
