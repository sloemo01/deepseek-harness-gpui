# On-demand loader host recording and asleep proof

Verification date: 2026-12-10, on the agent3 macOS VM. This proof covers the host-side recording store, scan decisions, stable preset recording scopes, scan scheduling, and the first packaged asleep wake path. Session-lazy wake, listener-slot reservation, worker recycling, and worker-side `registerAsleep` remain outside this proof.

## Verdict

The packaged desktop backend proves the asleep tier end to end for the bare fixture `dsh-tool-parity-probe`: its two tools mount from a recording without evaluating the fixture JavaScript at boot, and the first use activates the row and returns the live tool result. Under the hardened guard, only 4 of 326 scanned rows are asleep candidates and 2 are session-lazy candidates; the count is a lower bound because the packaged Node filesystem guard still prevents `dsh-fs-sandbox` and dependent rows from recording.

The scan no longer blocks host readiness. Warm scanning is below the 50 ms target: 5.820042 ms for 326 rows in the repeated-boot measurement and 5.567084 ms in the final proof boot. Cold scanning after deleting the lazy-recording cache took 1528.3615 ms for 326 rows and ran in a background task after the host was already listening.

## Packaged proof

| Step | Result | Evidence |
| --- | --- | --- |
| Source identity | measured | Branch `claude/inspiring-dirac-t3bb9n` with recording format version 3. |
| Backend identity | measured | `/tmp/lazy-proof-app/DSH.app/Contents/Resources/dsh` is 86,851,952 bytes; SHA-256 `0124cceef14e2141fb96c23752dad81a5c243e04bb3d973eef5eedee8cff118f`; `dsh --version` prints `0.2.3-alpha.2`. |
| Cold scan | passed | `/tmp/lazy-coldscan-v3.log`: 326 rows in 1528.3615 ms after the cache directory was deleted. |
| Warm scan | passed | `/tmp/lazy-warmscan-v3.log`: 326 rows in 5.820042 ms. |
| Host-ready ordering | passed | `/tmp/lazy-warmscan-v3.log`: `dsh host ready` at `04:20:37.539927`; scan completion at `04:20:37.590723`. The scan completion never precedes or gates the listener. |
| Activation demand chain | measured | Desktop unary `session/create` calls `demand_full_surface`; `/tmp/asleep-desktop-proof.log` records `profile activation demanded kind="unary" endpoint="session/create"`, then `profile boot: activation started required_entries=10`. The Node worker itself starts lazily inside the first worker bridge request, not when the host binds. |
| Asleep decision | passed | Final proof scan classified `dsh-tool-parity-probe` as `asleep-candidate` with key `95609e06f25ea5dab8027ec18777fd475ef03fd48579f54506011a8b8d8b648b`. |
| Stand-in mount | passed | `/tmp/asleep-desktop-proof.log`: `row deferred: stand-ins mounted from its snapshot row=dsh-tool-parity-probe ... tools=2 commands=0`. |
| No boot evaluation | passed | The fixture module marker `/tmp/dsh-parity-probe-module-evaluated` did not exist before use, and no fixture activation or wake line appears before the prompt. |
| Wake and live result | passed | First use logged `deferred row activated on first use row=dsh-tool-parity-probe`; the module marker then contained `evaluated`; session events contain the fixture marker `lazy-wake-proof-9173` and tool name; the proof reached `turn/end`. |
| Proof artifacts | written | `/tmp/asleep-desktop-proof.json`, `/tmp/asleep-desktop-proof.log`, `/tmp/asleep-desktop-events.json`. |

## Hardened-guard tier distribution

| Decision | Rows | Meaning |
| --- | ---: | --- |
| asleep-candidate | 4 | Valid recordings contain only replayable tool registrations in this scan. |
| session-lazy-candidate | 2 | Valid recordings contain registrations plus only session-scoped listeners. |
| resident | 66 | Valid recordings or guard evidence require boot/runtime residency. |
| native | 183 | Rows bound to native factories; no JavaScript sleep decision applies. |
| awake | 60 | No valid recording or unresolved `!!js` configuration; conservative fallback is the existing awake path. |
| group | 11 | Composition grouping rows rather than plugin activation rows. |

Awake rows split into 52 `noRecording` rows and 8 `unresolvedConfig` rows. The final proof scan found exactly these asleep candidates: unscoped `dsh-tool-parity-probe` plus three scoped `tool-ask-user` rows. The session-lazy candidates are `timeout-policy` and `repeat-tool-reminder`.

## Per-row decisions

| Row | Plugin | Routing scope | Decision | Reasons/events | Key |
| --- | --- | --- | --- | --- | --- |
| `tool-plugin-manager` | `@deepseek-ai/dsh-plugin-manager/tools` | — | native |  |  |
| `plugin-manager` | `@deepseek-ai/dsh-plugin-manager` | — | native |  |  |
| `timer` | `@deepseek-ai/cordis-plugin-timer` | — | resident | `ctx.mixin`, `ctx.provide` | `04f1c57e…` |
| `hmr` | `@deepseek-ai/dsh-hmr` | — | native |  |  |
| `llm` | `@deepseek-ai/dsh-llm` | — | native |  |  |
| `deepseek-llm-api-extensions` | `@deepseek-ai/dsh-deepseek-llm-api-extensions` | — | resident | `ctx.provide` | `5555d648…` |
| `session` | `@deepseek-ai/dsh-session` | — | native |  |  |
| `session-log-deepseek` | `@deepseek-ai/dsh-session-log-deepseek` | — | native |  |  |
| `typert` | `@deepseek-ai/dsh-typert-registry` | — | resident | `ctx.provide` | `fcea77a5…` |
| `typert-loader` | `@deepseek-ai/dsh-typert-loader` | — | resident | `ctx.on:internal/plugin`, `service:loader.entries` | `0b59540f…` |
| `typert-gateway` | `@deepseek-ai/dsh-api-gateway` | — | native |  |  |
| `remote-access` | `@deepseek-ai/dsh-api-remote-access` | — | native |  |  |
| `session-title` | `@deepseek-ai/dsh-session-title` | — | resident | `ctx.on:llm/stream`, `ctx.on:session/disposed`, `ctx.on:session/event`, `ctx.provide`, `service:sessionProjections.register` | `66b756a5…` |
| `session-title-llm` | `@deepseek-ai/dsh-session-title-first-prompt-llm` | — | resident | `service:sessionTitle.register` | `d5abdb96…` |
| `user-questions` | `@deepseek-ai/dsh-user-questions` | — | resident | `ctx.inject`, `ctx.on:agent/inbox/claimed`, `ctx.on:agent/inbox/discarded`, `ctx.on:session/event`, `ctx.provide` | `9977eece…` |
| `agent` | `@deepseek-ai/dsh-agent` | — | native |  |  |
| `plugin-package-inventory-deepseek` | `@deepseek-ai/dsh-plugin-package-inventory-deepseek` | — | resident | `service:deepseekLlmApiExtensions.register` | `90d3c1e0…` |
| `agent-default-model` | `@deepseek-ai/dsh-agent-default-model` | — | native |  |  |
| `jobs` | `@deepseek-ai/dsh-jobs-local` | — | native |  |  |
| `llm-retry` | `@deepseek-ai/dsh-llm-retry` | — | resident | `ctx.on:agent/request-error`, `service:sessionProjections.register` | `600098dc…` |
| `config-editor` | `@deepseek-ai/dsh-config-editor` | — | resident | `ctx.provide` | `5ccfa89e…` |
| `settings` | `@deepseek-ai/dsh-settings` | — | resident | `ctx.on:app-boot/config-reload`, `ctx.provide` | `c0c9031a…` |
| `authorization` | `@deepseek-ai/dsh-authorization` | — | native |  |  |
| `deepseek-account` | `@deepseek-ai/dsh-deepseek-account` | — | awake | `unresolvedConfig` |  |
| `deepseek-auth` | `@deepseek-ai/dsh-deepseek-auth` | — | native |  |  |
| `credentials` | `@deepseek-ai/dsh-credentials-local` | — | native |  |  |
| `llm-pi-ai` | `@deepseek-ai/dsh-llm-pi-ai` | — | native |  |  |
| `session-persistence-jsonl` | `@deepseek-ai/dsh-session-persistence-jsonl` | — | native |  |  |
| `attachment-local` | `@deepseek-ai/dsh-attachment-local` | — | resident | `ctx.provide` | `deb9a970…` |
| `session-query-sqlite` | `@deepseek-ai/dsh-session-query-sqlite` | — | resident | `ctx.inject`, `ctx.provide`, `service:sessionProjections.register` | `7a348d9f…` |
| `working-directory` | `@deepseek-ai/dsh-working-directory` | — | awake | `noRecording` | `c76f391f…` |
| `session-projection` | `@deepseek-ai/dsh-session-projection` | — | native |  |  |
| `storage` | `@deepseek-ai/dsh-storage` | — | resident | `ctx.provide` | `a9e8db9b…` |
| `storage-json` | `@deepseek-ai/dsh-storage-json` | — | awake | `unresolvedConfig` |  |
| `storage-domain` | `@deepseek-ai/dsh-storage-domain` | — | resident | `ctx.inject`, `ctx.provide`, `service:storage.mount` | `b63af765…` |
| `session-projection-cache` | `@deepseek-ai/dsh-session-projection-cache` | — | resident | `ctx.on:session/created`, `ctx.on:session/disposed`, `ctx.on:session/event`, `ctx.provide`, `node.fsReadOutside`, `service:storageDomain.open` | `badcdbdc…` |
| `otel` | `@deepseek-ai/dsh-otel` | — | native |  |  |
| `session-telemetry-otel` | `@deepseek-ai/dsh-session-telemetry-otel` | — | native |  |  |
| `subprocess` | `@deepseek-ai/dsh-subprocess-local` | — | native |  |  |
| `cli-account` | `@deepseek-ai/dsh-cli-account` | — | resident | `ctx.provide` | `7aa1b8c5…` |
| `sandbox` | `@deepseek-ai/dsh-sandbox-local` | — | native |  |  |
| `sandbox-policy` | `@deepseek-ai/dsh-sandbox-policy` | — | native |  |  |
| `bash-sandbox` | `@deepseek-ai/dsh-bash-sandbox` | — | native |  |  |
| `pwsh-sandbox` | `@deepseek-ai/dsh-pwsh-sandbox` | — | native |  |  |
| `approval` | `@deepseek-ai/dsh-user-approval` | — | native |  |  |
| `permission` | `@deepseek-ai/dsh-permission-presets` | — | native |  |  |
| `shell-env` | `@deepseek-ai/dsh-shell-env` | — | native |  |  |
| `tool-bash` | `@deepseek-ai/dsh-tool-bash` | — | native |  |  |
| `tool-pwsh` | `@deepseek-ai/dsh-tool-pwsh` | — | native |  |  |
| `tool-jobs` | `@deepseek-ai/dsh-tool-jobs` | — | native |  |  |
| `fs-observation-policy` | `@deepseek-ai/dsh-fs-observation-policy` | — | awake | `noRecording` | `7c494e2a…` |
| `tool-fs` | `@deepseek-ai/dsh-tool-fs` | — | awake | `noRecording` | `9e99df3b…` |
| `tool-fs-search` | `@deepseek-ai/dsh-tool-fs-search` | — | awake | `noRecording` | `40ad58e0…` |
| `agent-instructions` | `@deepseek-ai/dsh-agent-instructions` | — | awake | `noRecording` | `edd970e0…` |
| `skill` | `@deepseek-ai/dsh-skill` | — | resident | `ctx.provide` | `75d551b2…` |
| `skill-filesystem` | `@deepseek-ai/dsh-skill-filesystem` | — | awake | `noRecording` | `e4f9cf38…` |
| `tool-skill` | `@deepseek-ai/dsh-tool-skill` | — | awake | `noRecording` | `5d39538d…` |
| `upstream-skills` | `@deepseek-ai/dsh-upstream-skills` | — | resident | `ctx.provide` | `fffa0fca…` |
| `commands` | `@deepseek-ai/dsh-commands` | — | native |  |  |
| `command-feedback` | `@deepseek-ai/dsh-command-feedback` | — | resident | `ctx.plugin`, `ctx.provide` | `62c9156d…` |
| `goal` | `@deepseek-ai/dsh-goal` | — | native |  |  |
| `goal-round-driver` | `@deepseek-ai/dsh-goal-round-driver` | — | native |  |  |
| `command-goal` | `@deepseek-ai/dsh-command-goal` | — | native |  |  |
| `plan-mode` | `@deepseek-ai/dsh-plan-mode` | — | native |  |  |
| `token-meter` | `@deepseek-ai/dsh-token-meter` | — | resident | `ctx.on:session/event`, `ctx.provide`, `service:sessionProjections.register` | `b81ddc40…` |
| `compaction-basic` | `@deepseek-ai/dsh-compaction-basic` | — | native |  |  |
| `command-compact` | `@deepseek-ai/dsh-command-compact` | — | native |  |  |
| `subagent` | `@deepseek-ai/dsh-subagent` | — | native |  |  |
| `agent-team` | `@deepseek-ai/dsh-agent-team` | — | native |  |  |
| `tool-agent-team` | `@deepseek-ai/dsh-tool-agent-team` | — | native |  |  |
| `subagent-spawn-in-process` | `@deepseek-ai/dsh-subagent-spawn-in-process` | — | native |  |  |
| `subagent-fork-in-process` | `@deepseek-ai/dsh-subagent-fork-in-process` | — | native |  |  |
| `tool-subagent-control` | `@deepseek-ai/dsh-tool-subagent-control` | — | awake | `noRecording` | `062bb67a…` |
| `tool-subagent` | `@deepseek-ai/dsh-tool-subagent` | — | awake | `noRecording` | `58b12e94…` |
| `tool-subagent-fork` | `@deepseek-ai/dsh-tool-subagent` | — | awake | `noRecording` | `e1a83f8d…` |
| `ptc-runtime` | `@deepseek-ai/dsh-ptc-runtime-node` | — | awake | `noRecording` | `8f9f97b9…` |
| `workflow-ptc` | `@deepseek-ai/dsh-workflow-ptc` | — | awake | `noRecording` | `caea443f…` |
| `tool-workflow` | `@deepseek-ai/dsh-tool-workflow` | — | awake | `noRecording` | `4883843a…` |
| `timeout-policy` | `@deepseek-ai/dsh-tool-call-timeout-policy` | — | session-lazy-candidate | `ctx.on:tools/execute` | `87cf3c84…` |
| `spill-local` | `@deepseek-ai/dsh-spill-local` | — | native |  |  |
| `spill-policy` | `@deepseek-ai/dsh-spill-policy` | — | native |  |  |
| `session-checkpoint-policy` | `@deepseek-ai/dsh-session-checkpoint-policy` | — | native |  |  |
| `tool-result-pruner` | `@deepseek-ai/dsh-compaction-tool-result-pruner` | — | native |  |  |
| `image-offload` | `@deepseek-ai/dsh-compaction-image-offload` | — | native |  |  |
| `tool-todo` | `@deepseek-ai/dsh-tool-todo` | — | native |  |  |
| `tool-goal` | `@deepseek-ai/dsh-tool-goal` | — | native |  |  |
| `repeat-tool-reminder` | `@deepseek-ai/dsh-repeat-tool-reminder` | — | session-lazy-candidate | `ctx.on:agent/pre-step`, `ctx.on:tools/post-execute` | `dbbc14ca…` |
| `web` | `@deepseek-ai/dsh-web` | — | resident | `ctx.provide` | `96697239…` |
| `web-search-deepseek` | `@deepseek-ai/dsh-web-search-deepseek` | — | resident | `service:web.registerSearchProvider` | `c646cb33…` |
| `web-deepseek-api` | `@deepseek-ai/dsh-web-deepseek-api` | — | resident | `service:web.registerFetchProvider`, `service:web.registerSearchProvider` | `76600284…` |
| `web-fetch-http` | `@deepseek-ai/dsh-web-fetch-http` | — | resident | `service:web.registerFetchProvider` | `e5e4edf0…` |
| `tool-web` | `@deepseek-ai/dsh-tool-web` | — | awake | `noRecording` | `a99af8fa…` |
| `mcp-resources` | `@deepseek-ai/dsh-mcp-resources` | — | resident | `capture:systemPrompt.dynamicText`, `ctx.inject`, `ctx.provide`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:mcp-resource-servers:dynamicText` | `0801dc39…` |
| `tools` | `@deepseek-ai/dsh-tools` | — | native |  |  |
| `tool-executor-native` | `@deepseek-ai/dsh-tool-executor-native` | — | native |  |  |
| `tool-executor-ptc` | `@deepseek-ai/dsh-tool-executor-ptc` | — | native |  |  |
| `system-prompt` | `@deepseek-ai/dsh-system-prompt` | — | native |  |  |
| `agent-loop` | `@deepseek-ai/dsh-agent-loop` | — | native |  |  |
| `fs-sandbox` | `@deepseek-ai/dsh-fs-sandbox` | — | awake | `noRecording` | `cf9de0d3…` |
| `llm-deepseek` | `@deepseek-ai/dsh-llm-deepseek-api-key` | — | native |  |  |
| `llm-deepseek-account` | `@deepseek-ai/dsh-llm-deepseek-account` | — | native |  |  |
| `desktop-product-telemetry` | `@deepseek-ai/dsh-host-product-telemetry-otel` | — | native |  |  |
| `product-analytics` | `@deepseek-ai/dsh-client-product-analytics` | — | native |  |  |
| `subagent-model-selection-settings` | `@deepseek-ai/dsh-tool-subagent/model-selection-settings` | — | resident | `ctx.provide` | `ec8ad88a…` |
| `message-feedback` | `@deepseek-ai/dsh-message-feedback` | — | resident | `ctx.provide` | `75850753…` |
| `session-log-download` | `@deepseek-ai/dsh-session-log-export` | — | resident | `ctx.webRoute`, `webServer.register` | `79f20666…` |
| `open-in-app` | `@deepseek-ai/dsh-host-open-in-app` | — | resident | `ctx.webRoute`, `service:webServer.register`, `webServer.register` | `e930a54b…` |
| `ui-file-actions` | `@deepseek-ai/dsh-client-ui-file-actions` | — | native |  |  |
| `ui-context-menu` | `@deepseek-ai/dsh-client-ui-context-menu` | — | native |  |  |
| `ui-open-in-app` | `@deepseek-ai/dsh-client-ui-open-in-app` | — | native |  |  |
| `workspace` | `@deepseek-ai/dsh-workspace` | — | resident | `ctx.provide`, `node.fsReadOutside`, `service:sessions.list`, `service:storageDomain.open` | `833b2b64…` |
| `session-reference` | `@deepseek-ai/dsh-session-reference` | — | resident | `ctx.on:agent/pre-step`, `ctx.provide` | `9f1595cb…` |
| `file-reference-local` | `@deepseek-ai/dsh-file-reference-local` | — | awake | `noRecording` | `81bc21c2…` |
| `session-stats` | `@deepseek-ai/dsh-session-stats` | — | resident | `service:sessionProjections.register` | `c91fbf9e…` |
| `session-turn-outline` | `@deepseek-ai/dsh-session-turn-outline` | — | native |  |  |
| `directory-picker` | `@deepseek-ai/dsh-host-directory-picker-auto` | — | native |  |  |
| `plugin-inventory` | `@deepseek-ai/dsh-host-plugin-inventory` | — | resident | `ctx.provide` | `f7e75c11…` |
| `session-controller` | `@deepseek-ai/dsh-api-session-controller` | — | awake | `noRecording` | `e1d3ebef…` |
| `tool-session-control` | `@deepseek-ai/dsh-tool-session-control` | — | awake | `noRecording` | `ab4b52be…` |
| `job-controller` | `@deepseek-ai/dsh-api-job-controller` | — | resident | `ctx.provide` | `fca9dab3…` |
| `terminal-controller` | `@deepseek-ai/dsh-api-terminal-controller` | — | awake | `noRecording` | `7f4b8186…` |
| `workspace-files` | `@deepseek-ai/dsh-api-workspace-files` | — | awake | `noRecording` | `e1a2b899…` |
| `schedule` | `@deepseek-ai/dsh-schedule` | — | resident | `ctx.inject`, `ctx.on:workspace/session-activity`, `ctx.on:workspace/session-stop`, `ctx.provide`, `node.fsReadOutside`, `service:storageDomain.open` | `59eae370…` |
| `ui-settings-account` | `@deepseek-ai/dsh-client-ui-settings-account` | — | native |  |  |
| `ui-account-notifications` | `@deepseek-ai/dsh-client-ui-account-notifications` | — | native |  |  |
| `settings-controller` | `@deepseek-ai/dsh-api-settings-controller` | — | resident | `ctx.plugin`, `ctx.provide` | `c5a08def…` |
| `mcp-manager` | `@deepseek-ai/dsh-mcp-manager` | — | resident | `ctx.provide` | `f24013ed…` |
| `mcp-account` | `@deepseek-ai/dsh-mcp-account` | — | awake | `noRecording` | `ae78287d…` |
| `workspace-controller` | `@deepseek-ai/dsh-api-workspace-controller` | — | resident | `ctx.on:domain/changed`, `ctx.plugin`, `ctx.provide`, `service:workspaceRegistry.list` | `a33e89a6…` |
| `cordis-host-runner` | `@deepseek-ai/dsh-cordis-host-runner` | — | resident | `ctx.provide` | `17b62f1e…` |
| `cordis-inspect-providers` | `@deepseek-ai/dsh-tool-cordis/host` | — | resident | `service:cordisInspect.register` | `410810e6…` |
| `web-startup` | `@deepseek-ai/dsh-web-app/startup` | — | native |  |  |
| `webserver` | `@deepseek-ai/dsh-host-webserver` | — | native |  |  |
| `web-runtime` | `@deepseek-ai/dsh-web-app` | — | native |  |  |
| `harness-dev-context` | `@deepseek-ai/dsh-harness-dev-context` | — | resident | `capture:systemPrompt.dynamicText`, `service:sessionProjections.register`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:app:web-surface:dynamicText`, `systemPrompt.section:harness:source:dynamicText` | `7b9a2211…` |
| `client-hmr` | `@deepseek-ai/dsh-client-hmr` | — | native |  |  |
| `modules` | `@deepseek-ai/dsh-client-modules` | — | native |  |  |
| `connection` | `@deepseek-ai/dsh-client-connection` | — | native |  |  |
| `authentication-token` | `@deepseek-ai/dsh-host-authentication-token` | — | native |  |  |
| `file-upload` | `@deepseek-ai/dsh-client-file-upload` | — | native |  |  |
| `api-remotes` | `@deepseek-ai/dsh-api-remotes` | — | native |  |  |
| `cordis-client-runner` | `@deepseek-ai/dsh-cordis-client-runner` | — | native |  |  |
| `ui-theme` | `@deepseek-ai/dsh-client-ui-theme` | — | native |  |  |
| `locale` | `@deepseek-ai/dsh-client-locale` | — | native |  |  |
| `shortcuts` | `@deepseek-ai/dsh-client-shortcuts` | — | native |  |  |
| `ui-shortcuts` | `@deepseek-ai/dsh-client-ui-shortcuts` | — | native |  |  |
| `ui-layout` | `@deepseek-ai/dsh-client-ui-layout` | — | native |  |  |
| `ui-renderer` | `@deepseek-ai/dsh-client-ui-renderer` | — | native |  |  |
| `ui-session` | `@deepseek-ai/dsh-client-ui-session` | — | native |  |  |
| `ui-session-status` | `@deepseek-ai/dsh-client-ui-session-status` | — | native |  |  |
| `resources` | `@deepseek-ai/dsh-client-resources` | — | native |  |  |
| `ui-sidebar` | `@deepseek-ai/dsh-client-ui-sidebar` | — | native |  |  |
| `ui-sidebar-right` | `@deepseek-ai/dsh-client-ui-sidebar-right` | — | native |  |  |
| `office-kit` | `@deepseek-ai/dsh-office-kit` | — | awake | `unresolvedConfig` |  |
| `workspace-dependencies` | `@deepseek-ai/dsh-tool-workspace-dependencies` | — | awake | `unresolvedConfig` |  |
| `skill-office` | `@deepseek-ai/dsh-skill-office` | — | awake | `unresolvedConfig` |  |
| `ui-sidebar-documentpreview` | `@deepseek-ai/dsh-client-ui-sidebar-documentpreview` | — | native |  |  |
| `ui-sidebar-browser` | `@deepseek-ai/dsh-client-ui-sidebar-browser` | — | native |  |  |
| `ui-sidebar-terminal` | `@deepseek-ai/dsh-client-ui-sidebar-terminal` | — | native |  |  |
| `ui-sidebar-files` | `@deepseek-ai/dsh-client-ui-sidebar-files` | — | native |  |  |
| `ui-settings` | `@deepseek-ai/dsh-client-ui-settings` | — | native |  |  |
| `ui-settings-general` | `@deepseek-ai/dsh-client-ui-settings-general` | — | native |  |  |
| `remote-connection` | `@deepseek-ai/dsh-client-remote-connection` | — | native |  |  |
| `ui-settings-models` | `@deepseek-ai/dsh-client-ui-settings-models` | — | native |  |  |
| `ui-plugin-manager` | `@deepseek-ai/dsh-client-ui-plugin-manager` | — | native |  |  |
| `ui-connector-account` | `@deepseek-ai/dsh-client-ui-connector-account` | — | native |  |  |
| `ui-conversation` | `@deepseek-ai/dsh-client-ui-conversation` | — | native |  |  |
| `ui-approval` | `@deepseek-ai/dsh-client-ui-approval` | — | native |  |  |
| `message-quotes` | `@deepseek-ai/dsh-message-quotes` | — | native |  |  |
| `ui-chat` | `@deepseek-ai/dsh-client-ui-chat` | — | native |  |  |
| `ui-brand-official` | `@deepseek-ai/dsh-client-ui-brand-official` | — | native |  |  |
| `ui-attachment` | `@deepseek-ai/dsh-client-ui-attachment` | — | native |  |  |
| `ui-file-drag` | `@deepseek-ai/dsh-client-ui-file-drag` | — | native |  |  |
| `ui-tool` | `@deepseek-ai/dsh-client-ui-tool` | — | native |  |  |
| `ui-cordis` | `@deepseek-ai/dsh-client-ui-cordis` | — | native |  |  |
| `deliverable-file-references` | `@deepseek-ai/dsh-deliverable-file-references` | — | resident | `service:systemPrompt.getSectionOrder` | `a386dfb4…` |
| `ui-deliverables` | `@deepseek-ai/dsh-client-ui-deliverables` | — | native |  |  |
| `workspace-changes` | `@deepseek-ai/dsh-workspace-changes` | — | awake | `noRecording` | `c2d2efd3…` |
| `action-cards` | `@deepseek-ai/dsh-action-cards` | — | resident | `ctx.on:agent/pre-step`, `ctx.on:loader/volatile-update`, `ctx.provide`, `service:sessionProjections.register` | `b404819c…` |
| `client-ui-action-cards` | `@deepseek-ai/dsh-client-ui-action-cards` | — | native |  |  |
| `creation-recommendations` | `@deepseek-ai/dsh-creation-recommendations` | — | resident | `ctx.on:agent/created`, `ctx.on:agent/disposed`, `service:actionCards.register`, `service:actionCards.skillProvider`, `service:agents.list`, `service:skills.registerProvider`, `service:tools.guard` | `5306f024…` |
| `client-ui-creation-recommendations` | `@deepseek-ai/dsh-client-ui-creation-recommendations` | — | native |  |  |
| `plugin-recommendations` | `@deepseek-ai/dsh-plugin-recommendations` | — | resident | `ctx.plugin`, `ctx.provide` | `e554a8bb…` |
| `client-ui-plugin-recommendations` | `@deepseek-ai/dsh-client-ui-plugin-recommendations` | — | native |  |  |
| `ui-workspace` | `@deepseek-ai/dsh-client-ui-workspace` | — | native |  |  |
| `ui-workflow-run` | `@deepseek-ai/dsh-client-ui-workflow-run` | — | native |  |  |
| `ui-input-trigger` | `@deepseek-ai/dsh-client-ui-input-trigger` | — | native |  |  |
| `ui-commands` | `@deepseek-ai/dsh-client-ui-commands` | — | native |  |  |
| `ui-skill` | `@deepseek-ai/dsh-client-ui-skill` | — | native |  |  |
| `ui-agent-team` | `@deepseek-ai/dsh-client-ui-agent-team` | — | native |  |  |
| `ui-subagent` | `@deepseek-ai/dsh-client-ui-subagent` | — | native |  |  |
| `ui-reference` | `@deepseek-ai/dsh-client-ui-reference` | — | native |  |  |
| `ui-secret-mask` | `@deepseek-ai/dsh-client-ui-secret-mask` | — | native |  |  |
| `ui-jobs` | `@deepseek-ai/dsh-client-ui-jobs` | — | native |  |  |
| `ui-schedule` | `@deepseek-ai/dsh-client-ui-schedule` | — | native |  |  |
| `ui-session-panel` | `@deepseek-ai/dsh-client-ui-session-panel` | — | native |  |  |
| `ui-goal` | `@deepseek-ai/dsh-client-ui-goal` | — | native |  |  |
| `ui-message-feedback` | `@deepseek-ai/dsh-client-ui-message-feedback` | — | native |  |  |
| `ui-model-selection` | `@deepseek-ai/dsh-client-ui-model-selection` | — | native |  |  |
| `ui-permission` | `@deepseek-ai/dsh-client-ui-permission-presets` | — | native |  |  |
| `ui-agent-preset` | `@deepseek-ai/dsh-client-ui-agent-preset` | — | native |  |  |
| `entry-customization` | `@deepseek-ai/dsh-client-ui-entry-customization` | — | native |  |  |
| `ui-settings-session-log` | `@deepseek-ai/dsh-client-ui-settings-session-log` | — | native |  |  |
| `ui-settings-shell` | `@deepseek-ai/dsh-client-ui-settings-shell` | — | native |  |  |
| `ui-settings-agent-loop` | `@deepseek-ai/dsh-client-ui-settings-agent-loop` | — | native |  |  |
| `ui-settings-subagent` | `@deepseek-ai/dsh-client-ui-settings-subagent` | — | native |  |  |
| `ui-settings-web-search` | `@deepseek-ai/dsh-client-ui-settings-web-search` | — | native |  |  |
| `ui-plan` | `@deepseek-ai/dsh-client-ui-plan` | — | native |  |  |
| `ui-user-questions` | `@deepseek-ai/dsh-client-ui-user-questions` | — | native |  |  |
| `ui-trajectory` | `@deepseek-ai/dsh-client-ui-trajectory` | — | native |  |  |
| `agent-preset-registry` | `@deepseek-ai/dsh-agent-preset-registry` | — | native |  |  |
| `preset-standard` | `@deepseek-ai/dsh-agent-preset` | — | native |  |  |
| `preset-ptc` | `@deepseek-ai/dsh-agent-preset` | — | native |  |  |
| `preset-minimal` | `@deepseek-ai/dsh-agent-preset` | — | native |  |  |
| `preset-cordis` | `@deepseek-ai/dsh-agent-preset` | — | native |  |  |
| `dsh-tool-parity-probe` | `dsh-tool-parity-probe` | — | asleep-candidate |  | `95609e06…` |
| `preset-lazyproof` | `@deepseek-ai/dsh-agent-preset` | — | native |  |  |
| `persona` | `@deepseek-ai/dsh-persona` | `preset:standard` | native |  |  |
| `agent-instructions` | `@deepseek-ai/dsh-agent-instructions` | `preset:standard` | awake | `noRecording` | `2be086ba…` |
| `time-context` | `@deepseek-ai/dsh-time-context` | `preset:standard` | resident | `ctx.on:agent/pre-step`, `service:sessionProjections.register` | `e28b1b8d…` |
| `tool-bash` | `@deepseek-ai/dsh-tool-bash` | `preset:standard` | native |  |  |
| `tool-pwsh` | `@deepseek-ai/dsh-tool-pwsh` | `preset:standard` | native |  |  |
| `tool-fs` | `@deepseek-ai/dsh-tool-fs` | `preset:standard` | awake | `noRecording` | `1612109a…` |
| `tool-fs-search` | `@deepseek-ai/dsh-tool-fs-search` | `preset:standard` | awake | `noRecording` | `1088933a…` |
| `tool-jobs` | `@deepseek-ai/dsh-tool-jobs` | `preset:standard` | native |  |  |
| `tool-schedule` | `@deepseek-ai/dsh-tool-schedule` | `preset:standard` | resident | `ctx.inject`, `systemPrompt.section:tool:schedule:dynamicText` | `48877e8d…` |
| `skill-filesystem` | `@deepseek-ai/dsh-skill-filesystem` | `preset:standard` | awake | `unresolvedConfig` |  |
| `tool-skill` | `@deepseek-ai/dsh-tool-skill` | `preset:standard` | awake | `noRecording` | `b663334e…` |
| `command-goal` | `@deepseek-ai/dsh-command-goal` | `preset:standard` | native |  |  |
| `tool-goal` | `@deepseek-ai/dsh-tool-goal` | `preset:standard` | native |  |  |
| `planning` | `cordis:group` | `preset:standard` | group |  |  |
| `plan-mode` | `@deepseek-ai/dsh-plan-mode` | `preset:standard` | native |  |  |
| `compaction` | `cordis:group` | `preset:standard` | group |  |  |
| `compaction-basic` | `@deepseek-ai/dsh-compaction-basic` | `preset:standard` | native |  |  |
| `command-compact` | `@deepseek-ai/dsh-command-compact` | `preset:standard` | native |  |  |
| `tool-result-pruner` | `@deepseek-ai/dsh-compaction-tool-result-pruner` | `preset:standard` | native |  |  |
| `delegation` | `cordis:group` | `preset:standard` | group |  |  |
| `tool-subagent-control` | `@deepseek-ai/dsh-tool-subagent-control` | `preset:standard` | resident | `capture:tools.functionMember`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder` | `9174c401…` |
| `tool-subagent` | `@deepseek-ai/dsh-tool-subagent` | `preset:standard` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `ctx.on:subagent/provider-added`, `ctx.on:subagent/provider-removed`, `service:subagents.getProvider`, `service:subagents.resolveMaxDepth`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:subagent:dynamicText` | `c08db4ca…` |
| `tool-subagent-fork` | `@deepseek-ai/dsh-tool-subagent` | `preset:standard` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `ctx.on:subagent/provider-added`, `ctx.on:subagent/provider-removed`, `service:subagents.getProvider`, `service:subagents.resolveMaxDepth`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:subagent_fork:dynamicText` | `1472c5b1…` |
| `workflow-ptc` | `@deepseek-ai/dsh-workflow-ptc` | `preset:standard` | awake | `noRecording` | `6af3a999…` |
| `tool-workflow` | `@deepseek-ai/dsh-tool-workflow` | `preset:standard` | awake | `noRecording` | `7ebc7d77…` |
| `tool-ask-user` | `@deepseek-ai/dsh-tool-ask-user` | `preset:standard` | asleep-candidate |  | `76570b1b…` |
| `tool-todo` | `@deepseek-ai/dsh-tool-todo` | `preset:standard` | native |  |  |
| `tool-web` | `@deepseek-ai/dsh-tool-web` | `preset:standard` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:web_fetch:dynamicText`, `systemPrompt.section:tool:web_search:dynamicText`, `tools.register:web_fetch:hasWhen`, `tools.register:web_search:hasWhen` | `b5337e4f…` |
| `tool-cordis` | `@deepseek-ai/dsh-tool-cordis` | `preset:standard` | native |  |  |
| `present` | `@deepseek-ai/dsh-tool-present` | `preset:standard` | awake | `noRecording` | `1d72c1c3…` |
| `tool-office` | `@deepseek-ai/dsh-tool-office` | `preset:standard` | awake | `noRecording` | `c9aba1ce…` |
| `tool-plugin-manager` | `@deepseek-ai/dsh-plugin-manager/tools` | `preset:standard` | native |  |  |
| `tool-plugin-market` | `@deepseek-ai/dsh-plugin-market/tools` | `preset:standard` | awake | `noRecording` | `8637fd11…` |
| `persona` | `@deepseek-ai/dsh-persona` | `preset:ptc` | native |  |  |
| `agent-instructions` | `@deepseek-ai/dsh-agent-instructions` | `preset:ptc` | awake | `noRecording` | `4c61ab8d…` |
| `time-context` | `@deepseek-ai/dsh-time-context` | `preset:ptc` | resident | `ctx.on:agent/pre-step`, `service:sessionProjections.register` | `474c4785…` |
| `tool-bash` | `@deepseek-ai/dsh-tool-bash` | `preset:ptc` | native |  |  |
| `tool-pwsh` | `@deepseek-ai/dsh-tool-pwsh` | `preset:ptc` | native |  |  |
| `tool-fs` | `@deepseek-ai/dsh-tool-fs` | `preset:ptc` | awake | `noRecording` | `6a130c30…` |
| `tool-fs-search` | `@deepseek-ai/dsh-tool-fs-search` | `preset:ptc` | awake | `noRecording` | `552c8649…` |
| `tool-jobs` | `@deepseek-ai/dsh-tool-jobs` | `preset:ptc` | native |  |  |
| `tool-schedule` | `@deepseek-ai/dsh-tool-schedule` | `preset:ptc` | resident | `ctx.inject`, `systemPrompt.section:tool:schedule:dynamicText` | `e2311302…` |
| `skill-filesystem` | `@deepseek-ai/dsh-skill-filesystem` | `preset:ptc` | awake | `unresolvedConfig` |  |
| `tool-skill` | `@deepseek-ai/dsh-tool-skill` | `preset:ptc` | awake | `noRecording` | `be750a59…` |
| `command-goal` | `@deepseek-ai/dsh-command-goal` | `preset:ptc` | native |  |  |
| `tool-goal` | `@deepseek-ai/dsh-tool-goal` | `preset:ptc` | native |  |  |
| `planning` | `cordis:group` | `preset:ptc` | group |  |  |
| `plan-mode` | `@deepseek-ai/dsh-plan-mode` | `preset:ptc` | native |  |  |
| `compaction` | `cordis:group` | `preset:ptc` | group |  |  |
| `compaction-basic` | `@deepseek-ai/dsh-compaction-basic` | `preset:ptc` | native |  |  |
| `command-compact` | `@deepseek-ai/dsh-command-compact` | `preset:ptc` | native |  |  |
| `tool-result-pruner` | `@deepseek-ai/dsh-compaction-tool-result-pruner` | `preset:ptc` | native |  |  |
| `delegation` | `cordis:group` | `preset:ptc` | group |  |  |
| `tool-subagent-control` | `@deepseek-ai/dsh-tool-subagent-control` | `preset:ptc` | resident | `capture:tools.functionMember`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder` | `b7c3aeec…` |
| `tool-subagent` | `@deepseek-ai/dsh-tool-subagent` | `preset:ptc` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `ctx.on:subagent/provider-added`, `ctx.on:subagent/provider-removed`, `service:subagents.getProvider`, `service:subagents.resolveMaxDepth`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:subagent:dynamicText` | `62fa0a80…` |
| `tool-subagent-fork` | `@deepseek-ai/dsh-tool-subagent` | `preset:ptc` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `ctx.on:subagent/provider-added`, `ctx.on:subagent/provider-removed`, `service:subagents.getProvider`, `service:subagents.resolveMaxDepth`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:subagent_fork:dynamicText` | `aa53112a…` |
| `workflow-ptc` | `@deepseek-ai/dsh-workflow-ptc` | `preset:ptc` | awake | `noRecording` | `ac66fd5b…` |
| `tool-workflow` | `@deepseek-ai/dsh-tool-workflow` | `preset:ptc` | awake | `noRecording` | `8671ebf6…` |
| `tool-ask-user` | `@deepseek-ai/dsh-tool-ask-user` | `preset:ptc` | asleep-candidate |  | `d158ef4d…` |
| `tool-todo` | `@deepseek-ai/dsh-tool-todo` | `preset:ptc` | native |  |  |
| `tool-web` | `@deepseek-ai/dsh-tool-web` | `preset:ptc` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:web_fetch:dynamicText`, `systemPrompt.section:tool:web_search:dynamicText`, `tools.register:web_fetch:hasWhen`, `tools.register:web_search:hasWhen` | `29a87c03…` |
| `tool-executor-ptc` | `@deepseek-ai/dsh-tool-executor-ptc` | `preset:ptc` | native |  |  |
| `present` | `@deepseek-ai/dsh-tool-present` | `preset:ptc` | awake | `noRecording` | `e2865429…` |
| `tool-office` | `@deepseek-ai/dsh-tool-office` | `preset:ptc` | awake | `noRecording` | `42361e76…` |
| `tool-plugin-manager` | `@deepseek-ai/dsh-plugin-manager/tools` | `preset:ptc` | native |  |  |
| `tool-plugin-market` | `@deepseek-ai/dsh-plugin-market/tools` | `preset:ptc` | awake | `noRecording` | `0599444d…` |
| `persona` | `@deepseek-ai/dsh-persona` | `preset:minimal` | native |  |  |
| `tool-fs` | `@deepseek-ai/dsh-tool-fs` | `preset:minimal` | awake | `noRecording` | `f1d4a7ae…` |
| `compaction` | `cordis:group` | `preset:minimal` | group |  |  |
| `compaction-basic` | `@deepseek-ai/dsh-compaction-basic` | `preset:minimal` | native |  |  |
| `command-compact` | `@deepseek-ai/dsh-command-compact` | `preset:minimal` | native |  |  |
| `persistent-shell` | `cordis:group` | `preset:minimal` | group |  |  |
| `pty` | `@deepseek-ai/dsh-terminal` | `preset:minimal` | resident | `ctx.provide` | `48109f09…` |
| `terminal-bash` | `@deepseek-ai/dsh-terminal-bash` | `preset:minimal` | awake | `noRecording` | `6034ce08…` |
| `persistent-bash` | `@deepseek-ai/dsh-tool-bash-persistent` | `preset:minimal` | awake | `noRecording` | `76228e56…` |
| `terminal-pwsh` | `@deepseek-ai/dsh-terminal-bash` | `preset:minimal` | awake | `noRecording` | `23733803…` |
| `persistent-pwsh` | `@deepseek-ai/dsh-tool-pwsh-persistent` | `preset:minimal` | awake | `noRecording` | `eb337617…` |
| `persona` | `@deepseek-ai/dsh-persona` | `preset:cordis` | native |  |  |
| `agent-instructions` | `@deepseek-ai/dsh-agent-instructions` | `preset:cordis` | awake | `noRecording` | `e124407b…` |
| `time-context` | `@deepseek-ai/dsh-time-context` | `preset:cordis` | resident | `ctx.on:agent/pre-step`, `service:sessionProjections.register` | `97173918…` |
| `tool-bash` | `@deepseek-ai/dsh-tool-bash` | `preset:cordis` | native |  |  |
| `tool-pwsh` | `@deepseek-ai/dsh-tool-pwsh` | `preset:cordis` | native |  |  |
| `tool-fs` | `@deepseek-ai/dsh-tool-fs` | `preset:cordis` | awake | `noRecording` | `36dcf6d4…` |
| `tool-fs-search` | `@deepseek-ai/dsh-tool-fs-search` | `preset:cordis` | awake | `noRecording` | `4f90433a…` |
| `tool-jobs` | `@deepseek-ai/dsh-tool-jobs` | `preset:cordis` | native |  |  |
| `tool-schedule` | `@deepseek-ai/dsh-tool-schedule` | `preset:cordis` | resident | `ctx.inject`, `systemPrompt.section:tool:schedule:dynamicText` | `5688ca54…` |
| `command-goal` | `@deepseek-ai/dsh-command-goal` | `preset:cordis` | native |  |  |
| `tool-goal` | `@deepseek-ai/dsh-tool-goal` | `preset:cordis` | native |  |  |
| `planning` | `cordis:group` | `preset:cordis` | group |  |  |
| `plan-mode` | `@deepseek-ai/dsh-plan-mode` | `preset:cordis` | native |  |  |
| `compaction` | `cordis:group` | `preset:cordis` | group |  |  |
| `compaction-basic` | `@deepseek-ai/dsh-compaction-basic` | `preset:cordis` | native |  |  |
| `command-compact` | `@deepseek-ai/dsh-command-compact` | `preset:cordis` | native |  |  |
| `tool-result-pruner` | `@deepseek-ai/dsh-compaction-tool-result-pruner` | `preset:cordis` | native |  |  |
| `delegation` | `cordis:group` | `preset:cordis` | group |  |  |
| `tool-subagent-control` | `@deepseek-ai/dsh-tool-subagent-control` | `preset:cordis` | resident | `capture:tools.functionMember`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder` | `29eaa039…` |
| `tool-subagent` | `@deepseek-ai/dsh-tool-subagent` | `preset:cordis` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `ctx.on:subagent/provider-added`, `ctx.on:subagent/provider-removed`, `service:subagents.getProvider`, `service:subagents.resolveMaxDepth`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:subagent:dynamicText` | `0605ae85…` |
| `tool-subagent-fork` | `@deepseek-ai/dsh-tool-subagent` | `preset:cordis` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `ctx.on:subagent/provider-added`, `ctx.on:subagent/provider-removed`, `service:subagents.getProvider`, `service:subagents.resolveMaxDepth`, `service:systemPrompt.context`, `service:systemPrompt.getContextOrder`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:subagent_fork:dynamicText` | `51ef250c…` |
| `workflow-ptc` | `@deepseek-ai/dsh-workflow-ptc` | `preset:cordis` | awake | `noRecording` | `8db8374b…` |
| `tool-workflow` | `@deepseek-ai/dsh-tool-workflow` | `preset:cordis` | awake | `noRecording` | `a2ec0bc8…` |
| `tool-ask-user` | `@deepseek-ai/dsh-tool-ask-user` | `preset:cordis` | asleep-candidate |  | `47bdf5d4…` |
| `tool-todo` | `@deepseek-ai/dsh-tool-todo` | `preset:cordis` | native |  |  |
| `tool-web` | `@deepseek-ai/dsh-tool-web` | `preset:cordis` | resident | `capture:systemPrompt.dynamicText`, `capture:tools.functionMember`, `service:systemPrompt.getSectionOrder`, `systemPrompt.section:tool:web_fetch:dynamicText`, `systemPrompt.section:tool:web_search:dynamicText`, `tools.register:web_fetch:hasWhen`, `tools.register:web_search:hasWhen` | `fadb5a7d…` |
| `tool-cordis` | `@deepseek-ai/dsh-tool-cordis` | `preset:cordis` | native |  |  |
| `skill-filesystem` | `@deepseek-ai/dsh-skill-filesystem` | `preset:cordis` | awake | `unresolvedConfig` |  |
| `tool-skill` | `@deepseek-ai/dsh-tool-skill` | `preset:cordis` | awake | `noRecording` | `5c961282…` |
| `present` | `@deepseek-ai/dsh-tool-present` | `preset:cordis` | awake | `noRecording` | `fc641d01…` |
| `tool-plugin-manager` | `@deepseek-ai/dsh-plugin-manager/tools` | `preset:cordis` | native |  |  |
| `tool-plugin-market` | `@deepseek-ai/dsh-plugin-market/tools` | `preset:cordis` | resident | `ctx.inject` | `3e172c30…` |

## Current limits

- The packaged Node filesystem guard defect is still present in the source used for this proof: the worker copies `fs` with `Object.assign(Object.create(null), realFs)` and replaces `realpath`/`realpathSync` with bare wrapper functions, dropping their `.native` own properties. Packaged `dsh-fs-sandbox` therefore fails to import with `The "original" argument must be of type function. Received undefined`; dependent filesystem rows cannot record. This defect makes the 4-row asleep count a lower bound, not the final payoff estimate.
- The worker emits `guard/lateViolation`, but the host cannot consume it in this proof: notify frames are still only traced and dropped by the Cordis frame reader. Host storage for late-violation invalidation exists, yet the end-to-end probe remains blocked upstream in `rust/crates/cordis`, which this lane does not edit.
- Late-violation tombstones are keyed by exact recording key. Because recording format or key-material changes produce a new key, row-scoped permanent residency across version/config changes is unresolved; this needs an explicit design decision rather than a workaround.
- Scoped preset rows are scanned with stable `preset:<definition-id>` key material, but the current mount seam cannot consume scoped recordings: `NodeJsBridgeDiet.lazy_module` passes no routing scope and the vendor loader `resolve` path does not receive the activation `EvalScope`. The proof therefore exercises the unscoped fixture only.
- `registrationOrder` is complete only for capture kinds carrying callback identifiers. `JsLlmDirectoryCapture` carries only `entries: Vec<Value>` and agent-preset captures are raw sanitized definition values; neither carries a callback ID, activation ordinal, or registration sequence, so directory/preset ordering cannot be reconstructed.
- The proof harness observed no worker process before prompt use. After the successful wake, the worker exited and the host twice logged `plugin worker exited: bridge activations marked failed in the loader projection entries=53`; empty post-prompt worker arrays are therefore not evidence of correct zero-worker recycling.
- Session-lazy rows were classified but not mounted asleep or woken; listener-slot reservation is a separate pending implementation.
