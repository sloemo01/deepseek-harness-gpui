#!/usr/bin/env python3
"""Validate oracle citations and scan the Rust migration surface for this lane.

This is intentionally static and compile-free. Evidence validation proves that
fixture citations point at real oracle text. Surface checks are only a
presence/absence heuristic for required capability seams; a pass is not proof
of behavioral parity, while a fail is a reliable sign that the named surface is
absent from the scanned Rust crate at this snapshot.
"""
from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterable

LANE_DIR = Path(__file__).resolve().parent
FIXTURES = LANE_DIR / "fixtures" / "workspace-filewatch-fs-contract.fixtures.json"
DEFAULT_ORACLE = Path("/Users/devin/repos/deepseek-harness")
DEFAULT_RUST = Path("/Users/devin/repos/deepseek-harness-gpui/rust")


@dataclass(frozen=True)
class SurfaceCheck:
    check_id: str
    crate_glob: str
    required_all: tuple[str, ...] = ()
    required_any: tuple[tuple[str, ...], ...] = ()
    forbidden_placeholder_paths: tuple[str, ...] = ()
    note: str = ""


def one(*alternatives: str) -> tuple[str, ...]:
    return tuple(alternatives)


SURFACE_CHECKS = (
    SurfaceCheck(
        "rust.fs.error-taxonomy.complete",
        "crates/fs/fs/src/**/*.rs",
        required_any=tuple(one(code) for code in (
            "FS_NOT_FOUND", "FS_NOT_DIRECTORY", "FS_NOT_TEXT", "FS_NOT_REGULAR_FILE",
            "FS_TOO_LARGE", "FS_PERMISSION_DENIED", "FS_SANDBOX_DENIED", "FS_IO_ERROR",
            "FS_STALE_VERSION", "FS_NOT_OBSERVED", "FS_AMBIGUOUS_EDIT", "FS_EDIT_NOT_FOUND",
            "FS_ABORTED", "FS_PATCH_MISMATCH", "FS_SAME_TARGET", "FS_ALREADY_EXISTS",
        )),
        note="Canonical wire strings should survive even if Rust enum variants differ.",
    ),
    SurfaceCheck(
        "rust.fs.core-trait.capabilities",
        "crates/fs/fs/src/**/*.rs",
        required_any=(
            one("watch"),
            one("process_path", "processPath"),
            one("file_url", "fileUrl"),
            one("contains"),
            one("stream_text", "streamText"),
            one("read_byte_range", "readByteRange"),
            one("patch_text", "patchText"),
            one("delete_file", "deleteFile"),
            one("move_file", "moveFile"),
        ),
        note="Read/write/edit alone is not the oracle capability seam.",
    ),
    SurfaceCheck(
        "rust.fs-local.resolution-canonicalization.present",
        "crates/fs/fs-local/src/**/*.rs",
        required_any=(one("canonicalize", "realpath"),),
        note="Only a minimal positive signal for symlink/realpath identity.",
    ),
    SurfaceCheck(
        "rust.fs-local.atomic-write.present",
        "crates/fs/fs-local/src/**/*.rs",
        required_any=(one("tempdir", "staging"), one("sync_all", "sync"), one("persist_noclobber", "no_clobber", "link")),
        note="Does not prove atomicity; it only detects staging/no-clobber machinery.",
    ),
    SurfaceCheck(
        "rust.fs-local.concurrency.per-target",
        "crates/fs/fs-local/src/**/*.rs",
        required_any=(one("HashMap", "BTreeMap", "DashMap", "locks"),),
        note="A single Mutex<()> cannot express the oracle's per-target-key serialization.",
    ),
    SurfaceCheck(
        "rust.fs-local.watch-and-large-reads",
        "crates/fs/fs-local/src/**/*.rs",
        required_any=(one("watch"), one("stream_text", "streamText"), one("read_byte_range", "readByteRange")),
    ),
    SurfaceCheck(
        "rust.fs-observation-policy.implemented",
        "crates/fs/fs-observation-policy/src/**/*.rs",
        required_any=(one("write_intent", "write-intent"), one("edit_intent", "edit-intent"), one("delete_intent", "delete-intent"), one("observed")),
        forbidden_placeholder_paths=("crates/fs/fs-observation-policy/src/units/u112a/mod.rs",),
    ),
    SurfaceCheck(
        "rust.workspace-files.implemented",
        "crates/api/workspace-files/src/**/*.rs",
        required_any=(one("WorkspaceFiles", "workspace_files"), one("changes"), one("list"), one("search"), one("read_bytes", "readBytes")),
        forbidden_placeholder_paths=("crates/api/workspace-files/src/units/u008b/mod.rs",),
    ),
    SurfaceCheck(
        "rust.workspace-files.watch-feed-semantics",
        "crates/api/workspace-files/src/**/*.rs",
        required_any=(one("ready"), one("outside-workspace", "outside_workspace"), one("watch-unsupported", "watch_unsupported"), one("fs/observed", "observed")),
    ),
    SurfaceCheck(
        "rust.workspace-files.search-ignore-semantics",
        "crates/api/workspace-files/src/**/*.rs",
        required_any=(one("--no-config"), one("--files"), one("--no-ignore"), one("--hidden"), one(".git")),
    ),
    SurfaceCheck(
        "rust.ui-sidebar-files.directory-node.implemented",
        "crates/client/ui-sidebar-files/src/**/*.rs",
        required_any=(one("DirectoryNode", "directory_node"), one("ready"), one("change"), one("dirty"), one("refresh_tree", "refreshTree")),
        forbidden_placeholder_paths=("crates/client/ui-sidebar-files/src/units/u162b/mod.rs",),
    ),
    SurfaceCheck(
        "rust.ui-sidebar-files.search-preferences.implemented",
        "crates/client/ui-sidebar-files/src/**/*.rs",
        required_any=(one("node_modules"), one("respect_gitignore", "respectGitignore"), one("show_hidden", "showHidden")),
        forbidden_placeholder_paths=("crates/client/ui-sidebar-files/src/units/u162c/mod.rs",),
    ),
)


def read_lines(path: Path) -> list[str]:
    return path.read_text(encoding="utf-8").splitlines()


def validate_evidence(fixtures_path: Path, oracle_root: Path) -> list[dict[str, object]]:
    data = json.loads(fixtures_path.read_text(encoding="utf-8"))
    results: list[dict[str, object]] = []
    for fixture in data["fixtures"]:
        for index, evidence in enumerate(fixture.get("oracle_evidence", [])):
            rel = evidence["path"]
            start, end = evidence["lines"]
            quote = evidence["quote"]
            path = oracle_root / rel
            result: dict[str, object] = {
                "fixture": fixture["id"],
                "evidence_index": index,
                "path": rel,
                "lines": [start, end],
                "quote": quote,
            }
            if not path.is_file():
                result.update(status="fail", detail="oracle file missing")
            elif start < 1 or end < start:
                result.update(status="fail", detail="invalid line range")
            else:
                lines = read_lines(path)
                if end > len(lines):
                    result.update(status="fail", detail=f"line range past EOF ({len(lines)} lines)")
                else:
                    excerpt = "\n".join(lines[start - 1:end])
                    if quote in excerpt:
                        result.update(status="pass", detail="quote found in cited lines")
                    else:
                        result.update(status="fail", detail="quote not found in cited lines")
            results.append(result)
    return results


def iter_files(root: Path, pattern: str) -> Iterable[Path]:
    yield from sorted(path for path in root.glob(pattern) if path.is_file())


def scan_surface(rust_root: Path) -> list[dict[str, object]]:
    results: list[dict[str, object]] = []
    for check in SURFACE_CHECKS:
        files = list(iter_files(rust_root, check.crate_glob))
        text = "\n".join(path.read_text(encoding="utf-8", errors="replace") for path in files)
        missing_all = [token for token in check.required_all if token not in text]
        missing_any = [list(group) for group in check.required_any if not any(token in text for token in group)]
        placeholder_failures: list[str] = []
        placeholder = "Replace this placeholder with the Rust implementation owned by this unit."
        for rel in check.forbidden_placeholder_paths:
            path = rust_root / rel
            if path.is_file() and placeholder in path.read_text(encoding="utf-8", errors="replace"):
                placeholder_failures.append(rel)
        ok = not missing_all and not missing_any and not placeholder_failures
        results.append({
            "check_id": check.check_id,
            "status": "pass" if ok else "fail",
            "crate_glob": check.crate_glob,
            "files_scanned": [str(path.relative_to(rust_root)) for path in files],
            "missing_all_tokens": missing_all,
            "missing_any_token_groups": missing_any,
            "placeholder_files": placeholder_failures,
            "note": check.note,
        })
    return results


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--oracle-root", type=Path, default=DEFAULT_ORACLE)
    parser.add_argument("--rust-root", type=Path, default=DEFAULT_RUST)
    parser.add_argument("--fixtures", type=Path, default=FIXTURES)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--no-fail", action="store_true", help="always exit 0 after writing/printing the report")
    args = parser.parse_args(argv)

    report = {
        "schema_version": 1,
        "lane": "workspace-filewatch-fs-contract",
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "method": "compile-free static evidence and surface scan; not a behavioral test",
        "oracle_root": str(args.oracle_root),
        "rust_root": str(args.rust_root),
        "fixtures": str(args.fixtures),
        "evidence_checks": validate_evidence(args.fixtures, args.oracle_root),
        "surface_checks": scan_surface(args.rust_root),
    }
    evidence_failed = sum(1 for row in report["evidence_checks"] if row["status"] != "pass")
    surface_failed = sum(1 for row in report["surface_checks"] if row["status"] != "pass")
    report["summary"] = {
        "evidence_total": len(report["evidence_checks"]),
        "evidence_failed": evidence_failed,
        "surface_total": len(report["surface_checks"]),
        "surface_failed": surface_failed,
    }
    rendered = json.dumps(report, indent=2, ensure_ascii=False) + "\n"
    if args.output:
        args.output.write_text(rendered, encoding="utf-8")
    else:
        sys.stdout.write(rendered)
    if args.no_fail:
        return 0
    return 1 if evidence_failed or surface_failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
