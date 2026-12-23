from datetime import datetime, timezone
import json
from pathlib import Path
import re
from statistics import median
import sys

root = Path(sys.argv[1])
ansi = re.compile(r"\x1b\[[0-9;]*m")
needles = {
    "compose": "profile boot: composing entries",
    "composed": "profile boot: composition settled",
    "activate": "profile boot: activation started",
    "activated": "profile boot: activation settled",
    "listen": "dsh host ready",
}
rows = []
for log in sorted(root.glob("*.phase.log")):
    sample = log.name.removesuffix(".phase.log")
    marks = {}
    for line in (root / f"{sample}.jsonl").read_text().splitlines():
        event = json.loads(line)
        marks.setdefault(event["event"], event["time"])
    phases = {}
    for line in ansi.sub("", log.read_text()).splitlines():
        for label in ("host.exec", "node.exec", "node.preload"):
            if label in line:
                phases.setdefault(label, float(line.split()[0]) * 1000)
        for label, needle in needles.items():
            if needle in line:
                phases.setdefault(label, datetime.strptime(
                    line.split()[0], "%Y-%m-%dT%H:%M:%S.%fZ",
                ).replace(tzinfo=timezone.utc).timestamp() * 1000)
    p = {**marks, **phases}
    spans = {
        "GUI process.start → Host exec wrapper": ("process.start", "host.exec"),
        "Host exec wrapper → profile compose": ("host.exec", "compose"),
        "Profile composition": ("compose", "composed"),
        "Composed → activation entry": ("composed", "activate"),
        "Activation entry → Node exec wrapper": ("activate", "node.exec"),
        "Node exec wrapper → preloaded code": ("node.exec", "node.preload"),
        "Node preload → activation settled": ("node.preload", "activated"),
        "Total activation": ("activate", "activated"),
        "Activation settled → listener ready": ("activated", "listen"),
        "GUI process.start → listener ready": ("process.start", "listen"),
        "Listener ready → input.ready": ("listen", "input.ready"),
    }
    row = {k: round(p[b] - p[a], 1) for k, (a, b) in spans.items()}
    print(sample, list(row.values()))
    if sample.startswith("warm-"):
        rows.append(row)
for key in spans:
    times = [row[key] for row in rows]
    print(f"{key}: n={len(times)} min={min(times):.1f} median={median(times):.1f} max={max(times):.1f} ms")
