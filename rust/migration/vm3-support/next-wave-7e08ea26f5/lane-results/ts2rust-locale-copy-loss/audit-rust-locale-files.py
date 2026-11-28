import json,re
from pathlib import Path
oracle=json.load(open('/tmp/oracle-locale-payload.json'))
orows=[tuple(x) for x in oracle['rows']]
# ns -> lang -> key -> msg
cat={}
for ns,lang,key,msg in orows: cat.setdefault(ns,{}).setdefault(lang,{})[key]=msg
key_index={}
for ns,lang,key,msg in orows: key_index.setdefault((lang,key),set()).add(ns)

def rsstr(s):
    try:return json.loads(s)
    except Exception:return None

def scan_file(p):
    text=p.read_text(errors='ignore')
    entries=[]
    # match-arm form: (Locale::En, "key") => "message" possibly braced
    pat=re.compile(r'\(Locale::(Zh|En|Ja|Es|Fr|De|Ru|Pt),\s*("(?:\\.|[^"\\])*")\s*\)\s*=>\s*(?:\{\s*)?("(?:\\.|[^"\\])*")',re.S)
    for m in pat.finditer(text):
        lang,key,msg=m.group(1).lower(),rsstr(m.group(2)),rsstr(m.group(3))
        if key is not None and msg is not None: entries.append((lang,key,msg,'match'))
    # triple rows: ("en", "key", "message")
    pat=re.compile(r'\(\s*("(?:\\.|[^"\\])*")\s*,\s*("(?:\\.|[^"\\])*")\s*,\s*("(?:\\.|[^"\\])*")\s*,?\s*\)',re.S)
    for m in pat.finditer(text):
        lang,key,msg=rsstr(m.group(1)),rsstr(m.group(2)),rsstr(m.group(3))
        if lang in {'zh','en','ja','es','fr','de','ru','pt'} and key is not None and msg is not None: entries.append((lang,key,msg,'triple'))
    # table constants: isolate const NAME blocks then pair tuples
    for cm in re.finditer(r'(?:pub\s+)?const\s+(ZH|EN|JA|ES|FR|DE|RU|PT)\s*:\s*&\[\(&str,\s*&str\)\]\s*=\s*&\[(.*?)\n\];',text,re.S):
        lang=cm.group(1).lower(); body=cm.group(2)
        pat=re.compile(r'\(\s*("(?:\\.|[^"\\])*")\s*,\s*("(?:\\.|[^"\\])*")\s*,?\s*\)')
        for m in pat.finditer(body):
            key,msg=rsstr(m.group(1)),rsstr(m.group(2))
            if key is not None and msg is not None: entries.append((lang,key,msg,'table'))
    # dedupe
    return list(dict.fromkeys(entries))

root=Path('/Users/devin/dsh-main-7e08/rust/crates/client')
reports=[]
for p in sorted(root.glob('**/locales.rs')):
    entries=scan_file(p)
    if not entries: continue
    langs=sorted(set(e[0] for e in entries))
    keys_by_lang={l:set(e[1] for e in entries if e[0]==l) for l in langs}
    # infer namespace by maximum mean overlap across represented languages
    scores=[]
    for ns,langsmap in cat.items():
        overlap=0; total=0
        for lang,keys in keys_by_lang.items():
            okeys=set(langsmap.get(lang,{}))
            overlap += len(keys & okeys); total += len(keys)
        scores.append((overlap/total if total else 0,overlap,total,ns))
    score,overlap,total,ns=max(scores)
    langmap=cat.get(ns,{})
    missing=[];extra=[];changed=[];exact=0
    for lang,key,msg,form in entries:
        om=langmap.get(lang,{}).get(key)
        if om is None:
            if key in {k for lmp in langmap.values() for k in lmp}: missing.append((lang,key,'locale missing though key exists in other locale'))
            else: extra.append((lang,key,msg))
        elif om==msg: exact+=1
        else: changed.append((lang,key,om,msg))
    # missing oracle rows for represented languages in inferred ns
    absent=[]
    for lang in langs:
      rustkeys=keys_by_lang.get(lang,set())
      for key in langmap.get(lang,{}):
        if key not in rustkeys: absent.append((lang,key,langmap[lang][key]))
    reports.append({'file':str(p),'entries':len(entries),'forms':sorted(set(e[3] for e in entries)),'inferred_namespace':ns,'inference_overlap':overlap,'inference_total':total,'inference_ratio':round(score,4),'exact':exact,'changed':len(changed),'extra_or_crosslocale':len(extra),'absent_oracle_rows_for_represented_langs':len(absent),'changed_examples':changed[:3],'extra_examples':extra[:3],'absent_examples':absent[:3]})
print(json.dumps(reports,ensure_ascii=False,indent=2))
