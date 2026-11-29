# plugin-invoke-matrix evidence
Generated: 2026-11-29T03:46:22Z
Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`).
The parent checkout remained at `57a22bc1c9747bb065bf72aa8a7435697f503641`; all Rust central evidence was read with `git show`/`git grep` at the exact central commit. No branch was switched and no product file was edited.
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
Runtime freshness: `/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent at every check including the final check; therefore no binary was launched, no GUI lock was acquired, and there are no screenshots. This does not obscure the result because the static composition evidence is independently fatal. `binary_built_at` is intentionally empty.
## Pass/fail matrix

| Surface | Status | Defect | Evidence |
|---|---:|---|---|
| commands/list host endpoint | fail | D1 | oracle: @Remote list(agent) on ctx.commands; packages/interaction/commands/src/index.ts:314-320; rust: GPUI requests commands/list at rust/apps/dsh-gpui/src/main.rs:10071, but desktop host endpoint list rust/apps/dsh/src/desktop_remote.rs:707-749 omits commands/list and grep finds no Rust host implementation |
| commands/execute host endpoint | fail | D1 | oracle: @Remote execute(agent,line,submittedAttachments,signal); packages/interaction/commands/src/index.ts:360-430; rust: GPUI posts commands/execute at rust/apps/dsh-gpui/src/remote.rs:339-379; no Rust host registration/implementation outside client-side references |
| command registry composition | fail | D2 | oracle: CommandRuntime is the ctx.commands service shared by command producers; packages/interaction/commands/src/index.ts:263-278; rust: ported registry exists in rust/crates/interaction/commands, but mechanical grep finds no CommandRuntime::new/dsh_interaction_commands composition in rust/apps, rust/crates/boot, or rust/crates/api |
| built-in slash command producers | fail | D2 | oracle: base patch composes commands, feedback, goal, plan-mode, compact; packages/bundle/base/cordis.patch.yml:332-372; rust: these rows remain explicit legacy admissions in rust/crates/boot/app-boot/src/units/u093a/inventory.rs:343-359 and :483-487; no command-service bridge reaches the desktop command plane |
| installed-plugin slash commands | fail | D3 | oracle: plugins ctx.commands.register global/scoped rows that become listable/executable; packages/interaction/commands/README.md:30-86; rust: JS bridge captures tools/prompt sections/web routes but has no commands.register/JsCommand capture in rust/crates/cordis/src/js_bridge |
| installed-plugin/bundled JS tools | fail | D4 | oracle: ctx.tools.register makes plugin tools model-visible in the active agent runtime; rust: runtime_boot supplies no JsToolMirrorService to the booted profile; separately the desktop command plane BrowserBackend is opened with default legacy_tools=None (rust/apps/dsh/src/desktop_remote.rs:678; rust/apps/web/src/backend.rs:1452), so legacy/installed plugin tool registrations cannot reach the model registry |
| plugin_manager model tool | fail | D5 | oracle: list/set/install/remove/version-exemption actions execute after escalation; packages/boot/plugin-manager/src/tools.ts:105-163; rust: native tool exists but PluginManagerAuthorization has no implementation/provider outside its defining crate; execution returns APPROVAL_UNAVAILABLE before every action at rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:445-447 |
| plugin manager UI/remote operations | pass-static | — | oracle: 15 @Remote methods readBundleDetail through removeBundle in packages/boot/plugin-manager/src/index.ts; rust: Rust PluginManagerRemoteNamespace::METHODS exposes same 15 names at rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2216-2232 and desktop.rs installs pluginManager/* when service exists |
| chat command lifecycle states | pass-static | — | oracle: running uses command.running; settled uses outcome text or command.failed/done; multiline outcome text becomes body; packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx:17-28; rust: browser transcript projection carries running/ok/error, summary fallback, and multiline body at rust/crates/client/ui-chat/src/units/u115a/transcript.rs:650-690 and renders through render_command_status_row at :1828-1833 |

## Defects and reproduction

### D1 — Slash-command unary endpoints are not served by the Rust desktop host (blocker)

Evidence: matrix rows 1-2; excerpts/rust_apps_dsh_src_desktop_remote.rs.650-735.txt and .735-770.txt; mechanical-grep.txt

Reproduction/expected-vs-actual: Launch GPUI desktop, open a Session, type /. The catalog request POST /api/commands/list has no registered host endpoint. If a command line is submitted after recognition, POST /api/commands/execute likewise has no registered host endpoint. Expected oracle behavior is command catalog rows and direct command execution rather than unknown-method transport failure or fallback to a model prompt.

### D2 — The ported CommandRuntime is not composed into the product runtime or desktop command plane (blocker)

Evidence: mechanical-grep.txt shows no CommandRuntime::new/dsh_interaction_commands composition outside the owning crate; oracle-references.txt lines for ctx.commands service

Reproduction/expected-vs-actual: Inspect central source or attempt any built-in slash command. Even if D1 endpoints were added, there is no composed ctx.commands registry/remote service for the endpoint to call, so /feedback, /goal, /plan, and /compact cannot reach their producers.

### D3 — JS plugin command registrations are not captured or mirrored (major)

Evidence: mechanical-grep.txt: no commands.register/JsCommand capture in rust/crates/cordis/src/js_bridge; js_bridge mod excerpts list only tool/prompt/web capture surfaces

Reproduction/expected-vs-actual: Install or compose a legacy plugin whose apply calls ctx.commands.register({name:"x",...}). In the oracle it appears in commands/list and executes. In the Rust bridge the registration stays inside the worker/is not represented at all, so no native host can enumerate or invoke it.

### D4 — Installed/legacy plugin tools cannot reach the production desktop model tool registry (blocker)

Evidence: rust/apps/dsh/src/desktop_remote.rs:678 opens BrowserBackend::open; rust/apps/web/src/backend.rs:1452 default legacy_tools=None; runtime_boot excerpt contains no JsToolMirrorService installation; mechanical-grep.txt

Reproduction/expected-vs-actual: Install a plugin contributing ctx.tools.register and start a model turn in GPUI desktop. The plugin activates only inside the booted Cordis/Node side, while the BrowserBackend model turn uses a separate ToolRegistry opened without legacy tool composition; the contributed tool is absent from the model tool catalog.

### D5 — The native plugin_manager tool always fails for lack of its authorization adapter (blocker)

Evidence: excerpts/rust_crates_boot_plugin-manager_src_units_u094c_tools.rs.377-523.txt lines 445-447; mechanical grep shows PluginManagerAuthorization only in its defining crate

Reproduction/expected-vs-actual: With plugin_manager present in the model tool catalog, invoke {"action":"list_plugins"}. Expected oracle behavior is escalation when needed followed by a JSON list result. Actual Rust execution returns ApprovalError/APPROVAL_UNAVAILABLE before dispatch because no PluginManagerAuthorizationService is ever provided, even for read-only list actions and even where danger-full-access would require no user approval.

## Files

- `result.json` — machine-readable verdict, matrix, defects, timestamps.
- `matrix.csv` — pass/fail matrix.
- `oracle-references.txt` — line-numbered TypeScript oracle excerpts.
- `mechanical-grep.txt` — exact mechanical presence/absence checks.
- `excerpts/` — line-numbered central-commit Rust excerpts.
- `STARTED_AT.txt`, `STATIC_ANALYZED_AT.txt`, `COMMANDS_AND_TIMESTAMPS.txt` — timing evidence.
