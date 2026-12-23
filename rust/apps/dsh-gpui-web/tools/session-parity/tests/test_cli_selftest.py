import unittest
from pathlib import Path

from session_parity.cli import compare_run, main
from session_parity.scenario import load_scenarios


ROOT = Path(__file__).resolve().parents[1]


class CliSelftestFixtureTests(unittest.TestCase):
    def test_fixture_compare_run_has_expected_verdicts(self):
        report = compare_run(ROOT / "fixtures" / "scenarios.selftest.jsonl", ROOT / "fixtures" / "captures")
        self.assertEqual(report["summary"], {
            "total": 9,
            "match": 8,
            "mismatch": 0,
            "notComparable": 1,
            "missingCapture": 0,
            "harnessError": 0,
        })
        verdicts = dict((row["scenarioId"], row["verdict"]) for row in report["scenarios"])
        self.assertEqual(verdicts["sessions.delete.native-only"], "not-comparable")
        for scenario_id in verdicts:
            if scenario_id != "sessions.delete.native-only":
                self.assertEqual(verdicts[scenario_id], "match", scenario_id)

    def test_validate_all_accepts_native_only_delete_layout(self):
        self.assertEqual(main([
            "validate-all",
            "--scenarios",
            str(ROOT / "fixtures" / "scenarios.selftest.jsonl"),
            "--capture-root",
            str(ROOT / "fixtures" / "captures"),
        ]), 0)

    def test_selftest_command_returns_success(self):
        self.assertEqual(main(["selftest"]), 0)

    def test_fixture_scenarios_cover_every_required_row_once(self):
        scenarios = load_scenarios(ROOT / "fixtures" / "scenarios.selftest.jsonl")
        rows = sorted(scenario["row"] for scenario in scenarios.values())
        self.assertEqual(rows, ["delete", "follow", "fork", "history", "list", "open", "projection", "rename", "search"])


if __name__ == "__main__":
    unittest.main()
