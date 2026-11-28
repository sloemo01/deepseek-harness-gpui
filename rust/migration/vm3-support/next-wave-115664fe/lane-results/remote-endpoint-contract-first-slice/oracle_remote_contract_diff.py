#!/usr/bin/env python3
"""Executable static oracle-diff harness for the Typert Remote contract first slice.

Compares the TypeScript oracle endpoint surface (wire names, modes, parameter
keys) against the Rust GPUI/Web client call sites. The contract facts enforced
here are anchored in the oracle implementation:

- `packages/api/gateway/src/index.ts` `remoteRequest`: `payload` must be exactly
  one plain-object `args` field; arrays are rejected (`isPlainObject` returns
  false for arrays at line 1716-1720).
- `assertExactArguments` (same file): args keys must exactly match the generated
  descriptor's wire parameter names; unexpected keys are rejected.
- Wire parameter names derive from the oracle method's TypeScript parameter
  names (`packages/typert/protocol/src/remote-info.ts`: `wire ??= name`).

Usage:
  python3 oracle_remote_contract_diff.py [--rust-root PATH] [--oracle-root PATH] [--out FILE]

Exit code 0 when no contract violations are found, 1 otherwise.
"""

import argparse
import json
import os
import re
import sys

ORACLE_ROOT_DEFAULT = "/Users/devin/repos/deepseek-harness"
RUST_ROOT_DEFAULT = "/Users/devin/dsh-main-115664"

# Oracle sources for the first-slice namespaces.
ORACLE_SOURCES = {
    "session": "packages/api/session-controller/src/index.ts",
    "settings": "packages/api/settings-controller/src/index.ts",
    "credentials": "packages/api/settings-controller/src/credentials.ts",
    "llm": "packages/llm/llm/src/index.ts",
    "agentPresets": "packages/preset/agent-preset-registry/src/index.ts",
    "permissionPresets": "packages/interaction/permission-presets/src/index.ts",
}

# Endpoints whose oracle parameter names are verified manually where the
# decorator/method shape extraction is ambiguous (renamed methods, signal-only
# methods). Values: (wire parameter names in order, mode).
MANUAL_ORACLE = {
    "llm/discoverModels": (["settingsNs", "request"], "unary"),  # remoteDiscoverModels renamed to discoverModels
    "agentPresets/list": ([], "unary"),
    "permissionPresets/catalog": ([], "unary"),
    "productAnalytics/report": (["event"], "unary"),
}

# Cancellation parameters never cross the wire as arguments.
NON_WIRE_PARAMS = {"signal"}


def extract_oracle_endpoints(oracle_root):
    """Extract (endpoint, mode, wire params) from oracle TypertRemoteService sources."""
    endpoints = {}
    for namespace, rel in ORACLE_SOURCES.items():
        path = os.path.join(oracle_root, rel)
        if not os.path.exists(path):
            continue
        src = open(path).read()
        lines = src.splitlines()
        for i, line in enumerate(lines):
            deco = re.match(r"\s*@Remote(?:\('([^']+)'\)|\(\{\s*mode:\s*'(\w+)'\s*\}\))?\s*$", line)
            if not deco:
                continue
            for j in range(i + 1, min(i + 14, len(lines))):
                header = " ".join(lines[j:j + 12])
                m = re.match(r"\s*(?:async\s+)?(\*?)([a-zA-Z]+)\s*\(([^)]*)\)", header)
                if not m or m.group(2) in ("if", "for", "while", "switch"):
                    continue
                method = m.group(2)
                name = deco.group(1) or method
                mode = "stream" if (deco.group(2) == "stream" or m.group(1) == "*") else "unary"
                # Drop nested generic argument lists so their commas do not
                # split the parameter list (e.g. Record<string, JsonValue>).
                raw = m.group(3)
                while "<" in raw:
                    raw = re.sub(r"<[^<>]*>", "", raw)
                params = []
                for piece in raw.split(","):
                    piece = piece.strip()
                    if not piece:
                        continue
                    pname = piece.split(":")[0].strip().rstrip("?")
                    if pname and pname not in NON_WIRE_PARAMS:
                        params.append(pname)
                endpoints[f"{namespace}/{name}"] = {"mode": mode, "params": params, "oracle_file": rel, "oracle_line": i + 1}
                break
    for key, (params, mode) in MANUAL_ORACLE.items():
        endpoints.setdefault(key, {"mode": mode, "params": params, "oracle_file": "manual", "oracle_line": 0})
        # Manual entries override extraction when the extraction used the implementing
        # method name rather than the wire endpoint name or misread parameters.
        endpoints[key] = {"mode": mode, "params": params, "oracle_file": endpoints[key].get("oracle_file", "manual"), "oracle_line": endpoints[key].get("oracle_line", 0)}
    return endpoints


# Rust client scan: find endpoint invocations and classify their argument shape.
CALL_RE = re.compile(
    r'(?:rpc_local_object|rpc_local|spawn_rpc_named|spawn_rpc|host_rpc_named_typed|host_rpc_typed|host_rpc_named|host_rpc|models_rpc|\.rpc|\.decode|\.unary|\.unary_args|\.unary_empty|self\.call)\s*\(\s*\n?\s*(?:&\w+\s*,\s*)?(?:"([a-zA-Z]+/[a-zA-Z]+)"|([A-Z][A-Z0-9_]*))',
)

CONST_RE = re.compile(r'const\s+([A-Z][A-Z0-9_]*)\s*:\s*&str\s*=\s*"([a-zA-Z]+/[a-zA-Z]+)"')


def scan_rust_file(path):
    """Yield per-endpoint invocation records with file/line and raw shape evidence."""
    if not os.path.exists(path):
        return []
    src = open(path).read()
    consts = dict(CONST_RE.findall(src))
    records = []
    for m in CALL_RE.finditer(src):
        line = src[: m.start()].count("\n") + 1
        endpoint = m.group(1) or consts.get(m.group(2) or "")
        if endpoint is None:
            continue
        # Capture the argument expression region following the endpoint literal.
        tail = src[m.end(): m.end() + 1200]
        positional = bool(re.match(r"\s*,\s*(vec!|Vec::new)", tail))
        keys = []
        obj = re.match(r"\s*,\s*json!\(\{", tail)
        if obj:
            # Balance braces inside the first json!({ ... }) object literal.
            depth = 0
            start = m.end() + obj.end() - 1
            end = start
            for k in range(start, min(start + 1000, len(src))):
                if src[k] == "{":
                    depth += 1
                elif src[k] == "}":
                    depth -= 1
                    if depth == 0:
                        end = k
                        break
            # Collect only depth-1 keys of the argument object.
            keys = []
            inner = src[start:end]
            d = 0
            i = 0
            while i < len(inner):
                ch = inner[i]
                if ch in "{[":
                    d += 1
                elif ch in "}]":
                    d -= 1
                elif ch == '"' and d == 1:
                    km = re.match(r'"([a-zA-Z][a-zA-Z0-9]*)"\s*:', inner[i:])
                    if km:
                        keys.append(km.group(1))
                        i += km.end()
                        continue
                i += 1
        records.append({
            "file": path,
            "line": line,
            "endpoint": endpoint,
            "positional_array": positional,
            "arg_keys": keys,
        })
    return records


def scan_rust_tree(rust_root):
    targets = []
    gpui = os.path.join(rust_root, "rust/apps/dsh-gpui/src")
    if os.path.isdir(gpui):
        for f in sorted(os.listdir(gpui)):
            if f.endswith(".rs") and f != "models_host.rs":  # orphaned: not in the module tree
                targets.append(os.path.join(gpui, f))
    webclient = os.path.join(rust_root, "rust/crates/client/web/src/webclient/settings.rs")
    if os.path.exists(webclient):
        targets.append(webclient)
    records = []
    for path in targets:
        records.extend(scan_rust_file(path))
    return records


def diff_contract(endpoints, records):
    violations = []
    missing = []
    covered = set()
    for rec in records:
        ep = endpoints.get(rec["endpoint"])
        if ep is None:
            # Endpoint outside the first-slice oracle inventory: not a violation here.
            continue
        covered.add(rec["endpoint"])
        if rec["positional_array"]:
            violations.append({
                "kind": "positional-array-args",
                "endpoint": rec["endpoint"],
                "file": rec["file"],
                "line": rec["line"],
                "detail": "payload.args must be a plain object keyed by wire parameter names; arrays are rejected by the gateway",
            })
            continue
        if rec["arg_keys"]:
            expected = set(ep["params"])
            unexpected = [k for k in rec["arg_keys"] if k not in expected]
            if unexpected:
                violations.append({
                    "kind": "unexpected-wire-key",
                    "endpoint": rec["endpoint"],
                    "file": rec["file"],
                    "line": rec["line"],
                    "detail": f"keys {unexpected} not in oracle wire parameters {sorted(expected)}",
                })
    return {"violations": violations, "covered_endpoints": sorted(covered)}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--rust-root", default=RUST_ROOT_DEFAULT)
    parser.add_argument("--oracle-root", default=ORACLE_ROOT_DEFAULT)
    parser.add_argument("--out")
    args = parser.parse_args()

    endpoints = extract_oracle_endpoints(args.oracle_root)
    records = scan_rust_tree(args.rust_root)
    result = diff_contract(endpoints, records)
    report = {
        "oracle_root": args.oracle_root,
        "rust_root": args.rust_root,
        "oracle_endpoints": endpoints,
        "scanned_invocations": records,
        "violations": result["violations"],
        "covered_endpoints": result["covered_endpoints"],
        "slice_endpoints_missing_client_coverage": [
            ep for ep in sorted(endpoints)
            if ep.split("/")[0] in ("session", "settings", "credentials") and ep not in result["covered_endpoints"]
        ],
    }
    text = json.dumps(report, indent=2)
    if args.out:
        open(args.out, "w").write(text + "\n")
    else:
        print(text)
    return 1 if result["violations"] else 0


if __name__ == "__main__":
    sys.exit(main())
