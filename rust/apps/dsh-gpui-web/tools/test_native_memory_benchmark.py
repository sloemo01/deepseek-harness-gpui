import os
import runpy
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench_common

BENCH = runpy.run_path(str(Path(__file__).with_name("native-memory-benchmark.py")))


HOST_TREE = {
    500: {"ppid": 1, "rss_kib": 75000, "command": "/x/target/release/dsh-web --port 0 --dist /d"},
    501: {"ppid": 500, "rss_kib": 275000, "command": "/x/Contents/MacOS/../Resources/runtime/bin/node"},
    502: {"ppid": 500, "rss_kib": 12000, "command": "/usr/bin/env helper"},
    900: {"ppid": 1, "rss_kib": 40000, "command": "/usr/libexec/unrelated"},
}


class MemoryTreeDetailTests(unittest.TestCase):
    def test_roles_distinguish_host_workers_and_others(self):
        detail = BENCH["memory_tree_detail"](500, dict(HOST_TREE))
        by_pid = {row["pid"]: row for row in detail["processes"]}
        self.assertEqual(by_pid[500]["role"], "host")
        self.assertEqual(by_pid[501]["role"], "worker")
        self.assertEqual(by_pid[502]["role"], "other")
        self.assertNotIn(900, by_pid)
        self.assertEqual(detail["edges"], [[500, 501], [500, 502]])
        self.assertEqual(detail["root_role"], "host")
        self.assertTrue(detail["footprint_collected"])

    def test_totals_convert_to_bytes_like_the_legacy_memory_tree(self):
        detail = BENCH["memory_tree_detail"](500, dict(HOST_TREE))
        foot, rss = BENCH["tree_totals_bytes"](detail)
        self.assertEqual(rss, (75000 + 275000 + 12000) * 1024)
        # synthetic pids do not exist: footprint is unavailable and totals zero
        self.assertEqual(foot, 0)
        self.assertEqual(detail["totals"]["footprint_missing"], 3)

    def test_role_totals_separate_worker_from_host(self):
        detail = BENCH["memory_tree_detail"](500, dict(HOST_TREE))
        self.assertEqual(detail["role_totals"]["host"]["rss_kib"], 75000)
        self.assertEqual(detail["role_totals"]["worker"]["rss_kib"], 275000)
        self.assertEqual(detail["role_totals"]["other"]["rss_kib"], 12000)

    def test_missing_host_is_a_runtime_error(self):
        with self.assertRaises(RuntimeError):
            BENCH["memory_tree_detail"](424242, dict(HOST_TREE))

    @unittest.skipUnless(sys.platform == "darwin", "footprint is macOS-only")
    def test_live_self_tree_collects_real_rows(self):
        # ps and footprint are read-only measurement tools; no app is launched.
        detail = BENCH["memory_tree_detail"](os.getpid())
        self.assertEqual(detail["root_pid"], os.getpid())
        self.assertEqual(detail["processes"][0]["role"], "host")
        self.assertGreater(detail["processes"][0]["rss_kib"], 0)
        self.assertTrue(detail["footprint_collected"])
        self.assertIsInstance(detail["processes"][0]["footprint_bytes"], int)


class EmitShapeTests(unittest.TestCase):
    """The memory-sample rows written to --jsonl must stay machine-readable."""

    def test_detail_rows_are_json_serializable(self):
        import json
        detail = BENCH["memory_tree_detail"](500, dict(HOST_TREE))
        encoded = json.dumps({
            "kind": "memory-sample", "repeat": 1, "block": 1, "position": 1, "step": "home",
            "native": {"pid": 1, "footprint_bytes": 0, "rss_bytes": 0},
            "host_tree": detail, "frames": None,
        })
        decoded = json.loads(encoded)
        self.assertEqual(decoded["host_tree"]["role_totals"]["worker"]["rss_kib"], 275000)


if __name__ == "__main__":
    unittest.main()
