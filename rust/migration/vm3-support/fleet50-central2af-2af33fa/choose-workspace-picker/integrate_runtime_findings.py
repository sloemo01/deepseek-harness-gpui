#!/usr/bin/env python3
"""Integrate successful runtime visual findings into the lane matrix."""
import datetime,json,pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/choose-workspace-picker')
CAND='2af33fae601a4cfcadca2582fa313f4737286564'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
interpretation={
 'generated_at':utc(),
 'candidate_commit':CAND,
 'runtime_results':'runtime-results.json',
 'seeded_workspaces':['alpha','beta','one/Shared (title Shared)','two/Shared (title Shared)'],
 'visual_findings':{
  'sidebar_initially_lists_four_seeded_workspaces':True,
  'workspace_chip_click_opens_picker':True,
  'open_picker_rows':['alpha (selected)','Add workspace...'],
  'open_picker_missing_seeded_rows':['beta','Shared','Shared'],
  'search_field_visible_in_open_picker':False,
  'chip_hover_fill_visual_change':False,
  'open_picker_overlaps_or_follows_composer rather than anchor-bottom-plus-4':True,
  'picker_closed_in_05_then_reopened_in_06_still_omits_rows':True,
 },
 'capture_measurements_px_approximate':{
  'note':'Measurements are in captured screenshot pixels within 03z-picker-open.png; they are visual evidence, not a replacement for exact CSS/source geometry.',
  'popover_outer_approx':{'x':120,'y':218,'width':187,'height':88},
  'selected_alpha_row_approx':{'x':124,'y':234,'width':178,'height':34},
  'add_workspace_row_approx':{'x':124,'y':270,'width':178,'height':34},
  'visible_workspace_row_count':1,
 },
 'keyboard_probe_reliability':'limited: the full-screen captures show System Settings in the macOS menu bar even after the AppleScript frontmost call, so Enter/Escape key delivery to dsh-gpui is not treated as proof. Keyboard conclusions in the matrix are exact-source oracle comparisons.',
 'outside_click_probe_reliability':'limited by state sequencing: the prior chip click may toggle the picker, so 05-after-outside-click.png is not treated as independent proof of outside-click behavior.',
 'robust_visual_evidence':['01-initial-hero.png','01z-initial-center.png','02-chip-hover.png','03-picker-open-click.png','03z-picker-open.png'],
}
(ART/'runtime-interpretation.json').write_text(json.dumps(interpretation,indent=2)+'\n')
matrix=json.loads((ART/'static-matrix.json').read_text())
rows=matrix['pass_fail_matrix']
new_row={
  'id':'runtime-picker-omits-seeded-workspaces',
  'status':'fail',
  'classification':'new',
  'severity':'critical',
  'oracle':'WorkspacePicker.tsx:82-85 reads every workspaceSnapshot.items entry and :120-135 turns those entries into picker rows; with the four seeded workspaces the oracle would list alpha, beta, and both Shared rows plus the pinned Add workspace action and would show search because workspaces.length > 1',
  'rust':'Runtime visual capture 03-picker-open-click.png/03z-picker-open.png shows only the selected alpha row and Add workspace, even though runtime-results.json records successful workspace/create RPCs for alpha, beta, one/Shared, and two/Shared and 01-initial-hero.png shows all four in the sidebar. The picker is closed in 05-after-outside-click.png and then visibly reconstructed in 06-after-composer-click.png, still with only alpha, so this is not merely the first open entity missing a live update. main.rs:10913-10925 intends to project every runtime.workspaces snapshot item, so the runtime integration state visible to the picker diverges from the sidebar/oracle contract',
  'reproduction':'Seed four workspaces through workspace/create, launch dsh-gpui, wait until the sidebar lists all four, then click the hero workspace chip. At candidate 2af33fa the picker displays only alpha and Add workspace; beta and both Shared rows are absent, search is hidden, and those workspaces cannot be picked from this control. Close and reopen/reconstruct the picker; the rows are still absent.',
  'runtime_evidence':'runtime-interpretation.json; runtime-results.json seed_rpc; 01-initial-hero.png; 03-picker-open-click.png; 03z-picker-open.png; 05-after-outside-click.png; 06-after-composer-click.png'
 }
if not any(r['id']=='runtime-picker-omits-seeded-workspaces' for r in rows):
 rows.append(new_row)
else:
 for i,r in enumerate(rows):
  if r['id']=='runtime-picker-omits-seeded-workspaces': rows[i]=new_row
# Strengthen two existing rows with runtime visual confirmation without changing their taxonomy.
for r in rows:
 if r['id']=='workspace-chip-hover-fill-missing':
  r['runtime_confirmation']='02-chip-hover.png after a measured move to x=598,y=548 shows no fill change relative to 01z-initial-center.png.'
 if r['id']=='popover-placement-width-not-anchored-or-clamped':
  r['runtime_confirmation']='03z-picker-open.png shows the popover below/overlapping the composer flow rather than anchored at chip bottom +4px; approximate captured width is 187px for one short row, determined by content rather than oracle anchor/viewport constraints.'
counts={'pass':sum(1 for r in rows if r['status']=='pass'),'fail':sum(1 for r in rows if r['status']=='fail'),'total':len(rows)}
matrix['pass_fail_matrix']=rows; matrix['counts']=counts
matrix['runtime_integration']={'integrated_at':utc(),'runtime_interpretation':'runtime-interpretation.json','new_runtime_defect':'runtime-picker-omits-seeded-workspaces'}
(ART/'static-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
print(json.dumps({'counts':counts,'added':'runtime-picker-omits-seeded-workspaces'},indent=2))
