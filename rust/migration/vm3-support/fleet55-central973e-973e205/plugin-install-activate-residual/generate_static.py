#!/usr/bin/env python3
"""Exact-candidate static evidence generation for fleet55 plugin-install-activate-residual."""
import hashlib
import json
import os
import re
import shlex
import subprocess
from datetime import datetime, timezone
from pathlib import Path

COMMIT = "973e20525b92dc7cd03d9f693c4dac30531dc9eb"
FLEET54 = "4e9cc5011a648ce53bcf7f3de5bf58f6454b7057"
FLEET53 = "6839679c8d6163bd9a392e397c242a1b385b661f"
FLEET45 = "94dca89161d346718661593dcac0d0b06be36273"
REPO = "/Users/devin/repos/deepseek-harness-gpui"
ORACLE_REPO = "/Users/devin/repos/deepseek-harness"
ART = Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/plugin-install-activate-residual")
MANIFEST = Path("/Users/devin/dsh-fleet55-runtime/build-manifest.json")
RUNTIME = Path("/Users/devin/dsh-fleet55-runtime")

def utc():
    return datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")

def run(argv, cwd=None, check=True):
    cp = subprocess.run(argv, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if check and cp.returncode != 0:
        raise RuntimeError(f"{argv!r} failed: {cp.stderr}")
    return cp

def git_show(path, commit=COMMIT, repo=REPO):
    return run(["git", "-C", repo, "show", f"{commit}:{path}"]).stdout

def object_id(path, commit):
    cp = run(["git", "-C", REPO, "rev-parse", f"{commit}:{path}"], check=False)
    return cp.stdout.strip() if cp.returncode == 0 else None

def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()

def numbered(text, start, end):
    lines = text.splitlines()
    return "".join(f"{i:5}\t{lines[i-1]}\n" for i in range(start, min(end, len(lines)) + 1))

def grep_lines(text, needle):
    return [{"line": i, "text": line.strip()} for i, line in enumerate(text.splitlines(), 1) if needle in line]

def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")

def main():
    ART.mkdir(parents=True, exist_ok=True)
    commands = []
    def record(argv):
        commands.append({"at": utc(), "argv": argv, "shell": " ".join(shlex.quote(x) for x in argv)})

    paths = {
        "gpui_cargo": "rust/apps/dsh-gpui/Cargo.toml",
        "gpui_plugin_manager": "rust/apps/dsh-gpui/src/plugin_manager.rs",
        "gpui_main": "rust/apps/dsh-gpui/src/main.rs",
        "manager": "rust/crates/boot/plugin-manager/src/units/u094b/manager.rs",
        "operations": "rust/crates/boot/plugin-manager/src/units/u094c/operations.rs",
        "patch": "rust/crates/boot/plugin-manager/src/units/u094c/patch.rs",
        "git_transport": "rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs",
        "inventory": "rust/crates/boot/app-boot/src/units/u093a/inventory.rs",
        "app_boot_mod": "rust/crates/boot/app-boot/src/units/u093a/mod.rs",
        "profile_plugins": "rust/crates/boot/app-boot/src/units/u093a/profile_plugins.rs",
        "config_ledger": "rust/crates/client/ui-plugin-manager/src/units/u153a/config_ledger.rs",
        "market_integration": "rust/crates/client/ui-plugin-market/src/units/u157c/integration.rs",
        "desktop_remote": "rust/apps/dsh/src/desktop_remote.rs",
    }
    for p in paths.values():
        record(["git", "-C", REPO, "show", f"{COMMIT}:{p}"])
    src = {key: git_show(path) for key, path in paths.items()}

    drift = {}
    for key, path in paths.items():
        drift[key] = {
            "path": path,
            "fleet45_object": object_id(path, FLEET45),
            "fleet53_object": object_id(path, FLEET53),
            "fleet54_object": object_id(path, FLEET54),
            "candidate_object": object_id(path, COMMIT),
        }
        drift[key]["same_as_fleet53"] = drift[key]["fleet53_object"] == drift[key]["candidate_object"]
        drift[key]["same_as_fleet54"] = drift[key]["fleet54_object"] == drift[key]["candidate_object"]
        drift[key]["same_as_fleet45"] = drift[key]["fleet45_object"] == drift[key]["candidate_object"]

    manager = src["manager"]
    operations = src["operations"]
    gpui = src["gpui_plugin_manager"]
    cargo = src["gpui_cargo"]
    inventory = src["inventory"]
    appmod = src["app_boot_mod"]

    install_range = "\n".join(manager.splitlines()[1069:1238])
    enable_bundle_range = "\n".join(manager.splitlines()[982:1008])
    persist_range = "\n".join(manager.splitlines()[225:267])
    list_versions_range = "\n".join(manager.splitlines()[1522:1644])
    update_before_remove = "\n".join(manager.splitlines()[1655:1788])

    # Mechanical facts. Each fact is phrased so `true` is the direct observation,
    # not implicitly a pass; interpretation lives in pass-fail-matrix.json.
    facts = {
        "gpui_cargo_has_plugin_manager_dependency": "dsh-client-ui-plugin-manager" in cargo,
        "gpui_cargo_has_plugin_market_dependency": "dsh-client-ui-plugin-market" in cargo,
        "gpui_source_mentions_plugin_market_crate": "plugin_market" in gpui or "PluginMarket" in gpui,
        "gpui_tab_vector_initially_empty_line": grep_lines(gpui, "tabs: Vec::new()"),
        "gpui_self_tabs_reads": grep_lines(gpui, "self.tabs"),
        "gpui_tabs_mutation_lines": [x for x in grep_lines(gpui, "tabs") if re.search(r"self\.tabs\s*=|self\.tabs\.push|tabs\.push", x["text"])],
        "install_log_event_lines": grep_lines(manager, "PLUGIN_MANAGER_INSTALL_LOG_EVENT"),
        "install_state_event_lines": grep_lines(manager, "PLUGIN_MANAGER_INSTALL_STATE_EVENT"),
        "update_state_event_lines": grep_lines(manager, "PLUGIN_MANAGER_UPDATE_STATE_EVENT"),
        "operation_options_mentions_on_output": "on_output" in "\n".join(manager.splitlines()[210:221]),
        "manager_contains_on_output_anywhere": "on_output" in manager,
        "applying_false_line": grep_lines(manager, "applying: false"),
        "applying_true_assignment_lines": [x for x in grep_lines(manager, "applying") if re.search(r"applying\s*=\s*true|applying:\s*true", x["text"])],
        "cancel_uses_only_synchronous_cancel": "cancellation.cancel();" in manager and "async fn cancel_install" not in manager,
        "install_path_activate_new_bundles_false": "activate_new_bundles" in install_range,
        "remove_path_activate_new_bundles_false_lines": grep_lines(manager, "activate_new_bundles"),
        "dependencies_last_fallback_line": grep_lines(manager, "dependencies.keys().last()"),
        "operations_expected_gate_lines": grep_lines(operations, "options.expected"),
        "operations_activation_default_lines": grep_lines(operations, "activate_new_bundles"),
        "inspect_transport_error_continue_line": grep_lines(manager, "let Ok(answer) = answer else { continue }"),
        "inspect_final_notfound_lines": grep_lines(manager, "no registry names"),
        "installed_from_lines": grep_lines(manager, "installed_from"),
        "list_versions_range_uses_installed_from": "installed_from" in list_versions_range,
        "list_versions_detail_break_lines": [x for x in grep_lines(manager, "let Ok(detail) = detail else { break }") if 1570 <= x["line"] <= 1610],
        "update_state_emit_lines_outside_declaration": [x for x in grep_lines(manager, "PLUGIN_MANAGER_UPDATE_STATE_EVENT") if x["line"] != 1908],
        "update_before_remove_mentions_inspect": "inspect(" in update_before_remove or "view_profile_package" in update_before_remove,
        "update_remove_line": grep_lines(manager, "self.remove_bundle(name).await"),
        "choose_git_transport_mentions_in_manager": grep_lines(manager, "choose_git_transport"),
        "choose_git_transport_mentions_in_operations": grep_lines(operations, "choose_git_transport"),
        "hmr_legacy_admission_lines": grep_lines(inventory, '"@deepseek-ai/dsh-hmr"'),
        "builtin_factory_hmr_mentions": grep_lines(appmod, "hmr"),
        "manager_concrete_hmr_lookup_lines": grep_lines(manager, "ctx.get::<dsh_boot_hmr"),
        "changeapplication_overridden_lines": grep_lines(manager, "ChangeApplication::Overridden"),
        "set_bundle_range_has_management_required": "ManagementRequired" in enable_bundle_range,
        "persist_range_has_platform_or_compatibility_validation": any(x in persist_range for x in ["assert_bundle_platform", "evaluate_plugin_compatibility", "compose_entries"]),
        "gpui_configledger_default_lines": grep_lines(gpui, "ConfigLedger::default()"),
        "gpui_configledger_source_mentions": grep_lines(gpui, "ConfigLedgerSource"),
        "gpui_hardcoded_official_items_lines": grep_lines(gpui, "rebuild_official_items"),
        "manager_pluginpackages_refresh_mentions": [x for x in grep_lines(manager, "refresh") if "refreshPackages" in x["text"] or "packages.refresh" in x["text"] or ".refresh(" in x["text"]],
        "profile_write_bundles_lines": grep_lines(src["profile_plugins"], "write_profile_bundles"),
        "patch_atomic_write_lines": grep_lines(src["patch"], "write_file_atomic"),
    }

    # Exact candidate excerpts, numbered at source line.
    excerpts = {
        "candidate-manager-install-cancel.txt": numbered(manager, 1070, 1345),
        "candidate-manager-inspect-listversions.txt": numbered(manager, 902, 978) + "\n" + numbered(manager, 1523, 1644),
        "candidate-manager-enable-persistence.txt": numbered(manager, 223, 270) + "\n" + numbered(manager, 983, 1068),
        "candidate-manager-remove-update.txt": numbered(manager, 1359, 1480) + "\n" + numbered(manager, 1646, 1863),
        "candidate-manager-hmr-events.txt": numbered(manager, 352, 379) + "\n" + numbered(manager, 1904, 2058) + "\n" + numbered(manager, 2279, 2324),
        "candidate-operations-activation-target.txt": numbered(operations, 717, 785) + "\n" + numbered(operations, 927, 1115),
        "candidate-patch-persistence.txt": numbered(src["patch"], 342, 440),
        "candidate-profile-plugin-persistence.txt": numbered(src["profile_plugins"], 106, 115),
        "candidate-gpui-composition.txt": numbered(cargo, 35, 48) + "\n" + numbered(gpui, 13, 36) + "\n" + numbered(gpui, 480, 490) + "\n" + numbered(gpui, 777, 827) + "\n" + numbered(gpui, 1406, 1510) + "\n" + numbered(gpui, 2160, 2182),
        "candidate-hmr-composition.txt": numbered(inventory, 426, 438) + "\n" + numbered(appmod, 94, 105),
        "candidate-config-ledger.txt": numbered(src["config_ledger"], 1, 122),
        "candidate-market-integration.txt": numbered(src["market_integration"], 1, 120),
    }
    for name, text in excerpts.items():
        write(ART / "excerpts" / name, text)

    # Oracle excerpts, using the checked-out oracle commit recorded below.
    oracle_files = {
        "plugin_manager": "packages/boot/plugin-manager/src/index.ts",
        "plugin_market": "packages/client/ui-plugin-market/src/client/index.ts",
        "config_ledger": "packages/client/ui-plugin-manager/src/client/config-ledger.ts",
        "base_patch": "packages/bundle/base/cordis.patch.yml",
    }
    oracle_text = {}
    for key, rel in oracle_files.items():
        record(["git", "-C", ORACLE_REPO, "show", f"HEAD:{rel}"])
        oracle_text[key] = run(["git", "-C", ORACLE_REPO, "show", f"HEAD:{rel}"]).stdout
    oracle_excerpts = {
        "oracle-install-cancel-target.txt": numbered(oracle_text["plugin_manager"], 1000, 1245),
        "oracle-registry-versions-update.txt": numbered(oracle_text["plugin_manager"], 621, 766) + "\n" + numbered(oracle_text["plugin_manager"], 853, 970),
        "oracle-enable-reload.txt": numbered(oracle_text["plugin_manager"], 1278, 1367),
        "oracle-remove.txt": numbered(oracle_text["plugin_manager"], 1150, 1188),
        "oracle-plugin-market.txt": numbered(oracle_text["plugin_market"], 1, 70),
        "oracle-config-ledger.txt": numbered(oracle_text["config_ledger"], 1, 105),
        "oracle-base-patch.txt": numbered(oracle_text["base_patch"], 14, 32),
    }
    for name, text in oracle_excerpts.items():
        write(ART / "excerpts" / name, text)

    mechanical = []
    def grep_report(name, path, pattern):
        argv = ["git", "-C", REPO, "grep", "-n", "-E", pattern, COMMIT, "--", path]
        cp = run(argv, check=False)
        record(argv)
        mechanical.append(f"## {name}\n$ {' '.join(shlex.quote(x) for x in argv)}\nexit={cp.returncode}\n{cp.stdout}{cp.stderr}\n")
    grep_report("gpui market composition", "rust/apps/dsh-gpui", "dsh-client-ui-plugin-market|PluginMarket|plugin_market")
    grep_report("gpui plugins.tab composition", "rust/apps/dsh-gpui", "plugins\\.tab|discover")
    grep_report("manager install/update event uses", "rust/crates/boot/plugin-manager/src/units/u094b/manager.rs", "PLUGIN_MANAGER_(INSTALL_LOG|UPDATE_STATE|INSTALL_STATE)_EVENT")
    grep_report("manager overridden result", "rust/crates/boot/plugin-manager/src/units/u094b/manager.rs", "ChangeApplication::Overridden")
    grep_report("git transport use", "rust/crates/boot/plugin-manager/src/units", "choose_git_transport")
    grep_report("hmr boot composition", "rust/crates/boot/app-boot/src/units/u093a", "dsh-hmr|Hmr|hmr")
    grep_report("gpui generic ledger", "rust/apps/dsh-gpui/src/plugin_manager.rs", "ConfigLedgerSource|ConfigLedger::default|rebuild_official_items")
    write(ART / "mechanical-grep.txt", "\n".join(mechanical))

    # Binary freshness is static verification only here; runtime launch evidence is separate.
    manifest = json.loads(MANIFEST.read_text())
    binary = {}
    for name in ("dsh", "dsh-gpui"):
        p = RUNTIME / name
        st = p.stat()
        binary[name] = {
            "path": str(p),
            "actual_sha256": sha256_file(p),
            "actual_size": st.st_size,
            "actual_mtime_epoch": st.st_mtime,
            "manifest": manifest.get("files", {}).get(name),
        }
        binary[name]["manifest_match"] = (
            binary[name]["actual_sha256"] == binary[name]["manifest"].get("sha256")
            and binary[name]["actual_size"] == binary[name]["manifest"].get("size")
        )
    binary_verification = {
        "verified_at": utc(),
        "manifest_path": str(MANIFEST),
        "manifest_candidate_commit": manifest.get("candidate_commit"),
        "exact_candidate": manifest.get("candidate_commit") == COMMIT,
        "manifest_built_at": manifest.get("built_at"),
        "build_exit": manifest.get("build_exit"),
        "source_worktree": manifest.get("source_worktree"),
        "source_worktree_head": run(["git", "-C", manifest.get("source_worktree", "/nonexistent"), "rev-parse", "HEAD"], check=False).stdout.strip(),
        "binaries": binary,
    }
    write(ART / "binary-verification.json", json.dumps(binary_verification, indent=2) + "\n")
    write(ART / "build-manifest-copy.json", json.dumps(manifest, indent=2) + "\n")

    oracle_head = run(["git", "-C", ORACLE_REPO, "rev-parse", "HEAD"]).stdout.strip()
    analysis = {
        "generated_at": utc(),
        "candidate_commit": COMMIT,
        "oracle_commit": oracle_head,
        "drift": drift,
        "facts": facts,
        "interpretation": {
            "unchanged_core_manager_since_fleet53": drift["manager"]["same_as_fleet53"] and drift["operations"]["same_as_fleet53"],
            "unchanged_core_manager_since_fleet54": drift["manager"]["same_as_fleet54"] and drift["operations"]["same_as_fleet54"],
            "gpui_market_not_composed": not facts["gpui_cargo_has_plugin_market_dependency"] and not facts["gpui_source_mentions_plugin_market_crate"] and not facts["gpui_tabs_mutation_lines"],
            "install_log_never_emitted": len(facts["install_log_event_lines"]) == 1 and not facts["operation_options_mentions_on_output"],
            "update_state_never_emitted": len(facts["update_state_event_lines"]) == 1 and not facts["update_state_emit_lines_outside_declaration"],
            "cancellation_applying_never_becomes_true": bool(facts["applying_false_line"]) and not facts["applying_true_assignment_lines"],
            "service_install_does_not_suppress_cli_autoactivation": not facts["install_path_activate_new_bundles_false"],
            "management_bundle_guard_absent_from_set_bundle_enabled": not facts["set_bundle_range_has_management_required"],
            "prewrite_enable_validation_absent": not facts["persist_range_has_platform_or_compatibility_validation"],
            "overridden_application_never_produced": not facts["changeapplication_overridden_lines"],
        },
    }
    write(ART / "static-analysis.json", json.dumps(analysis, indent=2) + "\n")
    write(ART / "file-drift.json", json.dumps(drift, indent=2) + "\n")
    write(ART / "commands.txt", "\n".join(x["shell"] for x in commands) + "\n")
    print(json.dumps({"status": "ok", "artifact": str(ART), "generated_at": analysis["generated_at"]}))

if __name__ == "__main__":
    main()
