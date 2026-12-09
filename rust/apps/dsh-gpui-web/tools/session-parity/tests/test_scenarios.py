import unittest
from pathlib import Path

from session_parity.causes import validate_written_cause
from session_parity.scenario import ScenarioError, load_scenarios, validate_scenario


ROOT = Path(__file__).resolve().parents[1]


class ScenarioTests(unittest.TestCase):
    def test_goal_10_6_scenario_file_covers_required_rows(self):
        scenarios = load_scenarios(ROOT / "scenarios" / "session-surfaces.jsonl")
        rows = set(scenario["row"] for scenario in scenarios.values())
        self.assertEqual(rows, {"list", "open", "rename", "delete", "fork", "history", "follow", "search", "projection"})
        self.assertIn("sessions.list.many", scenarios)

    def test_native_only_delete_has_complete_written_cause(self):
        scenarios = load_scenarios(ROOT / "scenarios" / "session-surfaces.jsonl")
        delete = scenarios["sessions.delete.native-only"]
        self.assertEqual(delete["comparability"], "native-only")
        self.assertEqual(validate_written_cause(delete["writtenCause"]), [])
        self.assertIn("no delete", delete["writtenCause"]["oracleBehavior"])

    def test_noncomparable_row_requires_written_cause(self):
        bad = {
            "scenarioFormat": "dsh.session-parity.scenario/v1",
            "id": "sessions.delete.bad",
            "surface": "sessions",
            "row": "delete",
            "title": "bad",
            "comparability": "native-only",
            "operations": [{"id": "delete", "kind": "unary", "endpoint": "session/delete", "request": {}}],
        }
        with self.assertRaises(ScenarioError):
            validate_scenario(bad)


if __name__ == "__main__":
    unittest.main()
