import json
import runpy
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


BENCH = runpy.run_path(str(Path(__file__).with_name("launch-bench.py")))
SETUP_COUNT = runpy.run_path(str(Path(__file__).with_name("setup-plugin-count.py")))


class LaunchBenchTests(unittest.TestCase):
    def test_synthetic_counts_have_matched_stores_without_loading_ui(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            source = root / "store"
            relative = SETUP_COUNT["PROFILE"]
            profile = source / relative
            (profile / "node_modules/kept").mkdir(parents=True)
            (source / "web-backend").mkdir()
            state = source / "web-backend/settings.json"
            state.write_text("{}")
            (source / "NOW").write_text("fixture date")
            (source / "home/.credentials.yaml").touch()
            original = {"dsh": {"profile": {"bundles": ["kept"]}}, "dependencies": {"kept": "1.0.0"}}
            (profile / "package.json").write_text(json.dumps(original))
            for count in (0, 50):
                with self.subTest(count=count):
                    output = root / str(count)
                    SETUP_COUNT["setup"](source, output, count)
                    installed = json.loads((output / "plugin-cohort.json").read_text())
                    self.assertEqual(len(installed), count)
                    desktop = output / relative
                    manifest = json.loads((desktop / "package.json").read_text())
                    self.assertEqual(manifest["dsh"]["profile"]["bundles"], ["kept", *installed])
                    self.assertEqual(set(manifest["dependencies"]), {"kept", *installed})
                    self.assertEqual({entry.name for entry in (desktop / "node_modules").iterdir()},
                                     {"kept", *installed})
                    for name in installed:
                        package = desktop / "node_modules" / name
                        metadata = json.loads((package / "package.json").read_text())
                        self.assertEqual(metadata["name"], name)
                        self.assertNotIn("client", metadata["dsh"])
                        self.assertEqual((package / metadata["dsh"]["bundle"]["patch"]).read_text(), "[]\n")
                    self.assertEqual((output / "web-backend/settings.json").read_text(), state.read_text())
                    self.assertEqual((output / "NOW").read_text(), "fixture date")
                    self.assertFalse((output / "home/.credentials.yaml").exists())
            self.assertEqual(json.loads((profile / "package.json").read_text()), original)
            self.assertEqual([entry.name for entry in (profile / "node_modules").iterdir()], ["kept"])

    @unittest.skipUnless(sys.platform == "darwin", "launch-bench CLI is macOS-only")
    def test_bench_refuses_mismatched_count_before_launching(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            (root / "home").mkdir()
            (root / "web-backend").mkdir()
            (root / "plugin-cohort.json").write_text("{}")
            output = root / "samples.jsonl"
            result = subprocess.run([
                sys.executable, str(Path(__file__).with_name("launch-bench.py")),
                "--binary", sys.executable, "--plugin-cohort", str(root), "--plugin-count", "50",
                "--jsonl", str(output),
            ], text=True, capture_output=True, timeout=5)
            self.assertEqual(result.returncode, 2)
            self.assertIn("plugin cohort manifest must contain 50 entries", result.stderr)
            self.assertFalse(output.exists())

    def test_supervised_ignores_attach_and_uses_a_private_fixture(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            source = root / "dsh-native"
            host = root / "dsh"
            host.touch(mode=0o700)
            store = root / "store"
            (store / "home").mkdir(parents=True)
            (store / "web-backend").mkdir()
            (store / "home" / ".credentials.yaml").touch()
            (store / "web-backend" / "settings.json").write_text("{}")
            work = root / "work"
            env = BENCH["launch_environment"](
                {"DSH_NATIVE_ATTACH_URL": "http://localhost:3090",
                 "DSH_NATIVE_ATTACH_COOKIE_FILE": "cookie"},
                work, source, "supervised", store, "fixture-id",
            )
            for key in BENCH["ATTACH_KEYS"]:
                self.assertNotIn(key, env)
            self.assertEqual(env["DSH_DESKTOP_HOST"], str(host.resolve()))
            self.assertEqual(env["DSH_DESKTOP_INSTANCE_DIR"], str(work / "instance"))
            self.assertEqual(env["DSH_NATIVE_OPEN_SESSION"], "fixture-id")
            self.assertEqual((Path(env["DSH_WEB_STATE_DIR"]) / "settings.json").read_text(), "{}")
            self.assertFalse((Path(env["DSH_HOME"]) / ".credentials.yaml").exists())
            self.assertTrue((store / "home" / ".credentials.yaml").exists())

    def test_attach_only_metadata_uses_ceiling_label(self):
        self.assertEqual(BENCH["run_metadata"]("attach", True, None)["workload"], "B-ceiling")
        self.assertEqual(BENCH["run_metadata"]("supervised", True, None)["build"], "release")

    def test_first_content_mark_wins(self):
        with tempfile.TemporaryDirectory() as work:
            trace = Path(work) / "trace.jsonl"
            trace.write_text(
                '{"event":"content.live","time":123}\n'
                '{"event":"content.live","time":456}\n'
                '{"event":"input.ready","time":100}\n'
                '{"event":"shell.live","time":120}\n'
                '{"event":"shell.live","time":130}\n'
            )
            marks = BENCH["read_marks"](trace)
        self.assertEqual(marks["content.live"], 123)
        self.assertEqual(marks["input.ready"], 100)
        self.assertEqual(marks["shell.live"], 120)

    def test_interrupted_final_write_is_not_a_mark(self):
        with tempfile.TemporaryDirectory() as work:
            trace = Path(work) / "trace.jsonl"
            trace.write_text(
                '{"event":"process.start","time":100}\n'
                '{"event":"content.live","time":'
            )
            marks = BENCH["read_marks"](trace)
        self.assertEqual(marks["process.start"], 100)
        self.assertIsNone(marks["content.live"])

    def test_percentiles_exclude_missing_content(self):
        rows = [
            {"elapsed_ms": {"process.start": i, "frame.first.presented": i, "input.ready": i,
                            "focus.ready": i,
                            "shell.live": i if i % 2 == 0 else None,
                            "content.live": i if i % 2 else None}}
            for i in range(10, 20)
        ]
        stats = BENCH["summarize"](rows)
        self.assertEqual(stats["process.start"], {"n": 10, "median_ms": 14.5, "p90_ms": 18})
        self.assertEqual(stats["shell.live"], {"n": 5, "median_ms": 14, "p90_ms": 18})
        self.assertEqual(stats["content.live"], {"n": 5, "median_ms": 15, "p90_ms": 19})
        self.assertEqual(BENCH["summarize"]([])["content.live"],
                         {"n": 0, "median_ms": None, "p90_ms": None})

    def test_cold_gate_requires_all_three_marks_to_beat_their_p90_limits(self):
        targets = BENCH["COLD_TARGETS_MS"]
        summary = {mark: {"n": 10, "median_ms": limit - 2, "p90_ms": limit - 1}
                   for mark, limit in targets.items()}
        self.assertTrue(all(row["pass"] for row in BENCH["cold_gate"](summary, 10).values()))
        summary["shell.live"]["n"] = 9
        summary["input.ready"]["p90_ms"] = targets["input.ready"]
        summary["content.live"]["p90_ms"] = targets["content.live"] + 1
        self.assertFalse(any(row["pass"] for row in BENCH["cold_gate"](summary, 10).values()))

    def test_rss_excludes_unrelated_processes_and_summarizes_host_descendants(self):
        sample = BENCH["rss_snapshot"](11, "12 11 500\n11 1 900\n19 1 300\n13 12 200\n")
        self.assertEqual(sample, {"client": 900, "host_tree": 700})
        summary = BENCH["summarize_rss"]([
            {"rss_kib": sample}, {"rss_kib": {"client": 1100, "host_tree": 800}},
        ])
        self.assertEqual(summary["client"], {"n": 2, "median_kib": 1000, "p90_kib": 1100})
        self.assertEqual(summary["host_tree"], {"n": 2, "median_kib": 750, "p90_kib": 800})
