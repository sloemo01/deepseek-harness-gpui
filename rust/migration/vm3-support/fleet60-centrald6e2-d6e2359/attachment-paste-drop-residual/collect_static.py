#!/usr/bin/env python3
"""Regenerate exact-commit static freshness evidence for this validation lane."""
import datetime
import hashlib
import json
import os
import re
import subprocess

REPO = "/Users/devin/repos/deepseek-harness-gpui"
ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/attachment-paste-drop-residual"
OLD = "725e33f29b3c3e336fa9aade145c7de68d95701b"
NEW = "d6e23593aa48c69ef4e823a842eaddb61d2ad200"
FILES = [
    "rust/apps/dsh-gpui/src/main.rs",
    "rust/crates/ui-prelude/src/composer_view.rs",
    "rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs",
    "rust/crates/client/ui-conversation/src/units/u121a/apply.rs",
    "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs",
    "rust/crates/client/ui-attachment/src/units/u146a/view.rs",
    "rust/crates/client/ui-attachment/src/units/u146a/mod.rs",
    "rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs",
    "rust/crates/client/file-upload/src/units/u167a/types.rs",
]


def git(*args, text=False):
    return subprocess.check_output(["git", "-C", REPO, *args], text=text)


def show(commit, path):
    return git("show", f"{commit}:{path}")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def segment(text, start, end):
    a = text.index(start)
    b = text.index(end, a)
    return text[a:b]


def main():
    comparison = {"baseline": OLD, "candidate": NEW, "files": {}}
    for path in FILES:
        before = show(OLD, path)
        after = show(NEW, path)
        comparison["files"][path] = {
            "baseline_sha256": sha256(before),
            "candidate_sha256": sha256(after),
            "identical": before == after,
            "baseline_bytes": len(before),
            "candidate_bytes": len(after),
        }
    with open(f"{ART}/file-hash-comparison.json", "w") as fh:
        json.dump(comparison, fh, indent=2)
        fh.write("\n")

    diff = git("diff", "--unified=2", OLD, NEW, "--", "rust/apps/dsh-gpui/src/main.rs", text=True)
    terms = re.compile(r"(attachment|paste|clipboard|ExternalPaths|intake|upload|receipt|refusal|is_dir|drop)", re.I)
    changed = [
        line for line in diff.splitlines()
        if (line.startswith("+") or line.startswith("-"))
        and not line.startswith(("+++", "---"))
        and terms.search(line)
    ]
    scan = {
        "diff_attachment_term_changed_lines": changed,
        "count": len(changed),
        "diff_stat": git("diff", "--stat", OLD, NEW, "--", "rust/apps/dsh-gpui/src/main.rs", text=True).strip(),
    }
    with open(f"{ART}/main-diff-lane-scan.json", "w") as fh:
        json.dump(scan, fh, indent=2)
        fh.write("\n")

    old_main = show(OLD, "rust/apps/dsh-gpui/src/main.rs").decode()
    new_main = show(NEW, "rust/apps/dsh-gpui/src/main.rs").decode()
    segments = {
        "intake_composer_paths": ("    fn intake_composer_paths", "    fn start_composer_attachment_upload"),
        "start_composer_attachment_upload": ("    fn start_composer_attachment_upload", "    fn remove_composer_attachment"),
        "retry_and_upload_state": ("    fn retry_composer_attachment", "    fn composer_draft_text"),
        "submit_admission_attachment_prefix": ("    fn submit_composer_admission", "        let prompt_mode = composer_prompt_mode"),
        "upload_composer_path": ("async fn upload_composer_path", "#[derive(Clone, Debug, serde::Deserialize)]\nstruct NativeFileReferenceCandidate"),
    }
    hashes = {}
    for name, (start, end) in segments.items():
        before = segment(old_main, start, end).encode()
        after = segment(new_main, start, end).encode()
        hashes[name] = {
            "identical": before == after,
            "fleet58_sha256": sha256(before),
            "candidate_sha256": sha256(after),
            "bytes": len(after),
        }
    with open(f"{ART}/main-function-segment-hashes.json", "w") as fh:
        json.dump({"baseline": OLD, "candidate": NEW, "segments": hashes}, fh, indent=2)
        fh.write("\n")

    manifest_dir = "/Users/devin/dsh-fleet60-runtime"
    with open(f"{manifest_dir}/build-manifest.json") as fh:
        manifest = json.load(fh)
    verification = {
        "verified_at": datetime.datetime.now(datetime.timezone.utc).isoformat().replace("+00:00", "Z"),
        "manifest_path": f"{manifest_dir}/build-manifest.json",
        "manifest_candidate_commit": manifest.get("candidate_commit"),
        "candidate_commit_matches": manifest.get("candidate_commit") == NEW,
        "binary_built_at": manifest.get("built_at"),
        "files": {},
    }
    for name in ("dsh", "dsh-gpui"):
        path = f"{manifest_dir}/{name}"
        with open(path, "rb") as fh:
            data = fh.read()
        stat = os.stat(path)
        expected = manifest["files"][name]
        digest = sha256(data)
        manifest_mtime = datetime.datetime.fromisoformat(expected["mtime"].replace("Z", "+00:00")).timestamp()
        verification["files"][name] = {
            "path": path,
            "sha256": digest,
            "sha256_matches": digest == expected["sha256"],
            "size": stat.st_size,
            "size_matches": stat.st_size == expected["size"],
            "mtime_epoch": int(stat.st_mtime),
            "mtime_utc": datetime.datetime.fromtimestamp(stat.st_mtime, datetime.timezone.utc).isoformat().replace("+00:00", "Z"),
            "manifest_mtime": expected["mtime"],
            "mtime_matches_within_seconds": abs(stat.st_mtime - manifest_mtime) < 1.0,
        }
    verification["all_match"] = verification["candidate_commit_matches"] and all(
        item["sha256_matches"] and item["size_matches"] and item["mtime_matches_within_seconds"]
        for item in verification["files"].values()
    )
    with open(f"{ART}/binary-verification.json", "w") as fh:
        json.dump(verification, fh, indent=2)
        fh.write("\n")
    with open(f"{ART}/build-manifest-copy.json", "w") as fh:
        json.dump(manifest, fh, indent=2)
        fh.write("\n")


if __name__ == "__main__":
    main()
