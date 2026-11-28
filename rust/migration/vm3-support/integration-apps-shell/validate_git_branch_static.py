#!/usr/bin/env python3
"""Static Cargo integration validation for a git ref without checkout or compilation."""
from __future__ import annotations

import argparse
import io
import json
import re
import subprocess
import sys
import tarfile
import tomllib
from collections import defaultdict, deque
from pathlib import PurePosixPath
from typing import Any

APP_PREFIXES = ("apps/", "python/")
PLUGIN_APP_PREFIXES = (
    "apps/", "python/", "crates/boot/", "crates/bundle/",
    "crates/extensions/", "crates/preset/", "crates/vendor/",
)


def git_text(repo: str, ref: str, path: str) -> str | None:
    proc = subprocess.run(["git", "-C", repo, "show", f"{ref}:{path}"], capture_output=True)
    if proc.returncode != 0:
        return None
    return proc.stdout.decode("utf-8", errors="replace")


def load_ref_tree(repo: str, ref: str) -> dict[str, bytes]:
    proc = subprocess.run(["git", "-C", repo, "archive", ref, "rust"], capture_output=True)
    if proc.returncode != 0:
        raise RuntimeError(proc.stderr.decode("utf-8", errors="replace"))
    files: dict[str, bytes] = {}
    with tarfile.open(fileobj=io.BytesIO(proc.stdout), mode="r:") as tar:
        for member in tar.getmembers():
            if member.isfile():
                data = tar.extractfile(member)
                if data:
                    files[member.name] = data.read()
    return files


def parse_toml(data: bytes) -> dict[str, Any]:
    return tomllib.loads(data.decode("utf-8"))


def dep_items(manifest: dict[str, Any]):
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for key, raw in manifest.get(section, {}).items():
            yield key, raw if isinstance(raw, dict) else {"version": raw}, section
    targets = manifest.get("target", {})
    if isinstance(targets, dict):
        for target_name, target in targets.items():
            if not isinstance(target, dict):
                continue
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                for key, raw in target.get(section, {}).items():
                    yield key, raw if isinstance(raw, dict) else {"version": raw}, f"target.{target_name}.{section}"


def source_exists(files: dict[str, bytes], member: str, rel: str) -> bool:
    return f"rust/{member}/{rel}" in files


def target_state(files: dict[str, bytes], member: str, manifest: dict[str, Any]) -> tuple[list[str], list[str]]:
    existing, missing, explicit = [], [], False
    tables: list[tuple[str, Any]] = []
    if isinstance(manifest.get("lib"), dict):
        tables.append(("lib", [manifest["lib"]]))
    for table in ("bin", "test", "bench", "example"):
        value = manifest.get(table)
        if isinstance(value, list):
            tables.append((table, value))
    for table, entries in tables:
        for entry in entries:
            if not isinstance(entry, dict):
                continue
            explicit = True
            rel = entry.get("path") or ("src/lib.rs" if table == "lib" else "src/main.rs" if table == "bin" else None)
            if rel:
                (existing if source_exists(files, member, rel) else missing).append(rel)
    if not explicit:
        for rel in ("src/lib.rs", "src/main.rs"):
            if source_exists(files, member, rel):
                existing.append(rel)
    return sorted(set(existing)), sorted(set(missing))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", default="/Users/devin/repos/deepseek-harness-gpui")
    parser.add_argument("--ref", default="origin/devin/lane-plugin-apps-shell")
    parser.add_argument("--output")
    args = parser.parse_args()
    files = load_ref_tree(args.repo, args.ref)
    commit = subprocess.check_output(["git", "-C", args.repo, "rev-parse", args.ref], text=True).strip()
    root_toml = files.get("rust/Cargo.toml")
    if root_toml is None:
        raise RuntimeError("rust/Cargo.toml missing in ref")
    workspace = parse_toml(root_toml)
    members = [str(x) for x in workspace.get("workspace", {}).get("members", [])]
    records: dict[str, dict[str, Any]] = {}
    package_members: dict[str, list[str]] = defaultdict(list)
    problems = []
    warnings = []
    for member in members:
        manifest_data = files.get(f"rust/{member}/Cargo.toml")
        if manifest_data is None:
            problems.append({"kind": "missing_member_manifest", "member": member})
            continue
        try:
            manifest = parse_toml(manifest_data)
        except Exception as exc:
            problems.append({"kind": "manifest_parse_error", "member": member, "error": str(exc)})
            continue
        name = manifest.get("package", {}).get("name")
        if isinstance(name, str):
            package_members[name].append(member)
        targets, missing_targets = target_state(files, member, manifest)
        if not targets:
            problems.append({"kind": "no_rust_target_source", "member": member})
        for rel in missing_targets:
            problems.append({"kind": "missing_declared_target_file", "member": member, "path": rel})
        records[member] = {"manifest": manifest, "name": name, "targets": targets}
        units_mod = files.get(f"rust/{member}/src/units/mod.rs", b"").decode("utf-8", errors="replace")
        declared = set(re.findall(r"^\s*(?:pub\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", units_mod, re.M))
        prefix = f"rust/{member}/src/units/"
        dirs = sorted({path[len(prefix):].split("/", 1)[0] for path in files if path.startswith(prefix) and path.count("/") >= prefix.count("/") + 1})
        dirs = [x for x in dirs if f"{prefix}{x}/mod.rs" in files]
        missing_mods = sorted(set(declared) - set(dirs))
        undeclared = sorted(set(dirs) - declared)
        if missing_mods or undeclared:
            problems.append({"kind": "unit_module_mismatch", "member": member, "declared_missing": missing_mods, "undeclared": undeclared})
        placeholders = []
        for unit in dirs:
            mod = files.get(f"{prefix}{unit}/mod.rs", b"").decode("utf-8", errors="replace")
            if "Replace this placeholder with the Rust implementation" in mod:
                placeholders.append(unit)
        if placeholders:
            warnings.append({"kind": "placeholder_units", "member": member, "units": placeholders})

    for package, paths in sorted(package_members.items()):
        if len(paths) > 1:
            problems.append({"kind": "duplicate_package_name", "package": package, "members": sorted(paths)})

    member_set = set(members)
    focus_members = sorted(m for m in members if m.startswith(PLUGIN_APP_PREFIXES))
    focus_set = set(focus_members)
    edges = []
    for member, record in records.items():
        base = PurePosixPath("rust") / member
        dep_keys = set()
        for dep, spec, section in dep_items(record["manifest"]):
            dep_keys.add(dep)
            rel = spec.get("path")
            if not isinstance(rel, str):
                continue
            dep_member = str((base / rel)).replace("\\", "/")
            parts = []
            for part in PurePosixPath(dep_member).parts:
                if part == "..":
                    if parts: parts.pop()
                elif part != ".":
                    parts.append(part)
            dep_member = "/".join(parts)
            if dep_member.startswith("rust/"):
                dep_member = dep_member[5:]
            dep_manifest_data = files.get(f"rust/{dep_member}/Cargo.toml")
            if dep_manifest_data is None:
                problems.append({"kind": "bad_path_dependency", "member": member, "dependency": dep, "path": rel, "resolved_member": dep_member, "section": section})
                continue
            try:
                dep_manifest = parse_toml(dep_manifest_data)
            except Exception as exc:
                problems.append({"kind": "dependency_manifest_parse_error", "member": member, "dependency": dep, "error": str(exc)})
                continue
            expected = spec.get("package", dep)
            actual = dep_manifest.get("package", {}).get("name")
            if actual != expected:
                problems.append({"kind": "path_dependency_package_name_mismatch", "member": member, "dependency": dep, "expected": expected, "actual": actual, "resolved_member": dep_member})
            if dep_member not in member_set:
                problems.append({"kind": "path_dependency_not_workspace_member", "member": member, "dependency": dep, "resolved_member": dep_member})
            if member in focus_set and section == "dependencies":
                edges.append({"consumer": member, "provider": dep_member, "dependency": dep, "focus_edge": dep_member in focus_set})
        features = record["manifest"].get("features", {})
        if isinstance(features, dict):
            for feature, values in features.items():
                if not isinstance(values, list):
                    continue
                for value in values:
                    if isinstance(value, str) and value.startswith("dep:") and value[4:] not in dep_keys:
                        problems.append({"kind": "feature_reference_error", "member": member, "feature": feature, "reference": value})

    lock_packages = set()
    lock_data = files.get("rust/Cargo.lock")
    if lock_data:
        try:
            lock = parse_toml(lock_data)
            lock_packages = {p.get("name") for p in lock.get("package", []) if isinstance(p, dict) and isinstance(p.get("name"), str)}
        except Exception:
            pass
    workspace_names = set(package_members)

    providers = defaultdict(list)
    indegree = {m: 0 for m in focus_members}
    for edge in edges:
        if edge["focus_edge"]:
            providers[edge["provider"]].append(edge["consumer"])
            indegree[edge["consumer"]] += 1
    q = deque(sorted(m for m, d in indegree.items() if d == 0))
    topo = []
    while q:
        m = q.popleft(); topo.append(m)
        for consumer in sorted(providers.get(m, [])):
            indegree[consumer] -= 1
            if indegree[consumer] == 0: q.append(consumer)

    app_surfaces = []
    for member in sorted(m for m in records if m.startswith(APP_PREFIXES)):
        manifest = records[member]["manifest"]
        app_surfaces.append({
            "member": member,
            "package_name": records[member]["name"],
            "targets": records[member]["targets"],
            "dependencies": sorted({dep for dep, spec, section in dep_items(manifest) if section == "dependencies"}),
        })

    report = {
        "repo": args.repo,
        "ref": args.ref,
        "commit": commit,
        "member_count": len(members),
        "parsed_member_count": len(records),
        "summary": {
            "problem_count": len(problems),
            "warning_count": len(warnings),
            "placeholder_unit_members": len(warnings),
            "workspace_packages_missing_from_lock": len(workspace_names - lock_packages),
        },
        "problems": problems,
        "warnings": warnings,
        "workspace_packages_missing_from_lock": sorted(workspace_names - lock_packages),
        "app_surfaces": app_surfaces,
        "cargo_focus_edges": sorted(edges, key=lambda x: (x["provider"], x["consumer"])),
        "cargo_provider_first_order": topo,
        "cargo_unordered_or_cyclic": sorted(focus_set - set(topo)),
    }
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        with open(args.output, "w", encoding="utf-8") as fh: fh.write(text)
    else:
        print(text, end="")
    return 1 if problems else 0

if __name__ == "__main__":
    sys.exit(main())
