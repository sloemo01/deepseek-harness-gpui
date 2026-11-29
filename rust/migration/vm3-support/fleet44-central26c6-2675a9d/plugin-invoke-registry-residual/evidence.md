# plugin-invoke-registry-residual evidence

Candidate under validation: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`devin/vm3-central6eebbc-ui-validation` / central26c6 integration). Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. All Rust source evidence was read with `git show`/`git grep` at the exact candidate; the parent checkout was not switched and no product source was edited.

## Runtime freshness / serialization

`/Users/devin/dsh-fleet44-runtime/build-manifest.json` names candidate commit `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and was built at `2026-11-29T05:19:43.209565+00:00`. Both binaries match manifest SHA-256 and sizes (`logs/binary-verification.json`): `dsh-gpui` SHA-256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`, mtime `2026-11-29T05:19:43.028807Z`.

Runtime lock attempts are recorded in `COMMANDS_AND_TIMESTAMPS.txt`. Runtime evidence is pending/blocked unless a later section below says otherwise; static evidence is independently decisive for every counted defect.

## Mechanical oracle comparison

Machine-readable comparison is in `static-analysis.json` and `pass-fail-matrix.json`; exact source excerpts are in `excerpts/`; oracle excerpts are in `oracle-references.txt`.

### Fixed since fleet40

1. **D1 endpoints fixed.** `commands/list` is registered in `rust/apps/web/src/backend.rs:5405-5418`; `commands/execute` is registered in `backend.rs:617-663` and dispatches into `commands_execute` at `backend.rs:3262-3301`. Desktop routes are no longer a handwritten partial list: `rust/apps/dsh/src/desktop_remote.rs:709-724` derives router registrations from the dispatcher inventory, and the same file pins `commands/list` in coverage tests at `1977-2151`.
2. **D2 registry/catalog fixed.** `BrowserBackend` constructs one `CommandRuntime` at `backend.rs:3150` and calls `register_oracle_command_catalog` at `3154-3157`. `command_handlers.rs:762-828` mechanically yields the exact six oracle first-party rows in the same order and with matching ids/names/descriptions; input literals are present (`static-analysis.json`).

### Still passing

1. **Plugin manager UI/remote namespace.** The Rust `PluginManagerRemoteNamespace::METHODS` array contains all 15 oracle `@Remote` methods in exact order (`static-analysis.json.plugin_manager_remote_method_comparison`).
2. **Chat command lifecycle states.** The oracle renders running when outcome is absent, outcome text or failed/done when settled, and newline text as body (`GenericCommandCard.tsx:17-28`). The Rust client fold carries `running`/`ok`/`error`, summary fallback, body, and renders through `render_command_status_row` (`excerpts/rust_ui_chat_transcript_680_725.txt`, `rust_ui_chat_transcript_1988_2015.txt`).

## Counted defects

### PIR-D1 — residual fleet40 D3: JS plugin command registrations are not captured or mirrored (major)

Exact-candidate `git grep commands -- rust/crates/cordis` is empty. The bridge defines tool, prompt, and web captures (`excerpts/rust_js_bridge_390_470.txt`) and mirrors only tool/web captures after activation (`excerpts/rust_js_bridge_1300_1365.txt`). Oracle plugins use `ctx.commands.register()` (`oracle-references.txt`, README lines 34-45) and the oracle shared `CommandRuntime` backs `list`/`execute` (`index.ts:263-320,360-430`).

Reproduction: install or compose a plugin registering `ctx.commands.register({name:"x", ...})`. Oracle: the command is listed and executable. Candidate: even if the worker-local legacy command service accepts it, there is no capture/mirror path into the native backend `CommandRuntime` used by GPUI, so it cannot appear or execute.

### PIR-D2 — changed-residual fleet40 D4: plugin tools still cannot reach the production desktop model registry (blocker)

Candidate added `JsToolMirror` infrastructure, but production does not wire it. Desktop uses `BrowserBackend::open` (`rust_desktop_remote_600_684.txt:667-680`), which selects `BrowserBackendOptions::default()` whose `legacy_tools` is `None` (`rust_web_backend_1490_1545.txt:1520-1536`). Backend activates legacy tooling only when options supply it (`rust_web_backend_3100_3175.txt:3117-3122`). Product `compose_dispatcher_for_host` also uses default options (`backend.rs:5147-5152`). `desktop.rs:170-188` extracts llm/default-model/presets/permission services from the booted runtime, but never its `tools` registry. The actual turn composer uses the separate BrowserBackend registry (`rust_session_composer_2060_2150.txt:2066-2110,2136-2139`).

Reproduction: install a plugin contributing `ctx.tools.register`, then start a GPUI model turn. The registration is captured only inside a worker/optional test composition; it never reaches the production `CanonicalToolResolver` registry, so the model does not see the tool.

### PIR-D3 — new/consequence isolated at candidate: plugin_manager is absent from the active GPUI model registry (blocker)

The fresh BrowserBackend registry registers bash, jobs, and file tools (`backend.rs:3102-3117`); mechanical grep finds no `plugin_manager`/`PluginManagerTool` registration in `rust/apps/web/src/backend.rs`. The booted runtime has a native factory (`runtime_boot.rs:1071-1078`), but desktop does not pass its registry into BrowserBackend. The oracle standard web preset includes `@deepseek-ai/dsh-plugin-manager/tools` when `profileContext` exists (`oracle-references.txt` standard patch lines 134-139).

Reproduction: trace a standard-profile GPUI turn: `CanonicalToolResolver` receives only the BrowserBackend registry. Since no plugin_manager registration is present there, the model cannot see/call it. This is independent of PIR-D4 and would remain even if the booted-runtime authorization adapter were fixed.

### PIR-D4 — residual fleet40 D5: plugin_manager authorization adapter is still missing (blocker)

`pluginManagerAuthorization` occurs only at its constant declaration and consumption (`mechanical-grep.txt`). There is no implementation or `ctx.provide` anywhere in Rust. If authorization is absent, execution returns `APPROVAL_UNAVAILABLE` before dispatch (`excerpts/rust_plugin_manager_tools_375_535.txt:445-448`). The oracle resolves sandbox policy and performs escalation approval before every action, including list actions (`oracle-references.txt`, tools.ts:105-163).

Reproduction: in the booted Cordis runtime where the native factory does register the tool, invoke `{"action":"list_plugins"}`. `PluginManagerToolPlugin` reads no service at `tools.rs:513-516`, constructs the tool with `authorization=None`, and every action fails before dispatch. In GPUI this is currently masked by PIR-D3 but remains an independent composition defect.

## Artifact index

- `result.json` — machine-readable verdict and defect matrix.
- `pass-fail-matrix.json`, `static-analysis.json` — comparison matrices and exact mechanical facts.
- `mechanical-grep.txt`, `js-toolmirror-allgrep.txt` — exact presence/absence grep evidence.
- `oracle-references.txt`, `oracle-catalog.expected.json` — oracle anchors.
- `excerpts/` — line-numbered exact-candidate Rust excerpts.
- `logs/binary-verification.json` — manifest/binary hash/mtime evidence.
- `driver/` — validation-only runtime drivers prepared for serialized execution.
