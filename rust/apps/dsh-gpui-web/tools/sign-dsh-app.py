#!/usr/bin/env python3
"""Sign DSH.app inside out for macOS notarization.

The bundle contains Mach-O helpers in node_modules, outside the locations
covered usefully by `codesign --deep`. This script scans for Mach-O magic,
signs runtime binaries with stable identifiers, preserves the already
notarized Computer Use helper bundles, and signs the outer app last with the
hardened runtime and a secure timestamp.
"""

import argparse
import hashlib
import os
from pathlib import Path
import plistlib
import re
import shlex
import subprocess
import sys

MACHO_MAGICS = {
    b"\xfe\xed\xfa\xce",
    b"\xce\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
    b"\xca\xfe\xba\xbf",
    b"\xbf\xba\xfe\xca",
}
CUA_BUNDLE = re.compile(
    r"^node_modules/@deepseek-ai/(?:dsh-cua-macos|dsh-experimental-cua-macos)"
    r"/native/bin/darwin-[^/]+/[^/]+/[^/]+\.app$"
)
OFFICE_EXECUTABLE = re.compile(
    r"^Contents/Resources/node_modules/@deepseek-ai/libreoffice-kit-darwin-(?:arm64|x64)/bin/[^/]+$"
)
TOOLS = Path(__file__).resolve().parent


def macho(path: Path) -> bool:
    try:
        with path.open("rb") as file:
            return file.read(4) in MACHO_MAGICS
    except OSError:
        return False


def within(path: Path, root: Path) -> bool:
    try:
        path.relative_to(root)
        return True
    except ValueError:
        return False


def inventory(app: Path) -> tuple[list[Path], list[Path]]:
    resources = app / "Contents/Resources"
    cua_roots = []
    if resources.exists():
        for root, directories, _ in os.walk(resources):
            for directory in directories:
                path = Path(root) / directory
                if directory.endswith(".app"):
                    relative = path.relative_to(resources).as_posix()
                    if CUA_BUNDLE.fullmatch(relative):
                        cua_roots.append(path)
    binaries = []
    for root, _, files in os.walk(app):
        root_path = Path(root)
        for file in files:
            path = root_path / file
            if path.is_symlink() or not path.is_file():
                continue
            if any(within(path, bundle) for bundle in cua_roots):
                continue
            if macho(path):
                binaries.append(path)
    return sorted(set(binaries), key=lambda path: str(path)), sorted(cua_roots, key=lambda path: str(path))


def run(arguments: list[str], *, capture: bool = False) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        arguments,
        check=True,
        text=True,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.PIPE if capture else None,
    )


def details(path: Path) -> str:
    result = run(["codesign", "--display", "--verbose=4", str(path)], capture=True)
    return f"{result.stdout}\n{result.stderr}"


def field(details_text: str, name: str) -> str:
    prefix = f"{name}="
    for line in details_text.splitlines():
        if line.startswith(prefix):
            return line[len(prefix):]
    return ""


def check_node_runtime(app: Path) -> None:
    """Fail unless the bundled Node keeps the JIT entitlement and actually starts.

    V8 needs MAP_JIT under the hardened runtime. Re-signing node without
    com.apple.security.cs.allow-jit (for example after stripping it) makes every
    worker abort at isolate creation with "Failed to reserve virtual memory for
    CodeRange", which disables every plugin.
    """
    node = app / "Contents/Resources/runtime/bin/node"
    if not node.exists():
        return
    entitlements = run(["codesign", "--display", "--entitlements", "-", "--xml", str(node)], capture=True)
    if "com.apple.security.cs.allow-jit" not in entitlements.stdout:
        raise RuntimeError(f"bundled node lacks com.apple.security.cs.allow-jit: {node}")
    probe = subprocess.run([str(node), "-e", "0"], capture_output=True, text=True, timeout=60)
    if probe.returncode != 0:
        raise RuntimeError(f"bundled node does not start (exit {probe.returncode}): {probe.stderr.strip()[:400]}")
    print(f"bundled node keeps allow-jit and starts: {node.relative_to(app)}")


def x86_64(path: Path) -> bool:
    result = run(["lipo", "-info", str(path)], capture=True)
    return "x86_64" in result.stdout


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("--identity")
    parser.add_argument(
        "--entitlements",
        type=Path,
        default=TOOLS / "macos-entitlements.plist",
        help="entitlements for the outer app and dsh-native process (default: the packaging plist beside this script)",
    )
    parser.add_argument(
        "--timestamp",
        choices=("default", "none"),
        default="default",
        help="use Apple's default secure timestamp authority, or none for local structural tests",
    )
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument(
        "--check-only",
        action="store_true",
        help="sign nothing; fail if the bundled node lost allow-jit or does not start (run after any manual re-sign)",
    )
    args = parser.parse_args()

    app = args.app.resolve()
    info_path = app / "Contents/Info.plist"
    if not info_path.exists():
        parser.error(f"not a macOS app bundle: {app}")
    if args.check_only:
        check_node_runtime(app)
        return 0
    if not args.identity:
        parser.error("--identity is required unless --check-only")
    if not args.entitlements.exists():
        parser.error(f"missing entitlements: {args.entitlements}")
    with info_path.open("rb") as file:
        info = plistlib.load(file)
    app_id = info.get("CFBundleIdentifier")
    if not isinstance(app_id, str) or not app_id:
        parser.error(f"missing CFBundleIdentifier: {info_path}")

    binaries, cua_bundles = inventory(app)
    timestamp = ["--timestamp"] if args.timestamp == "default" else ["--timestamp=none"]

    def sign_command(path: Path, *, outer: bool = False) -> list[str]:
        result = [
            "codesign",
            "--force",
            "--sign",
            args.identity,
            "--options",
            "runtime",
            *timestamp,
        ]
        if outer:
            result.extend(["--entitlements", str(args.entitlements)])
        else:
            relative = path.relative_to(app).as_posix()
            if relative == "Contents/MacOS/dsh-native":
                # `launch` is only a shell wrapper. After exec, the running
                # process is dsh-native, so the process itself must carry the
                # bundle identifier and outer application's entitlements.
                result.extend(["--identifier", app_id, "--entitlements", str(args.entitlements)])
            else:
                identifier = f"{app_id}.runtime.{hashlib.sha256(relative.encode()).hexdigest()}"
                result.extend(["--identifier", identifier])
                entitlements = None
                if relative == "Contents/Resources/runtime/bin/node":
                    entitlements = TOOLS / (
                        "node-x64-entitlements.plist" if x86_64(path) else "node-entitlements.plist"
                    )
                elif OFFICE_EXECUTABLE.fullmatch(relative):
                    entitlements = TOOLS / "jit-entitlements.plist"
                if entitlements is not None:
                    result.extend(["--entitlements", str(entitlements)])
        result.append(str(path))
        return result

    operations = [sign_command(path) for path in binaries]
    operations.append(sign_command(app, outer=True))
    print(
        f"signing inventory: {len(binaries)} bare Mach-O files, "
        f"{len(cua_bundles)} preserved Computer Use helper bundles"
    )
    for path in binaries:
        print(f"  macho: {path.relative_to(app)}")
    for path in cua_bundles:
        print(f"  preserved notarized helper: {path.relative_to(app)}")

    if args.dry_run:
        for operation in operations:
            print("dry-run:", shlex.join(operation))
        return 0

    for path in cua_bundles:
        run(["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(path)])
        run(["xcrun", "stapler", "validate", str(path)])
        run(["spctl", "--assess", "--type", "execute", "--verbose=4", str(path)])

    for operation in operations:
        run(operation)

    for path in binaries:
        run(["codesign", "--verify", "--strict", str(path)])
        output = details(path)
        if not any(line.startswith("CodeDirectory") and "flags=" in line and "runtime" in line for line in output.splitlines()):
            raise RuntimeError(f"hardened runtime missing after signing: {path}")
        if args.timestamp == "default" and "Timestamp=" not in output:
            raise RuntimeError(f"secure timestamp missing after signing: {path}")
    run(["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(app)])
    check_node_runtime(app)

    outer = details(app)
    outer_team = field(outer, "TeamIdentifier")
    outer_developer_id = "Authority=Developer ID Application:" in outer
    for path in cua_bundles:
        helper_team = field(details(path), "TeamIdentifier")
        if outer_developer_id and helper_team != outer_team:
            raise RuntimeError(
                f"Computer Use helper team {helper_team or '<missing>'} does not match outer team {outer_team}: {path}"
            )
    print(f"signed and verified {app}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
