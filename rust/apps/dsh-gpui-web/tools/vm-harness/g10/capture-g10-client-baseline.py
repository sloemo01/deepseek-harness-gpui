#!/usr/bin/env python3
"""Capture the product-only oracle/native client probe baselines."""
import json, os, shutil, sys, threading
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import g10_client_parity as sweep
import g10_tool_parity as toolh

OUT = Path(os.environ.get("G10_CLIENT_BASELINE_OUT", "/Users/devin/dsh-test/g10-client-baseline"))
WORK = Path(os.environ.get("G10_CLIENT_BASELINE_WORK", "/Users/devin/dsh-test/g10-client-baseline-work"))


def main():
    shutil.rmtree(WORK, ignore_errors=True)
    OUT.mkdir(parents=True, exist_ok=True)
    results = {}
    for mode in ("home", "settings", "plugins"):
        threads = []
        for side, runner in (("oracle", sweep.oracle_client), ("native", sweep.native_client)):
            home = WORK / f"{side}-{mode}"
            toolh.copy_base(home)
            def run(side=side, home=home, runner=runner, mode=mode):
                results[f"{side}-{mode}"] = runner(home, mode)
            thread = threading.Thread(target=run)
            thread.start()
            threads.append(thread)
        for thread in threads:
            thread.join()
        oracle_probe = WORK / f"oracle-{mode}/oracle-probe.json"
        native_payload, _surfaces = sweep.latest_native_payloads(WORK / f"native-{mode}")
        if not oracle_probe.exists() or native_payload is None:
            raise SystemExit(f"baseline capture incomplete: {results}")
        shutil.copyfile(oracle_probe, OUT / f"oracle-{mode}.json")
        (OUT / f"native-{mode}.json").write_text(json.dumps(native_payload, indent=2) + "\n")
    shutil.copyfile(OUT / "oracle-home.json", OUT / "oracle.json")
    shutil.copyfile(OUT / "native-home.json", OUT / "native.json")
    print(json.dumps({"out": str(OUT), "results": results}, separators=(",", ":")))


if __name__ == "__main__":
    main()
