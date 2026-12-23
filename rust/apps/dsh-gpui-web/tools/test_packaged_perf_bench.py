import runpy
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


PACKAGED = runpy.run_path(str(Path(__file__).with_name("packaged-perf-bench.py")))
BENCH = str(Path(__file__).with_name("packaged-perf-bench.py"))


def make_template(root: Path):
    for name in ("profile", "profile-web"):
        directory = root / name
        (directory / "nested").mkdir(parents=True)
        (directory / "nested/state.txt").write_text(f"pristine {name}")
        (directory / "instance.lock").write_text("lock")


class RestoreProfilesTests(unittest.TestCase):
    def test_copies_template_over_stale_profile(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            template = tmp / "template"
            make_template(template)
            home = tmp / "home"
            home.mkdir()
            (home / "profile").mkdir()
            (home / "profile/stale.txt").write_text("stale")
            PACKAGED["restore_profiles"](
                template / "profile", template / "profile-web",
                home / "profile", home / "profile-web", home,
            )
            self.assertEqual((home / "profile/nested/state.txt").read_text(), "pristine profile")
            self.assertFalse((home / "profile/stale.txt").exists())
            # instance.lock from the template is not carried over
            self.assertFalse((home / "profile/instance.lock").exists())
            self.assertEqual((home / "profile-web/nested/state.txt").read_text(), "pristine profile-web")

    def test_refuses_a_symlinked_profile_instead_of_copying_into_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            template = tmp / "template"
            make_template(template)
            home = tmp / "home"
            home.mkdir()
            outside = tmp / "outside"
            outside.mkdir()
            (home / "profile").symlink_to(outside)
            with self.assertRaises(ValueError):
                PACKAGED["restore_profiles"](
                    template / "profile", template / "profile-web",
                    home / "profile", home / "profile-web", home,
                )
            self.assertEqual(list(outside.iterdir()), [])

    def test_refuses_profile_paths_outside_the_app_home(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            template = tmp / "template"
            make_template(template)
            home = tmp / "home"
            home.mkdir()
            with self.assertRaises(ValueError):
                PACKAGED["restore_profiles"](
                    template / "profile", template / "profile-web",
                    tmp / "escaping-profile", home / "profile-web", home,
                )
            self.assertFalse((tmp / "escaping-profile").exists())


class CliValidationTests(unittest.TestCase):
    """Validation failures exit before any app launch or purge."""

    def run_cli(self, *extra):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            output = tmp / "out.jsonl"
            result = subprocess.run([
                sys.executable, BENCH,
                "--app-home", str(tmp / "app"), "--template-home", str(tmp / "tpl"),
                "--session", "s", "--output", str(output), *extra,
            ], text=True, capture_output=True, timeout=5)
            return result, output

    def test_footprint_contradicts_no_memory(self):
        result, output = self.run_cli("--footprint", "--no-memory")
        self.assertEqual(result.returncode, 2)
        self.assertIn("--footprint contradicts --no-memory", result.stderr)
        self.assertFalse(output.exists())

    def test_empty_block_label_is_refused(self):
        result, output = self.run_cli("--block", " ")
        self.assertEqual(result.returncode, 2)
        self.assertIn("--block must not be empty", result.stderr)
        self.assertFalse(output.exists())

    def test_runs_must_be_positive(self):
        result, output = self.run_cli("--runs", "0")
        self.assertEqual(result.returncode, 2)
        self.assertIn("--runs must be at least 1", result.stderr)
        self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
