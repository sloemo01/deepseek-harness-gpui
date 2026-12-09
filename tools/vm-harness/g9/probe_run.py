import os, re, sys, json, shutil, subprocess
sys.path.insert(0, os.path.expanduser("~/dsh-test/g9"))
import g9_sweep as g
home = os.path.join(g.RUNS, "probe-c1")
if os.path.exists(home): shutil.rmtree(home)
subprocess.run(["cp", "-cR", os.path.join(os.path.expanduser("~/dsh-test/g9"), "base"), home], check=True)
for s in ("probe_setup.sh", "probe2_setup.sh", "probe3_setup.sh"): print(subprocess.run(["bash", os.path.expanduser("~/dsh-test/g9/" + s), home], capture_output=True, text=True).stdout.strip())
od, olog = g.oracle_run(home, os.path.join(home, "oracle.json"))
nd, nlog = g.native_run(home, os.path.join(home, "native.json"))
import glob
for f in sorted(glob.glob(os.path.join(home, "profile", "cf-*.json"))):
    print("==", f.replace(home, "<run>"), open(f).read().replace(os.path.expanduser("~"), "<home>"))

for name, d in (("oracle", od), ("native", nd)):
    print(name, [(e["id"], e["state"]) for e in (d or {}).get("entries", []) if "g9-cf" in str(e.get("id"))], [t for t in (d or {}).get("tools", []) if "ctxfold" in t])
for name, log in (("oracle", olog), ("native", nlog)):
    for line in log.splitlines():
        if "g9-cf" in line and "no native implementation" not in line: print(name, "log:", re.sub(r"\x1b\[[0-9;]*m", "", line).replace(os.path.expanduser("~"), "<home>")[:400])
