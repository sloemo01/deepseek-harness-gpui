#!/usr/bin/env python3
"""Supplemental exact-candidate mechanical comparison for fleet54 plugin-invoke-registry-residual."""
import hashlib, json, pathlib, re, subprocess
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/plugin-invoke-registry-residual')
RUST = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
PRIOR = '6839679c8d6163bd9a392e397c242a1b385b661f'
ORACLE_COMMIT = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args): return subprocess.run(args, text=True, capture_output=True, check=False)
def git_show(repo, commit, path):
    r=run(['git','-C',str(repo),'show',f'{commit}:{path}'])
    if r.returncode: raise RuntimeError(f'{commit}:{path}: {r.stderr}')
    return r.stdout
def rust(path, commit=COMMIT): return git_show(RUST, commit, path)
def oracle(path): return git_show(ORACLE, ORACLE_COMMIT, path)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def line_of(text, needle, start=1):
    for i,l in enumerate(text.splitlines(),1):
        if i >= start and needle in l: return i
    return None
def write_excerpt(name, pieces):
    chunks=[]
    for origin,text,ranges in pieces:
        ls=text.splitlines()
        for a,b in ranges:
            chunks.append(f'--- {origin} lines {a}-{b}')
            for n in range(a,min(b,len(ls))+1): chunks.append(f'{n:5d}\t{ls[n-1]}')
    (OUT/'excerpts'/name).write_text('\n'.join(chunks)+'\n')
def around(text, needle, before=3, after=12):
    line=line_of(text,needle)
    if line is None: raise RuntimeError('missing '+needle)
    return (max(1,line-before), min(len(text.splitlines()), line+after))
def grep(pattern, paths):
    r=run(['git','-C',str(RUST),'grep','-n','-E',pattern,COMMIT,'--']+paths)
    return {'pattern':pattern,'paths':paths,'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr,
            'command':f"git -C {RUST} grep -n -E '{pattern}' {COMMIT} -- {' '.join(paths)}"}

def main():
    generated=utc()
    files={
      'backend':'rust/apps/web/src/backend.rs',
      'desktop':'rust/apps/dsh/src/desktop.rs',
      'factories':'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
      'js_bridge':'rust/crates/cordis/src/js_bridge/mod.rs',
      'node_worker':'rust/crates/cordis/src/js_bridge/node_worker.rs',
      'command_mirror':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',
      'command_runtime':'rust/crates/interaction/commands/src/units/u007c/runtime.rs',
      'tool_mirror':'rust/crates/core/tools/src/units/u022a/js_mirror.rs',
      'pm_tools':'rust/crates/boot/plugin-manager/src/units/u094c/tools.rs',
      'transcript':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
      'commands_view':'rust/crates/client/ui-chat/src/units/u126a/commands.rs',
      'gpui_main':'rust/apps/dsh-gpui/src/main.rs',
      'gpui_remote':'rust/apps/dsh-gpui/src/remote.rs',
      'contract':'rust/migration/validation/gpui-desktop-backend-contract.md',
      'standard_patch':'rust/crates/bundle/web-app/oracle/presets/standard.patch.yml',
    }
    src={k:rust(p) for k,p in files.items()}
    prior_src={k:rust(p,PRIOR) for k,p in files.items()}
    o={
      'commands':oracle('packages/interaction/commands/src/index.ts'),
      'goal_command':oracle('packages/goal/command-goal/src/index.ts'),
      'pipeline':oracle('packages/core/tools/src/pipeline.ts'),
      'schema':oracle('packages/core/tools/src/schema.ts'),
      'contracts':oracle('packages/core/tools/src/contracts.ts'),
      'goal_tool':oracle('packages/goal/tool-goal/src/index.ts'),
      'web_search':oracle('packages/web/tool-web/src/search.ts'),
      'web_fetch':oracle('packages/web/tool-web/src/fetch.ts'),
      'pm_tools':oracle('packages/boot/plugin-manager/src/tools.ts'),
      'fs_tool':oracle('packages/fs/tool-fs/src/index.ts'),
      'patch':oracle('packages/bundle/web-app/presets/standard.patch.yml'),
      'generic':oracle('packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx'),
      'status':oracle('packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx'),
      'disclosure':oracle('packages/client/ui-primitives/src/DisclosureRow.tsx'),
    }

    write_excerpt('rust_command_mirror_agent_projection.txt',[
      ('candidate rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',src['command_mirror'],[(62,118)]),
      ('candidate rust/crates/cordis/src/js_bridge/node_worker.rs',src['node_worker'],[(6449,6475)]),
    ])
    write_excerpt('oracle_command_invocation_goal.txt',[
      ('oracle packages/interaction/commands/src/index.ts',o['commands'],[(40,58),(360,430)]),
      ('oracle packages/goal/command-goal/src/index.ts',o['goal_command'],[(118,174)]),
    ])
    write_excerpt('rust_tool_worker_capture_invoke.txt',[
      ('candidate rust/crates/cordis/src/js_bridge/node_worker.rs register capture',src['node_worker'],[(3108,3148)]),
      ('candidate rust/crates/cordis/src/js_bridge/node_worker.rs invocation outcome',src['node_worker'],[(6365,6443)]),
    ])
    write_excerpt('rust_tool_mirror_invocation.txt',[
      ('candidate rust/crates/core/tools/src/units/u022a/js_mirror.rs execution projection/effects',src['tool_mirror'],[(154,238)]),
      ('candidate rust/crates/core/tools/src/units/u022a/js_mirror.rs mirrored facets',src['tool_mirror'],[(288,315)]),
    ])
    write_excerpt('rust_standard_patch_apply_patch_drift.txt',[
      ('candidate rust/crates/bundle/web-app/oracle/presets/standard.patch.yml',src['standard_patch'],[(20,35),(43,55)]),
      ('oracle packages/bundle/web-app/presets/standard.patch.yml',o['patch'],[(20,36),(44,56)]),
      ('oracle packages/fs/tool-fs/src/index.ts',o['fs_tool'],[(30,40),(49,55),(93,103)]),
    ])

    write_excerpt('oracle_tool_contract.txt',[
      ('oracle packages/core/tools/src/contracts.ts registration options',o['contracts'],[(116,132)]),
      ('oracle packages/core/tools/src/schema.ts tool facets',o['schema'],[(491,545)]),
      ('oracle packages/core/tools/src/pipeline.ts execution effects',o['pipeline'],[(99,150),(560,587)]),
      ('oracle packages/goal/tool-goal/src/index.ts product deferContext use',o['goal_tool'],[(295,312)]),
      ('oracle packages/web/tool-web/src/search.ts product facets',o['web_search'],[(402,419)]),
      ('oracle packages/web/tool-web/src/fetch.ts product facets',o['web_fetch'],[(497,516)]),
    ])

    extra_greps={
      'commands_execute_production_backend_exact':grep('commands/execute|"commands", "execute"|"commands",\\s*"execute"',['rust/apps/web/src','rust/apps/dsh/src']),
      'profile_command_service_extraction_exact':grep('get::<[^>]*CommandRuntime|get\\("commands"',['rust/apps/web/src','rust/apps/dsh/src']),
      'plugin_manager_authorization_exact':grep('PluginManagerAuthorization|PLUGIN_MANAGER_AUTHORIZATION_SERVICE|pluginManagerAuthorization',['rust/**/*.rs']),
      'tool_effect_bridge_exact':grep('deferredContexts|deferred_contexts|concludesTurn|concludes_turn',['rust/crates/cordis/src/js_bridge','rust/crates/core/tools/src/units/u022a']),
      'tool_function_facets_capture_exact':grep('presentationMeta|presentCall|presentResult|projectContent|finalizeContent|isConcurrencySafe|options\\?\\.when|when:',['rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/core/tools/src/units/u022a/js_mirror.rs']),
      'render_command_node_view_references_exact':grep('render_command_node_view',['rust/crates/client/ui-chat/src','rust/apps/dsh-gpui/src']),
      'command_agent_live_projection_exact':grep('invoke_command|commandFacts\\.agent|resolveToolAgent|mirrorAgent',['rust/crates/interaction/commands/src','rust/crates/cordis/src/js_bridge/node_worker.rs']),
    }
    with (OUT/'mechanical-grep.txt').open('a') as f:
        f.write('\n\n## fleet54 supplemental exact-candidate greps\n')
        for name,g in extra_greps.items():
            f.write(f'\n## {name}\ncommand: {g["command"]}\nexit={g["exit"]}\n{g["stdout"]}{g["stderr"]}\n')

    continuity={}
    for k,p in files.items():
        continuity[p]={
          'prior_sha256':sha(prior_src[k]),
          'candidate_sha256':sha(src[k]),
          'unchanged_since_fleet53_candidate':prior_src[k]==src[k],
        }
    (OUT/'fleet53-file-continuity.json').write_text(json.dumps(continuity,indent=2,sort_keys=True)+'\n')

    # Dynamic exact facts: these booleans are deliberately source-mechanical, not similarity judgments.
    native_discards_effects = 'Ok(outcome?.value)' in src['tool_mirror']
    worker_returns_effects = all(x in src['node_worker'] for x in ['const deferredContexts = [];','let concludesTurn = false;','deferredContexts,','concludesTurn,'])
    tool_capture = re.search(r'activation\.toolCaptures\.push\(\{(.*?)\}\);',src['node_worker'],re.S)
    capture_body=tool_capture.group(1) if tool_capture else ''
    capture_missing=[]
    for facet in ['presentationMeta','projectContent','finalizeContent','isConcurrencySafe','presentCall','presentResult']:
        # Captures use camelCase keys when they bridge metadata at all.
        if facet not in capture_body and facet[0].lower()+facet[1:] not in capture_body:
            capture_missing.append(facet)
    mirror_none=[]
    for rust_name,oracle_name in [('presentation_meta: None','output.presentationMeta'),('project_content: None','projectContent'),('finalize_content: None','finalizeContent'),('is_concurrency_safe: None','isConcurrencySafe'),('present_call: None','presentCall'),('present_result: None','presentResult')]:
        if rust_name in src['tool_mirror']: mirror_none.append(oracle_name)
    command_plain_identity = all(x in src['command_mirror'] for x in ['("id".to_owned(), Value::String(scope_identity.clone()))','"sessionId".to_owned()','"session".to_owned()']) and 'followup' not in src['command_mirror']
    worker_command_direct = 'agent: commandFacts.agent,' in src['node_worker']
    worker_tool_live_projection = all(x in src['node_worker'] for x in ['agents/resolveToolAgent','agent = mirrorAgent(live.id)','serviceOwners.get(\'agents\') === \'bridge-projection\''])
    facts={
      'generated_at':generated,
      'candidate_commit':COMMIT,
      'prior_candidate_commit':PRIOR,
      'oracle_commit':ORACLE_COMMIT,
      'file_continuity':continuity,
      'command_invocation_mirror_deep_comparison':{
        'candidate_projects_plain_identity_only':command_plain_identity,
        'worker_passes_plain_command_facts_agent_directly':worker_command_direct,
        'candidate_file_unchanged_since_fleet53':continuity[files['command_mirror']]['unchanged_since_fleet53_candidate'],
        'candidate_refs':['rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-99','rust/crates/cordis/src/js_bridge/node_worker.rs:6449-6475'],
        'oracle_refs':['packages/interaction/commands/src/index.ts:41-57','packages/interaction/commands/src/index.ts:421','packages/goal/command-goal/src/index.ts:118-174'],
        'oracle_requires_exact_agent':True,
      },
      'tool_invocation_mirror_deep_comparison':{
        'worker_returns_deferred_contexts_and_concludes_turn':worker_returns_effects,
        'native_mirror_discards_outcome_effect_fields':native_discards_effects,
        'native_mirror_reads_only_outcome_value_ref':'rust/crates/core/tools/src/units/u022a/js_mirror.rs:223-237',
        'capture_missing_function_facets':capture_missing,
        'mirror_hard_codes_facets_none':mirror_none,
        'register_options_when_not_captured':'when' not in capture_body,
        'candidate_file_unchanged_since_fleet53':continuity[files['tool_mirror']]['unchanged_since_fleet53_candidate'],
        'worker_agent_projection_changed_since_fleet53':continuity[files['node_worker']]['unchanged_since_fleet53_candidate'] is False,
        'worker_live_tool_agent_projection_present':worker_tool_live_projection,
        'oracle_refs':['packages/core/tools/src/contracts.ts:124','packages/core/tools/src/schema.ts:491-545','packages/core/tools/src/pipeline.ts:100-115','packages/core/tools/src/pipeline.ts:141-146','packages/core/tools/src/pipeline.ts:570-581'],
      },
      'candidate_delta_relevant_to_lane':{
        'node_worker_changed':continuity[files['node_worker']]['unchanged_since_fleet53_candidate'] is False,
        'backend_changed':continuity[files['backend']]['unchanged_since_fleet53_candidate'] is False,
        'gpui_main_changed':continuity[files['gpui_main']]['unchanged_since_fleet53_candidate'] is False,
        'command_mirror_changed':continuity[files['command_mirror']]['unchanged_since_fleet53_candidate'] is False,
        'tool_mirror_changed':continuity[files['tool_mirror']]['unchanged_since_fleet53_candidate'] is False,
        'chat_transcript_changed':continuity[files['transcript']]['unchanged_since_fleet53_candidate'] is False,
        'correct_commands_view_changed':continuity[files['commands_view']]['unchanged_since_fleet53_candidate'] is False,
        'note':'4e9cc501 improves the mirrored tool agent projection through the agent plane, but the command mirror file and the effect/facet discard sites are unchanged; backend changes do not extract the profile commands service or register commands/execute.',
      },
      'oracle_standard_patch_exact_hash_equal':sha(src['standard_patch'])==sha(o['patch']),
      'standard_patch_apply_patch_drift':{
        'candidate_apply_patch_true':'applyPatch: true' in src['standard_patch'],
        'oracle_apply_patch_false':'applyPatch: false' in o['patch'],
        'oracle_tool_fs_registers_apply_patch_only_when_true':'if (resolved.applyPatch) applyApplyPatchTool(ctx, sandbox)' in o['fs_tool'],
        'introducing_commit':'5578602a4924774a66994be31a5877b7b78dcb64',
        'introducing_commit_subject':'Enable apply_patch in the Standard web preset',
      },
      'line_refs':{
        'worker_tool_capture':line_of(src['node_worker'],'activation.toolCaptures.push'),
        'worker_tool_deferred_contexts':line_of(src['node_worker'],'const deferredContexts = [];'),
        'worker_tool_live_agent_resolution':line_of(src['node_worker'],"hostServiceCall('agents/resolveToolAgent'"),
        'worker_command_direct_agent':line_of(src['node_worker'],'agent: commandFacts.agent,'),
        'tool_mirror_reads_only_value':line_of(src['tool_mirror'],'Ok(outcome?.value)'),
        'tool_mirror_presentation_meta_none':line_of(src['tool_mirror'],'presentation_meta: None,'),
        'tool_mirror_project_content_none':line_of(src['tool_mirror'],'project_content: None,'),
        'command_mirror_plain_agent_start':line_of(src['command_mirror'],'let agent = Value::Object'),
      },
    }
    # Merge without discarding the primary static facts.
    p=OUT/'static-analysis.json'
    base=json.loads(p.read_text())
    for k,v in facts.items():
        if k=='line_refs':
            base.setdefault('line_refs',{}).update(v)
        elif k!='file_continuity':
            base[k]=v
    base['fleet53_file_continuity_path']='fleet53-file-continuity.json'
    p.write_text(json.dumps(base,indent=2,sort_keys=True)+'\n')

    defects=[
      {
        'id':'F54-PIR-D1','severity':'blocker','status':'open','fleet53_overlap':'residual (F53-PIR-D1)','fleet45_overlap':'stale-pass; regression introduced in 6839679c wave and still present',
        'title':'commands/execute production endpoint is still absent',
        'reproduction':['Open a GPUI chat session.','Submit a registered slash command such as /goal.','Session.command() delegates to NativeCommandsNamespace.execute, which POSTs /api/commands/execute.','No production backend dispatcher/router registration exists, so the call fails before parsing, lifecycle logging, attachment admission, or handler invocation.'],
        'candidate_refs':['rust/apps/dsh-gpui/src/remote.rs:323-390','rust/apps/dsh-gpui/src/main.rs:12178-12198','rust/migration/validation/gpui-desktop-backend-contract.md:34-35,65','mechanical grep commands_execute_production_backend_exact exit=1/0 with no production implementation lines'],
        'oracle_refs':['packages/interaction/commands/src/index.ts:360-430'],
        'evidence':['excerpts/rust_gpui_command_client_and_live_wiring.txt','excerpts/rust_contract_command_gap.txt','excerpts/oracle_commands.txt','mechanical-grep.txt','static-analysis.json'],
      },
      {
        'id':'F54-PIR-D2','severity':'blocker','status':'open','fleet53_overlap':'residual (F53-PIR-D2)','fleet45_overlap':'stale-pass; regression introduced in 6839679c wave and still present',
        'title':'commands/list reads a detached empty registry rather than the booted profile command registry',
        'reproduction':['Boot the standard profile; JS command captures mirror into the profile CommandRuntime.','Create a live session and query commands/list.','BrowserBackend reads its private CommandRuntime::new(), while no app code extracts the booted profile commands service.','The catalog is empty/missing profile commands even though registration mirroring occurred elsewhere.'],
        'candidate_refs':['rust/apps/web/src/backend.rs:2678','rust/apps/web/src/backend.rs:5426-5436','rust/crates/interaction/commands/src/units/u007c/runtime.rs:563-584','rust/crates/boot/app-boot/src/units/u093a/factories.rs:1196-1228','rust/apps/dsh/src/desktop.rs:186-206'],
        'oracle_refs':['packages/interaction/commands/src/index.ts:285-291','packages/interaction/commands/src/index.ts:314-320','packages/bundle/web-app/presets/standard.patch.yml'],
        'evidence':['excerpts/rust_backend_command_runtime_isolation.txt','excerpts/rust_command_runtime_constructor_empty.txt','excerpts/rust_profile_mirror_mounts.txt','excerpts/rust_command_list_test_hollow_assertion.txt','mechanical-grep.txt'],
      },
      {
        'id':'F54-PIR-D3','severity':'blocker','status':'open','fleet53_overlap':'residual (F53-PIR-D3)','fleet45_overlap':'residual fleet45 PIR-D4, now unmasked',
        'title':'plugin_manager authorization/approval adapter is absent',
        'reproduction':['Invoke plugin_manager with {"action":"list_plugins"} in a profile where the tool is registered.','PluginManagerToolPlugin reads pluginManagerAuthorization and finds no service.','Execution returns APPROVAL_UNAVAILABLE before manager execution, including read-only list actions.'],
        'candidate_refs':['rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:382-407','rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:445-448','rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:513-516','rust/apps/dsh/src/runtime_boot.rs:449-452','rust/apps/web/src/bin/dsh-web.rs'],
        'oracle_refs':['packages/boot/plugin-manager/src/tools.ts:105-112'],
        'evidence':['excerpts/rust_plugin_manager_authorization.txt','excerpts/rust_plugin_manager_tool_registration.txt','excerpts/oracle_plugin_manager_tool.txt','mechanical-grep.txt'],
      },
      {
        'id':'F54-PIR-D4','severity':'major','status':'open','fleet53_overlap':'residual (F53-PIR-D4)','fleet45_overlap':'residual fleet45 PIR-D5',
        'title':'chat-visible multiline command bodies remain expanded without oracle disclosure/visual semantics',
        'reproduction':['Execute a command producing multiline output, such as bare /goal with no goal set.','Observe the settled GPUI command row.','Live rendering uses u115a render_row_with_interactions/render_command_status_row, which appends the full body unconditionally; the oracle-shaped u126a renderer is still unreferenced.'],
        'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:20193-20199','rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1148-1199','rust/crates/client/ui-chat/src/units/u126a/commands.rs:71-165','rust/crates/client/ui-chat/src/units/u126a/commands.rs:372-389'],
        'oracle_refs':['packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx:17-27','packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx:23-57','packages/client/ui-primitives/src/DisclosureRow.tsx:43-122'],
        'evidence':['excerpts/rust_chat_command_live.txt','excerpts/rust_chat_command_correct_unused.txt','excerpts/rust_gpui_command_client_and_live_wiring.txt','excerpts/oracle_chat_command.txt','mechanical-grep.txt'],
      },
      {
        'id':'F54-PIR-D5','severity':'blocker','status':'open','fleet53_overlap':'residual (F53-PIR-D5)','fleet45_overlap':'changed fleet45 PIR-D1; mirror exists but invocation authority remains incompatible',
        'title':'mirrored command invocation still passes a plain identity object instead of the exact live Agent',
        'reproduction':['Compose a legacy command plugin whose handler uses oracle live Agent behavior, such as /goal with attachments or goal-domain mutation.','After connecting the missing endpoint/registry, invoke through the mirror.','The JS handler receives only id/sessionId/session.id; agent.followup and live session/domain behavior are absent.'],
        'candidate_refs':['rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-99','rust/crates/cordis/src/js_bridge/node_worker.rs:6449-6475'],
        'oracle_refs':['packages/interaction/commands/src/index.ts:41-57','packages/interaction/commands/src/index.ts:421','packages/goal/command-goal/src/index.ts:118-174'],
        'evidence':['excerpts/rust_command_mirror_agent_projection.txt','excerpts/oracle_command_invocation_goal.txt','static-analysis.json'],
      },
      {
        'id':'F54-PIR-D6','severity':'major','status':'open','fleet53_overlap':'residual (F53-PIR-D6)','fleet45_overlap':'newly identified in fleet53; still latent in 4e9cc501',
        'title':'mirrored tool deferContext/concludeTurn effects are collected then discarded',
        'reproduction':['Register a legacy JS tool whose execute calls exec.deferContext(...) or exec.concludeTurn().','Invoke it through the mirrored native ToolRegistry.','The worker returns deferredContexts/concludesTurn, but the native mirror returns only outcome.value; follow-up context and turn termination are silently dropped.'],
        'candidate_refs':['rust/crates/cordis/src/js_bridge/node_worker.rs:6385-6438','rust/crates/core/tools/src/units/u022a/js_mirror.rs:223-237','rust/crates/cordis/src/js_bridge/mod.rs:531-536'],
        'oracle_refs':['packages/core/tools/src/pipeline.ts:141-146','packages/core/tools/src/pipeline.ts:570-581','packages/goal/tool-goal/src/index.ts:301-310'],
        'evidence':['excerpts/rust_tool_worker_capture_invoke.txt','excerpts/rust_tool_mirror_invocation.txt','excerpts/oracle_tool_contract.txt','mechanical-grep.txt'],
      },
      {
        'id':'F54-PIR-D7','severity':'major','status':'open','fleet53_overlap':'residual (F53-PIR-D7)','fleet45_overlap':'newly identified in fleet53; still latent in 4e9cc501',
        'title':'mirrored tool registration drops options and function facets required for scheduling, metadata, post-processing, and chat cards',
        'reproduction':['Boot a profile containing legacy web/filesystem tools.','Invoke web_search/web_fetch or read/edit through the mirrored registry.','Compare scheduling/result metadata/transcript cards with oracle: registration options.when is not captured; presentationMeta/projectContent/finalizeContent/isConcurrencySafe/presentCall/presentResult are hard-coded absent.'],
        'candidate_refs':['rust/crates/cordis/src/js_bridge/node_worker.rs:3108-3148','rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313'],
        'oracle_refs':['packages/core/tools/src/contracts.ts:124','packages/core/tools/src/schema.ts:491-545','packages/core/tools/src/pipeline.ts:100-115','packages/core/tools/src/pipeline.ts:570-579','packages/web/tool-web/src/search.ts:402-419','packages/web/tool-web/src/fetch.ts:497-516'],
        'evidence':['excerpts/rust_tool_worker_capture_invoke.txt','excerpts/rust_tool_mirror_invocation.txt','excerpts/oracle_tool_contract.txt','mechanical-grep.txt'],
      },
      {
        'id':'F54-PIR-D8','severity':'major','status':'open','fleet53_overlap':'new at 4e9cc501 (fleet53 standard.patch.yml was oracle-identical)','fleet45_overlap':'new oracle-composition drift',
        'title':'Standard preset now enables apply_patch unlike the oracle composition',
        'reproduction':['Compare the exact candidate standard preset with the TypeScript oracle.','Candidate tool-fs config has applyPatch: true while oracle has applyPatch: false.','Oracle tool-fs registration logic calls applyApplyPatchTool only when resolved.applyPatch is true, so the Standard model-visible tool catalog gains apply_patch in the Rust composition although the oracle catalog excludes it.'],
        'candidate_refs':['rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:27-30','introducing commit 5578602a4924774a66994be31a5877b7b78dcb64 (Enable apply_patch in the Standard web preset)'],
        'oracle_refs':['packages/bundle/web-app/presets/standard.patch.yml:27-31','packages/fs/tool-fs/src/index.ts:36-37','packages/fs/tool-fs/src/index.ts:53','packages/fs/tool-fs/src/index.ts:97-101'],
        'evidence':['excerpts/rust_standard_patch_apply_patch_drift.txt','static-analysis.json'],
      },
    ]
    (OUT/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')

    matrix=[
      {'surface':'booted-profile JS ctx.tools.register mirroring into production model registry','result':'pass','classification':'fixed/still-passing fleet45 PIR-D2','evidence':'ToolsPlugin mounts JS_TOOL_MIRROR; desktop extracts booted tools; backend profile tooling flows into TurnCompositionServices','runtime':'pending-or-statically-decisive'},
      {'surface':'mirrored tool live Agent projection','result':'pass-improved','classification':'improved at 4e9cc501','evidence':'native facts include scopeKey/session facts and worker resolves agents/resolveToolAgent through the bridge projection','runtime':'pending-or-statically-decisive'},
      {'surface':'mirrored tool deferContext/concludeTurn effects','result':'fail','classification':'residual F53-PIR-D6','evidence':'worker returns effects; native mirror returns only outcome.value','runtime':'pending-or-statically-decisive'},
      {'surface':'mirrored tool registration options/function facets','result':'fail','classification':'residual F53-PIR-D7','evidence':'worker capture omits options/presentation/project/finalize/concurrency/presenters and native mirror hard-codes None','runtime':'pending-or-statically-decisive'},
      {'surface':'booted-profile JS ctx.commands.register capture/mirror machinery','result':'pass-internal','classification':'fixed-in-profile but production-masked','evidence':'JsCommandCapture/JsCommandMirror/invoke_command exist and CommandsPlugin mounts mirror','runtime':'pending-or-statically-decisive'},
      {'surface':'commands/list production catalog reflects booted registry','result':'fail','classification':'residual F53-PIR-D2','evidence':'BrowserBackend constructs a fresh empty runtime and no production extraction exists','runtime':'pending-or-statically-decisive'},
      {'surface':'commands/execute production endpoint','result':'fail','classification':'residual F53-PIR-D1','evidence':'GPUI posts commands/execute; exact candidate contract and grep show no production composition','runtime':'pending-or-statically-decisive'},
      {'surface':'mirrored command live Agent authority','result':'fail','classification':'residual F53-PIR-D5','evidence':'command mirror still projects only plain id/sessionId/session.id and worker passes it directly','runtime':'pending-or-statically-decisive'},
      {'surface':'plugin_manager model tool registration','result':'pass-registration','classification':'fixed/still-passing fleet45 PIR-D3 registration half','evidence':'desktop and web boot register PluginManagerToolNativeFactory','runtime':'pending-or-statically-decisive'},
      {'surface':'plugin_manager authorization/approval behavior','result':'fail','classification':'residual F53-PIR-D3 / fleet45 PIR-D4','evidence':'authorization trait has no implementation outside u094c/tools.rs; absent service returns APPROVAL_UNAVAILABLE','runtime':'pending-or-statically-decisive'},
      {'surface':'pluginManager/* UI remote namespace','result':'pass','classification':'still-passing','evidence':'15 Rust METHODS exactly match oracle @Remote order','runtime':'not-runtime-required'},
      {'surface':'standard profile command/plugin composition source','result':'fail-input-source','classification':'new F54-PIR-D8 oracle drift','evidence':'candidate standard.patch.yml sha256 differs: tool-fs applyPatch true versus oracle false; exact six command rows otherwise remain in the patch','runtime':'not-runtime-required'},
      {'surface':'chat command lifecycle state mapping','result':'partial-pass','classification':'still-passing state mapping only','evidence':'u115a maps absent/success/failure to running/ok/error and extracts multiline body','runtime':'pending-or-statically-decisive'},
      {'surface':'chat command multiline body disclosure/visual parity','result':'fail','classification':'residual F53-PIR-D4 / fleet45 PIR-D5','evidence':'correct u126a renderer remains unreferenced; live u115a row always appends body','runtime':'pending-or-statically-decisive'},
    ]
    (OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
    print(json.dumps({'generated_at':generated,'defects':len(defects),'static_analysis':str(OUT/'static-analysis.json')}))

if __name__=='__main__': main()
