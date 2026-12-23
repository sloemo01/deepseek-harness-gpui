import unittest

from session_parity.compare import compare_event_arrays_exact, compare_values_exact, downlink_item_projection, terminal_projection


def entry(seq, text="x"):
    return {"type": "event", "event": {"type": "user/message", "seq": seq, "time": seq, "data": {"text": text}}}


class CompareTests(unittest.TestCase):
    def test_exact_comparator_distinguishes_boolean_and_integer(self):
        diffs = compare_values_exact({"value": True}, {"value": 1})
        self.assertTrue(any("JSON type differs" in diff["message"] for diff in diffs))

    def test_array_order_is_significant(self):
        diffs = compare_values_exact([1, 2], [2, 1])
        self.assertTrue(any(diff["path"] == "$[0]" for diff in diffs))
        self.assertTrue(any(diff["path"] == "$[1]" for diff in diffs))

    def test_event_arrays_match_exactly_when_equal_and_ordered(self):
        self.assertEqual(compare_event_arrays_exact([entry(1), entry(2)], [entry(1), entry(2)]), [])

    def test_identically_misordered_event_arrays_are_still_invalid(self):
        diffs = compare_event_arrays_exact([entry(2), entry(1)], [entry(2), entry(1)])
        self.assertGreaterEqual(len(diffs), 2)
        self.assertTrue(any("oracle durable event array" in diff["message"] for diff in diffs))
        self.assertTrue(any("native durable event array" in diff["message"] for diff in diffs))

    def test_duplicate_event_seqs_are_invalid(self):
        diffs = compare_event_arrays_exact([entry(1), entry(1)], [entry(1), entry(1)])
        self.assertTrue(any("duplicate seqs" in diff["message"] for diff in diffs))

    def test_stream_projection_compares_downlink_items_not_uplink_timing(self):
        frames = [
            {"index": 0, "direction": "up", "type": "item", "value": {"cancel": True}},
            {"index": 1, "direction": "down", "type": "item", "value": {"type": "snapshot"}},
            {"index": 2, "direction": "down", "type": "item", "value": {"type": "event"}},
        ]
        self.assertEqual(downlink_item_projection(frames, 1), [{"position": 0, "value": {"type": "snapshot"}}])

    def test_capture_stopped_terminal_is_canonical_for_bounded_streams(self):
        self.assertEqual(terminal_projection({"type": "cancelled"}, 1), {"type": "capture-stopped"})
        self.assertEqual(
            terminal_projection({"type": "capture-ended", "reason": "limit", "afterItems": 1}, 1),
            {"type": "capture-stopped"},
        )
        self.assertEqual(terminal_projection({"type": "end"}, 1), {"type": "end"})


if __name__ == "__main__":
    unittest.main()
