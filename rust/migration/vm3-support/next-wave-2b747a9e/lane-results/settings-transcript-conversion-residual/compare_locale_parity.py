#!/usr/bin/env python3
"""Static exact oracle/Rust locale dictionary comparison for the wave-10 lane."""
import json,re,sys
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-2b747a9e/lane-results/settings-transcript-conversion-residual')
oracle=json.load(open(ART/'oracle-locales.json'))

def rust_unescape(s):
    # Rust string literal body without delimiters. Source dictionaries are UTF-8;
    # cover the escapes used by generated locale tables.
    def repl(m):
        x=m.group(1)
        if x.startswith('u{') and x.endswith('}'):
            return chr(int(x[2:-1],16))
        return {'n':'\n','r':'\r','t':'\t','0':'\0','\\':'\\','"':'"',"'":"'"}.get(x,x)
    return re.sub(r'\\(u\{[0-9a-fA-F]+\}|.)',repl,s)

def parse_array_const(text,name):
    m=re.search(r'(?:pub(?:\(super\))?\s+)?(?:const|static)\s+'+re.escape(name)+r'\s*:\s*&?\s*\[',text)
    if not m: return {}
    start=m.end()
    # arrays in these files are flat tuples; regex entries is sufficient and preserves duplicates evidence
    body=text[start:]
    end=body.find('\n];')
    if end>=0: body=body[:end]
    out={}
    dup=[]
    for mm in re.finditer(r'\(\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)',body,re.S):
        k=rust_unescape(mm.group(1)); v=rust_unescape(mm.group(2))
        if k in out: dup.append(k)
        out[k]=v
    if dup: out['__duplicates__']=dup
    return out

def parse_match_blocks(text):
    out={}
    for lm in re.finditer(r'Locale::(En|Zh|Ja|Es|Fr|De|Ru|Pt)\s*=>\s*match\s+key\s*\{',text):
        lang=lm.group(1).lower()
        start=lm.end(); i=start; depth=1
        # scan to matching close brace approximately; strings have no braces except placeholders, which are inside quotes
        in_str=False; esc=False
        while i<len(text) and depth:
            c=text[i]
            if in_str:
                if esc: esc=False
                elif c=='\\': esc=True
                elif c=='"': in_str=False
            else:
                if c=='"': in_str=True
                elif c=='{': depth+=1
                elif c=='}': depth-=1
            i+=1
        body=text[start:i-1]
        entries={}
        for mm in re.finditer(r'"((?:\\.|[^"\\])*)"\s*=>\s*(?:\{\s*)?"((?:\\.|[^"\\])*)"(?:\s*\})?\s*,?',body,re.S):
            entries[rust_unescape(mm.group(1))]=rust_unescape(mm.group(2))
        out[lang]=entries
    return out

def parse_rust(path):
    text=Path(path).read_text()
    # generated tuple-table files
    tables={}
    for name,lang in [('EN','en'),('ZH','zh'),('JA','ja'),('ES','es'),('FR','fr'),('DE','de'),('RU','ru'),('PT','pt')]:
        entries=parse_array_const(text,name)
        if entries: tables[lang]=entries
    if tables: return tables
    # Locale::ALL-order row arrays used by permission copy: "key" => [en, zh, ja, es, fr, de, ru, pt]
    if 'Locale::ALL' in text and 'match key' in text:
        rowout={lang:{} for lang in ['en','zh','ja','es','fr','de','ru','pt']}
        for mm in re.finditer(r'"((?:\\.|[^"\\])*)"\s*=>\s*\[(.*?)\]', text, re.S):
            key=rust_unescape(mm.group(1))
            vals=[rust_unescape(x) for x in re.findall(r'"((?:\\.|[^"\\])*)"', mm.group(2))]
            if len(vals)==8:
                for lang,val in zip(['en','zh','ja','es','fr','de','ru','pt'],vals): rowout[lang][key]=val
        if any(rowout.values()): return rowout
    return parse_match_blocks(text)

def compare(label,oracle_file,rust_path):
    od=oracle[oracle_file]
    rd=parse_rust(rust_path)
    checks=[]; missing_keys={}; extra_keys={}; value_mismatches=[]; missing_languages=[]
    for lang in ['en','zh','ja','es','fr','de','ru','pt']:
        if lang not in od: continue
        if lang not in rd:
            missing_languages.append(lang); continue
        o=od[lang]; r=rd[lang]
        miss=sorted(set(o)-set(r)); extra=sorted(set(r)-set(o)-{'__duplicates__'})
        if miss: missing_keys[lang]=miss
        if extra: extra_keys[lang]=extra
        for k in sorted(set(o)&set(r)):
            if o[k]!=r.get(k): value_mismatches.append({'language':lang,'key':k,'oracle':o[k],'rust':r[k]})
    return {
      'label':label,'oracle':oracle_file,'rust':rust_path,
      'oracle_counts':{k:len(v) for k,v in od.items()},'rust_counts':{k:len(v) for k,v in rd.items()},
      'missing_languages':missing_languages,'missing_keys':missing_keys,'extra_keys':extra_keys,
      'value_mismatch_count':len(value_mismatches),'value_mismatches':value_mismatches[:200],
      'pass':not missing_languages and not missing_keys and not extra_keys and not value_mismatches,
    }

base='/Users/devin/repos/deepseek-harness/packages/client/'
root='/Users/devin/dsh10-lane-settings-transcript-conversion-residual/'
maps=[
 ('chat','ui-chat/src/client/locale.ts',root+'rust/crates/client/ui-core/src/chat/locale_data.rs'),
 ('settings-account','ui-settings-account/src/client/locales.ts',root+'rust/crates/client/ui-settings-account/src/units/u152c/locales.rs'),
 ('settings-agent-loop','ui-settings-agent-loop/src/client/locales.ts',root+'rust/crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs'),
 ('settings-general','ui-settings-general/src/client/locales.ts',root+'rust/crates/client/ui-settings-general/src/units/u158a/locales.rs'),
 ('settings-models','ui-settings-models/src/client/locales.ts',root+'rust/crates/client/ui-settings-models/src/units/u155c/copy.rs'),
 ('settings-session-log','ui-settings-session-log/src/client/locales.ts',root+'rust/crates/client/ui-settings-session-log/src/units/u152c/locales.rs'),
 ('settings-shell','ui-settings-shell/src/client/locales.ts',root+'rust/crates/client/ui-settings-shell/src/units/u159b/locales.rs'),
 ('settings-subagent','ui-settings-subagent/src/client/locales.ts',root+'rust/crates/client/ui-settings-subagent/src/units/u159b/locales.rs'),
 ('settings-web-search','ui-settings-web-search/src/client/locales.ts',root+'rust/crates/client/ui-settings-web-search/src/units/u160c/locales.rs'),
 ('settings-permission','ui-permission-presets/src/client/locales.ts',root+'rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs'),
]
results=[]
for label,of,rp in maps:
    results.append(compare(label,base+of,rp))
summary={'schema':'dsh.wave10.settings-transcript.locale-parity.v1','results':results,'pass_count':sum(r['pass'] for r in results),'total':len(results)}
out=ART/'locale-parity-report.json'
out.write_text(json.dumps(summary,ensure_ascii=False,indent=2))
print(json.dumps({'pass_count':summary['pass_count'],'total':summary['total'],'failures':[{'label':r['label'],'missing_keys':r['missing_keys'],'extra_keys':r['extra_keys'],'value_mismatch_count':r['value_mismatch_count'],'rust_counts':r['rust_counts']} for r in results if not r['pass']]},ensure_ascii=False,indent=2))
