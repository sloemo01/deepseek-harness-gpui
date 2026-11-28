#!/usr/bin/env python3
"""Validate rust/migration/asset-inventory.json against the TypeScript oracle.

Read-only validation harness. It uses git ls-files in the oracle checkout so
untracked build output cannot affect the comparison.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import os
import re
import subprocess
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path

IMAGE_EXTENSIONS = {
    "png", "apng", "webp", "gif", "jpg", "jpeg", "ico", "icns", "avif",
    "bmp", "cur", "tiff", "tif", "svg", "svgz", "lottie", "riv", "glb",
    "gltf", "mp4", "webm", "mov", "m4v",
}
FONT_EXTENSIONS = {"woff", "woff2", "ttf", "otf", "ttc", "otc"}
VISUAL_EXTENSIONS = IMAGE_EXTENSIONS | FONT_EXTENSIONS
SOURCE_EXTENSIONS = {"ts", "tsx", "js", "jsx", "mts", "mjs", "html"}
VISUAL_SOURCE_RE = re.compile(
    r"<svg\b|data:image/(?:svg\+xml|png|webp|gif|jpeg)", re.IGNORECASE
)
VISUAL_NAME_RE = re.compile(r"icon|logo|glyph|illustration|wordmark|artwork|whale|waveform")


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def tracked_files(root: Path) -> list[str]:
    raw = subprocess.check_output(
        ["git", "-C", str(root), "ls-files", "-z", "--", "apps", "packages"]
    )
    return sorted(part.decode("utf-8") for part in raw.split(b"\0") if part)


def ext(path: str) -> str:
    return path.rsplit(".", 1)[-1].lower() if "." in path else ""


def area(path: str) -> str:
    name = os.path.basename(path)
    parts = path.split("/")
    if (
        "tests" in parts
        or "test" in parts
        or "fixtures" in parts
        or ".spec." in name
        or ".e2e." in name
    ):
        return "test"
    if "scripts" in parts or name.startswith("generate_icon"):
        return "generator"
    return "production"


def confidence(path: str, markers: int, named_artwork: bool) -> str:
    stem = os.path.splitext(os.path.basename(path))[0].lower()
    if named_artwork or VISUAL_NAME_RE.search(stem):
        return "high"
    clientish = (
        path.startswith("packages/client/")
        or "/src/client/" in path
        or "/src/components/" in path
        or path.startswith("packages/experimental/client-ui")
        or path.startswith("packages/experimental/session-inspector/src/client")
    )
    if markers and clientish:
        return "medium"
    return "low"


def scan_inline_candidates(root: Path, files: list[str], inventory_paths: set[str]) -> list[dict]:
    rows = []
    for rel in files:
        extension = ext(rel)
        if extension not in SOURCE_EXTENSIONS or rel.endswith(".d.ts"):
            continue
        data = (root / rel).read_bytes()
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError:
            continue
        markers = len(VISUAL_SOURCE_RE.findall(text))
        stem = os.path.splitext(os.path.basename(rel))[0].lower()
        named_artwork = stem.endswith("artwork")
        if not markers and not named_artwork:
            continue
        rows.append(
            {
                "path": rel,
                "in_inventory": rel in inventory_paths,
                "area": area(rel),
                "confidence": confidence(rel, markers, named_artwork),
                "bytes": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
                "explicit_visual_marker_count": markers,
                "selection_reason": (
                    "filename ends in artwork" if named_artwork and not markers else
                    "literal <svg> or data:image marker" if markers and not named_artwork else
                    "artwork filename plus literal visual marker"
                ),
            }
        )
    return sorted(rows, key=lambda row: row["path"])


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--oracle", default="/Users/devin/repos/deepseek-harness")
    parser.add_argument(
        "--inventory",
        default="/Users/devin/repos/deepseek-harness-gpui/rust/migration/asset-inventory.json",
    )
    parser.add_argument("--json-out")
    parser.add_argument("--csv-out")
    args = parser.parse_args()

    oracle = Path(args.oracle)
    inventory_path = Path(args.inventory)
    inventory = json.loads(inventory_path.read_text(encoding="utf-8"))
    entries = inventory["assets"]
    by_path = {entry["path"]: entry for entry in entries}
    inventory_paths = set(by_path)
    files = tracked_files(oracle)

    missing_files = []
    digest_mismatches = []
    for entry in entries:
        rel = entry["path"]
        path = oracle / rel
        if not path.is_file():
            missing_files.append(rel)
            continue
        data = path.read_bytes()
        actual_sha = hashlib.sha256(data).hexdigest()
        if len(data) != entry["bytes"] or actual_sha != entry["sha256"]:
            digest_mismatches.append(
                {
                    "path": rel,
                    "inventory_bytes": entry["bytes"],
                    "oracle_bytes": len(data),
                    "inventory_sha256": entry["sha256"],
                    "oracle_sha256": actual_sha,
                }
            )

    visual_files = sorted(path for path in files if ext(path) in VISUAL_EXTENSIONS)
    visual_inventory = sorted(path for path in inventory_paths if ext(path) in VISUAL_EXTENSIONS)
    static_missing = sorted(set(visual_files) - set(visual_inventory))
    static_extra = sorted(set(visual_inventory) - set(visual_files))

    supplementary = []
    for rel in files:
        if rel.endswith(".webmanifest"):
            kind = "launcher_manifest"
            reason = "PWA launcher manifest references install icons"
        elif rel.endswith("Montserrat-OFL.txt"):
            kind = "font_license"
            reason = "license text accompanying bundled Montserrat font files"
        else:
            continue
        data = (oracle / rel).read_bytes()
        supplementary.append(
            {
                "path": rel,
                "kind": kind,
                "in_inventory": rel in inventory_paths,
                "bytes": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
                "reason": reason,
            }
        )

    inline_rows = scan_inline_candidates(oracle, files, inventory_paths)
    inline_missing = [row for row in inline_rows if not row["in_inventory"]]

    css_files = {path for path in files if ext(path) == "css"}
    yaml_files = {path for path in files if ext(path) == "yaml"}
    locale_json = {
        path
        for path in files
        if ext(path) == "json"
        and (
            "/locale/" in path
            or "/locales/" in path
            or os.path.basename(path)
            in {"de.json", "en.json", "zh.json", "es.json", "fr.json", "ja.json", "pt.json", "ru.json"}
        )
    }
    inventory_css = {path for path in inventory_paths if ext(path) == "css"}
    inventory_yaml = {path for path in inventory_paths if ext(path) == "yaml"}
    inventory_json = {entry["path"] for entry in entries if entry["kind"] == "json"}
    inventory_ts = {entry["path"] for entry in entries if entry["kind"] == "ts"}
    locale_ts = {
        path
        for path in files
        if ext(path) == "ts"
        and not path.endswith(".d.ts")
        and (
            "locale" in os.path.splitext(os.path.basename(path))[0].lower()
            or "/locale/" in path
            or "/locales/" in path
            or "/i18n/" in path
        )
    }
    production_inline_missing = [
        row for row in inline_missing if row["area"] in {"production", "generator"}
    ]
    high_production_inline_missing = [
        row for row in production_inline_missing if row["confidence"] == "high"
    ]

    report = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "inputs": {
            "oracle_root": str(oracle),
            "inventory": str(inventory_path),
            "inventory_sha256": sha256_file(inventory_path),
        },
        "inventory_integrity": {
            "declared_count": inventory.get("count"),
            "entry_count": len(entries),
            "count_matches_entries": inventory.get("count") == len(entries),
            "duplicate_path_count": len(entries) - len(inventory_paths),
            "kind_counts": dict(sorted(Counter(entry["kind"] for entry in entries).items())),
            "entries_outside_apps_packages": sorted(
                path for path in inventory_paths if not path.startswith(("apps/", "packages/"))
            ),
            "kind_extension_mismatches": sorted(
                entry["path"] for entry in entries if ext(entry["path"]) != entry["kind"]
            ),
            "missing_oracle_files": missing_files,
            "digest_mismatches": digest_mismatches,
        },
        "static_visual_assets": {
            "extensions": sorted(VISUAL_EXTENSIONS),
            "oracle_count": len(visual_files),
            "oracle_extension_counts": dict(sorted(Counter(ext(path) for path in visual_files).items())),
            "inventory_count": len(visual_inventory),
            "missing_from_inventory": static_missing,
            "extra_in_inventory": static_extra,
        },
        "supplementary_asset_files": {
            "note": "Asset-adjacent tracked files that are not images or fonts themselves.",
            "entries": supplementary,
            "missing_from_inventory": [row for row in supplementary if not row["in_inventory"]],
        },
        "source_defined_visual_candidates": {
            "note": "Heuristic inference: TypeScript/TSX/JS sources with literal SVG/data-image markup or artwork filenames. These are not standalone files in the inventory's static visual extension set; confidence expresses visual relevance, not proof that the inventory contract intended to catalog them.",
            "candidate_count": len(inline_rows),
            "missing_count": len(inline_missing),
            "missing_counts_by_area_and_confidence": {
                f"{key[0]}:{key[1]}": count
                for key, count in sorted(Counter((row["area"], row["confidence"]) for row in inline_missing).items())
            },
            "missing_from_inventory": inline_missing,
        },
        "style_and_locale_crosscheck": {
            "css": {
                "oracle_count": len(css_files),
                "inventory_count": len(inventory_css),
                "missing_from_inventory": sorted(css_files - inventory_css),
                "extra_in_inventory": sorted(inventory_css - css_files),
            },
            "yaml": {
                "oracle_count": len(yaml_files),
                "inventory_count": len(inventory_yaml),
                "missing_from_inventory": sorted(yaml_files - inventory_yaml),
                "extra_in_inventory": sorted(inventory_yaml - yaml_files),
            },
            "locale_json": {
                "oracle_count": len(locale_json),
                "inventory_json_count": len(inventory_json),
                "missing_from_inventory": sorted(locale_json - inventory_json),
                "extra_in_inventory": sorted(inventory_json - locale_json),
            },
            "locale_ts": {
                "oracle_count": len(locale_ts),
                "inventory_ts_count": len(inventory_ts),
                "missing_from_inventory": sorted(locale_ts - inventory_ts),
                "inventory_entries_not_matching_locale_heuristic": sorted(inventory_ts - locale_ts),
            },
        },
        "verdict": {
            "inventory_entries_byte_exact": not missing_files and not digest_mismatches,
            "static_icons_images_fonts_complete": not static_missing and not static_extra,
            "supplementary_asset_files_complete": all(row["in_inventory"] for row in supplementary),
            "production_or_generator_visual_source_candidates_absent": len(production_inline_missing),
            "high_confidence_production_or_generator_visual_source_candidates_absent": len(high_production_inline_missing),
            "source_defined_visual_catalog_complete_under_broad_interpretation": len(production_inline_missing) == 0,
        },
    }

    if args.json_out:
        Path(args.json_out).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if args.csv_out:
        with Path(args.csv_out).open("w", newline="", encoding="utf-8") as handle:
            writer = csv.DictWriter(
                handle,
                fieldnames=[
                    "list", "path", "kind_or_confidence", "area", "bytes", "sha256", "reason"
                ],
            )
            writer.writeheader()
            for row in report["supplementary_asset_files"]["missing_from_inventory"]:
                writer.writerow(
                    {
                        "list": "supplementary_missing",
                        "path": row["path"],
                        "kind_or_confidence": row["kind"],
                        "area": area(row["path"]),
                        "bytes": row["bytes"],
                        "sha256": row["sha256"],
                        "reason": row["reason"],
                    }
                )
            for row in inline_missing:
                writer.writerow(
                    {
                        "list": "source_defined_visual_candidate_missing",
                        "path": row["path"],
                        "kind_or_confidence": row["confidence"],
                        "area": row["area"],
                        "bytes": row["bytes"],
                        "sha256": row["sha256"],
                        "reason": row["selection_reason"],
                    }
                )
    print(json.dumps(report["verdict"], sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
