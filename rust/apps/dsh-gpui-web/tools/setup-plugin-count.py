#!/usr/bin/env python3
"""Stage enabled, UI-invisible synthetic bundles in a private frozen store."""

import argparse
import json
from pathlib import Path
import shutil


PROFILE = Path("home/profiles/desktop")
PREFIX = "dsh-bench-invisible-"
VERSION = "0.0.0"


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def setup(source, output, count):
    if count < 0:
        raise ValueError("plugin count must not be negative")
    source = source.resolve()
    output = output.resolve()
    if output.is_relative_to(source):
        raise ValueError("output must be outside the frozen store")
    profile = source / PROFILE
    modules = profile / "node_modules"
    manifest_path = profile / "package.json"
    for path in (source / "home", profile.parent, profile, modules, manifest_path):
        if path.is_symlink():
            raise ValueError(f"cannot stage into a symlinked profile path: {path}")
    manifest = json.loads(manifest_path.read_text())
    bundles = manifest["dsh"]["profile"]["bundles"]
    dependencies = manifest.setdefault("dependencies", {})
    names = [f"{PREFIX}{index:03}" for index in range(1, count + 1)]
    existing = set(bundles) | dependencies.keys()
    if modules.exists():
        existing.update(entry.name for entry in modules.iterdir())
    if any(name.startswith(PREFIX) for name in existing):
        raise ValueError("source must not already contain synthetic count plugins")
    output.mkdir(mode=0o700)
    try:
        for directory in ("home", "web-backend"):
            shutil.copytree(source / directory, output / directory, symlinks=True,
                            ignore=shutil.ignore_patterns(".credentials.yaml"))
        shutil.copy2(source / "NOW", output / "NOW")
        for name in names:
            package = output / PROFILE / "node_modules" / name
            package.mkdir(parents=True)
            write_json(package / "package.json", {
                "name": name,
                "version": VERSION,
                "private": True,
                "dsh": {"bundle": {"patch": "./cordis.patch.yml"}},
            })
            (package / "cordis.patch.yml").write_text("[]\n")
            bundles.append(name)
            dependencies[name] = VERSION
        if names:
            write_json(output / PROFILE / "package.json", manifest)
        write_json(output / "plugin-cohort.json", {
            name: {"version": VERSION, "spec": "synthetic:installed-invisible"} for name in names
        })
    except BaseException:
        shutil.rmtree(output)
        raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture-store", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path, help="new directory for the private cohort")
    parser.add_argument("--plugin-count", required=True, type=int)
    args = parser.parse_args()
    try:
        setup(args.fixture_store, args.output, args.plugin_count)
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"setup-plugin-count: {error}\n")
