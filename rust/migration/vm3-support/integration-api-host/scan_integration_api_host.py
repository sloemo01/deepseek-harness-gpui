#!/usr/bin/env python3
"""Static integration-readiness scan for the api/host/sdk/acp/credentials/account lane.

Read-only with respect to both repositories. It writes machine-readable reports only
inside this support directory. It intentionally performs no cargo compilation.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
DEFAULT_TARGET = Path("/Users/devin/repos/deepseek-harness-gpui")
DEFAULT_ORACLE = Path("/Users/devin/repos/deepseek-harness")
DEFAULT_OWNERSHIP = HERE.parent / "ownership" / "dsh-ownership-report.json"
GROUPS = {"api", "host", "sdk", "acp", "credentials", "account"}
LANE_REF = "origin/devin/lane-api-model"


def run_git(repo: Path, *args: str) -> str:
    result = subprocess.run(
        ["git", "-C", str(repo), *args],
        check=False,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if result.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout


def git_text(repo: Path, ref: str, path: str) -> str | None:
    result = subprocess.run(
        ["git", "-C", str(repo), "show", f"{ref}:{path}"],
        check=False,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    return result.stdout if result.returncode == 0 else None


def line_number(text: str, needle: str) -> int | None:
    for index, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return index
    return None


def unit_state_from_files(files: list[tuple[str, str]]) -> dict[str, Any]:
    rs = [(path, text) for path, text in files if path.endswith(".rs")]
    loc = sum(len(text.splitlines()) for _, text in rs)
    joined = "\n".join(text for _, text in rs)
    if not rs or "Replace this placeholder" in joined:
        state = "placeholder"
    elif "not runtime behavior" in joined or "Cargo replaces tsdown" in joined:
        state = "metadata-only"
    elif loc >= 20:
        state = "implemented"
    else:
        state = "skeleton"
    return {
        "state": state,
        "rust_files": len(rs),
        "rust_loc": loc,
        "has_readme": any(path.endswith("README.md") for path, _ in files),
    }


def disk_unit_state(target: Path, scope: str) -> dict[str, Any]:
    root = target / scope
    files: list[tuple[str, str]] = []
    if root.is_dir():
        for path in root.rglob("*"):
            if path.is_file():
                try:
                    files.append((str(path.relative_to(root)), path.read_text(errors="replace")))
                except UnicodeDecodeError:
                    pass
    return unit_state_from_files(files)


def ref_unit_state(target: Path, ref: str, scope: str) -> dict[str, Any]:
    try:
        names = run_git(target, "ls-tree", "-r", "--name-only", ref, "--", scope).splitlines()
    except RuntimeError:
        names = []
    files: list[tuple[str, str]] = []
    for name in names:
        if not name.startswith(scope + "/"):
            continue
        text = git_text(target, ref, name)
        if text is not None:
            files.append((name[len(scope) + 1 :], text))
    return unit_state_from_files(files)


def manifest_internal_deps(text: str | None) -> list[str]:
    if text is None:
        return []
    deps: list[str] = []
    for line in text.splitlines():
        match = re.match(r"(dsh-[a-z0-9-]+)\s*=", line.strip())
        if match and match.group(1) != "dsh-prelude":
            deps.append(match.group(1))
    return sorted(set(deps))


def package_dependency_evidence(oracle: Path, source_package: str) -> list[dict[str, Any]]:
    manifest = oracle / source_package / "package.json"
    if not manifest.is_file():
        return []
    text = manifest.read_text()
    data = json.loads(text)
    rows: list[dict[str, Any]] = []
    for section in ("dependencies", "peerDependencies"):
        for name in sorted(data.get(section, {})):
            if not name.startswith("@deepseek-ai/dsh-"):
                continue
            rows.append(
                {
                    "package": name,
                    "short_name": name.removeprefix("@deepseek-ai/dsh-"),
                    "section": section,
                    "line": line_number(text, f'"{name}"'),
                }
            )
    return rows


def inventory(target: Path, oracle: Path, ownership_path: Path) -> dict[str, Any]:
    ownership = json.loads(ownership_path.read_text())
    rows = []
    for scope in ownership["flat_scope_ownership"]:
        source = scope["source_package"]
        parts = source.split("/")
        if len(parts) < 3 or parts[1] not in GROUPS:
            continue
        target_scope = scope["target_scope"]
        crate_manifest = scope["target"] + "/Cargo.toml"
        main_manifest = None
        manifest_path = target / crate_manifest
        if manifest_path.is_file():
            main_manifest = manifest_path.read_text()
        branch_manifest = git_text(target, LANE_REF, crate_manifest)
        rows.append(
            {
                "source_package": source,
                "crate": scope["crate"],
                "target": scope["target"],
                "target_scope": target_scope,
                "unit_id": scope["unit_id"],
                "owner": scope["owner"],
                "ownership_status": scope["status"],
                "oracle_loc": scope["loc"],
                "oracle_files": scope["files"],
                "main_state": disk_unit_state(target, target_scope),
                "lane_api_model_state": ref_unit_state(target, LANE_REF, target_scope),
                "oracle_internal_dependencies": package_dependency_evidence(oracle, source),
                "main_manifest_internal_dependencies": manifest_internal_deps(main_manifest),
                "lane_api_model_manifest_internal_dependencies": manifest_internal_deps(branch_manifest),
            }
        )
    rows.sort(key=lambda row: row["target_scope"])
    return {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "target_checkout": str(target),
        "oracle_checkout": str(oracle),
        "lane_ref_inspected": LANE_REF,
        "compilation": "not run; static scan only",
        "rows": rows,
    }


def validate_static(target: Path, oracle: Path) -> dict[str, Any]:
    checks: list[dict[str, Any]] = []

    def add(check_id: str, passed: bool, evidence: str, detail: str) -> None:
        checks.append(
            {
                "id": check_id,
                "status": "pass" if passed else "fail",
                "evidence": evidence,
                "detail": detail,
            }
        )

    host_lib = (target / "rust/crates/host/src/lib.rs").read_text()
    add(
        "host-router-omits-remote-mux",
        'remote.mux' not in host_lib and '"/api/{*endpoint}"' in host_lib,
        "rust/crates/host/src/lib.rs:95-99",
        "The Axum router registers health and unary /api wildcard routes only; no websocket mux route is mounted.",
    )

    host_rpc = (target / "rust/crates/host/src/rpc.rs").read_text()
    envelope = host_rpc[host_rpc.index("fn envelope_issues") : host_rpc.index("fn bad_request")]
    add(
        "host-rpc-missing-required-payload-validation",
        '"payload"' not in envelope,
        "rust/crates/host/src/rpc.rs:255-280; packages/client/connection/src/rpc-schema.ts:35-40",
        "Host envelope validation checks type/rpcId/method but not payload; the oracle schema requires payload.",
    )

    host_manifest = (target / "rust/crates/host/Cargo.toml").read_text()
    add(
        "host-crate-has-no-api-gateway-dependency",
        "dsh-api-gateway" not in host_manifest,
        "rust/crates/host/Cargo.toml:14-28",
        "The current embeddable host cannot directly mount the completed gateway unit without a manifest and adapter change.",
    )

    authorization = git_text(
        target,
        LANE_REF,
        "rust/crates/credentials/authorization/src/units/u005b/mod.rs",
    ) or ""
    local = git_text(
        target,
        LANE_REF,
        "rust/crates/credentials/credentials-local/src/units/u005b/mod.rs",
    ) or ""
    add(
        "authorization-calls-local-unimplemented-modify-record",
        ".modify_record(&key, &mut mutate)" in authorization
        and "use modify_record_async" in local,
        "lane-api-model rust/crates/credentials/authorization/src/units/u005b/mod.rs:464-466; rust/crates/credentials/credentials-local/src/units/u005b/mod.rs:1063-1080",
        "Authorization commit uses the trait method that the only local provider implementation explicitly rejects.",
    )

    protocol = git_text(
        target,
        LANE_REF,
        "rust/crates/sdk/protocol/src/units/u004c/mod.rs",
    ) or ""
    add(
        "sdk-protocol-missing-query-completed-notification-type",
        "session.query.completed" not in protocol and "SessionQueryCompleted" not in protocol,
        "lane-api-model rust/crates/sdk/protocol/src/units/u004c/mod.rs; packages/sdk/protocol/src/types.ts:199-213",
        "The Rust protocol vocabulary does not name the documented command-completion notification.",
    )

    schema = (oracle / "packages/client/connection/src/rpc-schema.ts").read_text()
    add(
        "oracle-payload-required-confirmed",
        "payload: z.unknown()" in schema,
        "packages/client/connection/src/rpc-schema.ts:35-40",
        "The TypeScript oracle client-request schema includes a required payload field.",
    )

    return {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "compilation": "not run; static scan only",
        "checks": checks,
        "status": "pass" if all(check["status"] == "pass" for check in checks) else "fail",
    }


def main() -> int:
    target = Path(os.environ.get("DSH_GPUI_REPO", DEFAULT_TARGET))
    oracle = Path(os.environ.get("DSH_ORACLE_REPO", DEFAULT_ORACLE))
    ownership_path = Path(os.environ.get("DSH_OWNERSHIP_REPORT", DEFAULT_OWNERSHIP))
    inv = inventory(target, oracle, ownership_path)
    (HERE / "integration-inventory.json").write_text(json.dumps(inv, indent=2) + "\n")
    validation = validate_static(target, oracle)
    (HERE / "validation-report.json").write_text(json.dumps(validation, indent=2) + "\n")
    print(f"wrote {len(inv['rows'])} inventory rows; validation {validation['status']}")
    return 0 if validation["status"] == "pass" else 1


if __name__ == "__main__":
    sys.exit(main())
