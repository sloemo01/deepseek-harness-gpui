#!/usr/bin/env python3
"""Wire/protocol oracle diff harness for the Rust web backend and client transports.

The harness is intentionally source-driven and cargo-independent.  It extracts the
TypeScript oracle's Remote surface, compares the composed Rust web-backend route
surface, and checks a small set of protocol invariants whose Rust implementation
must be mechanically faithful.  It emits one machine-readable JSON report; use
--strict to make any gap or confirmed defect a failing exit status.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any


@dataclass(frozen=True)
class Endpoint:
    namespace: str
    method: str
    mode: str
    oracle_file: str
    oracle_line: int

    @property
    def route(self) -> str:
        return f"{self.namespace}/{self.method}"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def line_number(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def git_commit(root: Path) -> str | None:
    try:
        return subprocess.check_output(
            ["git", "-C", str(root), "rev-parse", "HEAD"],
            stderr=subprocess.DEVNULL,
            text=True,
        ).strip()
    except Exception:
        return None


def oracle_endpoints(oracle: Path) -> list[Endpoint]:
    sources = [
        ("session", oracle / "packages/api/session-controller/src/index.ts"),
        ("workspace", oracle / "packages/api/workspace-controller/src/index.ts"),
        ("directoryPicker", oracle / "packages/api/workspace-controller/src/directory-picker.ts"),
    ]
    endpoints: list[Endpoint] = []
    for namespace, path in sources:
        text = read(path)
        pattern = re.compile(
            r"@Remote\((?P<args>[^)]*)\)\s*(?:async\s+)?(?:\*\s*)?(?P<method>[A-Za-z_$][\w$]*)\s*\(",
            re.S,
        )
        for match in pattern.finditer(text):
            args = " ".join(match.group("args").split())
            mode = "stream" if "mode" in args and "stream" in args else "unary"
            endpoints.append(
                Endpoint(
                    namespace=namespace,
                    method=match.group("method"),
                    mode=mode,
                    oracle_file=str(path.relative_to(oracle)),
                    oracle_line=line_number(text, match.start()),
                )
            )
    return endpoints


def rust_registrations(rust: Path) -> dict[str, dict[str, Any]]:
    path = rust / "rust/apps/web/src/backend.rs"
    text = read(path)
    pattern = re.compile(
        r"register_(?P<kind>unary|stream)\s*\(\s*&mut dispatcher\s*,\s*\"(?P<namespace>[^\"]+)\"\s*,\s*\"(?P<method>[^\"]+)\"",
        re.S,
    )
    found: dict[str, dict[str, Any]] = {}
    for match in pattern.finditer(text):
        route = f"{match.group('namespace')}/{match.group('method')}"
        found[route] = {
            "mode": match.group("kind"),
            "file": "rust/apps/web/src/backend.rs",
            "line": line_number(text, match.start()),
        }
    return found


def trait_methods(text: str, trait_name: str) -> dict[str, int]:
    match = re.search(rf"trait\s+{re.escape(trait_name)}\b(?P<body>.*?)\n}}", text, re.S)
    if not match:
        return {}
    body = match.group("body")
    return {
        name.group(1): line_number(text, match.start("body") + name.start())
        for name in re.finditer(r"(?:async\s+)?fn\s+([a-z][a-z0-9_]*)\s*\(", body)
    }


def snake(name: str) -> str:
    return re.sub(r"(?<!^)([A-Z])", r"_\1", name).lower()


def endpoint_coverage(oracle: Path, rust: Path) -> dict[str, Any]:
    expected = oracle_endpoints(oracle)
    actual = rust_registrations(rust)
    rows = []
    missing = []
    mode_mismatches = []
    for endpoint in expected:
        registration = actual.get(endpoint.route)
        status = "registered"
        if registration is None:
            status = "missing"
            missing.append(endpoint.route)
        elif registration["mode"] != endpoint.mode:
            status = "mode-mismatch"
            mode_mismatches.append(endpoint.route)
        rows.append(
            {
                "route": endpoint.route,
                "oracle_mode": endpoint.mode,
                "oracle": {"file": endpoint.oracle_file, "line": endpoint.oracle_line},
                "rust_registration": registration,
                "status": status,
            }
        )
    expected_routes = {endpoint.route for endpoint in expected}
    extra = sorted(route for route in actual if route not in expected_routes)

    session_client_file = rust / "rust/crates/api/session-controller/src/units/u003/remote.rs"
    workspace_client_file = rust / "rust/crates/api/workspace-controller/src/units/u005a/model.rs"
    native_file = rust / "rust/apps/dsh-gpui/src/remote.rs"
    session_trait = trait_methods(read(session_client_file), "SessionNamespace")
    workspace_trait = trait_methods(read(workspace_client_file), "WorkspaceRemote")
    native_text = read(native_file)
    native_impl_block = re.search(r"impl\s+WorkspaceRemote\s+for\s+NativeWorkspaceRemote(?P<body>.*?)\n}\n\n/// Owns one reconnecting", native_text, re.S)
    native_workspace_methods = {}
    if native_impl_block:
        body_start = native_impl_block.start("body")
        native_workspace_methods = {
            match.group(1): line_number(native_text, body_start + match.start())
            for match in re.finditer(r"async\s+fn\s+([a-z][a-z0-9_]*)\s*\(", native_impl_block.group("body"))
        }

    session_unary = [endpoint for endpoint in expected if endpoint.namespace == "session" and endpoint.mode == "unary"]
    workspace_unary = [endpoint for endpoint in expected if endpoint.namespace == "workspace" and endpoint.mode == "unary"]
    client_surface = {
        "session_namespace_trait": {
            "file": "rust/crates/api/session-controller/src/units/u003/remote.rs",
            "covered": sorted(endpoint.method for endpoint in session_unary if snake(endpoint.method) in session_trait),
            "missing": sorted(endpoint.method for endpoint in session_unary if snake(endpoint.method) not in session_trait),
        },
        "workspace_remote_trait": {
            "file": "rust/crates/api/workspace-controller/src/units/u005a/model.rs",
            "covered": sorted(endpoint.method for endpoint in workspace_unary if snake(endpoint.method) in workspace_trait),
            "missing": sorted(endpoint.method for endpoint in workspace_unary if snake(endpoint.method) not in workspace_trait),
        },
        "native_workspace_remote_impl": {
            "file": "rust/apps/dsh-gpui/src/remote.rs",
            "covered": sorted(endpoint.method for endpoint in workspace_unary if snake(endpoint.method) in native_workspace_methods),
            "missing": sorted(endpoint.method for endpoint in workspace_unary if snake(endpoint.method) not in native_workspace_methods),
        },
    }
    return {
        "oracle_count": len(expected),
        "registered_count": sum(1 for row in rows if row["status"] == "registered"),
        "missing_count": len(missing),
        "mode_mismatch_count": len(mode_mismatches),
        "missing": missing,
        "mode_mismatches": mode_mismatches,
        "extra_registrations": extra,
        "rows": rows,
        "client_surface": client_surface,
    }


def source_check(check_id: str, title: str, path: Path, needle: str, present: bool, detail: str) -> dict[str, Any]:
    text = read(path)
    found = needle in text
    ok = found if present else not found
    line = line_number(text, text.index(needle)) if found else None
    return {
        "id": check_id,
        "title": title,
        "status": "pass" if ok else "defect",
        "file": str(path),
        "line": line,
        "detail": detail,
    }


def transport_checks(rust: Path) -> list[dict[str, Any]]:
    root = rust
    checks = [
        source_check(
            "canonical-mux-path",
            "canonical gateway mux uses the oracle /api/remote.mux route",
            root / "rust/crates/api/gateway/src/units/u001/protocol.rs",
            'REMOTE_STREAM_MUX_PATH: &str = "/api/remote.mux"',
            True,
            "constant must remain byte-identical to packages/api/gateway/src/stream-protocol.ts",
        ),
        source_check(
            "canonical-stream-error-exact-keys",
            "canonical stream parser rejects extra keys in Host error objects",
            root / "rust/crates/api/gateway/src/units/u001/protocol.rs",
            'exact_keys(error_object, &["code", "message", "details"])',
            True,
            "oracle parseRemoteStreamServerMessage uses exactKeys(value.error, ['code','message','details'])",
        ),
        source_check(
            "browser-stream-error-exact-keys",
            "browser stream parser rejects extra keys in Host error objects",
            root / "rust/crates/client/web/src/webclient/transport/wire.rs",
            'exact_keys(error, &["code", "message", "details"])',
            True,
            "the browser duplicate parser must enforce the same exact-key boundary as the oracle",
        ),
        source_check(
            "browser-multipart-safe-index",
            "browser multipart attachment indexes reject non-JS-safe integers",
            root / "rust/crates/client/web/src/webclient/transport/wire.rs",
            "9_007_199_254_740_991",
            True,
            "oracle requires Number.isSafeInteger before accepting an array path segment",
        ),
        source_check(
            "connection-multipart-safe-index",
            "connection multipart attachment indexes reject non-JS-safe integers",
            root / "rust/crates/client/connection/src/units/u139b/rpc.rs",
            "9_007_199_254_740_991",
            True,
            "oracle requires Number.isSafeInteger before accepting an array path segment",
        ),
        source_check(
            "connection-multipart-no-panicking-slices",
            "connection multipart parser returns wire errors instead of panicking on truncation",
            root / "rust/crates/client/connection/src/units/u139b/rpc.rs",
            "body[cursor..]",
            False,
            "truncated multipart input is hostile wire input and must not panic",
        ),
        source_check(
            "web-backend-required-parameters",
            "composed web Remote descriptors do not mark required request objects optional",
            root / "rust/apps/web/src/backend.rs",
            "accepts_undefined: false",
            True,
            "oracle Session/Workspace request parameters have no question token, so missing wire fields must fail exact-argument validation",
        ),
        source_check(
            "web-backend-oracle-failure-mapping",
            "composed workspace mutations preserve oracle Remote failure codes",
            root / "rust/apps/web/src/backend.rs",
            '"workspace/session-active"',
            True,
            "WorkspaceCommands maps typed domain errors to session/not-found, workspace/session-active, workspace/move-invalid, and workspace/not-found",
        ),
        source_check(
            "web-backend-initialize-shape",
            "workspace/initializeDefault returns the oracle WorkspaceValue shape rather than create's created flag",
            root / "rust/apps/web/src/backend.rs",
            '"created": workspace.is_some()',
            False,
            "oracle initializeDefault returns {workspace} or undefined; created exists only on workspace/create",
        ),
        source_check(
            "pure-recovery-controller",
            "typed recovery state machine exists and is shared by browser drivers",
            root / "rust/crates/client/connection/src/units/u139a/recovery.rs",
            "pub struct Controller",
            True,
            "oracle behavior is represented as explicit State/Start/Connected/SlowReadiness/Cancel effects",
        ),
        source_check(
            "recovery-oracle-defaults",
            "typed recovery uses oracle timing defaults 500/2/10000/3000/15000",
            root / "rust/crates/client/connection/src/units/u139a/recovery.rs",
            "backoff_base_ms: 500,",
            True,
            "packages/client/connection/src/recovery-config.ts supplies the same schema defaults",
        ),
        source_check(
            "recovery-half-jitter-backoff",
            "typed recovery delay is 50-100% of the exponential cap like the oracle",
            root / "rust/crates/client/connection/src/units/u139a/recovery.rs",
            "cap * (1. + jitter.clamp(0., 1.)) / 2_000.",
            True,
            "oracle backoffDelay is cap / 2 + Math.random() * (cap / 2)",
        ),
        source_check(
            "recovery-offline-manual-reconnect-test",
            "typed recovery has executable coverage for offline suspension and manual reconnect replacement",
            root / "rust/crates/client/connection/src/units/u139a/recovery.rs",
            "offline_suspends_automatic_retries_but_manual_reconnect_replaces_in_place",
            True,
            "oracle setNetworkAvailable(false) suspends automatic retries while reconnect() remains immediate",
        ),
        source_check(
            "recovery-readiness-deadline",
            "typed recovery implements the oracle slow-readiness warning and hard readiness timeout",
            root / "rust/crates/client/connection/src/units/u139a/recovery.rs",
            "ready_timeout_ms",
            True,
            "oracle waitForReady warns then aborts a generation at its readiness deadline",
        ),
    ]
    return checks


def build_report(rust: Path, oracle: Path) -> dict[str, Any]:
    coverage = endpoint_coverage(oracle, rust)
    checks = transport_checks(rust)
    defects = [check for check in checks if check["status"] == "defect"]
    status = "pass"
    if defects or coverage["missing"] or coverage["mode_mismatches"]:
        status = "gaps"
    return {
        "schema_version": 1,
        "status": status,
        "rust_root": str(rust),
        "oracle_root": str(oracle),
        "rust_commit": git_commit(rust),
        "oracle_commit": git_commit(oracle),
        "transport_checks": checks,
        "transport_defects": defects,
        "endpoint_coverage": coverage,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--rust-root", type=Path, default=Path(__file__).resolve().parents[3])
    parser.add_argument("--oracle-root", type=Path, default=Path(__file__).resolve().parents[3])
    parser.add_argument("--output", type=Path)
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args()

    report = build_report(args.rust_root.resolve(), args.oracle_root.resolve())
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)
    if args.strict and report["status"] != "pass":
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
