#!/usr/bin/env python3
"""Product-surface parity audit for ui-conversation-tools; compact evidence only."""
import json
import os
from pathlib import Path

REWRITE=Path('/Users/devin/repos/deepseek-harness-gpui')
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-conversion-ui-conversation-tools')
LANE='ui-conversation-tools'

def read(path):
    return path.read_text(encoding='utf-8')

def scan_scope(scope):
    base=REWRITE/scope
    files=[]; lines=0; bytes_=0; placeholder=[]
    if base.exists():
        for p in sorted(base.rglob('*')):
            if p.is_file() and p.suffix in {'.rs','.md','.yaml','.json'}:
                txt=read(p); files.append(p); lines+=len(txt.splitlines()); bytes_+=len(txt.encode())
                for i,line in enumerate(txt.splitlines(),1):
                    if 'Replace this placeholder with the Rust implementation owned by this unit.' in line:
                        placeholder.append({'path':str(p.relative_to(REWRITE)),'line':i,'snippet':line.strip()})
    return {'exists':base.exists(),'file_count':len(files),'lines':lines,'bytes':bytes_,'exact_placeholder_evidence':placeholder}

def production_matches(scope,terms,include_locale=False):
    base=REWRITE/scope; out=[]
    if not base.exists(): return out
    for p in sorted(base.rglob('*.rs')):
        if not include_locale and p.name in {'locales.rs','l10n.rs'}: continue
        txt=read(p)
        for i,line in enumerate(txt.splitlines(),1):
            if any(t in line for t in terms):
                out.append({'path':str(p.relative_to(REWRITE)),'line':i,'snippet':line.strip()[:180]})
    return out

def ev(path,line,snippet):
    return {'path':path,'line':line,'snippet':snippet}

def main():
    lanes=json.loads(read(REWRITE/'rust/migration/lanes.json'))
    lane=next(x for x in lanes['lanes'] if x['lane']==LANE)
    by_source={p['source']:p for p in lane['packages']}
    scope_inventory=[]
    placeholder_defects=[]
    for p in lane['packages']:
        scan=scan_scope(p['target_scope'])
        rec={'package':p['source'],'crate':p['crate'],'target_scope':p['target_scope'],**scan}
        scope_inventory.append(rec)
        if scan['exact_placeholder_evidence'] or not scan['exists']:
            placeholder_defects.append({
                'package':p['source'],'crate':p['crate'],'target_scope':p['target_scope'],
                'assigned_oracle_files':p['files'],'assigned_file_count':len(p['files']),'declared_loc':p['loc'],
                'production_evidence':scan['exact_placeholder_evidence'] or [{'path':p['target_scope'],'line':None,'snippet':'target scope missing'}],
                'oracle_evidence':[{'path':p['files'][0],'line':1,'snippet':'first assigned oracle implementation file; full assigned file list is in conversion-quality.json'}],
                'parity_defect':'placeholder-production-scope',
            })
    def pkg(name): return by_source[name]
    def surface(id,area,package,evidence,terms,required,include_locale=False):
        p=pkg(package)
        matches=production_matches(p['target_scope'],terms,include_locale)
        return {
            'id':id,'product_area':area,'owning_package':package,'crate':p['crate'],'target_scope':p['target_scope'],
            'oracle_evidence':evidence,'production_probe_terms':terms,'production_matches':matches,
            'status':'present-in-production-scope' if matches else 'missing-behavior-in-production-scope',
            'parity_defect':not matches,'required_parity_control':required,
        }
    surfaces=[
        surface('general-settings-link-opening','General setting','packages/client/ui-chat',[
            ev('packages/client/ui-chat/src/client/apply.ts',174,"scope.slots.inject('settings.general.item', () => scope.slots.register({"),
            ev('packages/client/ui-chat/src/client/apply.ts',176,"id: 'link-opening'"),
            ev('packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx',12,'built-in browser availability is bound as useBrowserAvailable')],
            ['link-opening','settings.general.item','LinkOpeningRow'],'Persist and render the link-opening General preference, including browser availability and fallback behavior.'),
        surface('general-settings-transcript-view','General setting','packages/client/ui-chat',[
            ev('packages/client/ui-chat/src/client/apply.ts',212,"ctx.slots.inject('settings.general.item', () => ctx.slots.register({"),
            ev('packages/client/ui-chat/src/client/apply.ts',214,"id: 'transcript-view'"),
            ev('packages/client/ui-chat/src/client/apply.ts',219,'transcriptView: transcriptView.mode')],
            ['transcript-view','TranscriptViewRow','collapseTiming','foldedReplies'],'Persist/render transcript-view mode, collapse timing, and folded replies in General settings.'),
        surface('general-settings-performance-usage','General setting','packages/client/ui-chat',[
            ev('packages/client/ui-chat/src/client/apply.ts',201,"ctx.slots.inject('settings.general.item', () => ctx.slots.register({"),
            ev('packages/client/ui-chat/src/client/apply.ts',203,"id: 'performance-usage'"),
            ev('packages/client/ui-chat/src/client/apply.ts',208,'setPerformanceUsage: (mode) => { performancePolicy.setMode(mode) }')],
            ['performance-usage','PerformanceUsageRow','PerformanceUsagePolicy'],'Persist/render performance-usage mode in General settings and connect it to chat rendering policy.'),
        surface('general-settings-composer-enter','General setting','packages/client/ui-conversation',[
            ev('packages/client/ui-conversation/src/client/apply.ts',195,"ctx.slots.inject('settings.general.item', () => ctx.slots.register({"),
            ev('packages/client/ui-conversation/src/client/apply.ts',197,"id: 'composer-enter'"),
            ev('packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx',1,"General Settings row for the Composer's busy-state Enter preference")],
            ['composer-enter','EnterBehaviorRow','busyEnter'],'Persist/render busy-state Enter behavior queue/steer in General settings.'),
        surface('model-provider-composer-seat','model/provider setting','packages/client/ui-conversation',[
            ev('packages/client/ui-conversation/src/client/contract/slots.ts',678,"'conversation.input.model': { kind: 'single', scope: 'session' }"),
            ev('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',543,"renderSlot('conversation.input.model', { locked: modelSeatLocked })"),
            ev('packages/client/ui-conversation/src/client/input/hub.ts',160,"const model = session.projections.faceOf('modelSelection').getSnapshot()")],
            ['conversation.input.model','modelSelection','modelSeatLocked'],'Preserve the live model-selection seat, lock rules, and submitted provider/model metadata. The selector implementation may be owned elsewhere, but this lane owns the seat and data handoff.'),
        surface('agent-preset-hero-and-submission','agent preset','packages/client/ui-conversation',[
            ev('packages/client/ui-conversation/src/client/apply.ts',356,"'conversation.hero.agentPreset': { kind: 'single', scope: 'session-maybe' }"),
            ev('packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx',145,"renderSlot('conversation.hero.agentPreset', {})"),
            ev('packages/client/ui-conversation/src/client/input/hub.ts',163,"const agentPreset = session.projections.faceOf('agentPreset').getSnapshot()")],
            ['conversation.hero.agentPreset','agentPreset','agent_preset'],'Render the agent-preset hero seat and preserve agentPreset in submission/analytics metadata.'),
        surface('conversation-views-more-menu','Settings/More surface','packages/client/ui-conversation',[
            ev('packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx',27,"The View tab row's More launcher"),
            ev('packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx',247,'<ViewsMoreMenu'),
            ev('packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx',248,"label={t('session.moreViews')}")],
            ['ViewsMoreMenu','visibleTabs','moreTabs','session.moreViews'],'Preserve view-tab overflow pinning, More-menu launch behavior, current-in-More state, and localized labels. Locale keys alone are not behavior parity.'),
        surface('built-in-session-source','built-in plugin/session infrastructure','packages/client/ui-session',[
            ev('packages/client/ui-session/src/client/index.ts',255,'const BUILTIN_SOURCE = {'),
            ev('packages/client/ui-session/src/client/index.ts',273,'BUILTIN_SOURCE')],
            ['BUILTIN_SOURCE','keyedHooks','projection'],'Preserve built-in session/projection/sessionId source semantics used by all session-scoped plugin rendering.'),
        surface('web-search-built-in-plugin-guidance','built-in plugin settings guidance','packages/web/web-search-deepseek',[
            ev('packages/web/web-search-deepseek/src/provider.ts',424,"guide the user to Plugins > Built-in plugin settings > Web search and fetch")],
            ['Built-in plugin settings','web-search-deepseek.baseURL'],'Preserve exact user guidance for built-in web-search endpoint recovery.',True),
    ]
    settings_more_accounting={
        'literal_settings_dot_more_registrations_in_lane_oracle':0,
        'conclusion':'No assigned oracle file registers a literal `settings.more` slot. The lane-owned More surface found is the conversation view overflow menu; it is audited as `conversation-views-more-menu`.',
    }
    defects=[x for x in surfaces if x['parity_defect']]
    result={
        'schema':'vm3-ui-conversation-tools-product-surface-parity-v1',
        'product_requirement':'agent presets, built-in plugins, models/providers, General settings, and Settings/More surfaces are mandatory parity, not optional',
        'production_scope_inventory':scope_inventory,
        'placeholder_scope_defects':placeholder_defects,
        'surface_inventory':surfaces,
        'surface_parity_defects':defects,
        'settings_more_accounting':settings_more_accounting,
        'summary':{
            'production_scopes':len(scope_inventory),'missing_scopes':sum(not x['exists'] for x in scope_inventory),
            'exact_placeholder_scopes':len(placeholder_defects),'surface_count':len(surfaces),
            'surface_parity_defect_count':len(defects),'surface_present_count':len(surfaces)-len(defects),
        },
    }
    (OUT/'product-surface-parity.json').write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps(result['summary'],indent=2))

if __name__=='__main__': main()
