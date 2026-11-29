#!/usr/bin/env python3
"""Mechanical exact-source comparison for fleet60 workspace-rows-icons-visual.

Inputs in this artifact are exact `git show` blobs at candidate
d6e23593aa48c69ef4e823a842eaddb61d2ad200 and exact oracle blobs at HEAD
4b399c39a6d1479cd84ca591b4d7c88e24d38a96. The checks are predicates over
user-visible geometry/icon/hover/resting/action-strip semantics, not loose
similarity judgements.
"""
import json, pathlib, re, datetime
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/workspace-rows-icons-visual')
CANDIDATE='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ORACLE=(ART/'oracle-commit.txt').read_text().strip()
rust=(ART/'rust-u165c-view.rs').read_text()
components=(ART/'rust-ui-prelude-components.rs').read_text()
o=ART/'oracle/packages/client/ui-workspace/src/client/rows'
otsx=(o/'Rows.tsx').read_text(); ocss=(o/'Rows.module.css').read_text(); obtsx=(o/'WorkspaceBrowser.tsx').read_text(); obcss=(o/'WorkspaceBrowser.module.css').read_text()
sdtsx=(ART/'oracle/StateDot.tsx').read_text(); sdcss=(ART/'oracle/StateDot.module.css').read_text()
icons=json.loads((ART/'icon-artwork-comparison.json').read_text())

def lines_of(text): return text.splitlines()
rl=lines_of(rust); ol=lines_of(otsx); cl=lines_of(ocss); bl=lines_of(obtsx); bcl=lines_of(obcss); comp=lines_of(components); sdt=lines_of(sdtsx); sdc=lines_of(sdcss)
def find(lines, needle, nth=1):
    seen=0
    for i,l in enumerate(lines,1):
        if needle in l:
            seen+=1
            if seen==nth:return i
    return None
def rline(n,nth=1):return find(rl,n,nth)
def oline(n,nth=1):return find(ol,n,nth)
def cline(n,nth=1):return find(cl,n,nth)
def bline(n,nth=1):return find(bl,n,nth)
def bcline(n,nth=1):return find(bcl,n,nth)
def compline(n,nth=1):return find(comp,n,nth)
def sdline(n,nth=1):return find(sdt,n,nth)
def sdcline(n,nth=1):return find(sdc,n,nth)
def rf(lines):
    if isinstance(lines,(int,type(None))): lines=[lines]
    return ['rust/crates/client/ui-workspace/src/units/u165c/view.rs:'+str(x) for x in lines if x]
def of(file,lines):
    if isinstance(lines,(int,type(None))): lines=[lines]
    return [f'packages/client/ui-workspace/src/client/rows/{file}:'+str(x) for x in lines if x]
checks=[]
def add(id,status,classification,evidence,oracle_refs,rust_refs,reproduction,note):
    checks.append({'id':id,'status':status,'classification':classification,'mechanical_evidence':evidence,'oracle_refs':oracle_refs,'rust_refs':rust_refs,'reproduction':reproduction,'note':note})

# Passes: exact asset equality plus a small number of mechanically matching row primitives.
iconpass=all(v.get('status')=='pass' for v in icons.values())
add('icon-artwork-folder-chevron-actions','pass' if iconpass else 'fail','unchanged-pass' if iconpass else 'residual',{'glyphs':icons},['packages/client/ui-primitives/src/icons/artwork.ts exact glyph entries'],['rust/crates/ui-prelude/src/generated/icons.rs exact glyph entries'],'Compare regular/medium SVG bytes and default artwork sizes for folder, chevron, menu, create, pin, and archive glyphs.','All nine relevant glyph artwork entries are byte-identical in regular and medium weights; usage defects are separate checks.')
folder_ok='row.expanded ? <IconFolderOpenRegular /> : <IconFolderCloseRegular />' in otsx and 'let glyph = if expanded {' in rust and '"folder-open"' in rust and '"folder-close"' in rust
add('folder-open-close-selection','pass' if folder_ok else 'fail','unchanged-pass' if folder_ok else 'residual',{'oracle':'expanded ? IconFolderOpenRegular : IconFolderCloseRegular','rust_glyph_line':rline('let glyph = if expanded')},of('Rows.tsx',oline('row.expanded ? <IconFolderOpenRegular />')),rf(rline('let glyph = if expanded')),'Expand and collapse a workspace row and inspect the folder glyph direction/state.','Expanded rows select folder-open and collapsed rows folder-close.')
rowgeom_ok='height: 32px;' in ocss and 'width: 16px;' in ocss and 'height: 20px;' in ocss and 'const ROW_HEIGHT: f32 = 32.0;' in rust and '.w(px(16.0))' in rust and '.h(px(20.0))' in rust
add('row-height-leading-slot','pass' if rowgeom_ok else 'fail','unchanged-pass' if rowgeom_ok else 'residual',{'oracle':'32px row, 16x20 leading slot','rust':'ROW_HEIGHT 32 plus 16x20 slot'},of('Rows.module.css',[cline('height: 32px;'),cline('width: 16px;'),cline('height: 20px;')]),rf([rline('const ROW_HEIGHT'),rline('.w(px(16.0))'),rline('.h(px(20.0))')]),'Measure the base project/session row height and leading status/folder cell.','Base 32px row and 16x20 leading slot dimensions match mechanically.')
resting='sidebar_time_label(node.updated_at, now, copy)' in rust and 'primary_status' in rust and 'icon("pin-fill").size(14.0)' in rust
add('session-resting-time-pending-pin','pass' if resting else 'fail','unchanged-pass' if resting else 'residual',{'rust':'trailing_label or sidebar_time_label(updated_at), one resting pin-fill','caveat':'trailing slot occupants and hover replacement are separate failures'},of('Rows.tsx',[oline('primaryStatus.trailingLabel ?? timeLabel'),oline('<PinnedIndicator')]),rf([rline('sidebar_time_label(node.updated_at, now, copy)'),rline('icon("pin-fill").size(14.0)')]),'Inspect a nonblank idle row and a pinned row at rest: compact time/pending text and a 14px pin marker should appear.','Time/pending trailing label and one resting pin indicator exist; slot composition and hover replacement remain separately defective.')

# Residual fleet58/fleet45 surfaces, freshly re-evaluated.
active_bad='let color = if group.contains_current || contains_current_descendant {' in rust
active_oracle='containsCurrentDescendant || (group.expanded && group.containsCurrent)' in otsx
add('folder-active-color-rule','fail' if active_bad and active_oracle else 'pass','residual' if active_bad and active_oracle else 'fixed',{'oracle':'descendant || (expanded && direct)','rust':'direct || descendant','rust_line':rline('let color = if group.contains_current')},of('Rows.tsx',oline('containsCurrentDescendant ||')),rf(rline('let color = if group.contains_current')),'Select a session directly owned by a workspace, collapse that workspace, and inspect folder color: oracle gates direct containment on expanded; Rust does not.','Rust ignores expanded state for direct current containment, so a collapsed directly-containing workspace can remain active-blue.')
ellipsis16=rust.count('icon("ellipsis-outline").size(16.0)')
css14='.iconButton > svg' in ocss and 'width: 14px;' in ocss and 'height: 14px;' in ocss
add('workspace-action-glyph-geometry','fail' if ellipsis16>=2 and css14 else 'pass','residual' if ellipsis16>=2 and css14 else 'fixed',{'oracle':'iconButton direct svg 14x14','rust_count_ellipsis_size16':ellipsis16,'rust_lines':[rline('.child(icon("ellipsis-outline").size(16.0))',1),rline('.child(icon("ellipsis-outline").size(16.0))',2)]},of('Rows.module.css',[cline('.iconButton > svg'),cline('width: 14px;'),cline('height: 14px;')]),rf([rline('.child(icon("ellipsis-outline").size(16.0))',1),rline('.child(icon("ellipsis-outline").size(16.0))',2)]),'Make either row action strip visible and measure the ellipsis glyph: oracle direct SVG is 14x14 inside the 24px button; Rust uses 16px.','Ellipsis is rendered at 16px in both session and workspace strips versus oracle direct SVG 14px inside the 24px button.')
chev_bad='if expanded { 90.0 } else { 0.0 }' in rust and '.size(px(16.0))' in rust
chev_oracle='transform: rotate(90deg);' in ocss and 'transition: transform 150ms' in ocss
add('expanded-chevron-size-rotation-motion','fail' if chev_bad and chev_oracle else 'pass','residual' if chev_bad and chev_oracle else 'fixed',{'oracle':'14px artwork, rotate(90deg), 150ms; caption color matches Rust and is not a defect','rust':'16px, radians(90.0), no transition token','gpui':'radians() stores a raw radian value','rust_lines':[rline('.hidden()'),rline('.size(px(16.0))'),rline('if expanded { 90.0 } else { 0.0 }')],'oracle_refs_extra':['packages/client/ui-primitives/src/icons/artwork.ts:42 triangle-right-fill size 14','gpui-display-radians-excerpt.txt']},of('Rows.module.css',[cline('transition: transform 150ms'),cline('transform: rotate(90deg)'),cline('.chevron {',3)]),rf([rline('.size(px(16.0))'),rline('if expanded { 90.0 } else { 0.0 }')]),'Hover/expand a workspace row and inspect chevron geometry/motion: oracle 14px, 90deg, 150ms; Rust 16px and raw 90 radians with no transition.','Rust uses size 16 and raw radians(90.0) with no 150ms transition. The prior fleet58 note incorrectly called the oracle chevron tertiary; exact CSS line 473 is caption, so color is not a defect.')
indent_bad='depth + 1,' in rust and re.search(r'\.mt\(px\(if depth == 0 \{ 4\.0 \} else \{ ROW_GAP \}\)\)',rust,re.S) is not None
indent_oracle="`${depth * 12}px`" in obtsx and '.groupSection + .groupSection' in obcss
add('tree-indentation-first-section-spacing','fail' if indent_bad and indent_oracle else 'pass','residual' if indent_bad and indent_oracle else 'fixed',{'oracle':'depth*12 inherited by the whole section; sibling sections margin-top 4px','rust':'own sessions depth+1; depth0 section always mt4; nested section mt ROW_GAP(2)','rust_lines':[rline('.mt(px(if depth == 0'),rline('depth + 1,',1),rline('depth + 1,',2)]},of('WorkspaceBrowser.tsx',[bline('`${depth * 12}px`'),bline('sessions.map((node)')])+of('WorkspaceBrowser.module.css',bcline('.groupSection + .groupSection')),rf([rline('.mt(px(if depth == 0'),rline('depth + 1,',1),rline('depth + 1,',2)]),'Inspect first/nested workspace top spacing and child-session x positions in Workspace Tree grouping.','Oracle indents whole sections depth*12px and gives only sibling sections 4px. Rust gives even the first depth-0 section 4px, gives nested sections 2px, and indents a workspace\'s own sessions one extra depth level.')
paint_oracle='border-inline: var(--dsh-sidebar-paint-inset) solid transparent;' in ocss and 'background-clip: padding-box;' in ocss
paint_bad='sidebar::ROW_PADDING - view_ring_inset()' in rust and 'PAINT_INSET' not in rust
add('session-row-base-paint-padding-geometry','fail' if paint_oracle and paint_bad else 'pass','residual' if paint_oracle and paint_bad else 'fixed',{'oracle':'3px transparent border + background-clip + padding subtraction','rust':'view_ring_inset=focus ring width 2px, no PAINT_INSET usage','rust_lines':[rline('sidebar::ROW_PADDING - view_ring_inset()',1),rline('pub(crate) fn view_ring_inset')]},of('Rows.module.css',[cline('.projectRow,'),cline('border-inline: var(--dsh-sidebar-paint-inset)'),cline('background-clip: padding-box'),cline('padding-inline-start: calc')]),rf([rline('sidebar::ROW_PADDING - view_ring_inset()',1),rline('pub(crate) fn view_ring_inset')]),'Measure session/project row fill and content x geometry: oracle has 3px transparent inline paint inset with background clipping; Rust has no paint inset and subtracts focus-ring width instead.','Rust has no 3px transparent paint-inset border/background-clip equivalent and subtracts the 2px focus-ring width instead, shifting content and widening painted hover/selection fill versus oracle.')
slots_oracle=all(x in otsx for x in ["'sidebar.session.row.leading'","'sidebar.session.row.trailing'","'sidebar.workspaces.session.row.action'"])
slots_missing=all(x not in rust for x in ['sidebar.session.row.leading','sidebar.session.row.trailing','sidebar.workspaces.session.row.action'])
add('oracle-row-slot-composition','fail' if slots_oracle and slots_missing else 'pass','residual' if slots_oracle and slots_missing else 'fixed',{'oracle':'leading/trailing/action/hover slots','rust':'slot ids absent; hardcoded activity/archive/pin'},of('Rows.tsx',[oline("'sidebar.session.row.leading'",3),oline("'sidebar.session.row.trailing'",3),oline("'sidebar.workspaces.session.row.action'",5),oline("'sidebar.session.row.hover'",3)]),rf([rline('// Leading slot'),rline('// Hover/menu actions in oracle order')]),'Contribute to sidebar.session.row.leading/trailing/hover or sidebar.workspaces.session.row.action in a plugin: oracle projects those occupants; Rust has no seats.','Extensible leading/trailing/action/hover slot seats are absent, so plugin contributions cannot project into rows.')
session_hidden_bad='actions.hidden().group_hover(row_group, |mut style| {\n                        style.visibility = Some(Visibility::Visible);' in rust
add('session-hover-action-strip-display','fail' if session_hidden_bad else 'pass','residual' if session_hidden_bad else 'fixed',{'rust':'display:none base plus visibility-only hover refinement','oracle':'.sessionRow:hover .rowActions display:inline-flex','gpui':'hidden() sets Display::None','rust_line':rline('actions.hidden().group_hover',1)},of('Rows.module.css',[cline('.sessionRow:hover .rowActions'),cline('.sessionRow:hover .rowResting')]),rf(rline('actions.hidden().group_hover',1)),'Hover a nonblank session row: oracle replaces resting content with action strip; Rust hides resting content but actions remain display:none because hover changes only visibility.','GPUI hidden() is display:none while the hover refinement only changes visibility; the session action strip can never be restored on hover. Keyboard focus-within action display is also absent.')
workspace_chevron_hidden='.hidden()\n                        .text_color(p.alias_label_caption)\n                        .group_hover(row_group, |mut style| {\n                            style.visibility = Some(Visibility::Visible);' in rust
workspace_actions_hidden='actions = actions.hidden().group_hover(row_group, |mut style| {\n                    style.visibility = Some(Visibility::Visible);' in rust
workspace_oracle='.projectRow:hover .chevron { display: inline-flex; }' in ocss and '.projectRow:hover .rowActions,' in ocss
workspace_bad=workspace_oracle and workspace_chevron_hidden and workspace_actions_hidden
add('workspace-hover-folder-chevron-action-reveal','fail' if workspace_bad else 'pass','residual' if workspace_bad else 'fixed',{'oracle':'projectRow hover sets chevron and rowActions display:inline-flex','rust':'chevron and workspace actions use hidden()/display:none base with visibility-only group_hover refinement','gpui':'hidden() sets Display::None','rust_lines':[rline('.hidden()',5),rline('actions = actions.hidden().group_hover')]},of('Rows.module.css',[cline('.projectRow:hover .chevron'),cline('.projectRow:hover .rowActions,')]),rf([rline('.hidden()',5),rline('actions = actions.hidden().group_hover')]),'Hover a workspace row: oracle hides folder and displays chevron/actions; Rust folder can hide but chevron/actions remain display:none because hover changes only visibility.','The workspace chevron and action strip are mounted with display:none and hover only sets visibility, so neither can appear; the folder-hide half does fire, leaving a blank leading cell on hover.')
search_oracle='.searchResultRow' in ocss and 'border-radius: var(--dsw-radius-lg);' in ocss and '.searchResultMeta' in ocss
search_bad='.rounded(px(radius::SM))' in rust and '.px(px(sidebar::ROW_PADDING))' in rust and 'dsh_ui_prelude::components::truncated(result.workspace.clone())' in rust
add('search-result-row-geometry','fail' if search_oracle and search_bad else 'pass','residual' if search_oracle and search_bad else 'fixed',{'oracle':'column row, radius-lg, metadata line, hover-only archived restore','rust':'outer center row, radius-sm, workspace beside title, always-mounted restore','rust_lines':[rline('.min_h(px(48.0))'),rline('.rounded(px(radius::SM))',3),rline('truncated(result.workspace.clone())')]},of('Rows.module.css',[cline('.searchResultRow {'),cline('border-radius: var(--dsw-radius-lg);'),cline('.searchResultMeta')])+of('Rows.tsx',[oline('<span className={css.searchResultMeta>') if oline('<span className={css.searchResultMeta>') else oline('searchResultMeta')]),rf([rline('.min_h(px(48.0))'),rline('.rounded(px(radius::SM))',3),rline('truncated(result.workspace.clone())')]),'Search for a session with workspace+snippet metadata and inspect row layout: oracle two-line radius-lg metadata row; Rust one-line-centered radius-sm layout.','Search rows use center row/radius-sm/workspace beside title rather than oracle column/two-line radius-lg geometry and metadata styling; archived restore visibility also ignores the oracle hover strip behavior.')
drag_oracle=all(x in ocss for x in ['55deg','125deg','height: 12px;'])
drag_bad='.h(px(2.0))' in rust and '125deg' not in rust and '55deg' not in rust
add('drag-insert-marker-chevrons','fail' if drag_oracle and drag_bad else 'pass','residual' if drag_oracle and drag_bad else 'fixed',{'oracle':'55deg+125deg chevron strokes plus rule','rust':'2px bar only; source comment says GPUI has no multi-gradient paint'},of('Rows.module.css',[cline('55deg'),cline('125deg')]),rf([rline('.h(px(2.0))',1),rline('GPUI has no multi-gradient paint')]),'Drag a compatible session/workspace over a drop half: oracle draws 55deg/125deg chevrons plus rule; Rust draws only the 2px bar.','Rust paints only the 2px rule; oracle requires the two diagonal chevron strokes joined to the rule.')

# Integrator status projection: row derivation can only show what the shell publishes.
main_excerpt=(ART/'rust-main-workspace-excerpt.rs').read_text()
status_oracle=all(x in (ART/'oracle/tree.ts').read_text() for x in ['status?.completionUnread === true','status?.completionFailed === true','status?.pendingInteraction?.kind','runningChildCount(list, s.id, statuses)'])
status_rust_incomplete='..ui_workspace_model::SessionStatus::default()' in main_excerpt and 'completion_unread' not in main_excerpt and 'pending_interaction' not in main_excerpt
add('session-status-projection-incomplete','fail' if status_oracle and status_rust_incomplete else 'pass','residual' if status_oracle and status_rust_incomplete else 'fixed',{'oracle':'useSessionStatus feeds pendingInteraction, completionUnread/Failed, and running child counts into row derivation','rust':'sync_workspace_sessions publishes only running plus SessionStatus::default() for every other field'},['packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:326','packages/client/ui-workspace/src/client/tree.ts:401-417'],['rust/apps/dsh-gpui/src/main.rs:11122-11134','rust/crates/client/ui-core/src/workspace/tree.rs:393-397'],'Create or seed a session with pending approval/question or unread completion/failure and inspect the leading dot, trailing compact label, and hover status lines.','The GPUI integrator drops unified pending-interaction and completion unread/failure fields, so even the correctly implemented row derivation cannot render oracle pending/completion icons or compact resting labels. Running-subagent counting can still fall back to per-Session running flags and is not counted as missing here.')

# Additional exact-source visual defects catalogued in fleet60 rather than assumed from fleet58.
marquee_oracle='useHoverMarquee' in otsx and 'text-overflow: ellipsis;' in ocss and '.sessionRow:hover .title' in ocss
marquee_rust_missing='useHoverMarquee' not in rust and '.text_ellipsis' not in components and '.overflow_hidden()' in components
add('session-title-overflow-marquee','fail' if marquee_oracle and marquee_rust_missing else 'pass','residual' if marquee_oracle and marquee_rust_missing else 'fixed',{'oracle':'resting ellipsis plus hover/menu MarqueeText with pointer handlers','rust':'plain overflow-hidden/nowrap truncated(); component comment says text_ellipsis is not used'},of('Rows.tsx',[oline('useHoverMarquee',2),oline('onPointerEnter={marquee.onPointerEnter}'),oline('<MarqueeText')])+of('Rows.module.css',[cline('text-overflow: ellipsis;',3),cline('.sessionRow:hover .title')]),['rust/crates/client/ui-workspace/src/units/u165c/view.rs:'+str(rline('dsh_ui_prelude::components::truncated(title.clone())')),'rust/crates/ui-prelude/src/components.rs:'+str(compline('pub fn truncated')),'rust/crates/ui-prelude/src/components.rs:'+str(compline('.overflow_hidden()'))],'Use a long session title: oracle ellipsizes at rest and marquees it on hover/menu-open; Rust clips without ellipsis and has no marquee.','Session-title overflow behavior is not oracle-equivalent: no resting ellipsis and no hover/menu marquee.')
spinner_oracle="state === 'ongoing'" in sdtsx and 'dsh-state-dot-dash' in sdcss and 'width={edge}' in sdtsx
spinner_bad='icon_asset_path("loading-outline"' in rust and '.size(px(10.0))' in rust and 'progress * TAU' in rust
add('running-activity-spinner-icon-motion','fail' if spinner_oracle and spinner_bad else 'pass','residual' if spinner_oracle and spinner_bad else 'fixed',{'oracle':'14px StateDot ongoing SVG: track plus breathing dash arc rotating in 1.5s, synchronized to document time','rust':'10px loading-outline product glyph rotating linearly in 1.5s','rust_lines':[rline('icon_asset_path("loading-outline"'),rline('progress * TAU')]},['packages/client/ui-primitives/src/StateDot.tsx:'+str(sdline("state === 'ongoing'")),'packages/client/ui-primitives/src/StateDot.module.css:'+str(sdcline('.spinnerTrack')),'packages/client/ui-primitives/src/StateDot.module.css:'+str(sdcline('@keyframes dsh-state-dot-dash'))],rf([rline('icon_asset_path("loading-outline"'),rline('.size(px(10.0))'),rline('progress * TAU')]),'Start work in a session and inspect the leading activity marker: oracle shows a 14px track+breathing-arc spinner; Rust shows a smaller rotating loading-outline glyph.','Running activity marker artwork, size, and motion are not oracle-equivalent.')

summary={'generated_at':datetime.datetime.now(datetime.UTC).isoformat(),'candidate_commit':CANDIDATE,'oracle_commit':ORACLE,'pass':sum(c['status']=='pass' for c in checks),'fail':sum(c['status']=='fail' for c in checks),'checks':checks}
(ART/'static-auto-checks.json').write_text(json.dumps(summary,indent=2)+'\n')
matrix=[{'check':c['id'],'status':c['status'],'classification':c['classification'],'note':c['note']} for c in checks]
(ART/'pass-fail-matrix.json').write_text(json.dumps({'candidate_commit':CANDIDATE,'oracle_commit':ORACLE,'pass':summary['pass'],'fail':summary['fail'],'matrix':matrix},indent=2)+'\n')
defects=[]
for c in checks:
    if c['status']=='fail':
        d={k:c[k] for k in ['id','classification','oracle_refs','rust_refs','reproduction','note','mechanical_evidence']}
        d['candidate_commit']=CANDIDATE
        d['revalidated_at']=summary['generated_at']
        defects.append(d)
(ART/'defects.json').write_text(json.dumps({'count':len(defects),'candidate_commit':CANDIDATE,'oracle_commit':ORACLE,'defects':defects},indent=2)+'\n')
print(json.dumps({'pass':summary['pass'],'fail':summary['fail'],'ids':{c['id']:c['status'] for c in checks}},indent=2))
