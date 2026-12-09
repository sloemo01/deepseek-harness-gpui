import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench_common


PS_SAMPLE = """\
     1     0  16272 /sbin/launchd
   344     1  22032 /usr/libexec/logd
  1000     1 969728 /Users/devin/dsh/dsh-native --launch-trace /tmp/trace.jsonl
  1001  1000 204800 /Users/devin/dsh/dsh desktop-host /repo /profile
  1002  1001 409600 /Users/devin/app/Contents/MacOS/../Resources/runtime/bin/node --worker
  1003  1001 102400 /opt/homebrew/bin/node /some/other/script.js
  1004  1000  51200 /usr/bin/env helper-tool
  2000     1  30000 /usr/libexec/UserEventAgent (System)
"""

FOOTPRINT_OUTPUT = """\
======================================================================
bash [82193]: 64-bit    Footprint: 1524096 B (16384 bytes per page)
======================================================================

      Dirty         Clean   Reclaimable    Regions    Category
        ---           ---           ---        ---    ---
   507904 B           0 B           0 B          9    Malloc Metadata
        ---           ---           ---        ---    ---
  1524096 B      425984 B           0 B        517    TOTAL

Auxiliary data:
    phys_footprint: 1507712 B
    phys_footprint_peak: 1600000 B
"""


def sample_table():
    return bench_common.parse_ps_table(PS_SAMPLE)


class ParsePsTableTests(unittest.TestCase):
    def test_parses_pid_ppid_rss_and_command_with_spaces(self):
        table = sample_table()
        self.assertEqual(table[1], {"ppid": 0, "rss_kib": 16272, "command": "/sbin/launchd"})
        self.assertEqual(table[2000]["command"], "/usr/libexec/UserEventAgent (System)")
        self.assertEqual(table[1001]["rss_kib"], 204800)

    def test_skips_rows_without_three_numeric_fields(self):
        table = bench_common.parse_ps_table("garbage line\n  12 11 500 /bin/x\n\n1 2\n")
        self.assertEqual(table, {12: {"ppid": 11, "rss_kib": 500, "command": "/bin/x"}})

    def test_skips_rows_without_a_command(self):
        self.assertEqual(bench_common.parse_ps_table("  12 11 500  \n"), {})


class ClassifyCommandTests(unittest.TestCase):
    def test_worker_variants(self):
        self.assertEqual(bench_common.classify_command(
            "/a/Contents/MacOS/../Resources/runtime/bin/node --worker"), "worker")
        self.assertEqual(bench_common.classify_command("/x/runtime/bin/node"), "worker")

    def test_host_variants(self):
        self.assertEqual(bench_common.classify_command("/x/dsh desktop-host /repo /profile"), "host")
        self.assertEqual(bench_common.classify_command("/x/target/release/dsh-web --port 0"), "host")

    def test_other(self):
        self.assertEqual(bench_common.classify_command("/x/dsh-native --launch-trace t"), "other")
        self.assertEqual(bench_common.classify_command("/usr/bin/env helper"), "other")
        # a node binary outside runtime/bin/node is not a plugin worker
        self.assertEqual(bench_common.classify_command("/opt/homebrew/bin/node script.js"), "other")


class SampleTreeTests(unittest.TestCase):
    def test_preorder_rows_roles_depths_and_edges(self):
        tree = bench_common.sample_tree(1000, sample_table(), root_role="client")
        by_pid = {row["pid"]: row for row in tree["processes"]}
        self.assertEqual(tree["processes"][0]["pid"], 1000)
        self.assertEqual(by_pid[1000]["role"], "client")
        self.assertEqual(by_pid[1001]["role"], "host")
        self.assertEqual(by_pid[1002]["role"], "worker")
        self.assertEqual(by_pid[1003]["role"], "other")
        self.assertEqual(by_pid[1004]["role"], "other")
        self.assertEqual(by_pid[1000]["depth"], 0)
        self.assertEqual(by_pid[1001]["depth"], 1)
        self.assertEqual(by_pid[1002]["depth"], 2)
        self.assertEqual(tree["edges"], [[1000, 1001], [1000, 1004], [1001, 1002], [1001, 1003]])
        self.assertEqual(tree["process_count"], 5)
        self.assertEqual(tree["max_depth"], 2)
        self.assertEqual(tree["root_pid"], 1000)
        self.assertEqual(tree["root_role"], "client")
        self.assertFalse(tree["footprint_collected"])

    def test_excludes_unrelated_processes(self):
        tree = bench_common.sample_tree(1000, sample_table(), root_role="client")
        self.assertNotIn(2000, {row["pid"] for row in tree["processes"]})
        self.assertNotIn(344, {row["pid"] for row in tree["processes"]})

    def test_role_totals_and_totals(self):
        tree = bench_common.sample_tree(1000, sample_table(), root_role="client")
        roles = tree["role_totals"]
        self.assertEqual(roles["client"]["rss_kib"], 969728)
        self.assertEqual(roles["host"]["rss_kib"], 204800)
        self.assertEqual(roles["worker"]["rss_kib"], 409600)
        self.assertEqual(roles["other"]["rss_kib"], 102400 + 51200)
        self.assertEqual(roles["worker"]["processes"], 1)
        total = tree["totals"]
        self.assertEqual(total["rss_kib"], 969728 + 204800 + 409600 + 102400 + 51200)
        self.assertEqual(total["processes"], 5)
        # footprint was not collected: every process counts as missing
        self.assertEqual(total["footprint_missing"], 5)
        self.assertEqual(total["footprint_bytes"], 0)

    def test_missing_root_raises(self):
        with self.assertRaises(ValueError):
            bench_common.sample_tree(9999, sample_table(), root_role="client")

    def test_command_basenames_do_not_leak_paths_or_args(self):
        tree = bench_common.sample_tree(1000, sample_table(), root_role="client")
        by_pid = {row["pid"]: row for row in tree["processes"]}
        self.assertEqual(by_pid[1000]["command"], "dsh-native")
        self.assertEqual(by_pid[1001]["command"], "dsh")
        self.assertEqual(by_pid[1002]["command"], "node")
        for row in tree["processes"]:
            self.assertNotIn("/", row["command"])
            self.assertNotIn(" ", row["command"])

    def test_tolerates_cycles_in_the_table(self):
        table = {
            1: {"ppid": 2, "rss_kib": 10, "command": "/x/a"},
            2: {"ppid": 1, "rss_kib": 20, "command": "/x/b"},
        }
        tree = bench_common.sample_tree(1, table, root_role="client")
        self.assertEqual(tree["process_count"], 2)


class FootprintParseTests(unittest.TestCase):
    def test_parses_auxiliary_line(self):
        self.assertEqual(bench_common.parse_footprint_bytes(FOOTPRINT_OUTPUT), 1507712)

    def test_does_not_match_the_peak_line(self):
        output = "Auxiliary data:\n    phys_footprint_peak: 1600000 B\n"
        self.assertIsNone(bench_common.parse_footprint_bytes(output))

    def test_does_not_match_human_units(self):
        output = "Auxiliary data:\n    phys_footprint: 15.5 MB\n"
        self.assertIsNone(bench_common.parse_footprint_bytes(output))

    def test_garbage_is_none(self):
        self.assertIsNone(bench_common.parse_footprint_bytes(""))
        self.assertIsNone(bench_common.parse_footprint_bytes("footprint: Unable to find pid\n"))


class SafeRestoreTreeTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / "root"
        self.root.mkdir()
        self.source = Path(self.tmp.name) / "source"
        (self.source / "nested").mkdir(parents=True)
        (self.source / "nested/state.txt").write_text("pristine")
        (self.source / "instance.sock").write_text("socket")

    def test_copies_content_and_honors_ignore_patterns(self):
        target = self.root / "target"
        target.mkdir()
        (target / "stale.txt").write_text("stale")
        bench_common.safe_restore_tree(
            self.source, target, self.root,
            ignore=shutil.ignore_patterns("instance.sock"),
        )
        self.assertEqual((target / "nested/state.txt").read_text(), "pristine")
        self.assertFalse((target / "stale.txt").exists())
        self.assertFalse((target / "instance.sock").exists())
        # the source is untouched
        self.assertTrue((self.source / "instance.sock").exists())

    def test_refuses_a_symlinked_target(self):
        outside = Path(self.tmp.name) / "outside"
        outside.mkdir()
        target = self.root / "target"
        target.symlink_to(outside)
        with self.assertRaises(ValueError):
            bench_common.safe_restore_tree(self.source, target, self.root)
        self.assertEqual(list(outside.iterdir()), [])

    def test_refuses_a_target_outside_root(self):
        target = Path(self.tmp.name) / "escaping"
        with self.assertRaises(ValueError):
            bench_common.safe_restore_tree(self.source, target, self.root)
        self.assertFalse(target.exists())

    def test_refuses_a_missing_source(self):
        with self.assertRaises(ValueError):
            bench_common.safe_restore_tree(Path(self.tmp.name) / "missing", self.root / "t", self.root)

    def test_nested_target_inside_root_is_allowed(self):
        nested = self.root / "a" / "b"
        nested.parent.mkdir(parents=True)
        bench_common.safe_restore_tree(self.source, nested, self.root)
        self.assertTrue((nested / "nested/state.txt").exists())


class CohortCompositionTests(unittest.TestCase):
    def test_classifies_by_install_spec(self):
        manifest = {
            "dsh-bench-invisible-001": {"version": "0.0.0", "spec": "synthetic:installed-invisible"},
            "dsh-our-free-model": {"version": "3.0.0", "spec": "git+https://github.com/x/y.git#abc"},
            "@fixture/live-client": {"version": "0.0.1", "spec": "file:/x/fixture"},
            "mystery": {"version": "1.0.0"},
        }
        composition = bench_common.cohort_composition(manifest)
        self.assertEqual(composition["total"], 4)
        self.assertEqual(composition["synthetic"], 1)
        self.assertEqual(composition["real_market"], 1)
        self.assertEqual(composition["fixture"], 1)
        self.assertEqual(composition["unclassified"], 1)
        self.assertEqual(composition["real_market_names"], ["dsh-our-free-model"])
        json.dumps(composition)  # machine-readable

    def test_all_synthetic_count_cohort_is_honest(self):
        manifest = {f"dsh-bench-invisible-{index:03}": {"version": "0.0.0", "spec": "synthetic:installed-invisible"}
                    for index in range(1, 501)}
        composition = bench_common.cohort_composition(manifest)
        self.assertEqual(composition["total"], 500)
        self.assertEqual(composition["synthetic"], 500)
        self.assertEqual(composition["real_market"], 0)
        self.assertEqual(composition["real_market_names"], [])


class SummarizeRoleMemoryTests(unittest.TestCase):
    def rows(self):
        def tree(client, host, worker, footprint_collected, host_fp=0, worker_fp=0):
            totals = {"client": {"rss_kib": client, "footprint_bytes": 0, "footprint_missing": 1, "processes": 1},
                      "host": {"rss_kib": host, "footprint_bytes": host_fp, "footprint_missing": 0, "processes": 1},
                      "worker": {"rss_kib": worker, "footprint_bytes": worker_fp, "footprint_missing": 0, "processes": 1}}
            return {"process_tree": {"footprint_collected": footprint_collected, "role_totals": totals}}
        return [tree(900, 300, 400, False), tree(1100, 500, 600, True, 1000, 2000)]

    def test_percentiles_per_role(self):
        summary = bench_common.summarize_role_memory(self.rows())
        self.assertEqual(summary["client"]["rss_kib"], {"n": 2, "median_kib": 1000, "p90_kib": 1100})
        self.assertEqual(summary["host"]["rss_kib"], {"n": 2, "median_kib": 400, "p90_kib": 500})
        self.assertEqual(summary["worker"]["rss_kib"]["median_kib"], 500)

    def test_footprint_only_from_collecting_rows(self):
        summary = bench_common.summarize_role_memory(self.rows())
        # only one of two rows collected footprints: n must be 1, not diluted
        self.assertEqual(summary["host"]["footprint_bytes"], {"n": 1, "median_bytes": 1000, "p90_bytes": 1000})
        self.assertNotIn("footprint_bytes", summary["client"] or {})

    def test_rows_without_process_tree_are_skipped(self):
        summary = bench_common.summarize_role_memory([{}, {"process_tree": None}])
        self.assertEqual(summary, {})


class PercentilesTests(unittest.TestCase):
    def test_matches_launch_bench_shape(self):
        stats = bench_common.percentiles([10, 30, 20], "ms")
        self.assertEqual(stats, {"n": 3, "median_ms": 20, "p90_ms": 30})
        self.assertEqual(bench_common.percentiles([], "ms"), {"n": 0, "median_ms": None, "p90_ms": None})

    def test_none_values_are_filtered(self):
        stats = bench_common.percentiles([None, 10, None, 20], "kib")
        self.assertEqual(stats, {"n": 2, "median_kib": 15, "p90_kib": 20})


if __name__ == "__main__":
    unittest.main()
