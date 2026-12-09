#!/usr/bin/env python3
"""Recompute client-half compare.json files from saved probe payloads after harness normalization changes."""
import json, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import g10_client_parity as sweep


def main():
    root = Path(sys.argv[1] if len(sys.argv) > 1 else "/Users/devin/dsh-test/g10-client-sweep")
    changed = 0
    for record_path in sorted(root.glob("*/record.json")):
        home = record_path.parent
        record = json.loads(record_path.read_text())
        row = {"repo": record["repo"], "dir": record.get("dir") or ".", "client_load_mode": (record.get("compare") or {}).get("client_load_mode")}
        compare = sweep.compare(row, record.get("install") or {}, home)
        before = json.dumps(record.get("compare"), sort_keys=True)
        after = json.dumps(compare, sort_keys=True)
        (home / "compare.json").write_text(json.dumps(compare, indent=2, sort_keys=True) + "\n")
        record["compare"] = compare
        record_path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
        changed += before != after
    print(json.dumps({"rows": len(list(root.glob('*/record.json'))), "changed": changed}, separators=(",", ":")))

if __name__ == "__main__":
    main()
