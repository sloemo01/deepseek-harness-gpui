import re, json, sys

def parse_ts(path):
    src = open(path, encoding='utf-8').read()
    locales = {}
    for name in ['zh','en','ja','es','fr','de','ru','pt']:
        m = re.search(r'export const %s = \{(.*?)\n\} satisfies' % name, src, re.S)
        if not m:
            print('no block for', name, file=sys.stderr); continue
        body = m.group(1)
        d = {}
        # entries: 'key': 'value' or 'key': "value" possibly multiline? values may contain template quotes
        pat = re.compile(r"'((?:[^'\\]|\\.)*)':\s*('(?:[^'\\]|\\.)*'|\"(?:[^\"\\]|\\.)*\")\s*,")
        for mm in pat.finditer(body):
            k = mm.group(1)
            raw = mm.group(2)
            q = raw[0]
            inner = raw[1:-1]
            v = inner.replace('\\n','\n').replace("\\'","'").replace('\\"','"').replace('\\\\','\\')
            d[k]=v
        locales[name]=d
    return locales

def parse_rust(path):
    src = open(path, encoding='utf-8').read()
    locales = {}
    parts = re.split(r'Locale::(\w+) => match key \{', src)
    for i in range(1, len(parts), 2):
        name = parts[i].lower()
        body = parts[i+1]
        end = body.find('\n        }')
        if end != -1: body = body[:end]
        d = {}
        pat = re.compile(r'"((?:[^"\\]|\\.)*)"\s*=>\s*(?:\{\s*"((?:[^"\\]|\\.)*)"\s*\}|"((?:[^"\\]|\\.)*)")\s*,?', re.S)
        for mm in pat.finditer(body):
            k = mm.group(1)
            v = mm.group(2) if mm.group(2) is not None else mm.group(3)
            if v is None: continue
            def ru_unesc(s):
                s = re.sub(r'\\u\{([0-9a-fA-F]+)\}', lambda m: chr(int(m.group(1),16)), s)
                return s.replace('\\n','\n').replace('\\"','"').replace('\\\\','\\')
            d[k]=ru_unesc(v)
        locales[name]=d
    return locales

ts = parse_ts(sys.argv[1])
rs = parse_rust(sys.argv[2])
report = {}
total_defects = 0
for loc in ['zh','en','ja','es','fr','de','ru','pt']:
    t = ts.get(loc, {})
    r = rs.get(loc, {})
    keys = sorted(set(t) | set(r))
    diffs = []
    for k in keys:
        tv = t.get(k); rv = r.get(k)
        if tv is None: diffs.append({'key':k,'oracle':None,'rust':rv,'kind':'rust-only'})
        elif rv is None: diffs.append({'key':k,'oracle':tv,'rust':None,'kind':'missing-in-rust'})
        elif tv != rv: diffs.append({'key':k,'oracle':tv,'rust':rv,'kind':'mismatch'})
    report[loc] = {'oracle_count':len(t),'rust_count':len(r),'diffs':diffs}
    total_defects += len(diffs)
report['_total_diffs'] = total_defects
print(json.dumps(report, ensure_ascii=False, indent=1))
