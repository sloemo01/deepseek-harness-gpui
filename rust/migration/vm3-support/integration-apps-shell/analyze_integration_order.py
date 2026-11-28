#!/usr/bin/env python3
"""Build a read-only integration-order report for the plugin/apps/shell branch.

Inputs are the copied ownership map and the TypeScript oracle package manifests.
No repository files are mutated.
"""
from __future__ import annotations

import argparse
import json
from collections import defaultdict, deque
from pathlib import Path
from typing import Any

FOCUS_LANE = "plugin-apps-shell"


def load_json(path: Path) -> Any:
    with path.open(encoding="utf-8") as fh:
        return json.load(fh)


def package_manifest(root: Path, source: str) -> dict[str, Any] | None:
    path = root / source / "package.json"
    if not path.is_file():
        return None
    return load_json(path)


def dep_names(manifest: dict[str, Any] | None) -> dict[str, list[str]]:
    if manifest is None:
        return {"dependencies": [], "peerDependencies": [], "devDependencies": []}
    return {
        section: sorted((manifest.get(section) or {}).keys())
        for section in ("dependencies", "peerDependencies", "devDependencies")
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--oracle-root", default="/Users/devin/repos/deepseek-harness")
    parser.add_argument("--lanes", default="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ownership/lanes.json")
    parser.add_argument("--output")
    args = parser.parse_args()
    oracle = Path(args.oracle_root).resolve()
    lanes = load_json(Path(args.lanes))["lanes"]

    package_to_owner: dict[str, dict[str, str]] = {}
    source_to_lane: dict[str, str] = {}
    duplicate_names: dict[str, list[str]] = defaultdict(list)
    for lane in lanes:
        for pkg in lane.get("packages", []):
            source = pkg["source"]
            source_to_lane[source] = lane["lane"]
            manifest = package_manifest(oracle, source)
            name = manifest.get("name") if manifest else None
            if isinstance(name, str):
                owner = {"lane": lane["lane"], "source": source, "target_scope": pkg["target_scope"]}
                if name in package_to_owner:
                    duplicate_names[name].append(source)
                else:
                    package_to_owner[name] = owner

    focus_lane = next(lane for lane in lanes if lane["lane"] == FOCUS_LANE)
    focus = []
    external_dependencies: dict[str, list[dict[str, str]]] = defaultdict(list)
    unresolved_dependencies: dict[str, list[str]] = defaultdict(list)
    edges: list[dict[str, str]] = []
    for pkg in focus_lane["packages"]:
        source = pkg["source"]
        manifest = package_manifest(oracle, source)
        sections = dep_names(manifest)
        record = {
            "source": source,
            "crate": pkg["crate"],
            "target_scope": pkg["target_scope"],
            "loc": pkg["loc"],
            "file_count": len(pkg.get("files", [])),
            "package_name": manifest.get("name") if manifest else None,
            "package_manifest": str((oracle / source / "package.json").relative_to(oracle)) if manifest else None,
            "declared_dependency_counts": {k: len(v) for k, v in sections.items()},
            "internal_edges": [],
            "external_lane_dependencies": [],
            "unmapped_runtime_dependencies": [],
        }
        runtime_names = sorted(sections["dependencies"])
        internal = []
        external = []
        unmapped = []
        for dep in runtime_names:
            owner = package_to_owner.get(dep)
            if owner is None:
                # Most non-workspace dependencies are npm externals; keep only DeepSeek/cordis-looking misses.
                if dep.startswith("@deepseek-ai/"):
                    unmapped.append(dep)
                continue
            edge = {
                "dependency": dep,
                "provider_source": owner["source"],
                "provider_lane": owner["lane"],
                "provider_target_scope": owner["target_scope"],
            }
            if owner["lane"] == FOCUS_LANE and owner["source"] != source:
                internal.append(edge)
                edges.append({"consumer": source, "provider": owner["source"], "dependency": dep})
            elif owner["lane"] != FOCUS_LANE:
                external.append(edge)
                external_dependencies[source].append(edge)
        record["internal_edges"] = sorted(internal, key=lambda x: x["dependency"])
        record["external_lane_dependencies"] = sorted(external, key=lambda x: (x["provider_lane"], x["dependency"]))
        record["unmapped_runtime_dependencies"] = sorted(unmapped)
        record["peer_dependency_constraints"] = sorted(sections["peerDependencies"])
        if unmapped:
            unresolved_dependencies[source] = sorted(unmapped)
        focus.append(record)

    focus_sources = {x["source"] for x in focus}
    consumers: dict[str, list[str]] = defaultdict(list)
    indegree = {source: 0 for source in focus_sources}
    for edge in edges:
        provider = edge["provider"]
        consumer = edge["consumer"]
        if provider in focus_sources and consumer in focus_sources:
            consumers[provider].append(consumer)
            indegree[consumer] += 1
    queue = deque(sorted(source for source, degree in indegree.items() if degree == 0))
    topo = []
    while queue:
        provider = queue.popleft()
        topo.append(provider)
        for consumer in sorted(consumers.get(provider, [])):
            indegree[consumer] -= 1
            if indegree[consumer] == 0:
                queue.append(consumer)
    cyclic_or_unordered = sorted(focus_sources - set(topo))

    external_lane_counts: dict[str, int] = defaultdict(int)
    for deps in external_dependencies.values():
        for dep in deps:
            external_lane_counts[dep["provider_lane"]] += 1

    report = {
        "oracle_root": str(oracle),
        "focus_lane": FOCUS_LANE,
        "method": "runtime dependencies in TypeScript package.json manifests drive ordering; peerDependencies are reported as compatibility constraints but do not drive ordering; devDependencies are excluded",
        "focus_package_count": len(focus),
        "focus_packages": sorted(focus, key=lambda x: x["source"]),
        "internal_dependency_edges": sorted(edges, key=lambda x: (x["provider"], x["consumer"])),
        "provider_first_order": topo,
        "cyclic_or_unordered": cyclic_or_unordered,
        "external_lane_dependency_counts": dict(sorted(external_lane_counts.items())),
        "unresolved_deepseek_runtime_dependencies": dict(sorted(unresolved_dependencies.items())),
        "duplicate_package_names_in_migration_map": dict(sorted(duplicate_names.items())),
    }
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    else:
        print(text, end="")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
