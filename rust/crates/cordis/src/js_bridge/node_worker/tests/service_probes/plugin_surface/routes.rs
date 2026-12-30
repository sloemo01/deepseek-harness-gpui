//! Static evidence only. A prefix (`/*`) is a distinct contract, never evidence
//! for an exact route below it. No module from the supplied stage is imported.
use super::Rows;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

// Preserve spaces in literals, but disregard indentation and documentation.
fn compact(source: &str) -> String {
    source
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//") && !line.starts_with("/*") && !line.starts_with('*'))
        .collect()
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> &'a str {
    s.split_once(start)
        .and_then(|(_, tail)| tail.split_once(end))
        .unwrap_or_else(|| panic!("unrecognized route declaration: expected {start:?} ... {end:?}"))
        .0
        .trim()
}

fn literal(s: &str, quote: char) -> &str {
    let inner = s
        .trim()
        .strip_prefix(quote)
        .and_then(|s| s.strip_suffix(quote))
        .expect("expected literal");
    assert!(
        !inner.is_empty() && !inner.contains([quote, '\\']) && !inner.contains(char::is_whitespace),
        "malformed literal"
    );
    inner
}

fn add(rows: &mut Rows, method: &str, path: &str) {
    assert!(matches!(
        method,
        "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE" | "OPTIONS" | "UPGRADE"
    ));
    assert!(
        path.starts_with('/')
            && !path.contains("//")
            && !path.contains("..")
            && (path == "/mcp/oauth/callback/{digest}"
                || path
                    .strip_suffix("/*")
                    .unwrap_or(path)
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))),
        "unresolved route path"
    );
    rows.insert(format!("route/{method} {path}"));
}

fn resource(rows: &mut Rows, path: &str) {
    add(rows, "GET", path);
    add(rows, "HEAD", path);
}

fn ts_files(dir: &Path, files: &mut Vec<String>) {
    for item in fs::read_dir(dir).unwrap() {
        let item = item.unwrap();
        let ty = item.file_type().unwrap();
        assert!(!ty.is_symlink(), "unexpected link in staged source");
        let file = item.path();
        let name = item.file_name();
        let name = name.to_str().unwrap();
        if matches!(name, "tests" | "__tests__" | "test")
            || name.contains(".test.")
            || name.contains(".spec.")
        {
            continue;
        }
        if ty.is_dir() {
            ts_files(&file, files);
        } else if ty.is_file()
            && matches!(
                file.extension().and_then(|s| s.to_str()),
                Some("ts" | "tsx" | "js" | "mjs")
            )
        {
            files.push(read(&file));
        }
    }
}

// Resolve within the package, not across packages: both detail APIs export
// DETAIL_FILE_PATH, with different values. CONNECT_PATH is a cross-package import.
fn ts_path<'a>(files: &'a [String], expr: &'a str) -> &'a str {
    let expr = expr.trim();
    if expr.starts_with('\'') {
        return literal(expr, '\'');
    }
    assert!(!expr.is_empty() && expr.bytes().all(|c| c.is_ascii_uppercase() || c == b'_'));
    let prefix = format!("const {expr} = ");
    let mut values = files.iter().flat_map(|s| s.lines()).filter_map(|line| {
        let line = line.trim();
        line.strip_prefix("export ")
            .unwrap_or(line)
            .strip_prefix(&prefix)
    });
    let value = values.next().unwrap_or_else(|| panic!("unresolved {expr}"));
    assert!(values.next().is_none(), "ambiguous {expr}");
    literal(value, '\'')
}

fn fetch(rows: &mut Rows, path: &str, methods: &str) {
    assert!(path.starts_with("/api/") && !path.contains('*'));
    for method in methods.split(',') {
        let method = literal(method, '\'');
        assert!(
            !rows.contains(&format!("route/{method} {path}")),
            "duplicate fetch method"
        );
        add(rows, method, path);
    }
}

fn fetch_routes(rows: &mut Rows, files: &[String], source: &str) {
    for registration in source.split(".fetch.register(").skip(1) {
        let descriptor = registration
            .strip_prefix('{')
            .expect("expected Fetch route object");
        let (field, tail) = descriptor.split_once(',').unwrap();
        let tail = tail.trim_start().strip_prefix("methods: [").unwrap();
        let (methods, body) = tail.split_once("],").unwrap();
        assert!(body.trim_start().starts_with("requestBody: "));
        if field == "path" && methods == "...methods" {
            let mut tuples = between(
                source,
                "const routes = [",
                "] as constfor (const [path, methods, handler] of routes)",
            );
            while !tuples.is_empty() {
                let (name, rest) = tuples.strip_prefix('[').unwrap().split_once(", [").unwrap();
                let (list, rest) = rest.split_once("], ").unwrap();
                let (handler, rest) = rest.split_once("],").unwrap();
                assert!(handler.starts_with("handle"));
                fetch(rows, ts_path(files, name), list);
                tuples = rest.trim_start();
            }
        } else if field == "path" {
            assert!(source.contains("const registerOwnerJsonRoute = (path: string,"));
            for call in source.split("registerOwnerJsonRoute(").skip(1) {
                fetch(
                    rows,
                    literal(call.split_once(',').unwrap().0, '\''),
                    methods,
                );
            }
        } else {
            fetch(
                rows,
                ts_path(files, field.trim().strip_prefix("path: ").unwrap()),
                methods,
            );
        }
    }
}

fn web_routes(rows: &mut Rows, files: &[String], source: &str, connect: &str) {
    for call in source.split("webServer.register(").skip(1) {
        if call.starts_with("route)") {
            // The two RPC carriers register a named WebRoute; resolve the
            // channel at the rpc.handle or rpc.intercept call, not as a glob.
            let path = between(
                source,
                "const route: WebRoute = {kind: 'prefix',path: ",
                ",",
            );
            assert!(path == "channel" || ts_path(files, path) == "/api");
            continue;
        }
        let prefix = match between(call, "kind: ", ",") {
            "'prefix'" => true,
            "'exact'" => false,
            _ => panic!("unknown route kind"),
        };
        let expr = between(call, "path: ", ",");
        if expr == "`/pairing/${operation}`" {
            assert!(!prefix && source.contains("if (request.method !== 'POST')"));
            for op in between(source, "for (const operation of [", "] as const)").split(',') {
                add(rows, "POST", &format!("/pairing/{}", literal(op, '\'')));
            }
            continue;
        }
        let base = match expr {
            "CONNECT_PATH" => connect,
            "DEVTOOLS_PATH" => {
                assert!(source.contains("const DEVTOOLS_PATH = INSPECTOR_DEVTOOLS_PATH"));
                ts_path(files, "INSPECTOR_DEVTOOLS_PATH")
            }
            _ => ts_path(files, expr),
        };
        let path = if prefix {
            format!("{base}/*")
        } else {
            base.to_owned()
        };
        let header = call.split_once("=>").map_or(call, |(s, _)| s);
        if header.contains("resource:") || header.contains("handler: ownerRead(") {
            if header.contains("ownerRead(") {
                assert!(source.contains("req.method !== 'GET' && req.method !== 'HEAD'"));
            }
            resource(rows, &path);
        } else if expr == "CONNECT_PATH" {
            assert!(
                call.contains("auth.authorizeConnect(")
                    && files.iter().any(
                        |s| s.contains("req.method !== 'GET' || url.pathname !== CONNECT_PATH")
                    )
            );
            add(rows, "GET", &path);
        } else if call.contains("if (request.method !== 'GET' && request.method !== 'HEAD')") {
            resource(rows, &path);
        } else {
            add(rows, between(call, "if (req.method !== '", "')"), &path);
        }
    }
    for call in source.split("webServer.registerFallback(").skip(1) {
        assert!(call.contains("resource: (request, peer) =>"));
        resource(rows, "/*");
    }
    for call in source.split("webServer.registerUpgrade(").skip(1) {
        let path = if call.starts_with("route)") {
            ts_path(
                files,
                between(source, "const route: WebUpgradeRoute = {path: ", ","),
            )
            .to_owned()
        } else {
            assert!(
                call.starts_with("{path: `${DEVTOOLS_PATH}/cdp`,")
                    && source.contains("const DEVTOOLS_PATH = INSPECTOR_DEVTOOLS_PATH")
            );
            format!("{}/cdp", ts_path(files, "INSPECTOR_DEVTOOLS_PATH"))
        };
        add(rows, "UPGRADE", &path);
    }
}

// Check every component before opening even the fixed cross-package imports.
// Checking only the leaf would follow a link at the package or src boundary.
fn staged(stage: &Path, relative: &Path) -> PathBuf {
    assert!(fs::symlink_metadata(stage).unwrap().is_dir());
    let mut path = stage.to_owned();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            panic!("invalid staged source path")
        };
        path.push(name);
        let ty = fs::symlink_metadata(&path).unwrap().file_type();
        assert!(
            ty.is_dir() || ty.is_file(),
            "link or special file in staged path"
        );
    }
    path
}

pub(super) fn original(stage: &Path) -> Rows {
    let scope = staged(stage, Path::new("node_modules/@deepseek-ai"));
    let connection = staged(&scope, Path::new("dsh-client-connection/src"));
    let connection_source = |name: &str| read(&staged(&connection, Path::new(name)));
    let protocol = [connection_source("connect-protocol.ts")];
    let connect = ts_path(&protocol, "CONNECT_PATH");
    assert!(
        read(&staged(
            &scope,
            Path::new("dsh-host-webserver/src/index.ts")
        ))
        .contains("req.method !== 'GET' && req.method !== 'HEAD'")
    );
    assert!(
        connection_source("rpc-host.ts")
            .contains("request.method !== 'POST' || endpoint === undefined")
    );
    for file in ["index.ts", "rpc-host.ts"] {
        assert!(
            compact(&connection_source(file)).contains("webServer.register(route)"),
            "RPC route removed"
        );
    }
    let mut rows = Rows::new();
    for package in fs::read_dir(scope).unwrap() {
        let package = package.unwrap();
        assert!(
            package.file_type().unwrap().is_dir(),
            "expected a real package directory"
        );
        let root = package.path().join("src");
        match fs::symlink_metadata(&root) {
            Ok(meta) => assert!(meta.is_dir(), "expected a real src directory"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => panic!("cannot inspect package src: {e}"),
        }
        let mut files = Vec::new();
        ts_files(&root, &mut files);
        for file in &files {
            if ![".fetch", "webServer", ".rpc", "webserver/request"]
                .iter()
                .any(|s| file.contains(s))
            {
                continue;
            }
            let source = compact(file);
            fetch_routes(&mut rows, &files, &source);
            web_routes(&mut rows, &files, &source, connect);
            for marker in [".rpc.handle(", ".rpc.intercept("] {
                for call in source.split(marker).skip(1) {
                    let path = ts_path(&files, call.split_once(',').unwrap().0);
                    add(&mut rows, "POST", &format!("{path}/*"));
                }
            }
            for callback in source.split(".on('webserver/request',").skip(1) {
                if callback.contains(
                    "request.method !== 'POST' || url.pathname !== '/' || !isQrLogin(url)",
                ) {
                    add(&mut rows, "POST", "/");
                } else if callback.contains("url.pathname !== '/oauth/callback'")
                    && callback.contains("req.method !== 'GET'")
                {
                    add(&mut rows, "GET", "/oauth/callback");
                } else if source.contains("const path = '/mcp/oauth/callback/' + createHash(")
                    && callback.contains("received.pathname !== redirect.pathname")
                    && callback.contains("req.method !== 'GET'")
                {
                    add(&mut rows, "GET", "/mcp/oauth/callback/{digest}");
                } else {
                    assert!(
                        callback.contains("auth.authorizeIndex("),
                        "unknown request middleware"
                    );
                }
            }
        }
    }
    rows
}

fn production(rust: &Path, file: &str) -> String {
    let text = read(&rust.join(file));
    compact(text.split("#[cfg(test)]\nmod ").next().unwrap())
}

fn constant<'a>(source: &'a str, name: &str) -> &'a str {
    literal(between(source, &format!("const {name}: &str = "), ";"), '"')
}

fn function<'a>(source: &'a str, name: &str) -> &'a str {
    let tail = source
        .split_once(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("missing route handler {name}"))
        .1;
    // The upload handler contains a nested Drop implementation. Keep its
    // outer body, but never borrow a method check from an adjacent handler.
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for (index, ch) in tail.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '{' if !quoted => depth += 1,
            '}' if !quoted => {
                depth = depth.checked_sub(1).expect("unbalanced handler");
                if depth == 0 {
                    return &tail[..=index];
                }
            }
            _ => (),
        }
    }
    panic!("unterminated route handler {name}")
}

fn webhost(rust: &Path, module: &str) -> String {
    production(rust, &format!("apps/web/src/webhost/{module}.rs"))
}

// Only the linked RPC dispatcher proves a POST prefix. A generic wildcard
// provides no evidence of any route, including exact Fetch descendants.
fn unary_prefix(rows: &mut Rows, rust: &Path) {
    let api = webhost(rust, "unary_api");
    let handle = function(&api, "handle");
    let gateway = production(rust, "crates/api/gateway/src/unary.rs");
    let check = function(&gateway, "check_unary_http<'a>");
    let imports = between(&api, "use dsh_api_gateway::unary::{", "};");
    let check_call = concat!(
        "let endpoint = match check_unary_http(API_PATH,",
        "parts.method.as_str(),parts.uri.path(),content_type,)"
    );
    if constant(&gateway, "API_PATH") == "/api"
        && ["API_PATH", "check_unary_http"]
            .iter()
            .all(|name| imports.split(',').any(|item| item.trim() == *name))
        && check.contains(r#"endpoint_from_path(channel, pathname).filter(|_| method == "POST")"#)
        && handle.contains(check_call)
        && handle.contains("gateway.invoke_carrier(&endpoint,")
    {
        add(rows, "POST", "/api/*");
    }
}

fn axum(rows: &mut Rows, rust: &Path, router: &str) {
    for call in router.split(".route(").skip(1) {
        let (arg, registration) = call.split_once(',').unwrap();
        let (verb, rest) = registration.trim().split_once('(').unwrap();
        let (handler, rest) = rest.split_once(')').unwrap();
        assert!(rest.starts_with(')') || rest.starts_with(",)"));
        if arg.contains("{*") {
            if (arg, verb, handler)
                == (
                    r#""/api/{*endpoint}""#,
                    "axum::routing::any",
                    "unary_api::handle",
                )
            {
                unary_prefix(rows, rust);
            }
            continue;
        }
        let path = match arg {
            "FILE_UPLOAD_PATH" => constant(
                &production(
                    rust,
                    "crates/client/file-upload/src/units/u167a/protocol.rs",
                ),
                arg,
            )
            .to_owned(),
            "dsh_boot_plugin_market::units::u099b::service::DETAIL_FILE_PATH" => constant(
                &production(rust, "crates/boot/plugin-market/src/units/u099b/service.rs"),
                "DETAIL_FILE_PATH",
            )
            .to_owned(),
            "file_api::PATH" => {
                assert!(webhost(rust, "file_api").contains("const PATH: &str = SessionMediaReferences::PATH;"));
                let source = production(rust, "crates/api/session-controller/src/units/u010b/media_references.rs");
                literal(between(&source, "const PATH: &'static str = ", ";"), '"').to_owned()
            }
            "path" => {
                let (module, name) = handler.split_once("::").unwrap();
                let source = webhost(rust, module);
                assert_eq!(verb, "axum::routing::any");
                assert!(
                    function(&source, name)
                        .contains("if !matches!(*request.method(), Method::GET | Method::HEAD)")
                );
                let marker =
                    format!("] {{router = router.route(path, axum::routing::any({handler}))");
                let before = router.split_once(&marker).unwrap().0;
                for member in before.rsplit_once("for path in [").unwrap().1.split(',') {
                    let (owner, field) = member.trim().split_once("::").unwrap();
                    assert_eq!(owner, module);
                    resource(rows, constant(&source, field));
                }
                continue;
            }
            _ if let Some((module @ ("open_in_app_api" | "plugin_index_api" | "office_live_api"), name)) = arg.split_once("::") => {
                constant(&webhost(rust, module), name).to_owned()
            }
            _ => literal(arg, '"').to_owned(),
        };
        if verb == "get" {
            if handler == "remote_mux::handle" {
                assert!(
                    function(&webhost(rust, "remote_mux"), "handle")
                        .contains("ws: WebSocketUpgrade")
                );
                add(rows, "UPGRADE", &path);
            } else {
                add(rows, "GET", &path);
            }
            continue;
        }
        assert_eq!(verb, "axum::routing::any");
        let (module, name) = handler.split_once("::").unwrap();
        let source = webhost(rust, module);
        let body = function(&source, name);
        match handler {
            "pairing_api::handle" => {
                assert!(
                    path.ends_with("/{operation}")
                        && body.contains("if parts.method != Method::POST {")
                );
                for operation in
                    between(body, "if !matches!(operation.as_str(), ", ") {").split('|')
                {
                    add(
                        rows,
                        "POST",
                        &path.replace("{operation}", literal(operation, '"')),
                    );
                }
            }
            "pairing_page::script" => {
                assert!(
                    body.contains("match *request.method() {")
                        && body.contains("Method::GET =>")
                        && body.contains("Method::HEAD =>")
                );
                resource(rows, &path);
            }
            "upload_api::handle" => {
                let upload = production(rust, "crates/client/file-upload/src/units/u167a/http.rs");
                assert!(
                    body.contains("handle_file_upload_http(")
                        && body.contains("UploadHttpRequest::new(parts.method.as_str(),")
                        && upload.contains("if request.method != \"POST\" {")
                );
                add(rows, "POST", &path);
            }
            "account_callback::handle" => {
                assert!(
                    body.contains("let get = request.method() == Method::GET;")
                        && body.contains("answer(backend, host, get, query).await")
                );
                add(rows, "GET", &path);
            }
            "present_api::open" | "present_api::changes_open" => {
                assert!(body.contains("if !matches!(parts.method, Method::GET | Method::POST)"));
                add(rows, "GET", &path);
                add(rows, "POST", &path);
            }
            "present_api::host" | "present_api::changes_summary" | "present_api::changes_diff"
            | "open_in_app_api::apps" | "open_in_app_api::open" => {
                add(
                    rows,
                    between(body, "if parts.method != Method::", " {"),
                    &path,
                );
            }
            "file_api::handle" => {
                assert!(
                    function(&source, "answer")
                        .contains("if !SessionMediaReferences::METHODS.contains(&method.as_str())")
                );
                resource(rows, &path);
            }
            // No specific reference method or path inferred from `any`.
            "pdf_api::handle" | "office_live_api::handle" => (),
            _ => panic!("unreviewed Axum handler {handler}"),
        }
    }
}

pub(super) fn native(rust: &Path) -> Rows {
    let mut rows = Rows::new();
    let module = webhost(rust, "mod");
    let router = function(&module, "router");
    axum(&mut rows, rust, router);

    let server = production(rust, "crates/host/webserver/src/units/u007c/server.rs");
    assert!(
        function(&server, "answer").contains(
            "if !handler_style && request.method != \"GET\" && request.method != \"HEAD\""
        )
    );
    let assets = webhost(rust, "assets");
    if router.contains(".fallback(assets::handle)")
        && assets.contains(".register_fallback(resource,")
    {
        resource(&mut rows, "/*");
        // Require an explicit root branch, not just the fallback.
        let root_branch = concat!(
            "parts.uri.path() == \"/\"&& matches!(parts.method,",
            "axum::http::Method::GET | axum::http::Method::HEAD)"
        );
        if function(&assets, "handle").contains(root_branch) {
            resource(&mut rows, "/");
        }
    }
    let boot = production(rust, "crates/boot/app-boot/src/units/u093a/factories.rs");
    let bundles = function(&boot, "register_client_module_routes");
    let prefix_route = concat!(
        "WebResourceRoute {kind: WebRouteKind::Prefix,",
        "path: dsh_client_modules::units::u137b::PLUGIN_ROUTE.to_owned(),"
    );
    if boot.contains("register_client_module_routes(&webserver, &self.registry)?")
        && bundles.contains(prefix_route)
        && bundles.contains("webserver.register(route)")
    {
        let host = production(rust, "crates/client/modules/src/units/u137b/host.rs");
        resource(&mut rows, &format!("{}/*", constant(&host, "PLUGIN_ROUTE")));
    }
    let open = production(rust, "crates/host/open-in-app/src/plugin.rs");
    if open.contains("server.register_handler_resource(route)?")
        && open.contains("RouteHandler::Icon => state.icon_route(request, peer).await")
        && open.contains("(WebRouteKind::Prefix,ICON_PREFIX_PATH.to_owned(),RouteHandler::Icon,)")
    {
        assert!(
            function(&open, "icon_route")
                .contains("if request.method != \"GET\" && request.method != \"HEAD\"")
        );
        resource(
            &mut rows,
            &format!("{}/*", constant(&open, "ICON_PREFIX_PATH")),
        );
    }
    let import = production(rust, "apps/web/src/backend/chat_import.rs");
    let mount = function(&import, "mount");
    if webhost(rust, "desktop_browser").contains("chat_import::mount(server, &host)")
        && mount.contains(
            "WebResourceRoute {kind: WebRouteKind::Exact,path: import::UPLOAD_PATH.to_owned(),",
        )
        && mount.contains("server.register_handler_resource(route)")
    {
        assert!(
            mount.contains("serve(backend, request,")
                && function(&import, "serve").contains("match target(&request)")
                && function(&import, "target").contains("if request.method != \"POST\"")
        );
        let port = production(rust, "crates/boot/app-boot/src/units/u093a/port/b14.rs");
        assert!(port.contains("::units::u071b as chat_import;"));
        let protocol = production(
            rust,
            "crates/experimental/deepseek-chat-import/src/units/u071b/mod.rs",
        );
        add(&mut rows, "POST", constant(&protocol, "UPLOAD_PATH"));
    }
    rows
}

#[test]
fn exact_routes_do_not_follow_wildcards_or_unregistered_constants() {
    let mut rows = Rows::new();
    let rust = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    axum(
        &mut rows,
        &rust,
        r#"const UNUSED: &str = "/api/file";.route("/api/{*endpoint}", axum::routing::any(other::handle)).route("/other/{*endpoint}", axum::routing::any(unary_api::handle)).route("/api/one", get(one))"#,
    );
    assert_eq!(rows, Rows::from(["route/GET /api/one".into()]));
    axum(
        &mut rows,
        &rust,
        r#".route("/api/{*endpoint}", axum::routing::any(unary_api::handle))"#,
    );
    assert_eq!(
        rows,
        Rows::from(["route/GET /api/one".into(), "route/POST /api/*".into()])
    );
}

#[cfg(unix)]
#[test]
fn stage_rejects_parent_components_and_symlinked_packages_or_sources() {
    let root = tempfile::tempdir().unwrap();
    let package = root.path().join("pkg");
    fs::create_dir(&package).unwrap();
    std::os::unix::fs::symlink(&package, root.path().join("linked")).unwrap();
    std::os::unix::fs::symlink(root.path(), package.join("src")).unwrap();
    for path in ["../", "linked", "pkg/src", "/"] {
        let stage = root.path();
        assert!(std::panic::catch_unwind(|| staged(stage, Path::new(path))).is_err());
    }
}

#[test]
fn invalid_or_unresolved_fetch_descriptors_fail_closed() {
    for descriptor in [
        "path: UNKNOWN,methods: ['GET']",
        "path: '/api/x',methods: []",
        "path: '/api/x',methods: ['GET','GET']",
        "path: '/api/x',methods: ['GET' + bad]",
        "path: '/api/*',methods: ['GET']",
    ] {
        let source = format!(
            "ctx.connection.fetch.register({{{descriptor},requestBody: 'buffered',fetch: run}})"
        );
        assert!(std::panic::catch_unwind(|| fetch_routes(&mut Rows::new(), &[], &source)).is_err());
    }
}
