//! Static endpoint evidence, not a claim that the owning plugin is enabled or
//! that its handler behaves correctly. Never use a call site, catalog entry,
//! gateway fallback, or a namespace alone as evidence for a method.
use std::{collections::BTreeSet, fs, path::Path};

type Rows = BTreeSet<String>;

// The declaration catalog is indexed by service. rc.4 TypertRemoteService
// constructors with `super(ctx, service, { namespace: ... })` override the
// default wire namespace. Method names in the oracle are already wire aliases.
fn namespace(service: &str) -> &str {
    match service {
        "credentialsController" => "credentials",
        "deepseekAccount" => "account",
        "directoryPickerController" => "directoryPicker",
        "jobController" => "job",
        "modelController" => "models",
        "sessionController" => "session",
        "sessionSkillCatalog" => "skills",
        "sessionToolResults" => "toolResults",
        "settingsController" => "settings",
        "speechController" => "speech",
        "terminalController" => "terminal",
        "workspaceController" => "workspace",
        _ => service,
    }
}

fn source(rust: &Path, path: &str) -> String {
    fs::read_to_string(rust.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

// Inspect only named production functions and tables, not the backend's
// extensive test module, which mentions many endpoints that it never serves.
fn function(src: &str, name: &str) -> String {
    let Some((_, body)) = src.split_once(&format!("fn {name}(")) else {
        return String::new();
    };
    compact(body.split_once("\n}").expect("unterminated function").0)
}

fn compact(src: &str) -> String {
    // Remove comments and layout, but never change a quoted wire name.
    let mut out = String::new();
    let mut chars = src.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '/' if chars.peek() == Some(&'/') => {
                chars.by_ref().find(|&c| c == '\n');
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                while let Some(c) = chars.next() {
                    if c == '*' && chars.next_if_eq(&'/').is_some() {
                        break;
                    }
                }
            }
            '"' => {
                out.push(ch);
                while let Some(c) = chars.next() {
                    out.push(c);
                    if c == '"' {
                        break;
                    }
                    if c == '\\' {
                        out.extend(chars.next());
                    }
                }
            }
            _ if ch.is_whitespace() => (),
            _ => out.push(ch),
        }
    }
    out
}

fn table<'a>(src: &'a str, name: &str) -> &'a str {
    src.split_once(&format!("const{name}:"))
        .and_then(|(_, rest)| rest.split_once('='))
        .and_then(|(_, rest)| rest.split_once("];"))
        .map_or("", |(body, _)| body)
}

fn literal(arg: &str) -> Option<&str> {
    let value = arg.strip_prefix('"')?.strip_suffix('"')?;
    (!value.is_empty() && !value.contains('"')).then_some(value)
}

fn js_entries(entries: &str, wires: &mut Rows) {
    for row in entries.split("js_remote").skip(1) {
        let Some(args) = row.strip_prefix('(').or_else(|| row.strip_prefix("_as(")) else {
            continue;
        };
        // namespace, service, wire, [JS implementation,] ...
        let mut args = args.split(',');
        if let (Some(ns), Some(method)) =
            (args.next().and_then(literal), args.nth(1).and_then(literal))
        {
            wires.insert(format!("{ns}/{method}"));
        }
    }
}

fn signatures(ns: &str, entries: &str, wires: &mut Rows) {
    for tuple in entries.split('(').skip(1) {
        if let Some(method) = tuple.split(',').next().and_then(literal) {
            wires.insert(format!("{ns}/{method}"));
        }
    }
}

fn native(body: &str, wires: &mut Rows) {
    // Each accepted helper actually registers a RegisteredRemoteMethod. The
    // direct descriptors cover readAloud, job and fileUploads.
    for helper in [
        "register_unary(",
        "register_unary_required(",
        "register_unary_cancellable(",
        "register_unary_required_cancellable(",
        "register_unary_void(",
        "register_stream(",
        "register_stream_with_uplink(",
        "descriptor:descriptor(",
        "letmutdescriptor=descriptor(",
    ] {
        for (at, _) in body.match_indices(helper) {
            let mut args = body[at + helper.len()..].split(',');
            if helper.starts_with("register_") {
                if !matches!(args.next(), Some("dispatcher" | "&mutdispatcher")) {
                    continue;
                }
            } else if !body.contains("dispatcher.register(RegisteredRemoteMethod{") {
                continue;
            }
            let (Some(ns), Some(method)) = (args.next(), args.next()) else {
                continue;
            };
            if let (Some(ns), Some(method)) = (literal(ns), literal(method)) {
                wires.insert(format!("{ns}/{method}"));
            } else if method == "method" {
                // Resolve only the concrete loop feeding this registration.
                let Some((_, header)) = body[..at].rsplit_once("for") else {
                    continue;
                };
                let Some((binding, values)) = header.split_once("in") else {
                    continue;
                };
                let Some((values, _)) = values.split_once('{') else {
                    continue;
                };
                let entries = match values {
                    "PLUGIN_MANAGER_SIGNATURES" | "METHODS" => table(body, values),
                    _ => values
                        .strip_prefix('[')
                        .and_then(|s| s.strip_suffix(']'))
                        .unwrap_or(""),
                };
                match (binding, literal(ns)) {
                    ("method", Some(ns)) => {
                        for method in entries.split(',').filter_map(literal) {
                            wires.insert(format!("{ns}/{method}"));
                        }
                    }
                    ("(method,parameters)" | "(method,params)" | "(method,function)", Some(ns)) => {
                        signatures(ns, entries, wires)
                    }
                    ("(namespace,method)", None) if ns == "namespace" => {
                        for pair in entries.split('(').skip(1) {
                            if let Some((ns, method)) = pair
                                .split_once(')')
                                .and_then(|(pair, _)| pair.split_once(','))
                                && let (Some(ns), Some(method)) = (literal(ns), literal(method))
                            {
                                wires.insert(format!("{ns}/{method}"));
                            }
                        }
                    }
                    _ => (),
                }
            }
        }
    }
}

pub(super) fn observe(rust: &Path, original: &Rows) -> Rows {
    let backend = source(rust, "apps/web/src/backend.rs");
    let desktop = function(&backend, "compose_desktop_dispatcher_with_backend");
    let mut wires = Rows::new();
    let bridge = function(&backend, "register_scoped_js_remotes");
    if bridge.contains("dispatcher.register(RegisteredRemoteMethod{") {
        for (name, call) in [
            ("JS_REMOTE_METHODS", "register_scoped_js_remotes"),
            ("JS_SCHEDULE_METHODS", "register_js_remote_services"),
        ] {
            if desktop.contains(&format!("{call}(&mutdispatcher,bridge.clone(),{name}"))
                || desktop.contains(&format!("{call}(&mutdispatcher,bridge,{name}"))
            {
                let start = backend
                    .split_once(&format!("const {name}:"))
                    .expect("missing JS registration table")
                    .1;
                js_entries(&compact(start.split_once("];").unwrap().0), &mut wires);
            }
        }
    }
    let mut mounted = desktop;
    for name in [
        "finish_dispatcher",
        "register_profile_state",
        "register_web_providers_with_bridge",
        "register_goals",
        "register_read_aloud",
        "register_native_schedule",
        "register_plugin_market",
        "register_speech",
    ] {
        if mounted.contains(&format!("{name}(")) {
            let body = function(&backend, name);
            native(&body, &mut wires);
            mounted.push_str(&body);
        }
    }
    if mounted.contains("chat_import::register_limits(") {
        native(
            &function(
                &source(rust, "apps/web/src/backend/chat_import.rs"),
                "register_limits",
            ),
            &mut wires,
        );
    }
    if mounted.contains("file_uploads::register(") {
        let src = source(rust, "apps/web/src/backend/file_uploads.rs");
        if function(&src, "register").contains("register_on(") {
            native(&function(&src, "register_on"), &mut wires);
        }
    }
    if mounted.contains("file_bytes::register(") {
        let body = function(&source(rust, "apps/web/src/backend/file_bytes.rs"), "register");
        if body.contains(".register(RegisteredRemoteMethod{") {
            for args in body.split("descriptor:descriptor(").skip(1) {
                let mut args = args.split(',').map(literal);
                if let (Some(Some(ns)), Some(Some(method))) = (args.next(), args.next()) {
                    wires.insert(format!("{ns}/{method}"));
                }
            }
        }
    }
    for module in ["cua_ptc", "cua_access", "live_view"] {
        if !mounted.contains(&format!("{module}::register(")) {
            continue;
        }
        let src = source(rust, &format!("apps/web/src/backend/{module}.rs"));
        let body = function(&src, "register");
        if !body.contains("dispatcher.register(RegisteredRemoteMethod{")
            || !body.contains("descriptor(NAMESPACE,method,")
        {
            continue;
        }
        let src = compact(&src);
        let constant = |name: &str| {
            src.split_once(&format!("const{name}:&str="))
                .and_then(|(_, tail)| tail.split_once(';'))
                .and_then(|(arg, _)| literal(arg))
        };
        let Some(ns) = constant("NAMESPACE") else {
            continue;
        };
        if body.contains("for(method,parameters)inMETHODS{") {
            signatures(ns, table(&src, "METHODS"), &mut wires);
        } else if let Some((_, values)) = body.split_once("formethodin[")
            && let Some((values, _)) = values.split_once("]{")
        {
            for method in values.split(',').filter_map(constant) {
                wires.insert(format!("{ns}/{method}"));
            }
        }
    }
    if mounted.contains("presets::register_desktop_preset_actions(") {
        let preset = source(
            rust,
            "crates/preset/agent-preset-registry/src/units/u103b/remote.rs",
        );
        let actions = function(
            &source(
                rust,
                "crates/api/session-controller/src/units/u002/presets.rs",
            ),
            "register_desktop_preset_actions",
        );
        if function(&preset, "direct_descriptor").contains("namespace:\"agentPresets\"")
            && actions.contains("dispatcher.register(method)")
        {
            for args in function(&preset, "registered_remote_methods")
                .split("descriptor:direct_descriptor(")
                .skip(1)
            {
                if let Some(method) = args.split(',').next().and_then(literal) {
                    wires.insert(format!("agentPresets/{method}"));
                }
            }
        }
    }
    original
        .iter()
        .filter_map(|row| {
            let endpoint = row.strip_prefix("host/remote/")?;
            let (service, method) = endpoint.split_once('/')?;
            wires
                .contains(&format!("{}/{method}", namespace(service)))
                .then(|| format!("runtime/remote/{endpoint}"))
        })
        .collect()
}

#[test]
fn remote_evidence_uses_only_registered_wire_names() {
    let mut wires = Rows::new();
    js_entries(
        &compact(
            r#"
        // js_remote("wrong", "svc", "comment", false, false, &[]),
        js_remote_as("mcpManager", "svc", "probe", "probeFromClient", true, &["name"]),
    "#,
        ),
        &mut wires,
    );
    native(
        &compact(
            r#"
        register_stream(&mut dispatcher, "session", "follow", vec![], handler);
        for method in ["one", "two"] {register_unary(dispatcher, "api", method, vec![], f);}
        register_unary(dispatcher, "api", dynamic, vec![], fallback);
        dispatcher.claims_endpoint("api/unserved");
        /* register_unary(dispatcher, "api", "old", vec![], f); */
    "#,
        ),
        &mut wires,
    );
    assert_eq!(
        wires,
        Rows::from(["api/one", "api/two", "mcpManager/probe", "session/follow"].map(String::from))
    );
}
