#!/usr/bin/env python3
"""Resolve reviewed matrix references after the initial broad scan."""
import json
from pathlib import Path
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-e4bc48122c/lane-results/popover-icon-edge-state-inventory')
ORACLE=Path('/Users/devin/repos/deepseek-harness')
WT=Path('/Users/devin/dsh11-lane-popover-icon-edge-state-inventory')
P=OUT/'inventory-matrix.json'
d=json.loads(P.read_text())

def find(base,rel,pattern):
    p=base/rel
    if not p.exists() or pattern is None: return None
    for i,l in enumerate(p.read_text(errors='ignore').splitlines(),1):
        if pattern in l:
            return {'path':rel,'line':i,'text':l.strip()[:500]}
    return None

def set_oracle(row,file,pattern):
    row['oracle']['component_file']=file
    row['oracle']['reference']=find(ORACLE,file,pattern)

def set_ref(row,key,file,pattern):
    row[key]['component_file']=file
    row[key]['reference']=find(WT,file,pattern)

oracle_fixes={
 'composer.keyboard':('packages/client/ui-conversation/src/client/input/editor/keymap.ts','export function registerComposerKeymap'),
 'transcript.message_actions':('packages/client/ui-chat/src/client/chat/MessageIconActions.tsx','export function MessageIconActions'),
 'transcript.error_empty_loading':('packages/client/ui-chat/src/client/chat/ChatView.tsx','export function ChatView'),
 'sidebar.more.keyboard':('packages/client/ui-primitives/src/Menu.tsx','KeyAction::Close'),
 'sidebar.workspace_browser':('packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx','export function WorkspaceBrowser'),
 'settings.language_menu':('packages/client/locale/src/client/LanguageRow.tsx','export function LanguageRow'),
 'settings.remote_connection':('packages/client/remote-connection/src/client/RemoteConnectionSection.tsx','export function RemoteConnectionSection'),
 'settings.model_management':('packages/client/ui-settings-models/src/client/ModelsSection.tsx','export function ModelsSection'),
 'right_sidebar.expand':('packages/client/ui-sidebar-right/src/client/shell/RightbarRoot.tsx','export function RightbarRoot'),
 'files.panel':('packages/client/ui-sidebar-files/src/client/FilesBody.tsx','export function FilesBody'),
 'browser.sidebar':('packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx','export function BrowserBody'),
}
rust_fixes={
 'primitive.modal.core':('mechanical_conversion','rust/crates/client/ui-primitives/src/units/u130b/menu_modal.rs','pub struct ModalLayerModel'),
 'primitive.modal.focus':('mechanical_conversion','rust/crates/client/ui-primitives/src/units/u130b/menu_modal.rs','pub struct ModalLayerModel'),
 'composer.editor':('mechanical_conversion','rust/crates/client/ui-conversation/src/units/u125b/draft_editor.rs','pub'),
 'composer.keyboard':('mechanical_conversion','rust/crates/client/ui-conversation/src/units/u121b/keymap.rs','pub'),
 'composer.geometry':('rust_gpui','rust/apps/dsh-gpui/src/main.rs','cm::INPUT_MIN_HERO'),
 'sidebar.shell':('mechanical_conversion','rust/crates/client/ui-sidebar/src/units/u168a/mod.rs','pub'),
 'sidebar.toggle':('mechanical_conversion','rust/crates/client/ui-sidebar/src/units/u168a/mod.rs','pub'),
 'sidebar.workspace_browser':('mechanical_conversion','rust/crates/client/ui-workspace/src/units/u165c/view.rs','pub'),
 'sidebar.drawer_resize':('mechanical_conversion','rust/crates/client/ui-layout/src/units/u147a/shell.rs','pub'),
 'settings.trigger':('rust_gpui','rust/crates/client/ui-settings-general/src/units/u158a/mod.rs','pub fn render_trigger'),
 'settings.language_menu':('mechanical_conversion','rust/crates/client/locale/src/units/u146a/mod.rs','pub'),
 'settings.remote_connection':('mechanical_conversion','rust/crates/client/remote-connection/src/units/u156c/mod.rs','pub'),
 'settings.model_management':('mechanical_conversion','rust/crates/client/ui-settings-models/src/units/u155b/catalog_view.rs','pub'),
 'settings.signin_dialog':('mechanical_conversion','rust/crates/client/ui-settings-account/src/units/u152c/platform.rs','pub'),
 'right_sidebar.expand':('mechanical_conversion','rust/crates/client/ui-sidebar-right/src/units/u161c/shell.rs','pub'),
 'files.panel':('mechanical_conversion','rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs','pub'),
 'document_preview.states':('mechanical_conversion','rust/crates/client/ui-sidebar-documentpreview/src/units/u164a/view.rs','pub'),
 'terminal.sidebar':('mechanical_conversion','rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs','pub'),
 'browser.sidebar':('mechanical_conversion','rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs','pub'),
}
# browser feature is in a different package lane from ui-settings-general conversion units.
for row in d['matrix']:
    if row['id'] in oracle_fixes: set_oracle(row,*oracle_fixes[row['id']])
    if row['id'] in rust_fixes:
        k,f,p=rust_fixes[row['id']]
        set_ref(row,k,f,p)
    # cad18 browser stop/cancel evidence is tracked in the overlay, not in the e4bc base tree.
    if row['id'] in ('composer.branch_logic','composer.stop_icon'):
        row['rust_web']['component_file']=None
        row['rust_web']['reference']=None
        row['web_status']='behaviorally_divergent'
        row['notes'] += ' cad18 central evidence is recorded separately in cad18_central_overlay and narrows, but does not close, the full oracle branch gap.'
# clear web refs that were only valid in cad18 overlay or absent in assigned base
for row in d['matrix']:
    for key in ['rust_web','rust_gpui','mechanical_conversion']:
        cf=row[key].get('component_file')
        if cf and not (WT/cf).exists():
            row[key]['reference']=None
            row[key]['evidence_note']='cited file does not exist in assigned base tree; see notes/overlay'
# validation metadata
unresolved=[]
for row in d['matrix']:
    if not (row['oracle']['reference'] or {}).get('line'):
        unresolved.append({'side':'oracle','id':row['id'],'file':row['oracle']['component_file']})
    for key in ['rust_gpui','rust_web','mechanical_conversion']:
        q=row[key]
        if q.get('component_file') and not (q.get('reference') or {}).get('line'):
            unresolved.append({'side':key,'id':row['id'],'file':q.get('component_file')})
d['validation']['reference_resolution']={'unresolved_count':len(unresolved),'unresolved':unresolved,'note':'Null references are explicit routing evidence where a guessed/generated analog could not be established in the assigned base; they are not silently elided.'}
d['validation']['commands_run'].append('python3 postprocess_refs.py')
P.write_text(json.dumps(d,indent=2,ensure_ascii=False))
print(json.dumps({'unresolved_count':len(unresolved),'first_unresolved':unresolved[:10]},indent=2))
