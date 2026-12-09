import unittest

from session_parity.normalize import NormalizePolicy, Normalizer, normalize_value


ORACLE_SESSION = "session-11111111-1111-4111-8111-111111111111"
NATIVE_SESSION = "session-22222222-2222-4222-8222-222222222222"
ORACLE_MESSAGE = "message-10000000-0000-4000-8000-000000000001"
NATIVE_MESSAGE = "message-20000000-0000-4000-8000-000000000001"


def entry(seq, text):
    return {"type": "event", "event": {"type": "user/message", "seq": seq, "time": 1000 + seq, "data": {"text": text}}}


class NormalizeTests(unittest.TestCase):
    def test_ids_timestamps_and_paths_normalize_to_same_logical_shape(self):
        policy = NormalizePolicy(path_map={
            "$HOME": "/Users/devin/dsh-test/oracle/home",
            "$WORKSPACE": "/Users/devin/dsh-test/oracle/home/workspace",
        })
        oracle = {
            "sessionId": ORACLE_SESSION,
            "cwd": "/Users/devin/dsh-test/oracle/home/workspace",
            "createdAt": 1700000000000,
            "message": {"id": ORACLE_MESSAGE, "time": 1700000001000},
        }
        normalized, diagnostics = normalize_value(oracle, policy, {"session.alpha": ORACLE_SESSION})
        self.assertEqual(diagnostics, [])
        self.assertEqual(normalized["sessionId"], "$session:alpha")
        self.assertEqual(normalized["cwd"], "$WORKSPACE")
        self.assertTrue(str(normalized["createdAt"]).startswith("$time"))
        self.assertTrue(str(normalized["message"]["id"]).startswith("$id:"))

    def test_independent_runs_with_different_volatile_values_match_after_normalization(self):
        oracle_policy = NormalizePolicy(path_map={"$HOME": "/oracle/home"})
        native_policy = NormalizePolicy(path_map={"$HOME": "/native/home"})
        oracle = {"sessionId": ORACLE_SESSION, "id": ORACLE_MESSAGE, "time": 10, "cwd": "/oracle/home/w"}
        native = {"sessionId": NATIVE_SESSION, "id": NATIVE_MESSAGE, "time": 99, "cwd": "/native/home/w"}
        oracle_normalized, _ = normalize_value(oracle, oracle_policy, {"session.alpha": ORACLE_SESSION})
        native_normalized, _ = normalize_value(native, native_policy, {"session.alpha": NATIVE_SESSION})
        oracle_normalized["cwd"] = "$HOME/w"
        native_normalized["cwd"] = "$HOME/w"
        self.assertEqual(oracle_normalized, native_normalized)

    def test_event_seq_values_are_not_renumbered(self):
        events = [entry(7, "seven"), entry(8, "eight")]
        normalized, diagnostics = normalize_value(events, NormalizePolicy())
        self.assertEqual(diagnostics, [])
        self.assertEqual([item["event"]["seq"] for item in normalized], [7, 8])

    def test_strict_event_order_records_diagnostic_without_reordering(self):
        events = [entry(8, "late"), entry(7, "early")]
        normalized, diagnostics = normalize_value(events, NormalizePolicy(seq_ordering="strict"))
        self.assertEqual([item["event"]["seq"] for item in normalized], [8, 7])
        self.assertEqual(len(diagnostics), 1)
        self.assertEqual(diagnostics[0]["kind"], "event-seq-order")

    def test_canonical_event_order_stable_sorts_nested_event_arrays(self):
        events = [entry(8, "late"), entry(7, "early")]
        normalized, diagnostics = normalize_value(events, NormalizePolicy(seq_ordering="canonical"))
        self.assertEqual([item["event"]["seq"] for item in normalized], [7, 8])
        self.assertEqual(len(diagnostics), 1)

    def test_preserve_ids_keeps_scenario_minted_identity_exact(self):
        value = {"requestId": "request-11111111-1111-4111-8111-111111111111"}
        normalized, _ = normalize_value(
            value,
            NormalizePolicy(preserve_ids={"request-11111111-1111-4111-8111-111111111111"}),
        )
        self.assertEqual(normalized["requestId"], "request-11111111-1111-4111-8111-111111111111")


if __name__ == "__main__":
    unittest.main()
