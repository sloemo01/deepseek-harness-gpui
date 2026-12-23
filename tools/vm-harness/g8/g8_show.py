import json, os, sys
stratum = sys.argv[1]
rows = [json.loads(l) for l in open(os.path.expanduser("~/dsh-test/g8/") + "ledger.jsonl")]
i = 0
for r in rows:
    if r["stratum"] != stratum:
        continue
    a = r["audit"]
    if a.get("cleared"):
        continue
    i += 1
    extra = ""
    if stratum == "deferred_candidate":
        slots = r.get("slots") or []
        extra = " tier=" + ("settings" if slots and all(s == "settings.section" for s in slots) else "idle") + " slots=" + ",".join(sorted(set(slots)))[:80]
    print("%s%d %s/%s [%s]%s %s" % (stratum[0].upper(), i, r["repo"], r["dir"], a.get("entry"), extra, a.get("unverifiable") or ""))
    for f in a["flags"][:4]:
        print("    " + f[:150])
