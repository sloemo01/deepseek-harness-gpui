#!/usr/bin/env python3
"""Static integration validator for the Rust/GPUI migration workspace.

Read-only: parses Cargo/TOML and migration metadata without invoking cargo or rustc.
The report separates definite manifest/target problems from integration-risk inference.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import tomllib
from collections import defaultdict, deque
from pathlib import Path
from typing import Any

APP_MEMBER_PREFIXES = ("apps/", "python/", "migration/validation")
PLUGIN_APP_PREFIXES = (
    "apps/", "python/", "crates/boot/", "crates/bundle/", "crates/extensions/",
    "crates/preset/", "crates/vendor/", "migration/validation",
)


def load_toml(path: Path) -> tuple[dict[str, Any] | None, str | None]:
    try:
        with path.open("rb") as fh:
            return tomllib.load(fh), None
    except Exception as exc:  # report parse failure; do not hide it behind typing
        return None, f"{type(exc).__name__}: {exc}"


def as_list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


def dependency_items(manifest: dict[str, Any]) -> list[tuple[str, dict[str, Any], str]]:
    """Return (dependency key, normalized spec, section) for all dependency sections."""
    out: list[tuple[str, dict[str, Any], str]] = []
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for key, raw in manifest.get(section, {}).items():
            spec = raw if isinstance(raw, dict) else {"version": raw}
            out.append((key, spec, section))
    target = manifest.get("target", {})
    if isinstance(target, dict):
        for target_name, target_spec in target.items():
            if not isinstance(target_spec, dict):
                continue
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                for key, raw in target_spec.get(section, {}).items():
                    spec = raw if isinstance(raw, dict) else {"version": raw}
                    out.append((key, spec, f"target.{target_name}.{section}"))
    return out


def target_files(member_dir: Path, manifest: dict[str, Any]) -> tuple[list[str], list[str]]:
    """Return existing target source files and missing explicitly declared target files."""
    existing: list[str] = []
    missing: list[str] = []
    explicit = False
    for table, default in (("lib", "src/lib.rs"), ("bin", "src/main.rs"), ("test", None), ("bench", None), ("example", None)):
        entries = manifest.get(table)
        if table in ("lib",) and isinstance(entries, dict):
            entries = [entries]
        if not isinstance(entries, list):
            continue
        for entry in entries:
            if not isinstance(entry, dict):
                continue
            explicit = True
            rel = entry.get("path") or default
            if rel:
                if (member_dir / rel).is_file():
                    existing.append(rel)
                else:
                    missing.append(rel)
    if not explicit:
        for rel in ("src/lib.rs", "src/main.rs"):
            if (member_dir / rel).is_file():
                existing.append(rel)
    elif not existing and not missing:
        # Explicit target tables with no paths fall back to defaults; this case is unlikely.
        for rel in ("src/lib.rs", "src/main.rs"):
            if (member_dir / rel).is_file():
                existing.append(rel)
    return sorted(set(existing)), sorted(set(missing))


def mod_declarations(rs_file: Path) -> set[str]:
    try:
        text = rs_file.read_text(encoding="utf-8")
    except Exception:
        return set()
    # Matches plain `pub mod x;`/`mod x;`; adequate for generated unit mod.rs files.
    return set(re.findall(r"^\s*(?:pub\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", text, re.M))


def unit_dirs(src_dir: Path) -> set[str]:
    units = src_dir / "units"
    if not units.is_dir():
        return set()
    return {p.name for p in units.iterdir() if p.is_dir() and (p / "mod.rs").is_file()}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default="/Users/devin/repos/deepseek-harness-gpui", help="repository checkout root")
    parser.add_argument("--output", help="write JSON report here")
    args = parser.parse_args()
    root = Path(args.root).resolve()
    rust = root / "rust"
    workspace_path = rust / "Cargo.toml"
    workspace, workspace_error = load_toml(workspace_path)
    problems: list[dict[str, Any]] = []
    warnings: list[dict[str, Any]] = []
    if workspace is None:
        print(json.dumps({"error": f"cannot parse {workspace_path}: {workspace_error}"}, indent=2))
        return 2

    members = [str(x) for x in as_list(workspace.get("workspace", {}).get("members", []))]
    member_records: dict[str, dict[str, Any]] = {}
    package_to_members: dict[str, list[str]] = defaultdict(list)
    missing_member_dirs: list[str] = []
    missing_manifests: list[str] = []
    manifest_parse_errors: list[dict[str, str]] = []
    no_target_members: list[str] = []
    missing_target_files: list[dict[str, Any]] = []
    empty_unit_shells: list[dict[str, Any]] = []

    for member in members:
        member_dir = rust / member
        if not member_dir.is_dir():
            missing_member_dirs.append(member)
            continue
        manifest_path = member_dir / "Cargo.toml"
        if not manifest_path.is_file():
            missing_manifests.append(member)
            continue
        manifest, error = load_toml(manifest_path)
        if manifest is None:
            manifest_parse_errors.append({"member": member, "error": error or "unknown"})
            continue
        package = manifest.get("package", {})
        name = package.get("name")
        if isinstance(name, str):
            package_to_members[name].append(member)
        existing_targets, missing_targets = target_files(member_dir, manifest)
        if not existing_targets:
            no_target_members.append(member)
        if missing_targets:
            missing_target_files.append({"member": member, "missing": missing_targets})
        declarations = mod_declarations(member_dir / "src" / "units" / "mod.rs")
        dirs = unit_dirs(member_dir / "src")
        undeclared = sorted(dirs - declarations)
        declared_missing = sorted(declarations - dirs) if dirs or declarations else []
        if dirs or declarations or undeclared or declared_missing:
            empty_unit_shells.append({
                "member": member,
                "unit_dirs": len(dirs),
                "declared_units": len(declarations),
                "undeclared_unit_dirs": undeclared,
                "declared_missing_unit_dirs": declared_missing,
            })
        member_records[member] = {
            "path": member,
            "manifest": manifest,
            "manifest_path": str(manifest_path.relative_to(root)),
            "package_name": name,
            "targets": existing_targets,
            "unit_dirs": sorted(dirs),
            "unit_declarations": sorted(declarations),
        }

    duplicate_package_names = {
        name: paths for name, paths in sorted(package_to_members.items()) if len(paths) > 1
    }

    member_set = set(members)
    bad_path_dependencies: list[dict[str, Any]] = []
    package_name_mismatches: list[dict[str, Any]] = []
    nonmember_path_dependencies: list[dict[str, Any]] = []
    for member, record in member_records.items():
        manifest = record["manifest"]
        member_dir = rust / member
        for dep_key, spec, section in dependency_items(manifest):
            rel = spec.get("path")
            if not isinstance(rel, str):
                continue
            dep_dir = (member_dir / rel).resolve()
            try:
                dep_member = str(dep_dir.relative_to(rust)).replace("\\", "/")
            except ValueError:
                bad_path_dependencies.append({
                    "member": member,
                    "dependency": dep_key,
                    "section": section,
                    "path": rel,
                    "problem": "path escapes rust workspace",
                })
                continue
            dep_manifest_path = dep_dir / "Cargo.toml"
            if not dep_manifest_path.is_file():
                bad_path_dependencies.append({
                    "member": member,
                    "dependency": dep_key,
                    "section": section,
                    "path": rel,
                    "problem": "dependency Cargo.toml missing",
                    "resolved_member": dep_member,
                })
                continue
            dep_manifest, error = load_toml(dep_manifest_path)
            if dep_manifest is None:
                bad_path_dependencies.append({
                    "member": member,
                    "dependency": dep_key,
                    "section": section,
                    "path": rel,
                    "problem": f"dependency manifest parse error: {error}",
                    "resolved_member": dep_member,
                })
                continue
            actual_name = dep_manifest.get("package", {}).get("name")
            expected_name = spec.get("package", dep_key)
            if actual_name != expected_name:
                package_name_mismatches.append({
                    "member": member,
                    "dependency": dep_key,
                    "expected_package": expected_name,
                    "actual_package": actual_name,
                    "section": section,
                    "resolved_member": dep_member,
                })
            if dep_member not in member_set:
                nonmember_path_dependencies.append({
                    "member": member,
                    "dependency": dep_key,
                    "section": section,
                    "resolved_member": dep_member,
                })

    # Validate optional dependency feature references in [features]. This catches direct dep:
    # references to dependencies absent from all sections. It intentionally does not evaluate
    # crate-to-crate transitive features.
    feature_reference_errors: list[dict[str, Any]] = []
    for member, record in member_records.items():
        manifest = record["manifest"]
        dep_keys = {key for key, _, _ in dependency_items(manifest)}
        features = manifest.get("features", {})
        if not isinstance(features, dict):
            continue
        for feature, values in features.items():
            for value in as_list(values):
                if not isinstance(value, str) or not value.startswith("dep:"):
                    continue
                dep = value[4:]
                if dep not in dep_keys:
                    feature_reference_errors.append({
                        "member": member,
                        "feature": feature,
                        "reference": value,
                        "problem": "dep: reference has no dependency in this manifest",
                    })

    # Compare lock packages to workspace package names as a stale-lockfile signal only.
    lock_path = rust / "Cargo.lock"
    lock_package_names: set[str] = set()
    lock_error = None
    if lock_path.is_file():
        lock, lock_error = load_toml(lock_path)
        if lock:
            lock_package_names = {
                p.get("name") for p in as_list(lock.get("package")) if isinstance(p, dict)
            }
            lock_package_names = {x for x in lock_package_names if isinstance(x, str)}
    workspace_package_names = set(package_to_members)
    lock_comparison = {
        "lock_readable": lock_error is None and lock_path.is_file(),
        "workspace_packages_missing_from_lock": sorted(workspace_package_names - lock_package_names),
        "lock_package_count": len(lock_package_names),
        "workspace_package_count": len(workspace_package_names),
    }

    # Focused integration graph: only plugin/apps/shell branch members.
    focus_members = sorted(m for m in member_records if m.startswith(PLUGIN_APP_PREFIXES))
    edges = []
    for member in focus_members:
        record = member_records[member]
        for dep_key, spec, section in dependency_items(record["manifest"]):
            if section != "dependencies":
                continue
            rel = spec.get("path")
            if not isinstance(rel, str):
                continue
            dep_dir = (rust / member / rel).resolve()
            try:
                dep_member = str(dep_dir.relative_to(rust)).replace("\\", "/")
            except ValueError:
                continue
            if dep_member in member_records:
                edges.append({
                    "from": member,
                    "to": dep_member,
                    "dependency": dep_key,
                    "focus_edge": dep_member in focus_members,
                })
    indegree = {m: 0 for m in focus_members}
    outgoing: dict[str, list[str]] = defaultdict(list)
    for edge in edges:
        if edge["focus_edge"]:
            indegree[edge["to"]] += 1
            outgoing[edge["from"]].append(edge["to"])
    layers: list[list[str]] = []
    remaining = set(focus_members)
    ready = deque(sorted(m for m in remaining if indegree[m] == 0))
    indeg = dict(indegree)
    while ready:
        layer = []
        while ready:
            m = ready.popleft()
            if m not in remaining:
                continue
            remaining.remove(m)
            layer.append(m)
            for target in outgoing.get(m, []):
                # Correct direction: `from` depends on `to`, so `to` must compile first.
                pass
        # The edge direction above is consumer -> provider. Build reverse dependency order below.
        if layer:
            layers.append(sorted(layer))
        else:
            break
        # Recompute in a simple provider-first loop rather than relying on queue mutation.
        break
    # Deterministic provider-first topological order.
    consumers: dict[str, list[str]] = defaultdict(list)
    provider_indegree = {m: 0 for m in focus_members}
    for edge in edges:
        if edge["focus_edge"]:
            provider = edge["to"]
            consumer = edge["from"]
            consumers[provider].append(consumer)
            provider_indegree[consumer] += 1
    topo: list[str] = []
    q = deque(sorted(m for m, deg in provider_indegree.items() if deg == 0))
    while q:
        provider = q.popleft()
        topo.append(provider)
        for consumer in sorted(consumers.get(provider, [])):
            provider_indegree[consumer] -= 1
            if provider_indegree[consumer] == 0:
                q.append(consumer)
    topo_remaining = sorted(set(focus_members) - set(topo))

    # App binary/package surface summary.
    app_surfaces = []
    for member in sorted(m for m in member_records if m.startswith(("apps/", "python/"))):
        rec = member_records[member]
        manifest = rec["manifest"]
        package = manifest.get("package", {})
        bins = []
        for entry in as_list(manifest.get("bin")):
            if isinstance(entry, dict):
                bins.append({"name": entry.get("name"), "path": entry.get("path")})
        app_surfaces.append({
            "member": member,
            "package_name": package.get("name"),
            "targets": rec["targets"],
            "bins": bins,
            "unit_dirs": rec["unit_dirs"],
            "dependencies": [
                {"key": key, "path": spec.get("path"), "section": section}
                for key, spec, section in dependency_items(manifest)
                if section == "dependencies"
            ],
        })

    for item in missing_member_dirs:
        problems.append({"severity": "blocker", "kind": "missing_workspace_member_dir", "member": item})
    for item in missing_manifests:
        problems.append({"severity": "blocker", "kind": "missing_workspace_member_manifest", "member": item})
    for item in manifest_parse_errors:
        problems.append({"severity": "blocker", "kind": "manifest_parse_error", **item})
    for name, paths in duplicate_package_names.items():
        problems.append({"severity": "blocker", "kind": "duplicate_package_name", "package": name, "members": paths})
    for item in bad_path_dependencies:
        problems.append({"severity": "blocker", "kind": "bad_path_dependency", **item})
    for item in package_name_mismatches:
        problems.append({"severity": "blocker", "kind": "path_dependency_package_name_mismatch", **item})
    for item in nonmember_path_dependencies:
        problems.append({"severity": "blocker", "kind": "path_dependency_not_workspace_member", **item})
    for item in feature_reference_errors:
        problems.append({"severity": "blocker", "kind": "feature_reference_error", **item})
    for item in missing_target_files:
        problems.append({"severity": "blocker", "kind": "missing_declared_target_file", **item})
    for item in no_target_members:
        problems.append({"severity": "blocker", "kind": "no_rust_target_source", "member": item})
    for rec in empty_unit_shells:
        if rec["undeclared_unit_dirs"] or rec["declared_missing_unit_dirs"]:
            problems.append({"severity": "blocker", "kind": "unit_module_mismatch", **rec})
        elif rec["unit_dirs"]:
            warnings.append({"severity": "risk", "kind": "unit_shell_present", **rec})

    report = {
        "root": str(root),
        "workspace": str(workspace_path.relative_to(root)),
        "member_count": len(members),
        "parsed_member_count": len(member_records),
        "summary": {
            "blocker_count": len(problems),
            "warning_count": len(warnings),
            "missing_member_dirs": len(missing_member_dirs),
            "missing_manifests": len(missing_manifests),
            "duplicate_package_name_groups": len(duplicate_package_names),
            "bad_path_dependencies": len(bad_path_dependencies),
            "package_name_mismatches": len(package_name_mismatches),
            "feature_reference_errors": len(feature_reference_errors),
            "members_without_targets": len(no_target_members),
        },
        "problems": problems,
        "warnings": warnings,
        "lock_comparison": lock_comparison,
        "app_surfaces": app_surfaces,
        "integration_focus": {
            "member_count": len(focus_members),
            "members": focus_members,
            "cargo_path_edges": edges,
            "provider_first_topological_order": topo,
            "unordered_or_cyclic_members": topo_remaining,
        },
    }
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    else:
        print(text, end="")
    return 1 if problems else 0

if __name__ == "__main__":
    sys.exit(main())
