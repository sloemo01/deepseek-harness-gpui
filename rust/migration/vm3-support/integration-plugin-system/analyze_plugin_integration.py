#!/usr/bin/env python3
"""Read-only plugin-system branch inventory and static integration checks.

This script intentionally does not compile Rust or mutate git. It inspects branch
refs through `git show`/`git diff` and validates text-level module/manifest facts.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from pathlib import Path, PurePosixPath
from typing import Any

PLUGIN_TERMS = re.compile(
    r"(^|/)(apps|vendor)/(cli|desktop|desktop-host|desktop-publisher|plugin-market-generator|web|cordis|cosmokit|group|hmr|include|loader|logger-console|schemastery|timer)(/|$)"
    r"|packages/(boot|bundle|preset)/(app-boot|cmdline|config-editor|hmr|plugin-manager|plugin-market|acp-app|base|headless|sdk-app|sdk-minimal|web-app|agent-preset|agent-preset-registry|persona)(/|$)"
    r"|packages/(client/modules|client/ui-plugin-manager|client/ui-plugin-market|client/ui-plugin-recommendations|extensions/plugin-recommendations|extensions/creation-recommendations|extensions/cordis-host-runner|extensions/cordis-client-runner|extensions/tool-cordis|extensions/ui-cordis|host/plugin-inventory|llm/plugin-package-inventory-deepseek|util/official-bundles|util/plugin-detail|util/plugin-market-index)(/|$)"
)

DSH_USE_RE = re.compile(r"\b(dsh_[a-z0-9_]+)::")
MOD_RE = re.compile(r"^\s*(?:pub\s+)?mod\s+([a-zA-Z0-9_]+)\s*;", re.MULTILINE)
INCLUDE_CONCAT_RE = re.compile(
    r"include_str!\s*\(\s*concat!\s*\(\s*env!\s*\(\s*\"CARGO_MANIFEST_DIR\"\s*\)\s*,\s*\"([^\"]+)\"",
    re.DOTALL,
)
INCLUDE_RELATIVE_RE = re.compile(r"include_str!\s*\(\s*\"([^\"]+)\"\s*\)", re.DOTALL)
PLACEHOLDER_RE = re.compile(r"Replace this placeholder with the Rust implementation owned by this unit")


def run_git(repo: Path, args: list[str], *, check: bool = True) -> str:
    proc = subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if check and proc.returncode:
        raise RuntimeError(f"git {' '.join(args)} failed: {proc.stderr.strip()}")
    return proc.stdout


def git_show(repo: Path, ref: str, path: str) -> str | None:
    proc = subprocess.run(
        ["git", "-C", str(repo), "show", f"{ref}:{path}"],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return proc.stdout if proc.returncode == 0 else None


def list_tree(repo: Path, ref: str, prefix: str) -> list[str]:
    out = run_git(repo, ["ls-tree", "-r", "--name-only", ref, "--", prefix])
    return [line for line in out.splitlines() if line]


def load_json(path: Path) -> Any:
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def package_rows(ownership_dir: Path) -> tuple[dict[str, list[dict[str, Any]]], dict[str, list[str]]]:
    """Return target-path package metadata and target-scope owners."""
    packages_by_target: dict[str, list[dict[str, Any]]] = defaultdict(list)
    owners_by_scope: dict[str, list[str]] = defaultdict(list)

    lanes = load_json(ownership_dir / "lanes.json")["lanes"]
    for lane in lanes:
        for package in lane.get("packages", []):
            row = dict(package)
            row["owner_lane"] = lane["lane"]
            row["owner_kind"] = "broad"
            packages_by_target[package["target"]].append(row)
            owners_by_scope[package["target_scope"]].append(lane["lane"])

    assignments = load_json(ownership_dir / "shared-support-assignments.json")
    for support_lane, data in assignments.items():
        for package in data.get("packages", []):
            row = dict(package)
            row["owner_lane"] = support_lane
            row["owner_kind"] = "support"
            packages_by_target[package["target"]].append(row)
            owners_by_scope[package["target_scope"]].append(support_lane)
    return packages_by_target, owners_by_scope


def branch_names(repo: Path) -> list[str]:
    out = run_git(repo, ["for-each-ref", "--format=%(refname:short)", "refs/remotes/origin/devin"])
    return sorted(line.strip() for line in out.splitlines() if line.strip())


def parse_name_status(diff: str) -> list[dict[str, str]]:
    rows = []
    for line in diff.splitlines():
        if not line:
            continue
        parts = line.split("\t")
        if len(parts) >= 2:
            rows.append({"status": parts[0], "path": parts[1]})
    return rows


def line_numbered_matches(text: str, regex: re.Pattern[str]) -> list[tuple[int, str, re.Match[str]]]:
    rows = []
    pos = 0
    for line_no, line in enumerate(text.splitlines(keepends=True), 1):
        for match in regex.finditer(line):
            rows.append((line_no, line.rstrip("\n"), match))
        pos += len(line)
    # Multi-line include_str! concat is handled separately over the whole text.
    return rows


def flatten_dependency_names(manifest: dict[str, Any]) -> set[str]:
    names: set[str] = set()
    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
        value = manifest.get(key)
        if isinstance(value, dict):
            names.update(value)
    target = manifest.get("target")
    if isinstance(target, dict):
        for target_table in target.values():
            if isinstance(target_table, dict):
                for key in ("dependencies", "dev-dependencies", "build-dependencies"):
                    value = target_table.get(key)
                    if isinstance(value, dict):
                        names.update(value)
    return names


def external_dependency_names(manifest: dict[str, Any]) -> dict[str, dict[str, Any]]:
    deps: dict[str, dict[str, Any]] = {}
    def add(table: dict[str, Any], section: str) -> None:
        for name, spec in table.items():
            if name.startswith("dsh-") or name == "dsh-prelude":
                continue
            deps.setdefault(name, {"sections": set(), "spec": spec})["sections"].add(section)
    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
        value = manifest.get(key)
        if isinstance(value, dict):
            add(value, key)
    target = manifest.get("target")
    if isinstance(target, dict):
        for target_name, target_table in target.items():
            if isinstance(target_table, dict):
                for key in ("dependencies", "dev-dependencies", "build-dependencies"):
                    value = target_table.get(key)
                    if isinstance(value, dict):
                        before = len(deps)
                        add(value, f"target.{target_name}.{key}")
                        # annotate target-specific names added by this table
                        for name in value:
                            if name in deps:
                                deps[name]["sections"].add(f"target.{target_name}.{key}")
    return deps


def resolve_include(manifest_dir: str, suffix: str) -> str:
    # suffix begins with '/', but is relative after the manifest-dir concatenation.
    parts: list[str] = []
    for part in (manifest_dir + "/" + suffix).split("/"):
        if part in ("", "."):
            continue
        if part == "..":
            if parts:
                parts.pop()
        else:
            parts.append(part)
    return "/".join(parts)


def scan_crate(repo: Path, ref: str, crate_path: str, checkout_root: Path, unit_filter: set[str] | None = None) -> dict[str, Any]:
    manifest_text = git_show(repo, ref, f"{crate_path}/Cargo.toml")
    result: dict[str, Any] = {
        "crate_path": crate_path,
        "manifest_present": manifest_text is not None,
        "missing_internal_dependencies": [],
        "missing_module_files": [],
        "include_str_missing_files": [],
        "include_str_verified_files": [],
        "external_dependencies_absent_from_lockfile": [],
        "root_exports": {},
    }
    if manifest_text is None:
        return result
    manifest = tomllib.loads(manifest_text)
    package_name = manifest.get("package", {}).get("name", "")
    package_underscore = package_name.replace("-", "_")
    dependency_names = {name.replace("-", "_") for name in flatten_dependency_names(manifest)}

    files = list_tree(repo, ref, crate_path)
    file_set = set(files)
    rust_files = [path for path in files if path.endswith(".rs")]
    if unit_filter is not None:
        def wanted(path: str) -> bool:
            parts = PurePosixPath(path).parts
            unit = next((part for part in parts if re.fullmatch(r"u[0-9a-f]+", part)), None)
            return unit in unit_filter or path.endswith("/src/lib.rs") or path.endswith("/src/units/mod.rs")
        rust_files = [path for path in rust_files if wanted(path)]
    lock_text = git_show(repo, ref, "rust/Cargo.lock") or ""
    locked_names = set(re.findall(r'^name = "([^"]+)"$', lock_text, re.MULTILINE))

    ext = external_dependency_names(manifest)
    missing_lock = []
    for name, info in sorted(ext.items()):
        spec = info["spec"]
        workspace = isinstance(spec, dict) and spec.get("workspace") is True
        # Workspace dependency versions are resolved in the root manifest; absence from
        # the tracked lock is still integration-relevant when a branch adds the edge.
        if name not in locked_names and not workspace:
            missing_lock.append({
                "name": name,
                "sections": sorted(info["sections"]),
                "spec": spec if isinstance(spec, str) else str(spec),
            })
    result["external_dependencies_absent_from_lockfile"] = missing_lock

    lib_text = git_show(repo, ref, f"{crate_path}/src/lib.rs")
    units_text = git_show(repo, ref, f"{crate_path}/src/units/mod.rs")
    if lib_text is not None:
        result["root_exports"] = {
            "lib_rs_path": f"{crate_path}/src/lib.rs",
            "exports_units": "pub mod units;" in lib_text,
            "units_mod_present": units_text is not None,
            "unit_modules_exported": sorted(re.findall(r"^\s*pub mod (u[0-9a-f]+);", units_text or "", re.MULTILINE)),
            "non_units_pub_items": [
                line.strip()
                for line in lib_text.splitlines()
                if line.strip().startswith("pub ") and "pub mod units;" not in line
            ],
        }

    missing_internal: dict[tuple[str, str], dict[str, Any]] = {}
    missing_modules: list[dict[str, Any]] = []
    include_missing: list[dict[str, Any]] = []
    include_verified: list[dict[str, Any]] = []

    for path in rust_files:
        text = git_show(repo, ref, path)
        if text is None:
            continue
        for line_no, line in enumerate(text.splitlines(), 1):
            for match in DSH_USE_RE.finditer(line):
                used = match.group(1)
                if used != package_underscore and used not in dependency_names:
                    key = (path, used)
                    missing_internal.setdefault(key, {
                        "file": path,
                        "used_crate": used,
                        "expected_dependency": used.replace("_", "-"),
                        "lines": [],
                    })["lines"].append({"line": line_no, "text": line.strip()})
            # Module declarations are line-local in this migration layout.
            mod_match = re.match(r"^\s*(?:pub\s+)?mod\s+([a-zA-Z0-9_]+)\s*;", line)
            if mod_match and path.endswith("mod.rs"):
                module = mod_match.group(1)
                parent = str(PurePosixPath(path).parent)
                if f"{parent}/{module}.rs" not in file_set and f"{parent}/{module}/mod.rs" not in file_set:
                    missing_modules.append({
                        "file": path,
                        "line": line_no,
                        "module": module,
                        "expected_one_of": [f"{parent}/{module}.rs", f"{parent}/{module}/mod.rs"],
                    })
        include_matches = []
        for match in INCLUDE_CONCAT_RE.finditer(text):
            include_matches.append((match, resolve_include(crate_path, match.group(1)), match.group(1)))
        for match in INCLUDE_RELATIVE_RE.finditer(text):
            include_matches.append((match, resolve_include(str(PurePosixPath(path).parent), match.group(1)), match.group(1)))
        for match, resolved, source_text in include_matches:
            line_no = text[: match.start()].count("\n") + 1
            row = {
                "file": path,
                "line": line_no,
                "suffix": source_text,
                "resolved_path": resolved,
            }
            # The TS oracle files are not branch-specific unless the branch edits them;
            # verify against the supplied read-only checkout filesystem.
            if (checkout_root / resolved).is_file():
                include_verified.append(row)
            else:
                include_missing.append(row)

    result["missing_internal_dependencies"] = sorted(missing_internal.values(), key=lambda x: (x["file"], x["used_crate"]))
    result["missing_module_files"] = missing_modules
    result["include_str_missing_files"] = include_missing
    result["include_str_verified_files"] = include_verified
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", type=Path, default=Path("/Users/devin/repos/deepseek-harness-gpui"))
    parser.add_argument("--ownership-dir", type=Path, default=Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ownership"))
    parser.add_argument("--base", default="main")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()

    repo = args.repo.resolve()
    packages_by_target, owners_by_scope = package_rows(args.ownership_dir)
    branches = branch_names(repo)
    plugin_targets = sorted(
        target for target, rows in packages_by_target.items() if any(PLUGIN_TERMS.search(row["source"]) for row in rows)
    )
    # The canonical Rust runtime is not in the migration package rows but is the
    # integration substrate used by the loader branch.
    if (repo / "rust/crates/cordis/Cargo.toml").is_file() and "rust/crates/cordis" not in plugin_targets:
        plugin_targets.insert(0, "rust/crates/cordis")

    branch_rows: list[dict[str, Any]] = []
    file_owners: dict[str, list[str]] = defaultdict(list)
    for branch in branches:
        commit = run_git(repo, ["rev-parse", "--short", branch]).strip()
        commit_date = run_git(repo, ["show", "-s", "--format=%cI", branch]).strip()
        diff_text = run_git(repo, ["diff", "--name-status", f"{args.base}...{branch}", "--", "rust"])
        changes = parse_name_status(diff_text)
        for change in changes:
            file_owners[change["path"]].append(branch)
        plugin_changes = []
        for change in changes:
            path = change["path"]
            crate = next((target for target in plugin_targets if path == target or path.startswith(target + "/")), None)
            if crate or path in {"rust/Cargo.lock", "rust/migration/lanes.json"}:
                plugin_changes.append({
                    **change,
                    "crate_path": crate,
                    "unit": next((part for part in PurePosixPath(path).parts if re.fullmatch(r"u[0-9a-f]+", part)), None),
                    "kind": "manifest" if path.endswith("Cargo.toml") else "lockfile" if path.endswith("Cargo.lock") else "migration-map" if path == "rust/migration/lanes.json" else "rust-source" if path.endswith(".rs") else "other",
                })
        missing_added_module_exports = []
        for change in changes:
            path = change["path"]
            if change["status"] != "A" or not path.endswith(".rs") or path.endswith(("/mod.rs", "/lib.rs", "/main.rs")):
                continue
            parent = str(PurePosixPath(path).parent)
            stem = PurePosixPath(path).name[:-3]
            parent_mod_path = f"{parent}/mod.rs"
            parent_mod = git_show(repo, branch, parent_mod_path) or ""
            if not re.search(r"^\s*(?:pub\s+)?mod\s+" + re.escape(stem) + r"\s*;", parent_mod, re.MULTILINE):
                missing_added_module_exports.append({
                    "file": path,
                    "parent_mod": parent_mod_path,
                    "missing_declaration": f"mod {stem}; or pub mod {stem};",
                })
        branch_rows.append({
            "branch": branch,
            "commit": commit,
            "commit_date": commit_date,
            "changed_rust_file_count": len(changes),
            "plugin_system_changed_files": plugin_changes,
            "missing_added_module_exports": missing_added_module_exports,
            "changed_manifests": sorted(row["path"] for row in changes if row["path"].endswith("Cargo.toml")),
            "changed_units": sorted({part for row in changes for part in PurePosixPath(row["path"]).parts if re.fullmatch(r"u[0-9a-f]+", part)}),
            "touches_lockfile": any(row["path"] == "rust/Cargo.lock" for row in changes),
            "touches_migration_lanes": any(row["path"] == "rust/migration/lanes.json" for row in changes),
        })

    overlaps = {
        path: sorted(owners)
        for path, owners in sorted(file_owners.items())
        if len(owners) > 1
    }

    # Scan branches that touch plugin-system files plus main. Scans are crate-wide
    # because integration compiles crates, not only changed files.
    scan_refs = [args.base] + [row["branch"] for row in branch_rows if row["plugin_system_changed_files"]]
    crate_scans: dict[str, dict[str, Any]] = {}
    branch_by_name = {row["branch"]: row for row in branch_rows}
    for ref in scan_refs:
        crate_scans[ref] = {}
        if ref == args.base:
            # Main is scanned only for the hand-written canonical runtime substrate;
            # migration placeholders are reported separately below.
            targets_with_units = {"rust/crates/cordis": None}
        else:
            targets_with_units = {}
            for change in branch_by_name[ref]["plugin_system_changed_files"]:
                crate = change.get("crate_path")
                if not crate:
                    continue
                units = targets_with_units.setdefault(crate, set())
                if change.get("unit"):
                    units.add(change["unit"])
        for target, units in targets_with_units.items():
            if git_show(repo, ref, f"{target}/Cargo.toml") is not None:
                crate_scans[ref][target] = scan_crate(repo, ref, target, repo, units)

    # Placeholder status for migration-owned scopes at each scan ref.
    scope_rows = sorted(set((row["target_scope"], row["target"], row["source"]) for rows in packages_by_target.values() for row in rows if row["target"] in plugin_targets))
    placeholder_status: dict[str, list[dict[str, Any]]] = {}
    for ref in scan_refs:
        rows = []
        for scope, target, source in scope_rows:
            mod_path = f"{scope}/mod.rs"
            text = git_show(repo, ref, mod_path)
            rows.append({
                "target_scope": scope,
                "crate_path": target,
                "source_package": source,
                "mod_path": mod_path,
                "present": text is not None,
                "placeholder": bool(text and PLACEHOLDER_RE.search(text)),
                "owners": sorted(set(owners_by_scope.get(scope, []))),
            })
        placeholder_status[ref] = rows

    report = {
        "schema_version": 1,
        "generated_by": "analyze_plugin_integration.py",
        "repository": str(repo),
        "base_ref": args.base,
        "read_only": True,
        "branches": branch_rows,
        "plugin_targets": plugin_targets,
        "visible_file_overlaps": overlaps,
        "crate_scans": crate_scans,
        "placeholder_status": placeholder_status,
        "notes": [
            "Branches absent from refs/remotes/origin/devin are represented only through ownership metadata, not invented as git refs.",
            "missing_internal_dependencies is a text scan of dsh_* crate references in branch-touched unit files compared with Cargo.toml dependency keys; it does not replace cargo check.",
            "external_dependencies_absent_from_lockfile is a lockfile consistency signal for non-workspace external dependencies; cargo may update the lock when not run with --locked.",
        ],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps({
        "output": str(args.output),
        "branches": len(branch_rows),
        "plugin_targets": len(plugin_targets),
        "visible_overlap_files": len(overlaps),
    }, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
