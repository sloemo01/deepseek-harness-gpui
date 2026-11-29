#!/usr/bin/env python3
import subprocess,re,json,pathlib,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/right-sidebar-start-cards-residual')
R='/Users/devin/repos/deepseek-harness-gpui'; O='/Users/devin/repos/deepseek-harness'; C='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
def git(repo,spec): return subprocess.check_output(['git','-C',repo,'show',spec],text=True)
main=git(R,C+':rust/apps/dsh-gpui/src/main.rs').splitlines()
css=(pathlib.Path(O)/'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css').read_text()
# Mechanical oracle order extraction from definition files.
defs=[]
for path,kind,pat in [
 ('packages/client/ui-sidebar-files/src/client/definition.tsx','files',r"id: 'workspace'.*?order: (\d+).*?title: \(\) => t\('guide\.title'\)"),
 ('packages/client/ui-sidebar-terminal/src/client/index.ts','terminal',r"id: 'new', order: (\d+), title: \(\) => t\('new'\)"),
 ('packages/client/ui-sidebar-browser/src/client/definition.tsx','browser',r"id: 'new', commandId: 'browser\.new'.*?order: (\d+).*?title: \(\) => t\('guide\.title'\)"),
]:
 txt=(pathlib.Path(O)/path).read_text()
 m=re.search(pat,txt,re.S)
 defs.append({'kind':kind,'order':int(m.group(1)) if m else None,'source':path,'match':bool(m)})
oracle_order=[d['kind'] for d in sorted(defs,key=lambda x:x['order'] if x['order'] is not None else 999)]+['more_tools']
# Candidate order from ids in exact source.
ids=[]
for i,l in enumerate(main,1):
 for key,pat in [('files','guide-entry-files-workspace'),('terminal','terminal-guide-entry'),('browser','guide-entry-browser'),('more_tools','guide-entry-more-tools')]:
  if pat in l: ids.append((i,key))
cand_order=[k for i,k in sorted(ids)]
# Slice helper around first card through more card.
def line_no(needle):
 for i,l in enumerate(main,1):
  if needle in l: return i
 raise KeyError(needle)
def slice_between(a,b):
 ia=line_no(a); ib=line_no(b)
 return '\n'.join(main[ia-1:ib])
files=slice_between('.id("guide-entry-files-workspace")','.child(render_shortcut_keys(&files_shortcut_keys, false, cx))')
# simpler: terminal until more start
ia=line_no('.id("terminal-guide-entry")'); ib=line_no('.id("guide-entry-more-tools")')
term='\n'.join(main[ia-1:ib-1])
ia=line_no('.id("guide-entry-more-tools")'); ib=line_no('guide = guide.child(more_card);')
more='\n'.join(main[ia-1:ib-1])
def has_all(text,toks): return {t:(t in text) for t in toks}
geom_tokens=['w(px(380.0))','max_w_full()','min_h(px(56.0))','px(px(20.0))','py(px(14.0))','gap(px(14.0))','rounded(px(radius::XL))','border(px(0.5))','w(px(26.0))','h(px(26.0))']
card_geometry={
 'files':has_all(files,geom_tokens),
 'terminal':has_all(term,geom_tokens),
 'more_tools':has_all(more,[x for x in geom_tokens if x not in ['w(px(26.0))','h(px(26.0))']]),
}
# More has icon box too but slice before child content; include manually from larger range
ia=line_no('.id("guide-entry-more-tools")'); ib=line_no('            if self.right_more_menu_open {')
morefull='\n'.join(main[ia-1:ib-1]); card_geometry['more_tools']=has_all(morefull,geom_tokens)
# oracle css extraction exact snippets
css_props={
 'guide_gap_14':'gap: 14px;' in css,
 'guide_safe_center':'justify-content: safe center;' in css,
 'guide_padding':'padding: 14px 24px;' in css,
 'guide_overflow':'overflow-y: auto;' in css,
 'hero_56':'<CompassGlyph size={56}' in (pathlib.Path(O)/'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx').read_text(),
 'hero_margin_16':'margin-bottom: 16px;' in css,
 'entry_width_380':'width: 380px;' in css,
 'entry_max_width':'max-width: 100%;' in css,
 'entry_min_height_56':'min-height: 56px;' in css,
 'entry_padding':'padding: 14px 20px;' in css,
 'entry_border':'border: 0.5px solid' in css,
 'entry_icon_26':'width: 26px;' in css and 'height: 26px;' in css,
}
# container exact proof
ia=line_no('let mut guide = div()'); ib=line_no('let trigger = div()',)
container='\n'.join(main[ia-1:ib-1])
cand_container={
 'gap_14':'gap(px(14.0))' in container,
 'plain_center':'.justify_center()' in container,
 'safe_center_present':'safe' in container,
 'padding':'px(px(24.0))' in container and 'py(px(14.0))' in container,
 'scroll':'overflow_y_scroll()' in container,
 'hero_56':'w(px(56.0))' in container and 'h(px(56.0))' in container,
 'hero_margin_16':'mb(px(16.0))' in container,
}
result={
 'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),
 'candidate_commit':C,
 'oracle_order_mechanical':oracle_order,
 'candidate_order_mechanical':cand_order,
 'order_exact_match':oracle_order==cand_order,
 'oracle_guide_entry_orders':defs,
 'oracle_css_props':css_props,
 'candidate_container_props':cand_container,
 'candidate_card_geometry_tokens':card_geometry,
 'geometry_cards_exact':all(all(v.values()) for v in card_geometry.values()),
 'centering_exact': css_props['guide_safe_center']==cand_container.get('safe_center_present',False),
}
(ART/'mechanical-comparison.json').write_text(json.dumps(result,indent=2))
print(json.dumps(result,indent=2))
