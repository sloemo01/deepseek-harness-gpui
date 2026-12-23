import shutil
import tempfile
import unittest
from pathlib import Path

from session_parity.jsonutil import read_json
from session_parity.proof import (
    ProofContext,
    extract_plan,
    extract_proof,
    scan_zstd_frames,
    session_jsonl_summary,
)


ROOT = Path(__file__).resolve().parents[1]


class ProofTests(unittest.TestCase):
    def test_plaintext_oracle_and_native_durable_proofs_have_same_normalized_hash(self):
        oracle = extract_plan(ROOT / "fixtures" / "proof-plan.oracle.json")
        native = extract_plan(ROOT / "fixtures" / "proof-plan.native.json")
        self.assertEqual(oracle["status"], "ok")
        self.assertEqual(native["status"], "ok")
        oracle_hash = oracle["artifacts"][0]["summary"]["canonicalSha256"]
        native_hash = native["artifacts"][0]["summary"]["canonicalSha256"]
        self.assertEqual(oracle_hash, native_hash)
        self.assertEqual(oracle["artifacts"][0]["summary"]["eventCount"], 12)
        self.assertTrue(oracle["artifacts"][0]["summary"]["seqsStrictlyIncreasing"])

    def test_file_hash_hook_hashes_an_existing_file(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "proof.txt"
            path.write_text("proof\n", encoding="utf-8")
            artifacts = extract_proof(
                [{"id": "file", "hook": "file-hash", "path": "proof.txt", "required": True}],
                ProofContext(base_dir=temporary),
            )
        self.assertEqual(artifacts[0]["status"], "ok")
        self.assertEqual(artifacts[0]["bytes"], 6)
        self.assertEqual(len(artifacts[0]["sha256Raw"]), 64)

    def test_unknown_hook_is_an_artifact_error_not_a_crash(self):
        artifacts = extract_proof(
            [{"id": "bad", "hook": "missing-hook", "path": "x", "required": False}],
            ProofContext(),
        )
        self.assertEqual(artifacts[0]["status"], "error")
        self.assertIn("unknown proof hook", artifacts[0]["error"])

    def test_zstd_scanner_reports_complete_frame_and_torn_suffix(self):
        path = ROOT / "fixtures" / "durable" / "zstd" / "session.v4.jsonl.zstd"
        raw = path.read_bytes()
        scanned = scan_zstd_frames(raw)
        self.assertEqual(len(scanned["frames"]), 1)
        self.assertIsNone(scanned["tornStart"])
        torn = scan_zstd_frames(raw + b"x")
        self.assertEqual(len(torn["frames"]), 1)
        self.assertEqual(torn["tornStart"], len(raw))

    def test_wrapped_journal_rows_still_contribute_event_order_evidence(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "session.v4.jsonl"
            path.write_text(
                '{"version":4}\n'
                '{"type":"event","event":{"type":"turn/start","seq":0,"time":1,"data":{}}}\n',
                encoding="utf-8",
            )
            summary = session_jsonl_summary(path, {})
        self.assertEqual(summary["summary"]["eventCount"], 1)
        self.assertEqual(summary["summary"]["firstSeq"], 0)

    @unittest.skipUnless(shutil.which("node"), "node is required for the zstd extraction hook")
    def test_torn_zstd_suffix_is_a_proof_error_by_default(self):
        source = ROOT / "fixtures" / "durable" / "zstd" / "session.v4.jsonl.zstd"
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "session.v4.jsonl.zstd"
            path.write_bytes(source.read_bytes() + b"x")
            try:
                session_jsonl_summary(path, {})
            except Exception as error:
                self.assertIn("torn final frame", str(error))
            else:
                self.fail("torn zstd suffix should fail closed")

    @unittest.skipUnless(shutil.which("node"), "node is required for the zstd extraction hook")
    def test_zstd_proof_hook_extracts_same_normalized_session_summary(self):
        plan = read_json(ROOT / "fixtures" / "proof-plan.oracle.json")
        spec = plan["artifacts"][0]
        plain = session_jsonl_summary(ROOT / "fixtures" / "durable" / "oracle" / "session.v4.jsonl", spec)
        compressed = session_jsonl_summary(ROOT / "fixtures" / "durable" / "zstd" / "session.v4.jsonl.zstd", spec)
        self.assertEqual(compressed["summary"]["container"], "zstd-jsonl")
        self.assertEqual(compressed["summary"]["zstd"]["completeFrames"], 1)
        self.assertEqual(compressed["summary"]["canonicalSha256"], plain["summary"]["canonicalSha256"])


if __name__ == "__main__":
    unittest.main()
