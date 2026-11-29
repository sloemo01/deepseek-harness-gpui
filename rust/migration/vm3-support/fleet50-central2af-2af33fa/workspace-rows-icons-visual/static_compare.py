#!/usr/bin/env python3
"""Mechanical exact-source predicate checks for lane workspace-rows-icons-visual at central 2af33fae."""
import json, pathlib, re
art=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/workspace-rows-icons-visual')
rust=(art/'rust-u165c-view.rs').read_text()
otsx=(art/'oracle/packages/client/ui-workspace/src/client/rows/Rows.tsx').read_text()
ocss=(art/'oracle/packages/client/ui-workspace/src/client/rows/Rows.module.css').read_text()
obtsx=(art/'oracle/packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx').read_text()
obcss=(art/'oracle/packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css').read_text()
icons=json.loads((art/'icon-artwork-comparison.json').read_text())
def has(s,x): return x in s
def rx(s,p): return re.search(p,s,re.S) is not None
def lines(s, needle, limit=8):
    return [i for i,l in enumerate(s.splitlines(),1) if needle in l][:limit]
def refs(file, needle, limit=8): return {'file':file,'lines':lines(globals()[file],needle,limit),'needle':needle}
checks=[]
def add(id,status,evidence,overlap,note): checks.append({'id':id,'status':status,'mechanical_evidence':evidence,'fleet45_overlap':overlap,'note':note})
add('icon-artwork-folder-chevron-actions','pass' if all(v.get('status')=='pass' for v in icons.values()) else 'fail',{'glyphs':icons,'comparison':'asset bytes equal oracle SVG serialization ignoring one insignificant trailing file newline; manifest sha256 covers exact asset bytes'},'pass-unchanged','All row-relevant glyph artwork, default sizes, weights, and manifest hashes match oracle.')
add('folder-open-close-selection','pass' if has(otsx,'row.expanded ? <IconFolderOpenRegular /> : <IconFolderCloseRegular />') and has(rust,'let glyph = if expanded {\n            "folder-open"\n        } else {\n            "folder-close"\n        };') else 'fail',{'oracle':refs('otsx','row.expanded ? <IconFolderOpenRegular />'),'rust':refs('rust','let glyph = if expanded')},'pass-unchanged','Expanded/collapsed workspace rows choose folder-open/folder-close as oracle.')
add('row-height-leading-slot','pass' if has(ocss,'height: 32px;') and has(ocss,'width: 16px;') and has(ocss,'height: 20px;') and has(rust,'const ROW_HEIGHT: f32 = 32.0;') and has(rust,'.w(px(16.0))') and has(rust,'.h(px(20.0))') else 'fail',{'oracle_height':refs('ocss','height: 32px;'),'oracle_slot_w':refs('ocss','width: 16px;'),'rust_height':refs('rust','const ROW_HEIGHT')},'pass-unchanged','32px rows and 16x20 leading slots match.')
workspace_hidden_swap = has(rust,'.group_hover(row_group, |style| style.hidden())\n                        .child(icon(glyph)') and has(rust,'.hidden()\n                        .text_color(p.alias_label_caption)\n                        .group_hover(row_group, |mut style| {\n                            style.visibility = Some(Visibility::Visible);')
workspace_actions_hidden = rx(rust,r'let mut actions = div\(\).*?if !menu_open \{\n\s+actions = actions\.hidden\(\)\.group_hover\(row_group, \|mut style\| \{\n\s+style\.visibility = Some\(Visibility::Visible\);')
add('workspace-hover-folder-chevron-action-reveal','fail' if workspace_hidden_swap and workspace_actions_hidden else 'pass',{'oracle':{**refs('ocss','.projectRow:hover .chevron'),'actions':refs('ocss','.projectRow:hover .rowActions')},'rust_folder_hidden':refs('rust','.group_hover(row_group, |style| style.hidden())'),'rust_chevron_hidden':refs('rust','.hidden()'),'rust_action_hidden':refs('rust','actions = actions.hidden().group_hover'),'gpui':'hidden() writes display:none; group-hover refinement only writes visibility:visible and cannot restore display'},'changed-new-regression','Regression versus fleet45-48 pass: folder/chevron swap and workspace action strip now use display:none plus visibility-only hover refinement, so neither chevron nor actions can appear on hover.')
resting=(has(rust,'sidebar_time_label(node.updated_at, now, copy)') and has(rust,'primary_status') and has(rust,'icon("pin-fill").size(14.0)'))
add('session-resting-time-pending-pin','pass' if resting else 'fail',{'rust_time':refs('rust','sidebar_time_label(node.updated_at'),'rust_pin':refs('rust','icon("pin-fill").size(14.0)'),'oracle':refs('otsx','renderSlot(\'sidebar.session.row.trailing\'')},'pass-unchanged-in-part','Time/pending label and one resting pin indicator exist; slot composition remains separately defective.')
active_bad=has(rust,'let color = if group.contains_current || contains_current_descendant {')
active_oracle=has(otsx,'containsCurrentDescendant || (group.expanded && group.containsCurrent)')
add('folder-active-color-rule','fail' if active_bad and active_oracle else 'pass',{'oracle':refs('otsx','containsCurrentDescendant || (group.expanded && group.containsCurrent)'),'rust':refs('rust','let color = if group.contains_current')},'residual','Rust ignores expanded state for direct current containment.')
ellipsis16=rust.count('icon("ellipsis-outline").size(16.0)') >= 2
css14=has(ocss,'.iconButton > svg') and has(ocss,'width: 14px;') and has(ocss,'height: 14px;')
add('workspace-action-glyph-geometry','fail' if ellipsis16 and css14 else 'pass',{'oracle':refs('ocss','.iconButton > svg'),'rust_ellipsis_lines':lines(rust,'icon("ellipsis-outline").size(16.0)'),'rust_count_ellipsis_size16':rust.count('icon("ellipsis-outline").size(16.0)')},'residual','Ellipsis remains rendered 16px versus oracle direct SVG 14px.')
chev_bad=has(rust,'if expanded { 90.0 } else { 0.0 }') and has(rust,'.size(px(16.0))\n                                .with_transformation(Transformation::rotate(radians(')
chev_oracle=has(ocss,'transform: rotate(90deg);') and has(ocss,'transition: transform 150ms')
add('expanded-chevron-size-color-rotation-motion','fail' if chev_bad and chev_oracle else 'pass',{'oracle_rotate':refs('ocss','transform: rotate(90deg);'),'oracle_transition':refs('ocss','transition: transform 150ms'),'rust_size':refs('rust','.size(px(16.0))'),'rust_radians':refs('rust','if expanded { 90.0 } else { 0.0 }')},'residual','Rust remains 16px/caption/raw radians(90.0)/no transition versus 14px/tertiary/90deg/150ms.')
indent_bad=has(rust,'depth + 1,') and rx(rust,r'\.mt\(px\(if depth == 0 \{ 4\.0 \} else \{ ROW_GAP \}\)\)')
indent_oracle=has(obtsx,"`${depth * 12}px`") and has(obcss,'.groupSection + .groupSection')
add('tree-indentation-first-section-spacing','fail' if indent_bad and indent_oracle else 'pass',{'oracle_depth':refs('obtsx','`${depth * 12}px`'),'oracle_sibling':refs('obcss','.groupSection + .groupSection'),'rust_mt':refs('rust','if depth == 0 { 4.0 }'),'rust_depth_plus':refs('rust','depth + 1,')},'residual','First depth-0 section still gets mt4 and own sessions remain one indent level too deep.')
paint_oracle=has(ocss,'border-inline: var(--dsh-sidebar-paint-inset) solid transparent;') and has(ocss,'background-clip: padding-box;')
paint_bad=has(rust,'sidebar::ROW_PADDING - view_ring_inset()') and 'PAINT_INSET' not in rust
add('session-row-base-paint-padding-geometry','fail' if paint_oracle and paint_bad else 'pass',{'oracle_border':refs('ocss','border-inline: var(--dsh-sidebar-paint-inset)'),'oracle_clip':refs('ocss','background-clip: padding-box;'),'rust_padding':refs('rust','sidebar::ROW_PADDING - view_ring_inset()')},'residual','No 3px paint inset border/clip; Rust still subtracts 2px focus-ring inset.')
slots_oracle=all(x in otsx for x in ["'sidebar.session.row.leading'","'sidebar.session.row.trailing'","'sidebar.workspaces.session.row.action'"])
slots_missing=all(x not in rust for x in ['sidebar.session.row.leading','sidebar.session.row.trailing','sidebar.workspaces.session.row.action'])
add('oracle-row-slot-composition','fail' if slots_oracle and slots_missing else 'pass',{'oracle_leading':refs('otsx',"'sidebar.session.row.leading'"),'oracle_trailing':refs('otsx',"'sidebar.session.row.trailing'"),'oracle_action':refs('otsx',"'sidebar.workspaces.session.row.action'"),'rust':'slot ids absent; hardcoded activity/archive/pin'},'residual','Extensible leading/trailing/action slots remain absent.')
hidden_bad=has(rust,'actions.hidden().group_hover(row_group, |mut style| {\n                        style.visibility = Some(Visibility::Visible);')
add('session-hover-action-strip-display','fail' if hidden_bad else 'pass',{'oracle':refs('ocss','.sessionRow:hover .rowActions'),'rust':refs('rust','actions.hidden().group_hover(row_group'),'gpui':'hidden() is display:none; visibility refinement cannot restore display'},'residual-critical','Session hover action strip still can never appear on hover.')
search_oracle=has(ocss,'.searchResultRow') and has(ocss,'border-radius: var(--dsw-radius-lg);') and has(ocss,'.searchResultMeta')
search_bad=has(rust,'.rounded(px(radius::SM))') and has(rust,'.px(px(sidebar::ROW_PADDING))') and has(rust,'dsh_ui_prelude::components::truncated(result.workspace.clone())')
add('search-result-row-geometry','fail' if search_oracle and search_bad else 'pass',{'oracle_row':refs('ocss','.searchResultRow'),'oracle_meta':refs('ocss','.searchResultMeta'),'rust_radius':refs('rust','.rounded(px(radius::SM))'),'rust_workspace':refs('rust','truncated(result.workspace.clone())')},'residual','Search rows remain center-aligned/radius-sm/workspace-on-title-line instead of oracle column/radius-lg/metadata-line geometry.')
drag_oracle=all(x in ocss for x in ['55deg','125deg','height: 12px;'])
drag_bad=has(rust,'.h(px(2.0))') and '125deg' not in rust and '55deg' not in rust
add('drag-insert-marker-chevrons','fail' if drag_oracle and drag_bad else 'pass',{'oracle_height':refs('ocss','height: 12px;'),'oracle_55':refs('ocss','55deg'),'oracle_125':refs('ocss','125deg'),'rust_bar':refs('rust','.h(px(2.0))')},'residual','Drag insertion marker remains only a 2px bar without oracle chevron strokes.')
summary={'pass':sum(c['status']=='pass' for c in checks),'fail':sum(c['status']=='fail' for c in checks),'partial':sum(c['status']=='partial' for c in checks),'checks':checks}
(art/'static-auto-checks.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps({'pass':summary['pass'],'fail':summary['fail'],'partial':summary['partial'],'ids':{c['id']:c['status'] for c in checks}},indent=2))
