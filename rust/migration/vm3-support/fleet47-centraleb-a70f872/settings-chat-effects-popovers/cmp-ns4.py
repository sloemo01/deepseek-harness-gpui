import re, json, sys

def extract_block(src, name):
    m = re.search(r'export const %s\b' % name, src)
    if not m: return None
    i = src.index('{', m.end())
    depth = 0; j = i; in_str = None; esc = False
    while j < len(src):
        c = src[j]
        if in_str:
            if esc: esc = False
            elif c == '\\': esc = True
            elif c == in_str: in_str = None
        else:
            if c in "'\"`": in_str = c
            elif c == '{': depth += 1
            elif c == '}':
                depth -= 1
                if depth == 0: return src[i+1:j]
        j += 1
    return None

def parse_entries(body):
    d = {}
    pat = re.compile(r"(?:'((?:[^'\\]|\\.)*)'|([A-Za-z_][A-Za-z0-9_]*))\s*:\s*('(?:[^'\\]|\\.)*'|\"(?:[^\"\\]|\\.)*\")\s*,?")
    for mm in pat.finditer(body):
        k = mm.group(1) if mm.group(1) is not None else mm.group(2)
        raw = mm.group(3); inner = raw[1:-1]
        v = inner.replace('\\n','\n').replace("\\'","'").replace('\\"','"')
        d[k] = v
    return d

def parse_ts(path):
    src = open(path, encoding='utf-8').read()
    out = {}
    for name in ['zh','en','ja','es','fr','de','ru','pt']:
        body = extract_block(src, name)
        if body is None: continue
        out[name] = parse_entries(body)
    return out

def ru_unesc(v):
    v = re.sub(r'\\u\{([0-9a-fA-F]+)\}', lambda m: chr(int(m.group(1),16)), v)
    return v.replace('\\n','\n').replace('\\"','"')

def parse_generated(path, ns):
    src = open(path, encoding='utf-8').read()
    out = {l: {} for l in ['zh','en','ja','es','fr','de','ru','pt']}
    pat = re.compile(r'\(\s*"%s"\s*,\s*"(\w+)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)' % re.escape(ns), re.S)
    for mm in pat.finditer(src):
        lang, k, v = mm.group(1), mm.group(2), mm.group(3)
        if lang in out: out[lang][k] = ru_unesc(v)
    return out

ts = parse_ts(sys.argv[1])
rs = parse_generated(sys.argv[2], sys.argv[3])
prefix = sys.argv[4] if len(sys.argv)>4 else ''
report = {}; tot = 0
for loc in ['zh','en','ja','es','fr','de','ru','pt']:
    t = {k:v for k,v in ts.get(loc,{}).items() if k.startswith(prefix)}
    r = {k:v for k,v in rs.get(loc,{}).items() if k.startswith(prefix)}
    keys = sorted(set(t)|set(r)); diffs=[]
    for k in keys:
        tv,rhv = t.get(k), r.get(k)
        if tv is None: diffs.append({'key':k,'kind':'rust-only','rust':rhv})
        elif rhv is None: diffs.append({'key':k,'kind':'missing-in-rust','oracle':tv})
        elif tv!=rhv: diffs.append({'key':k,'kind':'mismatch','oracle':tv,'rust':rhv})
    report[loc]={'oracle_count':len(t),'rust_count':len(r),'diffs':diffs}
    tot+=len(diffs)
report['_total']=tot
print(json.dumps(report, ensure_ascii=False, indent=1))
