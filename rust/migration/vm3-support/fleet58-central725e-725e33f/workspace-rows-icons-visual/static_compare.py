#!/usr/bin/env python3
"""Mechanical exact-source predicate checks for fleet58 workspace-rows-icons-visual."""
import json, pathlib, re
art=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/workspace-rows-icons-visual')
rust=(art/'rust-u165c-view.rs').read_text()
o=art/'oracle/packages/client/ui-workspace/src/client/rows'
otsx=(o/'Rows.tsx').read_text(); ocss=(o/'Rows.module.css').read_text(); obtsx=(o/'WorkspaceBrowser.tsx').read_text(); obcss=(o/'WorkspaceBrowser.module.css').read_text()
icons=json.loads((art/'icon-artwork-comparison.json').read_text())
def has(s,x): return x in s
def line(path, needle, nth=1):
    lines=path.read_text().splitlines() if hasattr(path,'read_text') else str(path).splitlines()
    seen=0
    for i,l in enumerate(lines,1):
        if needle in l:
            seen+=1
            if seen==nth: return i
    return None
rlines=rust.splitlines()
def rline(needle,nth=1):
    seen=0
    for i,l in enumerate(rlines,1):
        if needle in l:
            seen+=1
            if seen==nth:return i
    return None
checks=[]
def add(id,status,fleet45,evidence,oracle_refs,rust_refs,note):
    checks.append({'id':id,'status':status,'fleet45_overlap':fleet45,'mechanical_evidence':evidence,'oracle_refs':oracle_refs,'rust_refs':rust_refs,'note':note})
# Shared/pass surfaces.
iconpass=all(v.get('status')=='pass' for v in icons.values())
add('icon-artwork-folder-chevron-actions','pass' if iconpass else 'fail','pass-unchanged',{'glyphs':icons},['packages/client/ui-primitives/src/icons/artwork.ts glyph entries'],['rust/crates/ui-prelude/src/generated/icons.rs glyph entries'],'All nine relevant row glyph SVGs/default sizes remain byte-identical in regular and medium weights.')
folder_ok=has(otsx,'row.expanded ? <IconFolderOpenRegular /> : <IconFolderCloseRegular />') and 'let glyph = if expanded {' in rust and '"folder-open"' in rust and '"folder-close"' in rust
add('folder-open-close-selection','pass' if folder_ok else 'fail','pass-unchanged',{'oracle':'expanded ? IconFolderOpenRegular : IconFolderCloseRegular','rust_glyph_line':rline('let glyph = if expanded')},['Rows.tsx:228-230'],['rust-u165c-view.rs:%s'%rline('let glyph = if expanded')],'Expanded rows select folder-open and collapsed rows folder-close.')
rowgeom_ok=has(ocss,'height: 32px;') and has(ocss,'width: 16px;') and has(ocss,'height: 20px;') and has(rust,'const ROW_HEIGHT: f32 = 32.0;') and has(rust,'.w(px(16.0))') and has(rust,'.h(px(20.0))')
add('row-height-leading-slot','pass' if rowgeom_ok else 'fail','pass-unchanged',{'oracle':'32px row, 16x20 slot','rust':'ROW_HEIGHT 32 plus 16x20 slot'},['Rows.module.css:111-140'],['rust-u165c-view.rs:1303,1331-1332'],'Base 32px row and 16x20 leading slot dimensions match mechanically.')
resting=has(rust,'sidebar_time_label(node.updated_at, now, copy)') and has(rust,'primary_status') and has(rust,'icon("pin-fill").size(14.0)')
add('session-resting-time-pending-pin','pass' if resting else 'fail','pass-unchanged',{'rust':'trailing_label or sidebar_time_label(updated_at), one resting pin-fill'},['Rows.tsx:650-662'],['rust-u165c-view.rs:1347-1381'],'Time/pending trailing label and one resting pin indicator exist; slot composition remains separately defective.')
# Failure surfaces.
active_bad=has(rust,'let color = if group.contains_current || contains_current_descendant {')
active_oracle=has(otsx,'containsCurrentDescendant || (group.expanded && group.containsCurrent)')
add('folder-active-color-rule','fail' if active_bad and active_oracle else 'pass','residual',{'oracle':'descendant || (expanded && direct)','rust':'direct || descendant','rust_line':rline('let color = if group.contains_current')},['Rows.tsx:204'],['rust-u165c-view.rs:%s'%rline('let color = if group.contains_current')],'Rust ignores expanded state for direct current containment, so a collapsed directly-containing workspace can remain active-blue.')
ellipsis16=rust.count('icon("ellipsis-outline").size(16.0)')
css14=has(ocss,'.iconButton > svg') and has(ocss,'width: 14px;') and has(ocss,'height: 14px;')
add('workspace-action-glyph-geometry','fail' if ellipsis16>=2 and css14 else 'pass','residual',{'oracle':'iconButton direct svg 14x14','rust_count_ellipsis_size16':ellipsis16,'rust_lines':[rline('.child(icon("ellipsis-outline").size(16.0))',1),rline('.child(icon("ellipsis-outline").size(16.0))',2)]},['Rows.module.css:438-458'],['rust-u165c-view.rs:1435,2083'],'Ellipsis is rendered at 16px in both session and workspace strips versus oracle direct SVG 14px inside the 24px button.')
chev_bad=has(rust,'.size(px(16.0))\n                                .with_transformation(Transformation::rotate(radians(') or has(rust,'if expanded { 90.0 } else { 0.0 }')
chev_oracle=has(ocss,'transform: rotate(90deg);') and has(ocss,'transition: transform 150ms')
add('expanded-chevron-size-color-rotation-motion','fail' if chev_bad and chev_oracle else 'pass','residual',{'oracle':'14px artwork, tertiary, rotate(90deg), 150ms','rust':'16px, caption, radians(90.0), no transition token','rust_lines':[2002,2010,2012]},['Rows.module.css:132-140,164-171'],['rust-u165c-view.rs:2001-2013'],'Rust uses size 16/caption/raw radians(90.0)/no transition versus oracle 14px/tertiary/90deg/150ms. GPUI radians() takes radians, so 90 is not 90 degrees.')
indent_bad=has(rust,'depth + 1,') and re.search(r'\.mt\(px\(if depth == 0 \{ 4\.0 \} else \{ ROW_GAP \}\)\)',rust,re.S) is not None
indent_oracle=has(obtsx,"`${depth * 12}px`") and has(obcss,'.groupSection + .groupSection')
add('tree-indentation-first-section-spacing','fail' if indent_bad and indent_oracle else 'pass','residual',{'oracle':'depth*12 on whole section; 4px only sibling sections','rust':'session depth+1; depth0 section always mt4','rust_lines':[rline('.mt(px(if depth == 0'),rline('depth + 1,',2)]},['WorkspaceBrowser.tsx:520','WorkspaceBrowser.module.css:463-469'],['rust-u165c-view.rs:1763,1818,1838'],'The first depth-0 section gets a 4px top margin and own sessions are indented one extra depth level.')
paint_oracle=has(ocss,'border-inline: var(--dsh-sidebar-paint-inset) solid transparent;') and has(ocss,'background-clip: padding-box;')
paint_bad=has(rust,'sidebar::ROW_PADDING - view_ring_inset()') and 'PAINT_INSET' not in rust
add('session-row-base-paint-padding-geometry','fail' if paint_oracle and paint_bad else 'pass','residual',{'oracle':'3px transparent border + background-clip + padding subtraction','rust':'view_ring_inset=focus ring width, no PAINT_INSET usage','rust_lines':[rline('sidebar::ROW_PADDING - view_ring_inset()',1),rline('pub(crate) fn view_ring_inset')]},['Rows.module.css:1-16'],['rust-u165c-view.rs:1309-1312,3122-3126'],'Rust has no 3px transparent paint-inset border/background-clip equivalent and subtracts the 2px focus-ring width instead.')
slots_oracle=all(x in otsx for x in ["'sidebar.session.row.leading'","'sidebar.session.row.trailing'","'sidebar.workspaces.session.row.action'"])
slots_missing=all(x not in rust for x in ['sidebar.session.row.leading','sidebar.session.row.trailing','sidebar.workspaces.session.row.action'])
add('oracle-row-slot-composition','fail' if slots_oracle and slots_missing else 'pass','residual',{'oracle':'leading/trailing/action slots','rust':'slot ids absent; hardcoded activity/archive/pin'},['Rows.tsx:628,660,675'],['rust-u165c-view.rs:1324-1540'],'Extensible leading/trailing/action slot seats are absent, so plugin contributions cannot project into rows.')
session_hidden_bad=has(rust,'actions.hidden().group_hover(row_group, |mut style| {\n                        style.visibility = Some(Visibility::Visible);')
add('session-hover-action-strip-display','fail' if session_hidden_bad else 'pass','residual-critical',{'rust':'display:none base plus visibility-only hover refinement','oracle':'.sessionRow:hover .rowActions display:inline-flex','rust_line':rline('actions.hidden().group_hover',1)},['Rows.module.css:254-264,303-318'],['rust-u165c-view.rs:1386-1398'],'GPUI hidden() is display:none while the hover refinement only changes visibility; the session action strip can never be restored on hover.')
workspace_chevron_hidden=has(rust,'.hidden()\n                        .text_color(p.alias_label_caption)\n                        .group_hover(row_group, |mut style| {\n                            style.visibility = Some(Visibility::Visible);')
workspace_actions_hidden=has(rust,'actions = actions.hidden().group_hover(row_group, |mut style| {\n                    style.visibility = Some(Visibility::Visible);')
workspace_oracle=has(ocss,'.projectRow:hover .chevron { display: inline-flex; }') and has(ocss,'.projectRow:hover .rowActions,')
workspace_bad=workspace_oracle and workspace_chevron_hidden and workspace_actions_hidden
add('workspace-hover-folder-chevron-action-reveal','fail' if workspace_bad else 'pass','new-regression-changed',{'oracle':'projectRow hover sets chevron and rowActions display:inline-flex','rust':'chevron and workspace actions use hidden()/display:none base with visibility-only group_hover refinement','rust_lines':[2001,2040]},['Rows.module.css:156-162,254-270'],['rust-u165c-view.rs:2001-2006,2038-2044'],'Relative to fleet45 this remains a changed regression first observed in direct central c9ff5b75 and still residual at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f: chevron and action strip are mounted with display:none and hover only sets visibility, so neither can appear. The folder hide half can disappear, worsening the row.')
search_oracle=has(ocss,'.searchResultRow') and has(ocss,'border-radius: var(--dsw-radius-lg);') and has(ocss,'.searchResultMeta')
search_bad=has(rust,'.rounded(px(radius::SM))') and has(rust,'.px(px(sidebar::ROW_PADDING))') and has(rust,'dsh_ui_prelude::components::truncated(result.workspace.clone())')
add('search-result-row-geometry','fail' if search_oracle and search_bad else 'pass','residual',{'oracle':'column row, radius-lg, metadata line','rust':'outer row, radius-sm, workspace on title line','rust_lines':[rline('.min_h(px(48.0))'),rline('.rounded(px(radius::SM))',3),rline('truncated(result.workspace.clone())')]},['Rows.module.css:32-48,60-109','Rows.tsx:430-483'],['rust-u165c-view.rs:2865-2929'],'Search rows use center row/radius-sm/workspace beside title rather than oracle column/two-line radius-lg geometry and metadata styling.')
drag_oracle=all(x in ocss for x in ['55deg','125deg','height: 12px;'])
drag_bad=has(rust,'.h(px(2.0))') and '125deg' not in rust and '55deg' not in rust
add('drag-insert-marker-chevrons','fail' if drag_oracle and drag_bad else 'pass','residual',{'oracle':'55deg+125deg chevron strokes plus rule','rust':'2px bar only'},['Rows.module.css:354-394'],['rust-u165c-view.rs:1705-1720'],'Rust paints only the 2px rule; oracle requires the two diagonal chevron strokes joined to the rule.')
summary={'pass':sum(c['status']=='pass' for c in checks),'fail':sum(c['status']=='fail' for c in checks),'checks':checks}
(art/'static-auto-checks.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps({'pass':summary['pass'],'fail':summary['fail'],'ids':{c['id']:c['status'] for c in checks}},indent=2))
