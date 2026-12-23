import json, os, re, sys
stratum = sys.argv[1]
only = set(sys.argv[2].split(",")) if len(sys.argv) > 2 and sys.argv[2] else None
PAT = re.compile(r"theme\.|applyTheme|setProperty\(|documentElement|systemPrompt|registerRoute|\.route\(|webserver|mkdirSync|mkdir\(|writeFileSync|writeFile\(|appendFile|spawn|execFile|execSync|exec\(|setInterval|setTimeout|\.on\(['\"]|process\.on|\.provide\(|preset|restrict\(|registerAdapter|registerProvider|addEventListener|globalThis\.|window\.[a-zA-Z_]+\s*=|document\.|MutationObserver|fetch\(|\.listen\(")
rows = [json.loads(l) for l in open(os.path.expanduser("~/dsh-test/g8/") + "ledger.jsonl")]
i = 0
for r in rows:
    if r["stratum"] != stratum or r["audit"].get("cleared"):
        continue
    i += 1
    tag = stratum[0].upper() + str(i)
    if only and tag not in only:
        continue
    base = os.path.join(os.path.expanduser("~/dsh-test/g8/") + "clones", r["repo"].replace("/", "__"), r["dir"])
    hits = []
    for f in r["audit"].get("files") or []:
        try:
            lines = open(os.path.join(base, f), encoding="utf-8", errors="replace").read().split("\n")
        except Exception:
            continue
        if len(lines) < 3 and sum(map(len, lines)) > 5000:
            continue
        for n, line in enumerate(lines, 1):
            if PAT.search(line) and not line.strip().startswith(("//", "*", "/*")):
                hits.append("%s:%d %s" % (f, n, line.strip()[:120]))
    print("%s %s/%s files=%d" % (tag, r["repo"], r["dir"], len(r["audit"].get("files") or [])))
    for h in hits[:7]:
        print("    " + h)
    if len(hits) > 7:
        print("    (+%d more)" % (len(hits) - 7))
