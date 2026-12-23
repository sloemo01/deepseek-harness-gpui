import copy
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import contextmanager
from pathlib import Path

ROOT = Path(__file__).resolve().parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from client_half_parity import (
    WKWEBVIEW_CAVEAT,
    artifact_layout,
    compare_evidence,
    format_markdown,
    init_run,
    normalize_native,
    normalize_oracle,
    redact_file,
    redact_json,
    slugify,
    validate_document,
    validate_evidence,
    validate_report,
    validate_scenario_catalog,
)
from client_half_parity.comparator import compare_slot_entries
from client_half_parity.normalize import sha256_text
from client_half_parity.schema import SchemaError

FIXTURES = ROOT / "fixtures"
TEST_TMP_ROOT = ROOT / ".test-tmp"


def load_json(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


@contextmanager
def harness_tempdir():
    TEST_TMP_ROOT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TEST_TMP_ROOT) as path:
        yield Path(path)


def tearDownModule():
    shutil.rmtree(TEST_TMP_ROOT, ignore_errors=True)


class NormalizationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.oracle_raw = load_json(FIXTURES / "raw" / "oracle-probe.json")
        cls.native_raw = load_json(FIXTURES / "raw" / "native-diagnostics.json")

    def test_oracle_normalization_is_canonical_and_structural(self):
        doc = normalize_oracle(self.oracle_raw)
        validate_evidence(doc)
        self.assertEqual(doc["side"], "oracle")
        self.assertEqual(doc["schema"], "dsh.client-half-evidence/v1")
        self.assertEqual(len(doc["slots"]), 2)
        first = doc["slots"][0]
        self.assertEqual(first["slot"], "settings.section")
        self.assertEqual(first["state"], "rendered")
        self.assertEqual(first["content"]["text"], "Example settings Enabled")
        self.assertEqual(len(first["content"]["text_sha256"]), 64)
        self.assertEqual(doc["visual_evidence"]["authoritative_capture"]["kind"], "browser_viewport_capture")
        self.assertTrue(doc["collection"]["slots_complete"])
        self.assertTrue(doc["redaction"]["applied"])

    def test_native_normalization_reads_plugin_surfaces_and_encodes_capture_caveat(self):
        doc = normalize_native(self.native_raw)
        validate_evidence(doc)
        self.assertEqual(doc["side"], "native")
        self.assertEqual(doc["visual_evidence"]["capture_plane_caveat"], WKWEBVIEW_CAVEAT)
        self.assertEqual(doc["visual_evidence"]["authoritative_capture"]["kind"], "os_screencapture")
        gpui_records = [
            record for record in doc["capture_provenance"] if record.get("kind") == "gpui_frame_capture"
        ]
        self.assertEqual(len(gpui_records), 1)
        self.assertTrue(gpui_records[0]["excludes_wkwebview_plugin_surfaces"])
        settings = next(entry for entry in doc["slots"] if entry["slot"] == "settings.section")
        self.assertEqual(settings["surface_id"], "surface-settings")
        self.assertEqual(settings["entry_id"], "example-settings")
        self.assertEqual(settings["content"]["descriptor"]["slot"], "settings.section")
        self.assertEqual(settings["state"], "rendered")

    def test_empty_probe_is_not_treated_as_proof_of_absence(self):
        doc = normalize_native({"app": {"product": "dsh-native"}})
        validate_evidence(doc)
        self.assertEqual(doc["slots"], [])
        self.assertFalse(doc["collection"]["slots_complete"])
        self.assertIn("not proof of slot absence", "\n".join(doc["notes"]))

    def test_normalization_redacts_before_hashing(self):
        raw = copy.deepcopy(self.oracle_raw)
        raw["slots"][0]["text"] = "Bearer fixture-secret-token"
        raw["slots"][0]["rect"] = {"x": 1, "y": 2, "width": 3, "height": 4, "token": "drop-me"}
        doc = normalize_oracle(raw)
        text = doc["slots"][0]["content"]["text"]
        self.assertEqual(text, "Bearer <redacted>")
        self.assertEqual(doc["slots"][0]["content"]["text_sha256"], sha256_text("Bearer <redacted>"))
        self.assertNotIn("fixture-secret-token", json.dumps(doc))

    def test_bare_capture_path_is_not_promoted_to_visual_evidence(self):
        raw = copy.deepcopy(self.native_raw)
        raw["captureProvenance"] = ["native/captures/unknown.png"]
        raw["screenshot"] = "native/captures/ambiguous.png"
        doc = normalize_native(raw)
        kinds = [record["kind"] for record in doc["capture_provenance"]]
        self.assertIn("diagnostic_capture", kinds)
        self.assertIsNone(doc["visual_evidence"]["authoritative_capture"])


class RedactionTests(unittest.TestCase):
    def test_sensitive_fixture_redacts_secrets_but_keeps_parity_data(self):
        raw = load_json(FIXTURES / "raw" / "sensitive.json")
        expected = load_json(FIXTURES / "expected" / "redacted-sensitive.json")
        self.assertEqual(redact_json(raw), expected)

    def test_redact_file_handles_plain_logs(self):
        with harness_tempdir() as tmp:
            source = tmp / "input.log"
            target = tmp / "output.log"
            source.write_text(
                "home=/Users/devin/secret\nAuthorization: Bearer fixture-secret-token\nDEEPSEEK_API_KEY=sk-fixture1234567890\n",
                encoding="utf-8",
            )
            self.assertEqual(redact_file(source, target), "text")
            output = target.read_text(encoding="utf-8")
            self.assertIn("/Users/<user>/secret", output)
            self.assertIn("Bearer <redacted>", output)
            self.assertIn("DEEPSEEK_API_KEY=<redacted>", output)
            self.assertNotIn("fixture-secret-token", output)
            self.assertNotIn("sk-fixture", output)


class ComparatorTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.oracle = normalize_oracle(load_json(FIXTURES / "raw" / "oracle-probe.json"))

    def native(self, name):
        return normalize_native(load_json(FIXTURES / "raw" / name))

    def test_structural_match_still_requires_manual_review_and_is_not_a_pass(self):
        report = compare_evidence(self.oracle, self.native("native-diagnostics.json"))
        validate_report(report)
        expected = load_json(FIXTURES / "expected" / "structural-report-summary.json")
        self.assertEqual(report["structural_verdict"], expected["structural_verdict"])
        self.assertEqual(report["visual_verdict"], expected["visual_verdict"])
        self.assertEqual(report["overall_verdict"], expected["overall_verdict"])
        self.assertEqual(report["summary"]["status_counts"], expected["status_counts"])
        self.assertNotEqual(report["overall_verdict"], "pass")
        self.assertNotIn('"pass"', json.dumps(report).lower())
        self.assertIn(WKWEBVIEW_CAVEAT, report["provenance_warnings"])
        self.assertEqual(report["blocking_reasons"], [])

    def test_frame_only_native_visual_evidence_is_not_comparable(self):
        report = compare_evidence(self.oracle, self.native("native-frame-only.json"))
        validate_report(report)
        expected = load_json(FIXTURES / "expected" / "frame-only-report-summary.json")
        self.assertEqual(report["structural_verdict"], expected["structural_verdict"])
        self.assertEqual(report["visual_verdict"], expected["visual_verdict"])
        self.assertEqual(report["overall_verdict"], expected["overall_verdict"])
        self.assertIn(WKWEBVIEW_CAVEAT, report["provenance_warnings"])
        self.assertTrue(any("OS-level screencapture" in reason for reason in report["blocking_reasons"]))
        self.assertTrue(report["visual_provenance"]["native"]["has_gpui_frame_capture"])
        self.assertFalse(report["visual_provenance"]["native"]["ready"])

    def test_content_and_order_mismatches_fail_structurally(self):
        report = compare_evidence(self.oracle, self.native("native-mismatch.json"))
        self.assertEqual(report["structural_verdict"], "mismatch")
        self.assertEqual(report["overall_verdict"], "mismatch")
        counts = report["summary"]["status_counts"]
        self.assertEqual(counts.get("content_mismatch"), 1)
        self.assertEqual(counts.get("order_mismatch"), 1)

    def test_unhosted_native_entries_are_structural_mismatches(self):
        report = compare_evidence(self.oracle, self.native("native-unhosted.json"))
        self.assertEqual(report["structural_verdict"], "mismatch")
        self.assertEqual(report["overall_verdict"], "mismatch")
        self.assertEqual(report["summary"]["status_counts"].get("state_mismatch"), 2)
        details = "\n".join(detail for row in report["rows"] for detail in row["details"])
        self.assertIn("oracle=rendered, native=unhosted", details)

    def test_registration_only_evidence_is_match_limited_not_full_match(self):
        oracle_raw = load_json(FIXTURES / "raw" / "oracle-probe.json")
        native_raw = load_json(FIXTURES / "raw" / "native-diagnostics.json")
        for row in oracle_raw["slots"]:
            for key in ("text", "visible", "rect"):
                row.pop(key, None)
        for row in native_raw["pluginSurfaces"]:
            for key in ("text", "visible", "bounds", "measured"):
                row.pop(key, None)
        report = compare_evidence(normalize_oracle(oracle_raw), normalize_native(native_raw))
        self.assertEqual(report["structural_verdict"], "match_limited")
        self.assertEqual(report["summary"]["status_counts"].get("match_limited"), 2)
        self.assertEqual(report["overall_verdict"], "manual_review_required")
        gaps = "\n".join(gap for row in report["rows"] for gap in row["evidence_gaps"])
        self.assertIn("content text evidence missing on both sides", gaps)

    def test_keyed_entries_pair_within_key_groups(self):
        def entry(key, label):
            return {
                "slot": "tab",
                "key": key,
                "label": label,
                "module": "dyn/@fixture/example",
                "entry_id": "same-owner",
                "state": "rendered",
                "content": {"text_sha256": key, "visible": True, "bounds": [0, 0, 10, 10]},
            }
        rows = compare_slot_entries("tab", [entry("a", "A"), entry("b", "B")], [entry("b", "B"), entry("a", "A")])
        self.assertEqual(sorted(row["status"] for row in rows), ["match", "match"])
        self.assertEqual({row["key"] for row in rows}, {"a", "b"})

    def test_theme_token_mismatch_fails_structurally(self):
        native_raw = load_json(FIXTURES / "raw" / "native-diagnostics.json")
        native_raw["themeTokens"]["--dsw-alias-brand-primary"] = "rgb(1, 2, 3)"
        report = compare_evidence(self.oracle, normalize_native(native_raw))
        self.assertEqual(report["structural_verdict"], "mismatch")
        self.assertEqual(report["overall_verdict"], "mismatch")
        self.assertTrue(any(row["slot"] == "theme" and row["status"] == "content_mismatch" for row in report["rows"]))
        self.assertTrue(any("theme token mismatch" in detail for row in report["rows"] for detail in row["details"]))

    def test_markdown_carries_caveat_and_no_pass_policy(self):
        report = compare_evidence(self.oracle, self.native("native-diagnostics.json"))
        markdown = format_markdown(report)
        self.assertIn(WKWEBVIEW_CAVEAT, markdown)
        self.assertIn("not a pass", markdown.lower())
        self.assertIn("manual_review_required", markdown)


class SchemaAndCatalogTests(unittest.TestCase):
    def test_scenario_catalog_is_valid_and_has_no_rows(self):
        catalog = load_json(ROOT / "scenarios" / "client-half-scenarios.json")
        validate_scenario_catalog(catalog)
        self.assertEqual(catalog["capture_caveat"], WKWEBVIEW_CAVEAT)
        self.assertEqual(catalog["row_selection"]["materialized_rows"], 0)
        self.assertGreaterEqual(len(catalog["scenarios"]), 5)
        self.assertTrue(all(scenario["rows"] == [] for scenario in catalog["scenarios"]))
        self.assertTrue(all(scenario["driver_status"] == "not_implemented" for scenario in catalog["scenarios"]))

    def test_json_schema_files_are_parseable(self):
        for path in (ROOT / "schema").glob("*.json"):
            with self.subTest(path=path.name):
                doc = load_json(path)
                self.assertIn("$schema", doc)
                self.assertIn("title", doc)

    def test_report_validator_rejects_pass_even_if_constructed_manually(self):
        report = compare_evidence(
            normalize_oracle(load_json(FIXTURES / "raw" / "oracle-probe.json")),
            normalize_native(load_json(FIXTURES / "raw" / "native-diagnostics.json")),
        )
        bad = copy.deepcopy(report)
        bad["overall_verdict"] = "pass"
        with self.assertRaises(SchemaError):
            validate_report(bad)

    def test_validate_document_dispatches_scenario_catalog(self):
        catalog = load_json(ROOT / "scenarios" / "client-half-scenarios.json")
        self.assertEqual(validate_document(catalog), "dsh.client-half-scenarios/v1")


class LayoutTests(unittest.TestCase):
    def test_layout_uses_private_redacted_normalized_and_capture_planes(self):
        paths = artifact_layout("/tmp/artifacts", "Run ID", "owner/repo", "client-half.settings-section")
        self.assertIn("gpui-diagnostic-only", str(paths["native_gpui_captures"]))
        self.assertIn("oracle/raw", str(paths["oracle_raw"]).replace("\\", "/"))
        self.assertEqual(slugify("owner/repo"), "owner-repo")

    def test_init_run_marks_everything_planned_not_run(self):
        with harness_tempdir() as tmp:
            result = init_run(tmp, "fixture run", ["owner/repo"])
            manifest = load_json(result["manifest"])
            self.assertEqual(manifest["status"], "planned_not_run")
            self.assertEqual(manifest["rows"][0]["status"], "planned_not_run")
            self.assertFalse(manifest["rows"][0]["evidence_materialized"])
            self.assertEqual(manifest["capture_caveat"], WKWEBVIEW_CAVEAT)
            self.assertIn("No scaffold-created row is a pass", manifest["pass_policy"])


class CliTests(unittest.TestCase):
    def run_cli(self, *args, cwd=ROOT):
        return subprocess.run(
            [sys.executable, "-m", "client_half_parity", *args],
            cwd=str(cwd),
            text=True,
            capture_output=True,
            timeout=10,
        )

    def test_cli_normalize_compare_and_validate(self):
        with harness_tempdir() as tmp:
            oracle_out = tmp / "oracle.json"
            native_out = tmp / "native.json"
            report_out = tmp / "report.json"
            markdown_out = tmp / "report.md"
            for side, source, output in (
                ("oracle", FIXTURES / "raw" / "oracle-probe.json", oracle_out),
                ("native", FIXTURES / "raw" / "native-diagnostics.json", native_out),
            ):
                result = self.run_cli(
                    "normalize", side, str(source), str(output),
                    "--scenario-id", "client-half.settings-section", "--row-id", "fixture/example"
                )
                self.assertEqual(result.returncode, 0, result.stderr)
            result = self.run_cli("compare", str(oracle_out), str(native_out), str(report_out), "--markdown", str(markdown_out))
            self.assertEqual(result.returncode, 0, result.stderr)
            report = load_json(report_out)
            self.assertEqual(report["overall_verdict"], "manual_review_required")
            self.assertIn(WKWEBVIEW_CAVEAT, markdown_out.read_text(encoding="utf-8"))
            result = self.run_cli("validate", str(report_out))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("dsh.client-half-report/v1", result.stdout)

    def test_cli_validates_scenario_catalog(self):
        result = self.run_cli("validate", str(ROOT / "scenarios" / "client-half-scenarios.json"))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("dsh.client-half-scenarios/v1", result.stdout)

    def test_cli_init_run_does_not_create_passes(self):
        with harness_tempdir() as tmp:
            result = self.run_cli("init-run", str(tmp), "cli-fixture", "--row", "owner/repo")
            self.assertEqual(result.returncode, 0, result.stderr)
            manifest = load_json(tmp / "runs" / "cli-fixture" / "manifest.json")
            self.assertEqual(manifest["status"], "planned_not_run")
            self.assertNotIn("pass", [row["status"] for row in manifest["rows"]])


if __name__ == "__main__":
    unittest.main()
