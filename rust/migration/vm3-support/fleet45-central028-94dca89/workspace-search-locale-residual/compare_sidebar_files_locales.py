#!/usr/bin/env python3
"""Mechanically compare sidebarFiles oracle dictionaries with exact-commit Rust constants."""
import json,re,sys
from pathlib import Path

def ts_unescape(s):
    out=[]; i=0
    while i<len(s):
        if s[i]!='\\': out.append(s[i]); i+=1; continue
        i+=1
        if i>=len(s): out.append('\\'); break
        c=s[i]; i+=1
        table={'n':'\n','r':'\r','t':'\t','0':'\0','\\':'\\',"'":"'",'"':'"','`':'`'}
        if c in table: out.append(table[c])
        elif c=='u' and i+4<=len(s): out.append(chr(int(s[i:i+4],16))); i+=4
        elif c=='x' and i+2<=len(s): out.append(chr(int(s[i:i+2],16))); i+=2
        else: out.append(c)
    return ''.join(out)

def rust_unescape(s):
    out=[]; i=0
    while i<len(s):
        if s[i]!='\\': out.append(s[i]); i+=1; continue
        i+=1
        if i>=len(s): out.append('\\'); break
        c=s[i]; i+=1
        table={'n':'\n','r':'\r','t':'\t','0':'\0','\\':'\\',"'":"'",'"':'"'}
        if c in table: out.append(table[c])
        elif c=='u' and i<len(s) and s[i]=='{':
            end=s.index('}',i); out.append(chr(int(s[i+1:end],16))); i=end+1
        else: out.append(c)
    return ''.join(out)

def parse_ts(path):
    text=Path(path).read_text()
    result={}
    for lang,body in re.findall(r'export const (zh|en|ja|es|fr|de|ru|pt) = \{(.*?)\n\} satisfies', text, re.S):
        entries={}
        pat=re.compile(r"(?:'((?:\\.|[^'\\])*)'|([A-Za-z_$][\w$]*))\s*:\s*(?:'((?:\\.|[^'\\])*)'|\"((?:\\.|[^\"\\])*)\")", re.S)
        for m in pat.finditer(body):
            key=m.group(1) if m.group(1) is not None else m.group(2)
            value=m.group(3) if m.group(3) is not None else m.group(4)
            entries[ts_unescape(key)]=ts_unescape(value)
        result[lang]=entries
    return result

def parse_rust(path):
    text=Path(path).read_text()
    # Ignore the test module: constants end before cfg(test).
    text=text.split('#[cfg(test)]',1)[0]
    result={}
    for lang,body in re.findall(r'pub const (ZH|EN|JA|ES|FR|DE|RU|PT): &\[\(&str, &str\)\] = &\[(.*?)\n\];', text, re.S):
        entries={}
        pat=re.compile(r'\(\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)', re.S)
        for m in pat.finditer(body):
            entries[rust_unescape(m.group(1))]=rust_unescape(m.group(2))
        result[lang.lower()]=entries
    return result

ts=parse_ts(sys.argv[1]); rs=parse_rust(sys.argv[2])
report={'oracle':sys.argv[1],'rust':sys.argv[2],'locales':{},'totals':{'missing_in_rust':0,'extra_in_rust':0,'mismatched':0,'oracle_keys':0,'rust_keys':0}}
for lang in sorted(set(ts)|set(rs)):
    a=ts.get(lang,{}); b=rs.get(lang,{})
    missing=sorted(set(a)-set(b)); extra=sorted(set(b)-set(a)); mismatch=sorted(k for k in set(a)&set(b) if a[k]!=b[k])
    report['locales'][lang]={'oracle_key_count':len(a),'rust_key_count':len(b),'missing_in_rust':missing,'extra_in_rust':extra,'mismatched':[{'key':k,'oracle':a[k],'rust':b[k]} for k in mismatch]}
    report['totals']['missing_in_rust']+=len(missing); report['totals']['extra_in_rust']+=len(extra); report['totals']['mismatched']+=len(mismatch); report['totals']['oracle_keys']+=len(a); report['totals']['rust_keys']+=len(b)
print(json.dumps(report,ensure_ascii=False,indent=2,sort_keys=True))
