#!/usr/bin/env python3
"""Focused exact locale parity checks for settings entries that affect chat UI."""
import json,re
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-2b747a9e/lane-results/settings-transcript-conversion-residual')
ROOT=Path('/Users/devin/dsh10-lane-settings-transcript-conversion-residual')
ORACLE=Path('/Users/devin/repos/deepseek-harness/packages/client')
raw=json.load(open(ART/'raw-oracle-locale-objects.json'))
langs=['en','zh','ja','es','fr','de','ru','pt']

def rust_unescape(s):
    def repl(m):
        x=m.group(1)
        if x.startswith('u{') and x.endswith('}'): return chr(int(x[2:-1],16))
        return {'n':'\n','r':'\r','t':'\t','0':'\0','\\':'\\','"':'"',"'":"'"}.get(x,x)
    return re.sub(r'\\(u\{[0-9a-fA-F]+\}|.)',repl,s)

def parse_array_const(text,name):
    m=re.search(r'(?:pub(?:\(super\))?\s+)?(?:const|static)\s+'+re.escape(name)+r'\s*:\s*&?\s*\[',text)
    if not m: return {}
    body=text[m.end():]
    end=body.find('\n];')
    if end>=0: body=body[:end]
    out={}
    for mm in re.finditer(r'\(\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)',body,re.S):
        out[rust_unescape(mm.group(1))]=rust_unescape(mm.group(2))
    return out

def parse_tuple_tables(path):
    text=Path(path).read_text()
    # Per-language arrays named EN/ZH/....
    out={}
    for name,lang in [('EN','en'),('ZH','zh'),('JA','ja'),('ES','es'),('FR','fr'),('DE','de'),('RU','ru'),('PT','pt')]:
        entries=parse_array_const(text,name)
        if entries: out[lang]=entries
    if out: return out
    # Generated `(language, key, message)` rows.
    out={lang:{} for lang in langs}
    for mm in re.finditer(r'\(\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)',text,re.S):
        lang=rust_unescape(mm.group(1))
        if lang in out: out[lang][rust_unescape(mm.group(2))]=rust_unescape(mm.group(3))
    return {k:v for k,v in out.items() if v}

def scan_balanced(text,start,open_ch='{',close_ch='}'):
    i=start; depth=1; in_str=False; esc=False
    while i<len(text) and depth:
        c=text[i]
        if in_str:
            if esc: esc=False
            elif c=='\\': esc=True
            elif c=='"': in_str=False
        else:
            if c=='"': in_str=True
            elif c==open_ch: depth+=1
            elif c==close_ch: depth-=1
        i+=1
    return text[start:i-1]

def parse_locale_match_blocks(path):
    text=Path(path).read_text(); out={}
    for lm in re.finditer(r'Locale::(En|Zh|Ja|Es|Fr|De|Ru|Pt)\s*=>\s*match\s+key\s*\{',text):
        lang=lm.group(1).lower(); body=scan_balanced(text,lm.end())
        entries={}
        for mm in re.finditer(r'"((?:\\.|[^"\\])*)"\s*=>\s*(?:\{\s*)?"((?:\\.|[^"\\])*)"(?:\s*\})?\s*,?',body,re.S):
            entries[rust_unescape(mm.group(1))]=rust_unescape(mm.group(2))
        out[lang]=entries
    return out

def parse_permission_function(path,fn):
    text=Path(path).read_text()
    fm=re.search(r'pub\s+fn\s+'+re.escape(fn)+r'\s*\([^)]*\)[^{]*\{',text)
    if not fm: return {}
    body=scan_balanced(text,fm.end())
    mm=re.search(r'match\s+key\s*\{',body)
    if not mm: return {}
    rows=scan_balanced(body,mm.end())
    out={lang:{} for lang in langs}
    for rm in re.finditer(r'"((?:\\.|[^"\\])*)"\s*=>\s*\[(.*?)\]',rows,re.S):
        key=rust_unescape(rm.group(1))
        vals=[rust_unescape(x) for x in re.findall(r'"((?:\\.|[^"\\])*)"',rm.group(2))]
        if len(vals)==8:
            for lang,val in zip(langs,vals): out[lang][key]=val
    return out

def compare(label,oracle,rust):
    missing_languages=[]; missing={}; extra={}; mismatches=[]
    for lang in langs:
        if lang not in oracle: continue
        if lang not in rust: missing_languages.append(lang); continue
        o,r=oracle[lang],rust[lang]
        if sorted(set(o)-set(r)): missing[lang]=sorted(set(o)-set(r))
        if sorted(set(r)-set(o)): extra[lang]=sorted(set(r)-set(o))
        for key in sorted(set(o)&set(r)):
            if o[key]!=r[key]: mismatches.append({'language':lang,'key':key,'oracle':o[key],'rust':r[key]})
    return {'label':label,'oracle_counts':{k:len(v) for k,v in oracle.items()},'rust_counts':{k:len(v) for k,v in rust.items()},'missing_languages':missing_languages,'missing_keys':missing,'extra_keys':extra,'value_mismatch_count':len(mismatches),'value_mismatches':mismatches[:100],'pass':not missing_languages and not missing and not extra and not mismatches}

def vars_for(package_file):
    return raw[str(ORACLE/package_file)]

def simple(package_file,rust):
    vars=vars_for(package_file)
    return {lang:vars[lang] for lang in langs if lang in vars},parse_tuple_tables(ROOT/rust)

results=[]
for label,pf,rust in [
 ('chat','ui-chat/src/client/locale.ts','rust/crates/client/ui-core/src/chat/locale_data.rs'),
 ('conversation','ui-conversation/src/client/locales.ts','rust/crates/client/ui-conversation/src/units/u117a/locales.rs'),
 ('settings-general','ui-settings-general/src/client/locales.ts','rust/crates/client/ui-settings-general/src/units/u158a/locales.rs'),
]:
    o,r=simple(pf,rust)
    if label=='settings-general': r=parse_locale_match_blocks(ROOT/rust)
    results.append(compare(label,o,r))
# Account dictionaries include the onboarding spread in every locale.
avars=vars_for('ui-settings-account/src/client/locales.ts')
account={}
for lang in langs:
    base=avars.get(lang,{})
    if base: account[lang]=dict(base)
results.append(compare('settings-account',account,parse_tuple_tables(ROOT/'rust/crates/client/ui-settings-account/src/units/u152c/locales.rs')))
# Permission settings and access are deliberately separate namespaces/functions.
pvars=vars_for('ui-permission-presets/src/client/locales.ts')
psettings={lang:pvars[lang] for lang in langs if lang in pvars}
paccess={lang:pvars.get('access'+lang.capitalize(),{}) for lang in langs}
paccess={k:v for k,v in paccess.items() if v}
results.append(compare('permission-settings',psettings,parse_permission_function(ROOT/'rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs','settings')))
results.append(compare('permission-access',paccess,parse_permission_function(ROOT/'rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs','access')))
summary={'schema':'dsh.wave10.focused-locale-parity.v2','baseline':'e4bc48122cb24464695cfa5e338dfab7e208a617','results':results,'pass_count':sum(r['pass'] for r in results),'total':len(results)}
(ART/'focused-locale-parity-report.json').write_text(json.dumps(summary,ensure_ascii=False,indent=2))
print(json.dumps({'pass_count':summary['pass_count'],'total':summary['total'],'failures':[{'label':r['label'],'missing':r['missing_keys'],'extra':r['extra_keys'],'mismatches':r['value_mismatch_count'],'rust_counts':r['rust_counts']} for r in results if not r['pass']]},ensure_ascii=False,indent=2))
