#!/usr/bin/env python3
"""Build the integration-tools-execution static inventory.

Read-only inputs: the GPUI rewrite clone, the TypeScript oracle clone, and the
copied ownership files. Outputs are written only in this support directory.
"""

from __future__ import annotations

import csv
import json
import os
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
REWRITE = Path(os.environ.get("DSH_GPUI_REPO", "/Users/devin/repos/deepseek-harness-gpui"))
ORACLE = Path(os.environ.get("DSH_ORACLE_REPO", "/Users/devin/repos/deepseek-harness"))
OWNERSHIP = HERE.parent / "ownership"
BRANCH = "origin/devin/lane-ui-conversation-tools"
BASE = "origin/main"
GROUPS = ["fs", "shell", "subprocess", "sandbox", "terminal", "ssh", "lsp", "web", "mcp", "ptc-runtime"]


def git(*args: str) -> str:
    return subprocess.check_output(["git", "-C", str(REWRITE), *args], text=True, errors="replace")


def git_lines(*args: str) -> list[str]:
    return git(*args).splitlines()


def git_show(ref_path: str) -> str:
    try:
        return git("show", ref_path)
    except subprocess.CalledProcessError:
        return ""


def scope_files(branch: str, scope: str) -> list[str]:
    try:
        return [p for p in git_lines("ls-tree", "-r", "--name-only", branch, scope) if p.endswith((".rs", ".md"))]
    except subprocess.CalledProcessError:
        return []


def load_json(path: Path):
    return json.loads(path.read_text())


def package_jsons() -> tuple[dict[str, str], dict[str, dict]]:
    packages: dict[str, str] = {}
    data: dict[str, dict] = {}
    for group in GROUPS:
        root = ORACLE / "packages" / group
        if not root.is_dir():
            continue
        for child in sorted(root.iterdir()):
            pj = child / "package.json"
            if not pj.exists():
                continue
            item = json.loads(pj.read_text())
            name = item["name"]
            rel = str(child.relative_to(ORACLE))
            packages[name] = rel
            data[name] = item
    return packages, data


def dependency_levels() -> tuple[list[dict], dict[str, dict]]:
    names, data = package_jsons()
    internal: dict[str, set[str]] = {name: set() for name in names}
    external: dict[str, set[str]] = {name: set() for name in names}
    for name, item in data.items():
        deps = set(item.get("dependencies", {})) | set(item.get("peerDependencies", {}))
        for dep in deps:
            if dep in names:
                internal[name].add(dep)
            elif dep.startswith("@deepseek-ai/dsh-"):
                external[name].add(dep)
    remaining = set(names)
    levels: list[list[str]] = []
    while remaining:
        ready = sorted(name for name in remaining if not (internal[name] & remaining))
        if not ready:
            raise RuntimeError(f"cycle in relevant package graph: {sorted(remaining)}")
        levels.append(ready)
        remaining.difference_update(ready)
    level_rows = []
    for index, level in enumerate(levels):
        level_rows.append({
            "level": index,
            "packages": [{"name": name, "source": names[name]} for name in level],
        })
    edges = {
        names[name]: {
            "package": name,
            "internal_dependencies": sorted(internal[name], key=lambda dep: names[dep]),
            "internal_dependency_sources": [names[dep] for dep in sorted(internal[name], key=lambda dep: names[dep])],
            "external_dsh_prerequisites": sorted(external[name]),
        }
        for name in names
    }
    return level_rows, edges


def main() -> None:
    report = load_json(OWNERSHIP / "dsh-ownership-report.json")
    migration_manifest = load_json(REWRITE / "rust/migration/manifest.json")
    exact_ownership = {item["target_scope"]: item for item in report["flat_scope_ownership"]}
    package_ownership = {
        (item["source_package"], item["crate"], item["target"]): item
        for item in report["flat_scope_ownership"]
    }
    scopes = []
    changed_output = git_lines("diff", "--name-only", f"{BASE}..{BRANCH}", "--", "rust/crates")
    changed_files = set(changed_output)
    for unit in migration_manifest["units"]:
        for package in unit["packages"]:
            scope = package["target_scope"]
            parts = scope.split("/")
            if len(parts) < 4 or parts[:2] != ["rust", "crates"] or parts[2] not in GROUPS:
                continue
            exact = exact_ownership.get(scope)
            rollup = package_ownership.get((package["source"], package["crate"], package["target"]))
            owner_exact = exact["owner"] if exact else None
            owner_inferred = rollup["owner"] if rollup else None
            ownership_status = exact["status"] if exact else (
                "inferred_from_package_rollup" if rollup else "owner_not_found_in_report"
            )
            files = scope_files(BRANCH, scope)
            rs_files = [p for p in files if p.endswith(".rs")]
            rs_lines = 0
            for path in rs_files:
                body = git_show(f"{BRANCH}:{path}")
                rs_lines += len(body.splitlines())
            scope_changed = any(p.startswith(scope + "/") for p in changed_files)
            manifest_path = package["target"] + "/Cargo.toml"
            manifest = git_show(f"{BRANCH}:{manifest_path}")
            dependency_lines = []
            in_deps = False
            for number, line in enumerate(manifest.splitlines(), 1):
                if line.startswith("["):
                    in_deps = line in {"[dependencies]", "[dev-dependencies]", "[build-dependencies]"} or line.startswith("[target.")
                elif in_deps and line.strip() and not line.strip().startswith("#"):
                    dependency_lines.append({"line": number, "text": line.strip()})
            scopes.append({
                "group": parts[2],
                "crate": package["crate"],
                "source_package": package["source"],
                "target_scope": scope,
                "unit_id": unit["id"],
                "owner": owner_exact or owner_inferred or "unknown",
                "owner_exact": owner_exact,
                "owner_inferred_from_package_rollup": owner_inferred,
                "ownership_status": ownership_status,
                "has_exact_ownership_entry": exact is not None,
                "oracle_loc": package["loc"],
                "oracle_files": [entry["path"] for entry in package["files"]],
                "visible_branch": BRANCH,
                "changed_in_visible_branch": scope_changed,
                "rust_files_in_visible_branch": len(rs_files),
                "rust_lines_in_visible_branch_scope": rs_lines,
                "mod_placeholder": "Replace this placeholder" in git_show(f"{BRANCH}:{scope}/mod.rs"),
                "public_unit_modules": sorted({p.split("/")[-1] for p in rs_files}),
                "cargo_dependency_lines": dependency_lines,
            })
    scopes.sort(key=lambda row: row["target_scope"])

    overlap = [
        row for row in scopes
        if (row["ownership_status"] == "reassigned_to_support_lane" or (
            row["ownership_status"] == "inferred_from_package_rollup" and row["owner"].startswith(("vm2-", "support-"))
        )) and row["changed_in_visible_branch"]
    ]
    placeholders = [row for row in scopes if row["mod_placeholder"]]

    remote_refs = set(git_lines("branch", "-r", "--format=%(refname:short)"))
    expected_support_refs = {
        "vm2-execution-runtime": ["origin/devin/vm2-execution-runtime", "origin/devin/support-vm2-execution-runtime"],
        "vm2-fs-shell-terminal": ["origin/devin/vm2-fs-shell-terminal", "origin/devin/support-vm2-fs-shell-terminal"],
        "support-app-profiles": ["origin/devin/support-app-profiles"],
    }
    branch_visibility = {
        lane: {"expected_refs": refs, "visible_refs": [ref for ref in refs if ref in remote_refs]}
        for lane, refs in expected_support_refs.items()
    }

    levels, edges = dependency_levels()

    interactive_impls = git_lines("grep", "-n", "impl InteractiveProvider", BRANCH, "--", "rust/crates")
    production_interactive_impls = [line for line in interactive_impls if "/tests.rs" not in line]
    terminal_bash_placeholder = any(
        row["target_scope"] == "rust/crates/terminal/terminal-bash/src/units/u113c" and row["mod_placeholder"]
        for row in scopes
    )
    web_unit = git_show(f"{BRANCH}:rust/crates/web/web/src/units/u109b/mod.rs")
    missing_provider_implementations = [
        {
            "capability": "interactive subprocess provider required by lsp-stdio",
            "evidence": "lsp-stdio README line 5 says the crate does not supply the local/SSH interactive spawn adapter; production impl search result is empty",
            "production_implementation_observed": bool(production_interactive_impls),
        },
        {
            "capability": "terminal PTY backend required by terminal service and persistent shell tools",
            "evidence": "terminal README lines 3-5 says the runtime does not supply the platform PTY backend; terminal-bash/u113c is a placeholder",
            "production_implementation_observed": not terminal_bash_placeholder,
        },
        {
            "capability": "web provider selection/runtime service",
            "evidence": "web/u109b/mod.rs contains provider traits but no WebRuntime symbol; oracle WebRuntime owns registration, selection, readiness, and events",
            "production_implementation_observed": "WebRuntime" in web_unit,
        },
    ]

    contract_blockers = [
        {
            "id": "temporary-tool-facade-mismatch",
            "severity": "critical",
            "evidence": [
                "fs/fs/u113a/tool_facade.rs lines 69-75: Tool::execute(input, context) -> Result<Value, ToolError>",
                "core/src/lib.rs lines 212-220: central scaffold ToolSchema uses input_schema",
                "packages/llm/llm/src/types.ts lines 517-528: oracle ToolSchema uses parameters and is owned by dsh-llm",
                "lane-core-runtime core/tools/u022a/mod.rs lines 180-186: ToolHandler::execute(call_id,args) -> ToolExecutionOutcome",
            ],
            "affected_examples": ["tool-fs", "tool-bash", "tool-lsp", "tool-web", "mcp-manager", "mcp-resources"],
        },
        {
            "id": "filesystem-sync-narrow-seam",
            "severity": "critical",
            "evidence": [
                "fs/fs/src/operations.rs lines 157-176: synchronous resolve/stat/list/read/write/edit trait",
                "packages/fs/fs/src/index.ts lines 149-190 and 198-350: async execution-world API with cancellation, streaming/range reads, patch/delete/move and per-call sandbox policy",
            ],
        },
        {
            "id": "shell-policy-and-async-contract-loss",
            "severity": "critical",
            "evidence": [
                "shell/shell/src/execution.rs lines 28-40: sandbox_policy is Option<String>",
                "shell/shell/src/execution.rs lines 124-143: execute synchronously returns a process object",
                "packages/shell/shell/src/types.ts lines 61-104 and 111-137: oracle carries structured SandboxExecutionPolicy",
                "packages/sandbox/sandbox/src/index.ts lines 48-68 and 78-84: policy has mode/workspace/roots/sessionId and is per call",
            ],
        },
        {
            "id": "split-cancellation-types",
            "severity": "critical",
            "evidence": [
                "subprocess/subprocess/src/execution.rs lines 10-38: custom watch CancellationToken",
                "fs/fs/u113a/tool_facade.rs lines 7-13: tokio_util CancellationToken in ToolContext",
                "terminal/backend.rs line 2 versus terminal/u114b/mod.rs line 5: different token families in adjacent terminal contracts",
            ],
        },
        {
            "id": "service-lifecycle-absent",
            "severity": "high",
            "evidence": [
                "packages/subprocess/subprocess/src/index.ts lines 95-127, packages/shell/shell/src/index.ts lines 36-67, packages/fs/fs/src/index.ts lines 104-107: oracle seams are Cordis services",
                "rust/migration/fusion/rust-gpui-integration-plan.md lines 31-32: providers must register at profile boot behind service definitions",
            ],
        },
        {
            "id": "mcp-local-transport-and-feature-gaps",
            "severity": "high",
            "evidence": [
                "mcp-client/u106a/stdio.rs lines 250-260: direct tokio::process spawn bypasses subprocess provider seam",
                "mcp-manager/u109b/README.md lines 7-9: reconnect/backoff, authorization, HTTP transport, SDK negotiation, credential redaction and attachment/model admission are not connected",
            ],
        },
        {
            "id": "web-runtime-missing",
            "severity": "high",
            "evidence": [
                "web/u109b/mod.rs lines 38-90: provider traits only",
                "packages/web/web/src/index.ts lines 104-150 and 198-250: oracle WebRuntime owns registration, provider selection, readiness, capping, search and fetch",
            ],
        },
        {
            "id": "terminal-backend-missing",
            "severity": "high",
            "evidence": [
                "terminal/u114b/mod.rs lines 135-154: backend traits",
                "terminal/u114b/README.md lines 3-5: runtime does not supply the platform PTY backend",
                "terminal-bash/u113c/mod.rs: placeholder",
            ],
        },
        {
            "id": "ssh-and-ptc-absent",
            "severity": "high",
            "evidence": [
                "all five SSH scopes and all four PTC scopes are placeholders in the visible branch inventory",
                "packages/ptc-runtime/ptc-runtime/src/index.ts lines 80-164: oracle requires isolation, owner release, initializer lifecycle, resolve/run split and disposal quiescence",
            ],
        },
    ]

    output = {
        "lane": "integration-tools-execution",
        "method": "read-only static inspection; no cargo compilation or git mutation was run",
        "revisions": {
            "origin/main": git("rev-parse", "origin/main").strip(),
            "origin/gpui-rust-rewrite": git("rev-parse", "origin/gpui-rust-rewrite").strip(),
            BRANCH: git("rev-parse", BRANCH).strip(),
            "origin/devin/lane-core-runtime": git("rev-parse", "origin/devin/lane-core-runtime").strip(),
            "origin/devin/lane-api-model": git("rev-parse", "origin/devin/lane-api-model").strip(),
        },
        "verified_facts": {
            "scope_count": len(scopes),
            "exact_ownership_entry_count": sum(1 for row in scopes if row["has_exact_ownership_entry"]),
            "package_rollup_inferred_count": sum(1 for row in scopes if row["ownership_status"] == "inferred_from_package_rollup"),
            "oracle_loc": sum(row["oracle_loc"] for row in scopes),
            "owner_summary": sorted({row["owner"] for row in scopes}),
            "scopes": scopes,
            "support_overlap_in_lane_ui_conversation_tools": overlap,
            "placeholder_scope_count": len(placeholders),
            "placeholder_scopes": placeholders,
            "branch_visibility": branch_visibility,
            "oracle_dependency_levels": levels,
            "oracle_dependency_edges": edges,
            "missing_provider_implementations": missing_provider_implementations,
            "support_assignment_line_evidence": {
                "vm2-execution-runtime": "ownership/shared-support-assignments.json lines 1652-1788",
                "vm2-fs-shell-terminal": "ownership/shared-support-assignments.json lines 1789-1928",
            },
        },
        "inference": {
            "contract_blockers": contract_blockers,
            "integration_order": [
                "Freeze canonical core/llm/tool/error/cancellation contracts before execution leaves; the oracle places ToolSchema in dsh-llm and ToolDefinition execution in dsh-tools.",
                "Port primitive service definitions and pure helpers first: fs-patch, subprocess, sandbox, terminal, lsp, web, mcp-resources/account, ptc-runtime, win32-process.",
                "Port local providers and transport-independent adapters: fs-local, subprocess-local including interactive/PTY support, sandbox-local/windows-acl, bash/pwsh local, lsp-stdio, web providers, mcp-client stdio, ptc-runtime-node.",
                "Port policy and sandbox adapters: sandbox-policy, fs-observation-policy, fs-sandbox, bash/pwsh sandbox, shell-env.",
                "Only then register model-facing tools in the canonical core registry: tool-fs, tool-fs-search, str-replace editor, foreground/persistent bash/pwsh, tool-lsp, tool-web, MCP manager/resources.",
                "Integrate SSH composition last because ssh and ssh-helper-runtime depend on local fs/subprocess/sandbox plus PTC node; then layer subprocess-ssh, fs-ssh, sandbox-ssh.",
            ],
            "compile_readiness": [
                "No compile failure is claimed: cargo was intentionally not run on this constrained VM.",
                "A green scaffold check is not readiness evidence because most generated crates expose only units/prelude dependencies; this is also stated by rust/migration/fusion/rust-gpui-integration-plan.md lines 19-23.",
                "Integration compile cannot be meaningfully rehearsed until the vm2-execution-runtime and vm2-fs-shell-terminal implementations are visible; neither expected remote ref was present in the inspected clone.",
            ],
        },
    }

    (HERE / "integration-readiness.json").write_text(json.dumps(output, indent=2, sort_keys=True) + "\n")
    with (HERE / "scope-inventory.csv").open("w", newline="") as handle:
        fieldnames = [
            "group", "crate", "source_package", "target_scope", "unit_id", "owner", "owner_exact",
            "owner_inferred_from_package_rollup", "ownership_status", "has_exact_ownership_entry",
            "oracle_loc", "changed_in_visible_branch", "rust_files_in_visible_branch",
            "rust_lines_in_visible_branch_scope", "mod_placeholder",
        ]
        writer = csv.DictWriter(handle, fieldnames=fieldnames)
        writer.writeheader()
        for row in scopes:
            writer.writerow({key: row[key] for key in fieldnames})


if __name__ == "__main__":
    main()
