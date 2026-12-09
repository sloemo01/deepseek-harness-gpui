import os, sys, json, shutil, subprocess, glob
sys.path.insert(0, os.path.expanduser("~/dsh-test/g9"))
import g9_sweep as g
home = os.path.join(g.RUNS, "probe-batcha-c1")
if os.path.exists(home): shutil.rmtree(home)
subprocess.run(["cp", "-cR", os.path.join(os.path.expanduser("~/dsh-test/g9"), "base"), home], check=True)
print(subprocess.run(["bash", os.path.expanduser("~/repos/dsh-wk/.env/wt/tools/vm-harness/g9/probe6_setup.sh"), home], capture_output=True, text=True).stdout.strip())
od, olog = g.oracle_run(home, os.path.join(home, "oracle.json"))
nd, nlog = g.native_run(home, os.path.join(home, "native.json"))
patterns = {"oracle": "oracle*.batcha-probe.json", "native": "g9-native-observe*.batcha-probe.json"}
for name in ("oracle", "native"):
    rows = []
    for f in sorted(glob.glob(os.path.join(home, patterns[name]))):
        rows.append((f, json.load(open(f))))
    print(name, json.dumps(rows, indent=2))
