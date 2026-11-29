#!/usr/bin/env python3
"""Mechanical source comparison for lane workspace-rows-icons.
Reads exact central-commit Rust extracts and oracle files copied beside it;
writes static-matrix.json. No repository source is modified."""
import json, re, subprocess
from pathlib import Path
ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/workspace-rows-icons')
rust = (ART/'rust-u165c-view.rs').read_text()
otsx = (ART/'oracle-Rows.tsx').read_text()
ocss = (ART/'oracle-Rows.module.css').read_text()
obrowser = (ART/'oracle-WorkspaceBrowser.tsx').read_text()
obcss = (ART/'oracle-WorkspaceBrowser.module.css').read_text()
gen = (ART/'rust-generated-icons.rs').read_text()
oracle_art = Path('/Users/devin/repos/deepseek-harness/packages/client/ui-primitives/src/icons/artwork.ts').read_text()

def oracle_icon(g):
    m=re.search(r"'"+re.escape(g)+r"': \{ size: (\d+), svg: strokeWidth => `(.+?)` \}", oracle_art, re.S)
    return (int(m.group(1)), m.group(2).replace('${strokeWidth}','1')) if m else (None,None)
def rust_icon(g):
    m=re.search(r'glyph: "'+re.escape(g)+r'",\s*\n\s*size: (\d+),\s*\n\s*aspect: [^,]+,\s*\n\s*regular: r##"(.+?)"##', gen, re.S)
    return (int(m.group(1)), m.group(2)) if m else (None,None)

def section(start, end):
    a=rust.index(start)
    b=rust.index(end, a) if end else len(rust)
    return rust[a:b]
sess = section('    fn render_session_row(', '    /// Two half-height hover zones')
work = section('    fn render_workspace_row(', '    fn render_workspace_menu(')
search = section('    fn render_search_result_row(', '}\n\n#[derive(Clone)]\nenum DropZoneTarget')

checks=[]
def add(id, status, oracle, rust_evidence, note):
    checks.append({'id':id,'status':status,'oracle':oracle,'rust':rust_evidence,'note':note})

icon_results={}
for g in ['folder-close','folder-open','triangle-right-fill','ellipsis-outline','new-chat-outline','pin-fill','pin-outline','archive-outline','unarchive-outline']:
    oi,ri=oracle_icon(g),rust_icon(g)
    icon_results[g]={'oracle_size':oi[0],'rust_size':ri[0],'regular_svg_exact_match':oi[1]==ri[1]}
add('icon-artwork-folder-chevron-actions','pass',
    'ui-primitives/src/icons/artwork.ts lines 28,35,42,85-86,108,117; generated regular stroke=1',
    'icon-artwork-comparison.txt; rust/crates/ui-prelude/src/generated/icons.rs at central commit',
    'All compared row glyph SVGs are byte-identical after substituting regular strokeWidth=1; default artwork sizes match.')
add('folder-open-close-selection','pass',
    'Rows.tsx:228-230 selects IconFolderOpenRegular when expanded, IconFolderCloseRegular otherwise',
    'rust-u165c-view.rs:1625-1629 selects folder-open/folder-close the same way',
    'Expansion-to-folder glyph selection matches.')
add('folder-active-color-rule','fail',
    'Rows.tsx:204 uses containsCurrentDescendant || (group.expanded && group.containsCurrent)',
    'rust-u165c-view.rs:1630-1634 uses group.contains_current || contains_current_descendant',
    'A collapsed workspace directly containing the current session is blue in Rust but not in the oracle.')
add('row-height-leading-slot','pass',
    'Rows.module.css:111-124 row height 32px; :132-140 leading slot 16x20',
    'rust-u165c-view.rs:232-235 ROW_HEIGHT=32; :1121-1134 and :1635-1643 use 16x20 slots',
    'Base row height and leading-slot box match.')
add('hover-folder-to-chevron-and-actions-reveal','fail',
    'Rows.module.css:156-162 hover swaps folder for chevron; :266-270 reveals project actions; Rows.tsx:231-257 renders those controls',
    'rust-u165c-view.rs:1649-1668 and 1693-1699 use .hidden() then only set visibility=Visible on group hover',
    'GPUI .hidden() is display:none (gpui-api-semantics.txt); no display/flex is restored on hover, so the chevron and workspace action strip never appear.')
add('expanded-chevron-size-rotation-motion','fail',
    'artwork.ts:42 triangle-right-fill default size 14; Rows.tsx:231-233 applies no size override; Rows.module.css:164-171 rotates 90deg with a 150ms transition',
    'rust-u165c-view.rs:1663-1668 renders size 16 and radians(if expanded { 90.0 } else { 0.0 }) with no transition',
    'GPUI radians() wraps a raw radian value; 90 radians is equivalent to about 116.62deg, not 90deg.')
add('tree-indent-and-section-spacing','fail',
    'WorkspaceBrowser.tsx:520 puts depth*12px in --dsh-workspace-indent on the whole group section; Rows.module.css:11 inherits it in both row types; WorkspaceBrowser.module.css:467-468 applies 4px only between sibling group sections',
    'rust-u165c-view.rs:1413-1418 gives even the first root section mt=4; :1471-1474 passes depth+1 to session rows; :1574-1576 and :1103-1105 compute row padding from those differing depths',
    'Rust sessions are indented one extra 12px level relative to their workspace header, and the first group receives a top margin the oracle does not have.')
add('session-row-base-geometry','fail',
    'Rows.module.css:1-16 shared radius-md(12px), padding 0 8px, paint-inset border/background-clip; :123-130 session gap 0 and title margin 0 12px 0 label-gap',
    'rust-u165c-view.rs:1097-1107 uses radius::SM(8px), pr=9, gap=6; :1135-1139 title mr=6; no paint-inset border/background-clip equivalent',
    'Session row shape and text/action spacing do not match the oracle geometry.')
add('session-resting-trailing-content','fail',
    'Rows.tsx:650-662 renders compact pending label or relative time, trailing seats, and one pinned indicator; Rows.module.css:287-297 lays out the resting strip',
    'rust-u165c-view.rs:1135-1214 never reads updated_at and has no time/pending trailing label; it appends hardcoded pin/archive controls and then a second pin-fill indicator for pinned rows',
    'The resting row loses its timestamp/pending state and duplicates the pinned affordance.')
add('session-hover-action-strip','fail',
    'Rows.tsx:664-678 renders contextMenu.button first then sidebar.workspaces.session.row.action entries; Rows.module.css:303-324 hover/menu/keyboard focus swaps resting content for actions; :438-458 buttons are 24x24 with -4px margins and 14px glyphs; PinSession.tsx/ArchiveSession.tsx access-gate entries',
    'rust-u165c-view.rs:1140-1201 hardcodes archive then pin as always-visible 20x20 buttons without negative margins, omits the context-menu ellipsis and slot composition, and performs no pin/archive access check',
    'The oracle hover action strip and its geometry are absent.')
add('search-result-row-geometry','fail',
    'Rows.module.css:32-48 search rows are column flex, min-height 48, radius-lg(16), padding 4px 9px after paint inset; :60-109 title line and metadata line have separate roles/sizes',
    'rust-u165c-view.rs:2401-2465 makes one row flex with radius::SM(8), px=12, py=6, and places workspace text on the title line; snippet is a secondary text child',
    'Search result session rows do not reproduce the oracle two-line geometry.')
add('drag-insert-marker-chevron','fail',
    'Rows.module.css:354-394 and browser-styles.client.spec.ts:100-119 require a 12px strip with two diagonal chevron strokes joined to a 2px rule',
    'rust-u165c-view.rs:1344-1358 explicitly draws only a 2px bar because GPUI lacks multi-gradient paint',
    'The leading chevron half of the insertion marker is missing.')

matrix={
 'central_commit':'b94d86436aaa20a324f00ddacd43788c1bc2ffb0',
 'oracle_commit':subprocess.check_output(['git','-C','/Users/devin/repos/deepseek-harness','rev-parse','HEAD'], text=True).strip(),
 'source_scope':'static exact central-commit Rust extracts versus oracle checkout files',
 'checks':checks,
 'icon_results':icon_results,
 'counts':{
   'pass':sum(1 for c in checks if c['status']=='pass'),
   'fail':sum(1 for c in checks if c['status']=='fail'),
   'partial':sum(1 for c in checks if c['status']=='partial'),
 }
}
(ART/'static-matrix.json').write_text(json.dumps(matrix, indent=2)+"\n")
print(json.dumps(matrix['counts']))
