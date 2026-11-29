#!/usr/bin/env python3
"""Mechanical exact-source predicate checks for lane workspace-rows-icons-visual."""
import json, pathlib, re
art=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/workspace-rows-icons-visual')
rust=(art/'rust-u165c-view.rs').read_text()
otsx=(art/'oracle/packages/client/ui-workspace/src/client/rows/Rows.tsx').read_text()
ocss=(art/'oracle/packages/client/ui-workspace/src/client/rows/Rows.module.css').read_text()
obtsx=(art/'oracle/packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx').read_text()
obcss=(art/'oracle/packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css').read_text()
icons=json.loads((art/'icon-artwork-comparison.json').read_text())
def has(s,x): return x in s
def rx(s,p): return re.search(p,s,re.S) is not None
checks=[]
def add(id,status,evidence): checks.append({'id':id,'status':status,'mechanical_evidence':evidence})
add('icon-artwork-folder-chevron-actions','pass' if all(v.get('status')=='pass' for v in icons.values()) else 'fail',{'glyphs':icons})
add('folder-open-close-selection','pass' if has(otsx,'row.expanded ? <IconFolderOpenRegular /> : <IconFolderCloseRegular />') and has(rust,'let glyph = if expanded {\n            "folder-open"\n        } else {\n            "folder-close"\n        };') else 'fail',{'oracle':'expanded ? IconFolderOpenRegular : IconFolderCloseRegular','rust':'if expanded folder-open else folder-close'})
add('row-height-leading-slot','pass' if has(ocss,'height: 32px;') and has(ocss,'width: 16px;') and has(ocss,'height: 20px;') and has(rust,'const ROW_HEIGHT: f32 = 32.0;') and has(rust,'.w(px(16.0))') and has(rust,'.h(px(20.0))') else 'fail',{'oracle':'32px row, 16x20 slot','rust':'ROW_HEIGHT 32, 16x20 slot'})
leading=rust[rust.find('let glyph = if expanded'):rust.find('row = row.child(dsh_ui_prelude::components::truncated(title).flex_1());')]
workspace_actions=rust[rust.find('// Hover/menu-open row actions in exact oracle order'):rust.find('row = row.child(actions);')]
visibility_swap=has(leading,'style.invisible()') and has(leading,'style.visible()') and '.hidden()' not in leading
state_owned_actions=has(workspace_actions,'if row_hovered || menu_open') and '.hidden()' not in workspace_actions
add('workspace-hover-folder-chevron-action-reveal','pass' if visibility_swap and state_owned_actions else 'fail',{'oracle':'folder display switches to chevron; rowActions display inline-flex on hover/menuOpen','rust_leading':'folder group_hover hidden plus chevron base hidden with visibility-only hover refinement','rust_actions':'actions base hidden with visibility-only hover refinement; no durable row_hovered render gate','gpui':'hidden() is Display::None; visibility refinement does not restore display'})
resting=(has(rust,'sidebar_time_label(node.updated_at, now, copy)') and has(rust,'primary_status') and has(rust,'icon("pin-fill").size(14.0)'))
add('session-resting-time-pending-pin','pass' if resting else 'fail',{'rust':'trailing_label or sidebar_time_label(updated_at), one resting pin-fill'})
active_bad=has(rust,'let color = if group.contains_current || contains_current_descendant {')
active_oracle=has(otsx,'containsCurrentDescendant || (group.expanded && group.containsCurrent)')
add('folder-active-color-rule','fail' if active_bad and active_oracle else 'pass',{'oracle':'descendant || (expanded && direct)','rust':'direct || descendant'})
ellipsis16=rust.count('icon("ellipsis-outline").size(16.0)') >= 2
css14=has(ocss,'.iconButton > svg') and has(ocss,'width: 14px;') and has(ocss,'height: 14px;')
add('workspace-action-glyph-geometry','fail' if ellipsis16 and css14 else 'pass',{'oracle':'iconButton direct svg 14x14','rust_count_ellipsis_size16':rust.count('icon("ellipsis-outline").size(16.0)')})
chev_bad=has(rust,'.size(px(16.0))\n                                .with_transformation(Transformation::rotate(radians(\n                                    if expanded { 90.0 } else { 0.0 },') or has(rust,'if expanded { 90.0 } else { 0.0 }')
chev_oracle=has(ocss,'transform: rotate(90deg);') and has(ocss,'transition: transform 150ms')
add('expanded-chevron-size-color-rotation-motion','fail' if chev_bad and chev_oracle else 'pass',{'oracle':'14px artwork, tertiary, rotate(90deg), 150ms','rust':'16px, caption, radians(90.0), no transition token'})
indent_bad=has(rust,'depth + 1,') and rx(rust,r'\.mt\(px\(if depth == 0 \{ 4\.0 \} else \{ ROW_GAP \}\)\)')
indent_oracle=has(obtsx,"`${depth * 12}px`") and has(obcss,'.groupSection + .groupSection')
add('tree-indentation-first-section-spacing','fail' if indent_bad and indent_oracle else 'pass',{'oracle':'depth*12 on whole section; 4px only sibling sections','rust':'session depth+1; depth0 section always mt4'})
paint_oracle=has(ocss,'border-inline: var(--dsh-sidebar-paint-inset) solid transparent;') and has(ocss,'background-clip: padding-box;')
paint_bad=has(rust,'sidebar::ROW_PADDING - view_ring_inset()') and 'PAINT_INSET' not in rust
add('session-row-base-paint-padding-geometry','fail' if paint_oracle and paint_bad else 'pass',{'oracle':'3px transparent border + background-clip + padding subtraction','rust':'view_ring_inset=2, no PAINT_INSET usage'})
slots_oracle=all(x in otsx for x in ["'sidebar.session.row.leading'","'sidebar.session.row.trailing'","'sidebar.workspaces.session.row.action'"])
slots_missing=all(x not in rust for x in ['sidebar.session.row.leading','sidebar.session.row.trailing','sidebar.workspaces.session.row.action'])
add('oracle-row-slot-composition','fail' if slots_oracle and slots_missing else 'pass',{'oracle':'leading/trailing/action slots','rust':'slot ids absent; hardcoded activity/archive/pin'})
hidden_bad=has(rust,'actions.hidden().group_hover(row_group, |mut style| {\n                        style.visibility = Some(Visibility::Visible);')
add('session-hover-action-strip-display','fail' if hidden_bad else 'pass',{'rust':'display:none base plus visibility-only hover refinement','oracle':'.sessionRow:hover .rowActions display:inline-flex'})
search_oracle=has(ocss,'.searchResultRow') and has(ocss,'border-radius: var(--dsw-radius-lg);') and has(ocss,'.searchResultMeta')
search_bad=has(rust,'.rounded(px(radius::SM))') and has(rust,'.px(px(sidebar::ROW_PADDING))') and has(rust,'dsh_ui_prelude::components::truncated(result.workspace.clone())')
add('search-result-row-geometry','fail' if search_oracle and search_bad else 'pass',{'oracle':'column row, radius-lg, metadata line','rust':'outer row, radius-sm, workspace on title line'})
drag_oracle=all(x in ocss for x in ['55deg','125deg','height: 12px;']) 
drag_bad=has(rust,'.h(px(2.0))') and '125deg' not in rust and '55deg' not in rust
add('drag-insert-marker-chevrons','fail' if drag_oracle and drag_bad else 'pass',{'oracle':'55deg+125deg chevron strokes plus rule','rust':'2px bar only'})
summary={
 'pass':sum(c['status']=='pass' for c in checks),
 'fail':sum(c['status']=='fail' for c in checks),
 'checks':checks,
}
(art/'static-auto-checks.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps({'pass':summary['pass'],'fail':summary['fail'],'ids':{c['id']:c['status'] for c in checks}},indent=2))
