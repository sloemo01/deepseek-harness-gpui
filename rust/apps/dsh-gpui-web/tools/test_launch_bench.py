import runpy
import tempfile
import unittest
from pathlib import Path


BENCH = runpy.run_path(str(Path(__file__).with_name("launch-bench.py")))


class LaunchBenchTests(unittest.TestCase):
    def test_first_content_mark_wins(self):
        with tempfile.TemporaryDirectory() as work:
            trace = Path(work) / "trace.jsonl"
            trace.write_text(
                '{"event":"content.live","time":123}\n'
                '{"event":"content.live","time":456}\n'
                '{"event":"input.ready","time":100}\n'
            )
            marks = BENCH["read_marks"](trace)
        self.assertEqual(marks["content.live"], 123)
        self.assertEqual(marks["input.ready"], 100)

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
                            "content.live": i if i % 2 else None}}
            for i in range(10, 20)
        ]
        stats = BENCH["summarize"](rows)
        self.assertEqual(stats["process.start"], {"n": 10, "median_ms": 14.5, "p90_ms": 18})
        self.assertEqual(stats["content.live"], {"n": 5, "median_ms": 15, "p90_ms": 19})
        self.assertEqual(BENCH["summarize"]([])["content.live"],
                         {"n": 0, "median_ms": None, "p90_ms": None})
