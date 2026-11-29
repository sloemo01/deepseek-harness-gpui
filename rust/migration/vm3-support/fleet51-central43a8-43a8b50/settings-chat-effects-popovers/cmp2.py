import re, json, sys

def parse_ts(path):
    src = open(path, encoding='utf-8').read()
    out = {}
    for name in ['zh','en','ja','es','fr','de','ru','pt']:
        m = re.search(r'export const %s = \{(.*?)\n\} satisfies' % name, src, re.S)
        if not m: continue
        d = {}
        for mm in re.finditer(r"'((?:[^'\\]|\\.)*)':\s*('(?:[^'\\]|\\.)*'|\"(?:[^\"\\]|\\.)*\")\s*,", m.group(1)):
            raw = mm.group(2)
            inner = raw[1:-1]
            v = inner.replace('\\n','\n').replace("\\'","'").replace('\\"','\"')
            d[mm.group(1)] = v
        out[name] = d
    return out

def ru_unesc(s):
    s = re.sub(r'\\u\{([0-9a-fA-F]+)\}', lambda m: chr(int(m.group(1),16)), s)
    return s.replace('\\n','\n').replace('\\"','"').replace('\\\\','\\')

def parse_rust_tables(path):
    src = open(path, encoding='utf-8').read()
    out = {}
    for m in re.finditer(r'pub const (\w+): &\[\(&str, &str\)\] = &\[(.*?)\n\];', src, re.S):
        name = m.group(1).lower()
        body = m.group(2)
        d = {}
        # tuples possibly multiline: ( "key" , "val" ) with arbitrary whitespace
        for mm in re.finditer(r'\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)', body):
            d[mm.group(1)] = ru_unesc(mm.group(2))
        out[name] = d
    return out

ts = parse_ts(sys.argv[1])
rs = parse_rust_tables(sys.argv[2])
prefix = sys.argv[3] if len(sys.argv)>3 else ''
report = {}
tot=0
for loc in ['zh','en','ja','es','fr','de','ru','pt']:
    t = {k:v for k,v in ts.get(loc,{}).items() if k.startswith(prefix)}
    r = {k:v for k,v in rs.get(loc,{}).items() if k.startswith(prefix)}
    keys = sorted(set(t)|set(r))
    diffs=[]
    for k in keys:
        tv,rhv = t.get(k), r.get(k)
        if tv is None: diffs.append({'key':k,'kind':'rust-only','rust':rhv})
        elif rhv is None: diffs.append({'key':k,'kind':'missing-in-rust','oracle':tv})
        elif tv!=rhv: diffs.append({'key':k,'kind':'mismatch','oracle':tv,'rust':rhv})
    report[loc]={'oracle_count':len(t),'rust_count':len(r),'diffs':diffs}
    tot+=len(diffs)
report['_total']=tot
print(json.dumps(report, ensure_ascii=False, indent=1))
