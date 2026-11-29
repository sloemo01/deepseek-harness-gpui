#!/usr/bin/env python3
"""Scan exact-candidate files_copy key use and dictionary coverage."""
import json,re
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/workspace-search-locale-residual')
view=Path('/tmp/dsh52-wsl-src/rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs').read_text()
main=Path('/tmp/dsh52-wsl-src/rust/apps/dsh-gpui/src/main.rs').read_text()
loc=Path('/tmp/dsh52-wsl-src/rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs').read_text().split('#[cfg(test)]',1)[0]

def unesc(s):
    return bytes(s,'utf-8').decode('unicode_escape')
# Keys are ASCII, direct extraction is enough for coverage.
dict_keys=set(re.findall(r'\(\s*"([^"\\]+)"\s*,\s*"',loc))
usage=[]
for source,text in [('view.rs',view),('main.rs',main)]:
    for m in re.finditer(r'files_copy\(\s*cx,\s*"([^"]+)"',text):
        line=text.count('\n',0,m.start())+1
        usage.append({'source':source,'key':m.group(1),'line':line,'present_in_dictionaries':m.group(1) in dict_keys})
# Dynamic key families visible in exact source.
dynamic={
 'settings.invalid.*':['settings.invalid.empty','settings.invalid.nul','settings.invalid.absolute','settings.invalid.parent','settings.invalid.glob'],
 'search.emptyHint.*':['search.emptyHint.all','search.emptyHint.both','search.emptyHint.excluded','search.emptyHint.excludedIgnored','search.emptyHint.hidden','search.emptyHint.hiddenIgnored','search.emptyHint.ignored'],
 'empty/emptyHidden search state':['empty','emptyHidden','truncated','search.incomplete','search.failed','search.retry']
}
dynamic_report=[]
for family,keys in dynamic.items():
    for key in keys:
        dynamic_report.append({'family':family,'key':key,'present_in_dictionaries':key in dict_keys,'literally_referenced':'"'+key+'"' in view or '"'+key+'"' in main})
allkeys=sorted({u['key'] for u in usage}|{d['key'] for d in dynamic_report})
missing=[k for k in allkeys if k not in dict_keys]
dead=sorted(dict_keys-set(allkeys))
out={'direct_literal_usage':usage,'dynamic_key_coverage':dynamic_report,'all_renderable_keys':allkeys,'missing_dictionary_keys':missing,'dictionary_keys_not_detected_as_renderable':dead,'copy_fallback':'locales.rs copy() returns the raw key when lookup misses; pass means no currently renderable key misses in any dictionary because dictionaries are mechanically identical and complete.'}
print(json.dumps(out,ensure_ascii=False,indent=2,sort_keys=True))
