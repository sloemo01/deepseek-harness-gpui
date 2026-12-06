import argparse
import json
import os
from pathlib import Path
import runpy
import statistics
import subprocess
import tempfile
import time

parser = argparse.ArgumentParser(description="Gate warm release readiness on the frozen store")
parser.add_argument("binary", type=Path)
parser.add_argument("store", type=Path)
parser.add_argument("--launch-bench", type=Path, default=Path.home() /
                    "repos/deepseek-harness-gpui/rust/apps/dsh-gpui-web/tools/launch-bench.py")
args = parser.parse_args()
bench = runpy.run_path(str(args.launch_bench))
binary = args.binary.resolve()
fixture_row = "session:session-6622e57c-01b2-401d-b0b1-01ebb2ecdb25"


def run(work, env, index, replay=None):
    trace, tree = work / f"{index}.jsonl", work / f"{index}-tree.json"
    command = [binary, "--launch-trace", trace]
    if replay:
        command += ["--replay", replay]
    else:
        command += ["--tree", tree, "--replay", work / "settle.json"]
    with (work / f"{index}.log").open("w") as log:
        required = {"input.ready", "shell.live", "replay.click", "content.live"}
        t0 = time.time_ns() // 1_000_000
        proc = subprocess.Popen(command, env=env, stdout=log, stderr=log)
        try:
            deadline = time.monotonic() + 35
            while time.monotonic() < deadline and proc.poll() is None:
                if replay and trace.exists():
                    marks = {}
                    for line in trace.read_text().splitlines(keepends=True):
                        if not line.endswith("\n"):
                            break
                        entry = json.loads(line)
                        marks.setdefault(entry["event"], entry["time"])
                        if required <= marks.keys():
                            break
                    if required <= marks.keys():
                        assert t0 <= marks["input.ready"] <= marks["replay.click"] <= marks["content.live"]
                        assert t0 <= marks["shell.live"]
                        return {"input.ready": marks["input.ready"] - t0,
                                "shell.live": marks["shell.live"] - t0,
                                "click_to_content.live": marks["content.live"] - marks["replay.click"]}
                elif not replay and tree.exists():
                    try:
                        return json.loads(tree.read_text())
                    except json.JSONDecodeError:
                        pass
                time.sleep(.05)
            raise RuntimeError(f"timed out or app exited while waiting for run {index}")
        finally:
            if proc.poll() is None:
                hosts = subprocess.run(["/usr/bin/pgrep", "-P", str(proc.pid)],
                                       capture_output=True, text=True).stdout.split()
                proc.terminate()
                proc.wait(timeout=5)
                for pid in map(int, hosts):
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        try:
                            os.kill(pid, 0)
                        except ProcessLookupError:
                            break
                        time.sleep(.05)
                    else:
                        raise RuntimeError("supervised Host did not exit")


with tempfile.TemporaryDirectory(prefix="dsh-warm-gate-", dir=Path.home(),
                                 ignore_cleanup_errors=True) as tmp:
    work = Path(tmp)
    env = bench["launch_environment"](os.environ, work, binary, "supervised", args.store, None)
    (work / "settle.json").write_text('[{"wait":1500}]')
    tree = run(work, env, "preflight")
    node = next(r for r in tree if (r["id"] or "").endswith("." + fixture_row))
    x, y, w, h = node["bounds"]
    assert w > 0 and h > 0
    replay = work / "open.json"
    replay.write_text(json.dumps([{"wait":1500}, {"click":[x+w/2, y+h/2]}, {"wait":3000}]))
    samples = []
    for i in range(1, 11):
        row = run(work, env, i, replay)
        samples.append(row)
        print(json.dumps(dict(row, run=i)), flush=True)
    results = {}
    for key, target in (("input.ready", 250), ("shell.live", None), ("click_to_content.live", 300)):
        values = sorted(row[key] for row in samples)
        median = statistics.median(values)
        results[key] = target is None or median < target
        print(json.dumps({"mark": key, "median_ms": median, "p90_ms": values[8],
                          "target_ms": target, "pass": results[key]}))
    raise SystemExit(0 if all(results.values()) else 1)
