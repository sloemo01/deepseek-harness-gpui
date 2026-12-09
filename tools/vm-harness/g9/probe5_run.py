import os, sys, json, shutil, subprocess, glob
sys.path.insert(0, os.path.expanduser("~/dsh-test/g9"))
import g9_sweep as g
home = os.path.join(g.RUNS, "probe-session-c1")
if os.path.exists(home): shutil.rmtree(home)
subprocess.run(["cp", "-cR", os.path.join(os.path.expanduser("~/dsh-test/g9"), "base"), home], check=True)
print(subprocess.run(["bash", os.path.expanduser("~/dsh-test/g9/probe5_setup.sh"), home], capture_output=True, text=True).stdout.strip())
od, olog = g.oracle_run(home, os.path.join(home, "oracle.json"))
nd, nlog = g.native_run(home, os.path.join(home, "native.json"))
# The probe writes <G9_OUT minus .json>.session-probe.json. The oracle harness
# receives G9_OUT=<home>/oracle.json; the native runner hardcodes
# G9_OUT=<home>/g9-native-observe.json inside the home, so the two probe files
# have different basenames and each side must glob its own.
patterns = {"oracle": "oracle*.session-probe.json", "native": "g9-native-observe*.session-probe.json"}
for name in ("oracle", "native"):
    rows = []
    for f in sorted(glob.glob(os.path.join(home, patterns[name]))):
        rows.append((f, json.load(open(f))))
    print(name, json.dumps(rows, indent=2))
