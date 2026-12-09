import tempfile
import unittest
from pathlib import Path

from session_parity import CAPTURE_FORMAT
from session_parity.capture import CaptureError, load_capture, validate_capture_records
from session_parity.jsonutil import write_jsonl


ROOT = Path(__file__).resolve().parents[1]


def header():
    return {
        "type": "capture",
        "captureFormat": CAPTURE_FORMAT,
        "side": "oracle",
        "scenarioId": "sessions.list.empty",
        "runId": "unit",
        "capturedAt": "2026-12-09T00:00:00Z",
        "captureComplete": True,
    }


def unary():
    return {
        "type": "unary",
        "captureFormat": CAPTURE_FORMAT,
        "captureSeq": 1,
        "operation": "list",
        "endpoint": "session/list",
        "request": {},
        "outcome": {"status": "ok", "value": {"items": []}},
    }


class CaptureValidationTests(unittest.TestCase):
    def test_minimal_unary_capture_is_valid(self):
        capture = validate_capture_records([header(), unary()])
        self.assertEqual(capture["header"]["side"], "oracle")
        self.assertEqual(len(capture["operations"]), 1)

    def test_fixture_capture_loads(self):
        capture = load_capture(ROOT / "fixtures" / "captures" / "sessions.open.cold" / "oracle.capture.jsonl")
        self.assertEqual([operation["operation"] for operation in capture["operations"]], [
            "read-events",
            "read-projections",
            "follow-open",
        ])

    def test_rejects_non_dense_stream_frame_indexes(self):
        stream = {
            "type": "stream",
            "captureFormat": CAPTURE_FORMAT,
            "captureSeq": 1,
            "operation": "follow",
            "endpoint": "session/follow",
            "request": {},
            "frames": [{"index": 1, "direction": "down", "type": "item", "value": {"type": "snapshot"}}],
            "terminal": {"type": "end"},
        }
        with self.assertRaises(CaptureError):
            validate_capture_records([header(), stream])

    def test_rejects_blank_lines_in_capture_files(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "bad.capture.jsonl"
            write_jsonl(path, [header(), unary()])
            with path.open("a", encoding="utf-8") as handle:
                handle.write("\n")
            with self.assertRaises(Exception):
                load_capture(path)


if __name__ == "__main__":
    unittest.main()
