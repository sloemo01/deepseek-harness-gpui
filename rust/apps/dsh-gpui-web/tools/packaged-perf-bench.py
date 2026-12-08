#!/usr/bin/env python3
"""Measure cold launch and one settled-session scroll in a packaged DSH.app.

The app home must contain DSH.app. The template home must contain pristine
`profile` and `profile-web` directories; they are copied over the app home's
mutable profile before every launch. Cold runs use `sudo -n purge`, so run this
only on an idle machine where passwordless sudo is available.
"""

import argparse
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

MARKS = (
    "process.start",
    "frame.first.presented",
    "input.ready",
    "focus.ready",
    "shell.live",
    "content.live",
    "content.followed",
)
NEEDED = MARKS + ("replay.scroll", "scroll.presented")


def copytree(source: Path, target: Path) -> None:
    shutil.copytree(
        source,
        target,
        symlinks=True,
        ignore=shutil.ignore_patterns("instance.sock", "instance.lock", "dsh-native.log"),
    )


def read_marks(path: Path) -> dict[str, int]:
    marks = {}
    if path.exists():
        for line in path.read_text().splitlines(keepends=True):
            if not line.endswith("\n"):
                break
            try:
                row = json.loads(line)
            except json.JSONDecodeError:
                break
            marks.setdefault(row.get("event"), row.get("time"))
    return marks


def summarize(rows: list[dict], key: str) -> dict:
    values = sorted(
        row[key] if key == "scroll_presented_latency_ms" else row["elapsed_ms"][key]
        for row in rows
    )
    return {
        "n": len(values),
        "median_ms": statistics.median(values),
        "p90_ms": values[max(0, math.ceil(len(values) * 0.9) - 1)],
        "values_ms": values,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--app-home", type=Path, required=True)
    parser.add_argument("--template-home", type=Path, required=True)
    parser.add_argument("--session", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=5)
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be at least 1")
    if args.output.exists():
        parser.error(f"output exists: {args.output}")

    app_home = args.app_home.resolve()
    template_home = args.template_home.resolve()
    launch = app_home / "DSH.app/Contents/MacOS/launch"
    profile = app_home / "profile"
    web = app_home / "profile-web"
    template_profile = template_home / "profile"
    template_web = template_home / "profile-web"
    for path in (launch, template_profile, template_web):
        if not path.exists():
            parser.error(f"missing {path}")

    def reset_profile() -> None:
        shutil.rmtree(profile, ignore_errors=True)
        shutil.rmtree(web, ignore_errors=True)
        copytree(template_profile, profile)
        copytree(template_web, web)

    def cleanup(process: subprocess.Popen) -> None:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=4)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=2)
        subprocess.run(
            ["pkill", "-f", str(app_home / "DSH.app")],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

    def one(index: int, trace_dir: Path, measured: bool) -> dict:
        reset_profile()
        if measured:
            subprocess.run(
                ["sudo", "-n", "/usr/sbin/purge"],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                timeout=60,
            )
        trace = trace_dir / f"run-{index}.jsonl"
        replay = trace_dir / f"replay-{index}.json"
        replay.write_text(json.dumps([
            {"size": [1440, 900]},
            {"wait": 5000},
            {"scroll": [1000, 500, 12]},
            {"wait": 1000},
        ]))
        env = os.environ.copy()
        env.update({
            "DSH_LAUNCH_TRACE": str(trace),
            "DSH_NATIVE_OPEN_SESSION": args.session,
            "DSH_NATIVE_REPLAY": str(replay),
            "DSH_LOG": "warn",
        })
        started = int(time.time() * 1000)
        process = subprocess.Popen(
            [str(launch)],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        deadline = time.monotonic() + 25
        try:
            while time.monotonic() < deadline:
                marks = read_marks(trace)
                if all(mark in marks for mark in NEEDED):
                    break
                if process.poll() is not None:
                    raise RuntimeError(f"exited status {process.returncode}")
                time.sleep(0.05)
            else:
                missing = ",".join(mark for mark in NEEDED if mark not in marks)
                raise RuntimeError(f"missing marks at timeout: {missing}")
            time.sleep(0.1)
            marks = read_marks(trace)
        finally:
            cleanup(process)
        missing = [mark for mark in NEEDED if mark not in marks]
        if missing:
            raise RuntimeError("missing marks: " + ",".join(missing))
        return {
            "run": index,
            "launch_epoch_ms": started,
            "elapsed_ms": {mark: marks[mark] - started for mark in MARKS},
            "scroll_presented_latency_ms": marks["scroll.presented"] - marks["replay.scroll"],
            "marks": marks,
        }

    with tempfile.TemporaryDirectory(prefix="packaged-perf-") as temporary:
        trace_dir = Path(temporary)
        preflight = one(0, trace_dir, measured=False)
        rows = []
        with args.output.open("x") as output:
            output.write(json.dumps({
                "kind": "preflight",
                "session": args.session,
                "app": str(app_home),
                "result": preflight,
            }) + "\n")
            for index in range(1, args.runs + 1):
                row = one(index, trace_dir, measured=True)
                row.update(kind="sample", session=args.session, app=str(app_home))
                rows.append(row)
                output.write(json.dumps(row) + "\n")
                output.flush()
                print("run", index, row["elapsed_ms"], row["scroll_presented_latency_ms"], flush=True)
            report = {
                "kind": "summary",
                "session": args.session,
                "runs": len(rows),
                "marks": {mark: summarize(rows, mark) for mark in MARKS},
                "scroll": summarize(rows, "scroll_presented_latency_ms"),
            }
            output.write(json.dumps(report) + "\n")
            print(json.dumps(report, indent=2), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
