import json, os, re, sys
stratum, tags = sys.argv[1], set(sys.argv[2].split(","))
rows = [json.loads(l) for l in open(os.path.expanduser("~/dsh-test/g8/") + "ledger.jsonl")]
i = 0
for r in rows:
    if r["stratum"] != stratum or r["audit"].get("cleared"):
        continue
    i += 1
    tag = stratum[0].upper() + str(i)
    if tag not in tags:
        continue
    base = os.path.join(os.path.expanduser("~/dsh-test/g8/") + "clones", r["repo"].replace("/", "__"), r["dir"])
    entry = r["audit"].get("entry")
    lines = open(os.path.join(base, entry), encoding="utf-8", errors="replace").read().split("\n")
    start = next((n for n, l in enumerate(lines) if re.search(r"(function apply\b|apply\s*[:=(]\s*(async\s*)?\(?\s*(ctx|context)|\bapply\(ctx)", l)), None)
    print("== %s %s %s:%s" % (tag, r["repo"], entry, start + 1 if start is not None else "?"))
    if start is None:
        continue
    shown = 0
    for l in lines[start:start + 70]:
        s = l.strip()
        if not s or s.startswith(("//", "*", "/*")) or re.match(r"^(description|parameters|type|properties|required|enum|items|default)\b", s):
            continue
        if len(l) - len(l.lstrip()) > 8:   # skip deep tool bodies
            continue
        print("   " + s[:110]); shown += 1
        if shown >= 22:
            break
