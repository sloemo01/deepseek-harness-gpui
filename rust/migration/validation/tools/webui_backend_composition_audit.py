#!/usr/bin/env python3
"""Keyless static audit of Rust WebUI backend composition wiring.

This harness intentionally uses source inspection only. It distinguishes real
production wiring from composition-looking fragments that are disconnected,
legacy-only, or explicitly stubbed. The JSON verdict is meant for migration
lane evidence; exit status is nonzero while required blockers remain.

Usage: webui_backend_composition_audit.py [--out verdict.json]
"""

import json
import re
import sys
from pathlib import Path


RUST_ROOT = Path(__file__).resolve().parents[3]


def read(relative):
    return (RUST_ROOT / relative).read_text()


def line_numbers(text, needle):
    return [index for index, line in enumerate(text.splitlines(), 1) if needle in line]


def first_line(text, needle):
    lines = line_numbers(text, needle)
    return lines[0] if lines else None


def evidence(path, line, detail):
    return {"path": path, "line": line, "detail": detail}


def check(name, passed, evidence_rows, impact):
    return {
        "name": name,
        "status": "pass" if passed else "fail",
        "evidence": evidence_rows,
        "impact": impact,
    }


def extract_between(text, start_needle, end_needle):
    start = text.find(start_needle)
    if start < 0:
        return ""
    end = text.find(end_needle, start)
    return text[start:end if end >= 0 else len(text)]


def audit():
    base_patch = read("crates/bundle/base/oracle/cordis.patch.yml")
    web_patch = read("crates/bundle/web-app/oracle/cordis.patch.yml")
    factories = read("crates/boot/app-boot/src/units/u093a/factories.rs")
    inventory = read("crates/boot/app-boot/src/units/u093a/inventory.rs")
    runtime_boot = read("apps/dsh/src/runtime_boot.rs")
    main = read("apps/dsh/src/main.rs")
    backend = read("apps/web/src/backend.rs")
    web_bin = read("apps/web/src/bin/dsh-web.rs")
    desktop_remote = read("apps/dsh/src/desktop_remote.rs")
    loader_activation = read("crates/vendor/loader/src/units/u101b/activation.rs")
    connection = read("crates/client/connection/src/units/u139b/service.rs")
    node_worker = read("crates/cordis/src/js_bridge/node_worker.rs")
    composer = read("crates/api/session-controller/src/units/u002/composer.rs")
    composer_smoke = read("crates/api/session-controller/tests/composer_smoke.rs")
    parity_doc = read("migration/fusion/backend-parity-fixture-harness.md")

    rows = {
        "session": first_line(base_patch, "- id: session"),
        "agent": first_line(base_patch, "- id: agent"),
        "session-projection": first_line(base_patch, "- id: session-projection"),
        "tools": first_line(base_patch, "- id: tools"),
        "system-prompt": first_line(base_patch, "- id: system-prompt"),
        "agent-loop": first_line(base_patch, "- id: agent-loop"),
        "webserver": first_line(web_patch, "- id: webserver"),
    }
    declared = check(
        "oracle rows declare core and webserver composition",
        all(line is not None for line in rows.values()),
        [evidence("rust/crates/bundle/base/oracle/cordis.patch.yml", line, key) for key, line in rows.items() if key != "webserver"]
        + [evidence("rust/crates/bundle/web-app/oracle/cordis.patch.yml", rows["webserver"], "webserver")],
        "The composed web profile declares the required rows; declaration alone is not activation or behavioral wiring.",
    )

    factory_names = [
        "@deepseek-ai/dsh-session",
        "@deepseek-ai/dsh-session-projection",
        "@deepseek-ai/dsh-agent",
        "@deepseek-ai/dsh-system-prompt",
        "@deepseek-ai/dsh-tools",
        "@deepseek-ai/dsh-agent-loop",
        "@deepseek-ai/dsh-host-webserver",
    ]
    factory_rows = [
        evidence(
            "rust/crates/boot/app-boot/src/units/u093a/factories.rs",
            first_line(factories, name),
            name,
        )
        for name in factory_names
    ]
    factories_registered = check(
        "native factories registered for core service keys",
        all(row["line"] is not None for row in factory_rows),
        factory_rows
        + [
            evidence(
                "rust/apps/dsh/src/runtime_boot.rs",
                first_line(runtime_boot, "app_boot::register_builtin_factories"),
                "production boot registers builtin factories",
            )
        ],
        "Factory registration exists for the central service rows, but this proves only activation-plane availability.",
    )

    loader_rows = [
        evidence(
            "rust/crates/vendor/loader/src/units/u101b/activation.rs",
            first_line(loader_activation, "pub struct LoaderService"),
            "loader service type",
        ),
        evidence(
            "rust/crates/vendor/loader/src/units/u101b/activation.rs",
            first_line(loader_activation, 'ctx.provide("loader"'),
            "loader service publication",
        ),
    ]
    loader = check(
        "loader service is published during activation",
        all(row["line"] is not None for row in loader_rows),
        loader_rows,
        "The activation inventory surface exists independent of whether product rows interoperate.",
    )

    agent_loop_impl = extract_between(factories, "impl Plugin for AgentLoopPlugin", "struct AgentLoopFactory")
    consumed = sorted(set(re.findall(r'ctx\.get::<[^>]+>\("([^"]+)"\)', agent_loop_impl)))
    shell_line = first_line(factories, "turn driving remains owned")
    agent_loop = check(
        "agent-loop consumes llm/tools/systemPrompt/sessionProjections for execution",
        all(key in consumed for key in ["llm", "tools", "systemPrompt", "sessionProjections"]) and shell_line is None,
        [
            evidence(
                "rust/crates/boot/app-boot/src/units/u093a/factories.rs",
                shell_line,
                "NativeAgentLoopService is documented as a shell; turn driving remains elsewhere",
            ),
            evidence(
                "rust/crates/boot/app-boot/src/units/u093a/factories.rs",
                first_line(factories, "impl Plugin for AgentLoopPlugin"),
                "apply consumes only: " + (", ".join(consumed) if consumed else "none"),
            ),
        ],
        "Activation ordering requires llm/tools/systemPrompt/sessionProjections, but AgentLoopPlugin reads only agents and sessions. No production turn executor is constructed here.",
    )

    session_controller_legacy_line = first_line(inventory, 'name: "@deepseek-ai/dsh-api-session-controller"')
    session_controller_native_line = first_line(factories, '"@deepseek-ai/dsh-api-session-controller"')
    session_controller = check(
        "session-controller has a native production factory",
        session_controller_native_line is not None,
        [
            evidence(
                "rust/crates/boot/app-boot/src/units/u093a/inventory.rs",
                session_controller_legacy_line,
                "session-controller remains an explicit legacy compatibility admission",
            ),
            evidence(
                "rust/crates/boot/app-boot/src/units/u093a/factories.rs",
                session_controller_native_line,
                "native factory registration absent" if session_controller_native_line is None else "native factory registration present",
            ),
        ],
        "The crate contains composer/host machinery, but the production loader has no native session-controller factory. The profile row resolves through the JS compatibility boundary instead.",
    )

    bridge_presence_line = first_line(node_worker, "if (serviceNames.has(name)) return {};")
    bridge_sanitize_line = first_line(node_worker, "providedServices[key] = sanitizeJson(value);")
    bridge = check(
        "legacy JS plugins interoperate with native service objects",
        bridge_presence_line is None and bridge_sanitize_line is None,
        [
            evidence(
                "rust/crates/cordis/src/js_bridge/node_worker.rs",
                bridge_presence_line,
                "presence-only native services are exposed to JS as empty objects",
            ),
            evidence(
                "rust/crates/cordis/src/js_bridge/node_worker.rs",
                bridge_sanitize_line,
                "JS-provided services cross back into Rust only after sanitizeJson drops callable behavior",
            ),
        ],
        "A legacy session-controller cannot call methods on native agents/sessions/tools services, and callable JS service implementations do not cross back into Rust intact.",
    )

    prompt_line = first_line(backend, "no production agent-loop/model adapter is composed")
    direct_compose_lines = [
        evidence("rust/apps/web/src/bin/dsh-web.rs", first_line(web_bin, "backend::compose_dispatcher().await"), "standalone browser host composes BrowserBackend directly"),
        evidence("rust/apps/dsh/src/desktop_remote.rs", first_line(desktop_remote, "BrowserBackend::open"), "desktop remote composes BrowserBackend directly"),
    ]
    prompt = check(
        "browser backend executes prompts end to end",
        prompt_line is None,
        [evidence("rust/apps/web/src/backend.rs", prompt_line, "session/prompt always returns session/agent-unavailable after validating text")]
        + direct_compose_lines,
        "Both production direct-composition paths use BrowserBackend, whose prompt endpoint explicitly fails before appending user input or activating an Agent.",
    )

    host_state_line = first_line(main, "HostState::default()")
    webserver_lookup_line = first_line(main, 'get::<dsh_host_webserver::units::u007c::WebServer>("webServer")')
    connection_default_line = first_line(connection, "..ConnectionInstallOptions::default()")
    server = check(
        "production web launcher binds profile webServer/connection routes",
        webserver_lookup_line is not None,
        [
            evidence("rust/apps/dsh/src/main.rs", host_state_line, "profile web launcher creates an empty default HostState/RpcRouter"),
            evidence("rust/apps/dsh/src/main.rs", webserver_lookup_line, "no webServer lookup in profile web launcher" if webserver_lookup_line is None else "webServer lookup present"),
            evidence("rust/crates/client/connection/src/units/u139b/service.rs", connection_default_line, "native connection apply installs default client transport options rather than host route bindings"),
        ],
        "The profile can activate a webServer route-registry service, but the actual HTTP launcher does not consume that registry; connection apply likewise does not bind gateway routes. The externally served API is disconnected from profile composition.",
    )

    fixture_rows = [
        evidence(
            "rust/crates/api/session-controller/tests/composer_smoke.rs",
            first_line(composer_smoke, "canonical_tool_result_commits_and_enters_the_next_step"),
            "keyless composer fixture test exists in source",
        ),
        evidence(
            "rust/crates/api/session-controller/tests/composer_smoke.rs",
            first_line(composer_smoke, "persisted_resume_replays_history_and_restored_inbox_in_the_next_turn"),
            "keyless resume composer fixture test exists in source",
        ),
        evidence(
            "rust/migration/fusion/backend-parity-fixture-harness.md",
            first_line(parity_doc, "No native Rust adapter is registered"),
            "backend parity harness explicitly has no native adapter registered",
        ),
    ]
    composer_install_line = first_line(composer, "pub fn install(agent: Arc<Agent>")
    fixtures = check(
        "keyless prompt-execution evidence is connected to production composition",
        session_controller_native_line is not None and prompt_line is None,
        fixture_rows
        + [
            evidence(
                "rust/crates/api/session-controller/src/units/u002/composer.rs",
                composer_install_line,
                "AgentTurnComposer implementation exists",
            )
        ],
        "Keyless composer tests exist, and backend fixture coverage exists, but neither is reached through production loader/session-controller/browser composition. They do not validate the shipped path.",
    )

    checks = [
        declared,
        factories_registered,
        loader,
        agent_loop,
        session_controller,
        bridge,
        server,
        prompt,
        fixtures,
    ]
    blockers = [item for item in checks if item["status"] == "fail"]
    return {
        "harness": "webui_backend_composition_audit.py",
        "rustRoot": str(RUST_ROOT),
        "status": "pass" if not blockers else "fail",
        "summary": {
            "passed": len(checks) - len(blockers),
            "failed": len(blockers),
            "total": len(checks),
        },
        "checks": checks,
        "blockers": [item["name"] for item in blockers],
    }


def main(argv):
    out = None
    if "--out" in argv:
        index = argv.index("--out")
        if index + 1 >= len(argv):
            print("missing path after --out", file=sys.stderr)
            return 2
        out = Path(argv[index + 1])
    verdict = audit()
    rendered = json.dumps(verdict, indent=2, sort_keys=True)
    if out:
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(rendered + "\n")
    print(json.dumps({"status": verdict["status"], "failed": verdict["summary"]["failed"], "blockers": verdict["blockers"]}, sort_keys=True))
    return 0 if verdict["status"] == "pass" else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
