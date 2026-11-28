#!/usr/bin/env python3
"""Validate the auth/admission matrix against the TypeScript oracle checkout.

Checks JSON shape, evidence file/line citations, CSV row correspondence, and a
small set of exact source markers. This is a static consistency validator; it
is intentionally read-only and does not compile or execute either repository.
"""
from __future__ import annotations

import csv
import json
import re
import sys
from pathlib import Path

LANE = Path(__file__).resolve().parent
MATRIX = LANE / "auth-admission-matrix.json"
CSV = LANE / "auth-admission-matrix.csv"
DEFAULT_ORACLE = Path("/Users/devin/repos/deepseek-harness")

REQUIRED_SURFACE_IDS = {
    "local-headless-cli",
    "in-process-owner-peer",
    "web-local-browser-token-v1",
    "web-public-remote-browser",
    "remote-qr-login",
    "remote-owner-approved-pairing",
    "desktop-private-credential",
    "api-http-connect-v2",
    "api-sdk-stdio-jsonrpc",
    "api-acp-stdio",
    "experimental-liveshare-viewer",
}

REQUIRED_SURFACE_FIELDS = [
    "id", "surface", "transport", "initialCredential", "admission", "peerAndPrincipal",
    "postAdmissionAuthorization", "revocationExpiry", "evidence", "confidence",
]

# Exact markers make stale extraction fail loudly without pretending to validate behavior.
SOURCE_MARKERS = [
    ("packages/client/connection/src/authentication.ts", "return { rejection: failed ? 503 : 401 }"),
    ("packages/client/connection/src/api-request-trust.ts", "sec-fetch-site"),
    ("packages/client/connection/src/rpc-host.ts", "if (peer.principal.kind !== 'owner') return Promise.resolve(new Response('forbidden', { status: 403 }))"),
    ("packages/api/gateway/src/index.ts", "reason: 'resource-invalid'"),
    ("packages/api/remote-access/src/index.ts", "if (principal.kind === 'owner' || action === FOLLOW_ACTION) return ALLOW"),
    ("packages/host/authentication-token/src/browser-auth.ts", "const COOKIE_PAYLOAD_VERSION = 1"),
    ("packages/host/authentication-token/src/browser-auth.ts", "const id = publish(interactions)"),
    ("packages/host/authentication-token/src/index.ts", "'HTTP/1.1 409 Conflict'"),
    ("packages/host/authentication-desktop/src/index.ts", "dsh-desktop-session"),
    ("apps/desktop/src/parent-authentication.ts", "randomBytes(32).toString('base64url')"),
    ("packages/client/remote-connection/src/index.ts", "createPeer({ principal: { kind: 'owner' } })"),
    ("packages/client/remote-connection/src/pairing-routes.ts", "path: `/pairing/${operation}`, auth: 'anonymous'"),
    ("packages/acp/acp/src/index.ts", "authMethods: []"),
    ("packages/experimental/liveshare/src/host/viewer-principal.ts", "'share-viewer': ShareViewerPrincipal"),
]

LINE_RANGE = re.compile(r"^(\d+)(?:-(\d+))?(?:,(\d+)(?:-(\d+))?)*$")


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def expand_ranges(spec: str) -> list[tuple[int, int]]:
    # Accept comma-separated contiguous ranges such as "12,53-58,73-77".
    ranges = []
    for part in spec.split(","):
        bits = part.split("-", 1)
        try:
            start = int(bits[0])
            end = int(bits[1]) if len(bits) == 2 else start
        except (ValueError, IndexError):
            raise ValueError(f"invalid line range {spec!r}")
        if start < 1 or end < start:
            raise ValueError(f"invalid line range {spec!r}")
        ranges.append((start, end))
    return ranges


def validate(oracle: Path) -> list[str]:
    errors: list[str] = []
    try:
        matrix = json.loads(MATRIX.read_text(encoding="utf-8"))
    except Exception as error:
        return [f"matrix JSON unreadable: {error}"]

    if matrix.get("schemaVersion") != 1:
        fail(errors, "schemaVersion must be 1")
    if matrix.get("lane") != "harness-auth-admission":
        fail(errors, "unexpected lane")
    if matrix.get("surfaceInterpretation", {}).get("kind") != "inference":
        fail(errors, "surface interpretation must be marked inference")

    surfaces = matrix.get("surfaces")
    if not isinstance(surfaces, list):
        fail(errors, "surfaces must be a list")
        surfaces = []
    ids = [row.get("id") for row in surfaces if isinstance(row, dict)]
    if len(ids) != len(set(ids)):
        fail(errors, "duplicate surface ids")
    missing_ids = REQUIRED_SURFACE_IDS - set(ids)
    if missing_ids:
        fail(errors, f"missing surface rows: {sorted(missing_ids)}")

    for row in surfaces:
        if not isinstance(row, dict):
            fail(errors, "surface row is not an object")
            continue
        for field in REQUIRED_SURFACE_FIELDS:
            if field not in row or row[field] in (None, "", []):
                fail(errors, f"{row.get('id', '<unknown>')}: missing {field}")
        if not isinstance(row.get("evidence"), list) or not row["evidence"]:
            continue
        for evidence in row["evidence"]:
            rel = evidence.get("path")
            lines = evidence.get("lines")
            if not rel or not lines:
                fail(errors, f"{row['id']}: evidence missing path/lines")
                continue
            path = oracle / rel
            if not path.is_file():
                fail(errors, f"{row['id']}: missing oracle file {rel}")
                continue
            try:
                ranges = expand_ranges(lines)
            except ValueError as error:
                fail(errors, f"{row['id']}: {error}")
                continue
            line_count = sum(1 for _ in path.open(encoding="utf-8", errors="replace"))
            for start, end in ranges:
                if end > line_count:
                    fail(errors, f"{row['id']}: {rel}:{lines} exceeds file line count {line_count}")

    for rel, needle in SOURCE_MARKERS:
        path = oracle / rel
        if not path.is_file():
            fail(errors, f"marker source missing: {rel}")
        elif needle not in path.read_text(encoding="utf-8", errors="replace"):
            fail(errors, f"marker absent in {rel}: {needle[:90]}")

    if CSV.is_file():
        with CSV.open(newline="", encoding="utf-8") as handle:
            csv_rows = list(csv.DictReader(handle))
        if [row.get("id") for row in csv_rows] != ids:
            fail(errors, "CSV row ids do not match matrix surface order")
    else:
        fail(errors, "CSV artifact missing")

    invariants = matrix.get("crossCuttingInvariants")
    if not isinstance(invariants, list) or len(invariants) < 8:
        fail(errors, "expected at least 8 cross-cutting invariants")
    return errors


def main() -> int:
    oracle = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else DEFAULT_ORACLE
    errors = validate(oracle)
    if errors:
        for error in errors:
            print(f"ERROR {error}", file=sys.stderr)
        return 1
    print(f"OK auth/admission matrix validated against {oracle}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
