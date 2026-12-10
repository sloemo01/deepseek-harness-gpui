# On-demand loader host recording proof

Verification date: 2026-12-10, on the agent3 macOS VM. This proof covers host-side recording storage and decision data only; it does not enable asleep activation, session-lazy wake, worker recycling, or worker-side `registerAsleep`.

## Verdict

The packaged web backend writes activation-complete recordings and, on a later compatibility-mode boot, reports a three-tier decision for every one of the 216 composed rows. Sixty-five rows would avoid loading their JavaScript at boot: 61 asleep candidates plus 4 session-lazy candidates. Fifty-seven legacy rows must stay resident, 70 rows are native, and 24 rows remain awake because they have no valid recording, unresolved `!!js` configuration, or a local-path shape.

The custom bare-package fixture `dsh-tool-parity-probe` is an asleep candidate. Its recording is `c19946e7ecc7350e571e1279902b5101ccb939b853a56e6db6718a334f40d11d`; guard `resident=false`, no violations; captures `2` tools; registration order `2` entries.

## Packaged proof

| Step | Result | Evidence |
| --- | --- | --- |
| Package assembly | passed | `/tmp/lazy-proof-app/DSH.app`, assembled from the approved cached Node/npm closure; the host backend inside it was then replaced with the release binary built at commit `488a2934c`. |
| Backend identity | measured | `Contents/Resources/dsh` is 86,546,672 bytes; SHA-256 `70793719463bc78e5fe0ca1ff6979646687ff33e409ed64db4145b96e8f499b3`; `dsh --version` prints `0.2.3-alpha.2`. |
| Recording boot | passed | `DSH_HOME=/tmp/lazy-proof-home-clean DSH_PLUGIN_LOAD_MODE=compat /tmp/lazy-proof-app/DSH.app/Contents/Resources/dsh web --patch /tmp/lazy-proof-overlay.yml --no-open` reached `dsh host ready`; it wrote 146 recordings. |
| Decision boot | passed | The same compatibility-mode command reached `dsh host ready` and emitted 216 `lazy loader boot decision` lines. |
| Fixture write | passed | Bare specifier `dsh-tool-parity-probe` resolved through the packaged `node_modules` base; the recording contains no configuration values. |
| Decision scan cost | measured | Decision lines spanned 1.838 s on the warm final proof boot (`01:04:20.214910` to `01:04:22.052783`). The first clean-home scan spanned 8.321 s; an earlier cold scan spanned 36.592 s. This synchronous hash cost is decision-only evidence, not a startup-time claim. |

## Decision summary

| Decision | Rows | Meaning in this proof |
| --- | ---: | --- |
| asleep-candidate | 61 | Valid recording; pure tool/command/static-prompt registration shape. |
| session-lazy-candidate | 4 | Valid recording; registrations plus only session-scoped listeners. |
| resident | 57 | Valid recording, but guard violations or capture shape require boot/runtime residency. |
| native | 70 | Row is bound to a native factory in the scan inventory, so no JavaScript sleep decision applies. |
| awake | 24 | No valid decision recording or key input; conservative fallback is the existing awake path. |

## Per-row decisions

| Row | Plugin | Decision | Reasons/events | Key |
| --- | --- | --- | --- | --- |
| `tool-plugin-manager` | `@deepseek-ai/dsh-plugin-manager/tools` | native |  |  |
| `plugin-manager` | `@deepseek-ai/dsh-plugin-manager` | native |  |  |
| `timer` | `@deepseek-ai/cordis-plugin-timer` | resident | ["ctx.mixin", "ctx.provide"] | `2f224018…` |
| `hmr` | `@deepseek-ai/dsh-hmr` | awake | ["noRecording"] | `5ea0f47e…` |
| `llm` | `@deepseek-ai/dsh-llm` | native |  |  |
| `deepseek-llm-api-extensions` | `@deepseek-ai/dsh-deepseek-llm-api-extensions` | resident | ["ctx.provide"] | `717c7360…` |
| `session` | `@deepseek-ai/dsh-session` | native |  |  |
| `session-log-deepseek` | `@deepseek-ai/dsh-session-log-deepseek` | native |  |  |
| `typert` | `@deepseek-ai/dsh-typert-registry` | resident | ["ctx.provide"] | `52b4dc48…` |
| `typert-loader` | `@deepseek-ai/dsh-typert-loader` | resident | ["ctx.on:internal/plugin"] | `97901218…` |
| `typert-gateway` | `@deepseek-ai/dsh-api-gateway` | native |  |  |
| `remote-access` | `@deepseek-ai/dsh-api-remote-access` | native |  |  |
| `session-title` | `@deepseek-ai/dsh-session-title` | resident | ["ctx.on:llm/stream", "ctx.on:session/disposed", "ctx.on:session/event", "ctx.provide"] | `b105f38e…` |
| `session-title-llm` | `@deepseek-ai/dsh-session-title-first-prompt-llm` | asleep-candidate |  | `98cb74bc…` |
| `user-questions` | `@deepseek-ai/dsh-user-questions` | resident | ["ctx.inject", "ctx.on:agent/inbox/claimed", "ctx.on:agent/inbox/discarded", "ctx.on:session/event", "ctx.provide"] | `aad9cd43…` |
| `agent` | `@deepseek-ai/dsh-agent` | native |  |  |
| `plugin-package-inventory-deepseek` | `@deepseek-ai/dsh-plugin-package-inventory-deepseek` | asleep-candidate |  | `b0cb399f…` |
| `agent-default-model` | `@deepseek-ai/dsh-agent-default-model` | native |  |  |
| `jobs` | `@deepseek-ai/dsh-jobs-local` | native |  |  |
| `llm-retry` | `@deepseek-ai/dsh-llm-retry` | session-lazy-candidate | ["ctx.on:agent/request-error"] | `6bb9aec4…` |
| `config-editor` | `@deepseek-ai/dsh-config-editor` | resident | ["ctx.provide"] | `b60a351f…` |
| `settings` | `@deepseek-ai/dsh-settings` | resident | ["ctx.on:app-boot/config-reload", "ctx.provide"] | `76433693…` |
| `authorization` | `@deepseek-ai/dsh-authorization` | native |  |  |
| `deepseek-account` | `@deepseek-ai/dsh-deepseek-account` | awake | ["unresolvedConfig"] |  |
| `deepseek-auth` | `@deepseek-ai/dsh-deepseek-auth` | native |  |  |
| `credentials` | `@deepseek-ai/dsh-credentials-local` | native |  |  |
| `llm-pi-ai` | `@deepseek-ai/dsh-llm-pi-ai` | native |  |  |
| `session-persistence-jsonl` | `@deepseek-ai/dsh-session-persistence-jsonl` | native |  |  |
| `attachment-local` | `@deepseek-ai/dsh-attachment-local` | resident | ["ctx.provide"] | `83fd7f6f…` |
| `session-query-sqlite` | `@deepseek-ai/dsh-session-query-sqlite` | resident | ["ctx.inject", "ctx.provide"] | `1a64781c…` |
| `working-directory` | `@deepseek-ai/dsh-working-directory` | resident | ["ctx.on:system-prompt/assemble", "ctx.provide"] | `2ac226ac…` |
| `session-projection` | `@deepseek-ai/dsh-session-projection` | native |  |  |
| `storage` | `@deepseek-ai/dsh-storage` | resident | ["ctx.provide"] | `64f28f96…` |
| `storage-json` | `@deepseek-ai/dsh-storage-json` | awake | ["unresolvedConfig"] |  |
| `storage-domain` | `@deepseek-ai/dsh-storage-domain` | resident | ["ctx.inject", "ctx.provide"] | `0761c67b…` |
| `session-projection-cache` | `@deepseek-ai/dsh-session-projection-cache` | resident | ["ctx.on:session/created", "ctx.on:session/disposed", "ctx.on:session/event", "ctx.provide"] | `bb72437a…` |
| `otel` | `@deepseek-ai/dsh-otel` | native |  |  |
| `session-telemetry-otel` | `@deepseek-ai/dsh-session-telemetry-otel` | native |  |  |
| `subprocess` | `@deepseek-ai/dsh-subprocess-local` | native |  |  |
| `cli-account` | `@deepseek-ai/dsh-cli-account` | resident | ["ctx.provide"] | `62d869c7…` |
| `sandbox` | `@deepseek-ai/dsh-sandbox-local` | native |  |  |
| `sandbox-policy` | `@deepseek-ai/dsh-sandbox-policy` | native |  |  |
| `bash-sandbox` | `@deepseek-ai/dsh-bash-sandbox` | native |  |  |
| `pwsh-sandbox` | `@deepseek-ai/dsh-pwsh-sandbox` | native |  |  |
| `approval` | `@deepseek-ai/dsh-user-approval` | native |  |  |
| `permission` | `@deepseek-ai/dsh-permission-presets` | awake | ["noRecording"] | `3b601d6a…` |
| `shell-env` | `@deepseek-ai/dsh-shell-env` | native |  |  |
| `tool-bash` | `@deepseek-ai/dsh-tool-bash` | native |  |  |
| `tool-pwsh` | `@deepseek-ai/dsh-tool-pwsh` | native |  |  |
| `tool-jobs` | `@deepseek-ai/dsh-tool-jobs` | native |  |  |
| `fs-observation-policy` | `@deepseek-ai/dsh-fs-observation-policy` | awake | ["noRecording"] | `654e2852…` |
| `tool-fs` | `@deepseek-ai/dsh-tool-fs` | awake | ["noRecording"] | `591244fd…` |
| `tool-fs-search` | `@deepseek-ai/dsh-tool-fs-search` | awake | ["noRecording"] | `94c82330…` |
| `agent-instructions` | `@deepseek-ai/dsh-agent-instructions` | awake | ["noRecording"] | `64736aa2…` |
| `skill` | `@deepseek-ai/dsh-skill` | resident | ["ctx.provide"] | `84ebd712…` |
| `skill-filesystem` | `@deepseek-ai/dsh-skill-filesystem` | awake | ["noRecording"] | `503aaa71…` |
| `tool-skill` | `@deepseek-ai/dsh-tool-skill` | awake | ["noRecording"] | `5a662a83…` |
| `upstream-skills` | `@deepseek-ai/dsh-upstream-skills` | resident | ["ctx.provide"] | `cb819e72…` |
| `commands` | `@deepseek-ai/dsh-commands` | native |  |  |
| `command-feedback` | `@deepseek-ai/dsh-command-feedback` | resident | ["ctx.plugin", "ctx.provide"] | `eaed7034…` |
| `goal` | `@deepseek-ai/dsh-goal` | native |  |  |
| `goal-round-driver` | `@deepseek-ai/dsh-goal-round-driver` | native |  |  |
| `command-goal` | `@deepseek-ai/dsh-command-goal` | native |  |  |
| `plan-mode` | `@deepseek-ai/dsh-plan-mode` | native |  |  |
| `token-meter` | `@deepseek-ai/dsh-token-meter` | resident | ["ctx.on:session/event", "ctx.provide"] | `a28e63b2…` |
| `compaction-basic` | `@deepseek-ai/dsh-compaction-basic` | native |  |  |
| `command-compact` | `@deepseek-ai/dsh-command-compact` | native |  |  |
| `subagent` | `@deepseek-ai/dsh-subagent` | native |  |  |
| `agent-team` | `@deepseek-ai/dsh-agent-team` | native |  |  |
| `tool-agent-team` | `@deepseek-ai/dsh-tool-agent-team` | native |  |  |
| `subagent-spawn-in-process` | `@deepseek-ai/dsh-subagent-spawn-in-process` | native |  |  |
| `subagent-fork-in-process` | `@deepseek-ai/dsh-subagent-fork-in-process` | native |  |  |
| `tool-subagent-control` | `@deepseek-ai/dsh-tool-subagent-control` | awake | ["noRecording"] | `d39af39a…` |
| `tool-subagent` | `@deepseek-ai/dsh-tool-subagent` | awake | ["noRecording"] | `dea5513e…` |
| `tool-subagent-fork` | `@deepseek-ai/dsh-tool-subagent` | awake | ["noRecording"] | `48a7f569…` |
| `ptc-runtime` | `@deepseek-ai/dsh-ptc-runtime-node` | resident | ["ctx.on:session/event", "ctx.provide"] | `ac89781f…` |
| `workflow-ptc` | `@deepseek-ai/dsh-workflow-ptc` | awake | ["noRecording"] | `b797636e…` |
| `tool-workflow` | `@deepseek-ai/dsh-tool-workflow` | awake | ["noRecording"] | `6d4e2b64…` |
| `timeout-policy` | `@deepseek-ai/dsh-tool-call-timeout-policy` | session-lazy-candidate | ["ctx.on:tools/execute"] | `4b90572c…` |
| `spill-local` | `@deepseek-ai/dsh-spill-local` | native |  |  |
| `spill-policy` | `@deepseek-ai/dsh-spill-policy` | native |  |  |
| `session-checkpoint-policy` | `@deepseek-ai/dsh-session-checkpoint-policy` | native |  |  |
| `tool-result-pruner` | `@deepseek-ai/dsh-compaction-tool-result-pruner` | native |  |  |
| `image-offload` | `@deepseek-ai/dsh-compaction-image-offload` | native |  |  |
| `tool-todo` | `@deepseek-ai/dsh-tool-todo` | native |  |  |
| `tool-goal` | `@deepseek-ai/dsh-tool-goal` | native |  |  |
| `repeat-tool-reminder` | `@deepseek-ai/dsh-repeat-tool-reminder` | session-lazy-candidate | ["ctx.on:agent/pre-step", "ctx.on:tools/post-execute"] | `f9eedaa9…` |
| `web` | `@deepseek-ai/dsh-web` | resident | ["ctx.provide"] | `b96765d6…` |
| `web-search-deepseek` | `@deepseek-ai/dsh-web-search-deepseek` | asleep-candidate |  | `c7eedb8f…` |
| `web-deepseek-api` | `@deepseek-ai/dsh-web-deepseek-api` | asleep-candidate |  | `1a5ecce9…` |
| `web-fetch-http` | `@deepseek-ai/dsh-web-fetch-http` | asleep-candidate |  | `c8bf324b…` |
| `tool-web` | `@deepseek-ai/dsh-tool-web` | awake | ["noRecording"] | `ad23971d…` |
| `mcp-resources` | `@deepseek-ai/dsh-mcp-resources` | resident | ["ctx.inject", "ctx.provide", "systemPrompt.section:mcp-resource-servers:dynamicText"] | `a988f811…` |
| `tools` | `@deepseek-ai/dsh-tools` | native |  |  |
| `tool-executor-native` | `@deepseek-ai/dsh-tool-executor-native` | native |  |  |
| `tool-executor-ptc` | `@deepseek-ai/dsh-tool-executor-ptc` | native |  |  |
| `system-prompt` | `@deepseek-ai/dsh-system-prompt` | native |  |  |
| `agent-loop` | `@deepseek-ai/dsh-agent-loop` | native |  |  |
| `fs-sandbox` | `@deepseek-ai/dsh-fs-sandbox` | resident | ["ctx.provide"] | `fc6a62f3…` |
| `llm-deepseek` | `@deepseek-ai/dsh-llm-deepseek-api-key` | native |  |  |
| `llm-deepseek-account` | `@deepseek-ai/dsh-llm-deepseek-account` | native |  |  |
| `desktop-product-telemetry` | `@deepseek-ai/dsh-host-product-telemetry-otel` | native |  |  |
| `product-analytics` | `@deepseek-ai/dsh-client-product-analytics` | awake | ["unresolvedConfig"] |  |
| `subagent-model-selection-settings` | `@deepseek-ai/dsh-tool-subagent/model-selection-settings` | resident | ["ctx.provide"] | `4a134dd1…` |
| `message-feedback` | `@deepseek-ai/dsh-message-feedback` | resident | ["ctx.provide"] | `163f7a08…` |
| `session-log-download` | `@deepseek-ai/dsh-session-log-export` | resident | ["webServer.register"] | `a8138055…` |
| `open-in-app` | `@deepseek-ai/dsh-host-open-in-app` | resident | ["webServer.register"] | `b914722b…` |
| `ui-file-actions` | `@deepseek-ai/dsh-client-ui-file-actions` | asleep-candidate |  | `d324219f…` |
| `ui-context-menu` | `@deepseek-ai/dsh-client-ui-context-menu` | asleep-candidate |  | `650b125f…` |
| `ui-open-in-app` | `@deepseek-ai/dsh-client-ui-open-in-app` | asleep-candidate |  | `d9c6b03d…` |
| `workspace` | `@deepseek-ai/dsh-workspace` | resident | ["ctx.provide"] | `32783533…` |
| `session-reference` | `@deepseek-ai/dsh-session-reference` | resident | ["ctx.on:agent/pre-step", "ctx.provide"] | `a79f0031…` |
| `file-reference-local` | `@deepseek-ai/dsh-file-reference-local` | resident | ["ctx.on:agent/created", "ctx.on:agent/disposed", "ctx.on:session/event", "ctx.provide"] | `a3b08425…` |
| `session-stats` | `@deepseek-ai/dsh-session-stats` | asleep-candidate |  | `8f94c086…` |
| `session-turn-outline` | `@deepseek-ai/dsh-session-turn-outline` | native |  |  |
| `directory-picker` | `@deepseek-ai/dsh-host-directory-picker-auto` | native |  |  |
| `plugin-inventory` | `@deepseek-ai/dsh-host-plugin-inventory` | resident | ["ctx.provide"] | `1f9ceb54…` |
| `session-controller` | `@deepseek-ai/dsh-api-session-controller` | awake | ["noRecording"] | `b1d2baf1…` |
| `tool-session-control` | `@deepseek-ai/dsh-tool-session-control` | awake | ["noRecording"] | `e17e08d3…` |
| `job-controller` | `@deepseek-ai/dsh-api-job-controller` | resident | ["ctx.provide"] | `227992f6…` |
| `terminal-controller` | `@deepseek-ai/dsh-api-terminal-controller` | resident | ["ctx.provide"] | `0f13e10b…` |
| `workspace-files` | `@deepseek-ai/dsh-api-workspace-files` | resident | ["ctx.inject", "ctx.on:fs/observed", "ctx.provide"] | `0fde158c…` |
| `schedule` | `@deepseek-ai/dsh-schedule` | resident | ["ctx.inject", "ctx.on:workspace/session-activity", "ctx.on:workspace/session-stop", "ctx.provide"] | `57c87f76…` |
| `ui-settings-account` | `@deepseek-ai/dsh-client-ui-settings-account` | resident | ["ctx.inject", "ctx.on:webserver/index-inject"] | `bfc3e7fe…` |
| `ui-account-notifications` | `@deepseek-ai/dsh-client-ui-account-notifications` | asleep-candidate |  | `bf6d8636…` |
| `settings-controller` | `@deepseek-ai/dsh-api-settings-controller` | resident | ["ctx.plugin", "ctx.provide"] | `d88cfbe6…` |
| `mcp-manager` | `@deepseek-ai/dsh-mcp-manager` | resident | ["ctx.provide"] | `282f7bbd…` |
| `mcp-account` | `@deepseek-ai/dsh-mcp-account` | resident | ["ctx.provide"] | `19d4c1d4…` |
| `workspace-controller` | `@deepseek-ai/dsh-api-workspace-controller` | resident | ["ctx.on:domain/changed", "ctx.plugin", "ctx.provide"] | `92a40c29…` |
| `cordis-host-runner` | `@deepseek-ai/dsh-cordis-host-runner` | resident | ["ctx.provide"] | `6366c78a…` |
| `cordis-inspect-providers` | `@deepseek-ai/dsh-tool-cordis/host` | asleep-candidate |  | `4edfd60a…` |
| `web-startup` | `@deepseek-ai/dsh-web-app/startup` | native |  |  |
| `webserver` | `@deepseek-ai/dsh-host-webserver` | native |  |  |
| `web-runtime` | `@deepseek-ai/dsh-web-app` | native |  |  |
| `harness-dev-context` | `@deepseek-ai/dsh-harness-dev-context` | resident | ["systemPrompt.section:app:web-surface:dynamicText", "systemPrompt.section:harness:source:dynamicText"] | `5dbf4132…` |
| `client-hmr` | `@deepseek-ai/dsh-client-hmr` | awake | ["noRecording"] | `1ef34d98…` |
| `modules` | `@deepseek-ai/dsh-client-modules` | native |  |  |
| `connection` | `@deepseek-ai/dsh-client-connection` | native |  |  |
| `authentication-token` | `@deepseek-ai/dsh-host-authentication-token` | native |  |  |
| `file-upload` | `@deepseek-ai/dsh-client-file-upload` | resident | ["ctx.on:session/disposed", "ctx.on:session/event", "ctx.provide", "webServer.register"] | `8c756b24…` |
| `api-remotes` | `@deepseek-ai/dsh-api-remotes` | native |  |  |
| `cordis-client-runner` | `@deepseek-ai/dsh-cordis-client-runner` | asleep-candidate |  | `a53fbe77…` |
| `ui-theme` | `@deepseek-ai/dsh-client-ui-theme` | resident | ["ctx.inject", "ctx.on:webserver/index-inject"] | `50e5c6fc…` |
| `locale` | `@deepseek-ai/dsh-client-locale` | resident | ["ctx.inject"] | `be7a061b…` |
| `shortcuts` | `@deepseek-ai/dsh-client-shortcuts` | asleep-candidate |  | `ce3909f7…` |
| `ui-shortcuts` | `@deepseek-ai/dsh-client-ui-shortcuts` | asleep-candidate |  | `df8dd413…` |
| `ui-layout` | `@deepseek-ai/dsh-client-ui-layout` | asleep-candidate |  | `ad1e966f…` |
| `ui-renderer` | `@deepseek-ai/dsh-client-ui-renderer` | asleep-candidate |  | `b79c42e2…` |
| `ui-session` | `@deepseek-ai/dsh-client-ui-session` | asleep-candidate |  | `2747324f…` |
| `ui-session-status` | `@deepseek-ai/dsh-client-ui-session-status` | resident | ["ctx.on:session/event", "ctx.provide"] | `0f81e22f…` |
| `resources` | `@deepseek-ai/dsh-client-resources` | asleep-candidate |  | `9da026ad…` |
| `ui-sidebar` | `@deepseek-ai/dsh-client-ui-sidebar` | asleep-candidate |  | `ca9eca69…` |
| `ui-sidebar-right` | `@deepseek-ai/dsh-client-ui-sidebar-right` | asleep-candidate |  | `961cfc50…` |
| `office-kit` | `@deepseek-ai/dsh-office-kit` | awake | ["unresolvedConfig"] |  |
| `workspace-dependencies` | `@deepseek-ai/dsh-tool-workspace-dependencies` | awake | ["unresolvedConfig"] |  |
| `skill-office` | `@deepseek-ai/dsh-skill-office` | awake | ["unresolvedConfig"] |  |
| `ui-sidebar-documentpreview` | `@deepseek-ai/dsh-client-ui-sidebar-documentpreview` | asleep-candidate |  | `c8d6adbc…` |
| `ui-sidebar-browser` | `@deepseek-ai/dsh-client-ui-sidebar-browser` | awake | ["noRecording"] | `ef831ccd…` |
| `ui-sidebar-terminal` | `@deepseek-ai/dsh-client-ui-sidebar-terminal` | asleep-candidate |  | `d77e4d6f…` |
| `ui-sidebar-files` | `@deepseek-ai/dsh-client-ui-sidebar-files` | asleep-candidate |  | `75edb03c…` |
| `ui-settings` | `@deepseek-ai/dsh-client-ui-settings` | resident | ["ctx.inject"] | `014e5a99…` |
| `ui-settings-general` | `@deepseek-ai/dsh-client-ui-settings-general` | resident | ["ctx.inject"] | `6265ca5b…` |
| `remote-connection` | `@deepseek-ai/dsh-client-remote-connection` | native |  |  |
| `ui-settings-models` | `@deepseek-ai/dsh-client-ui-settings-models` | asleep-candidate |  | `050f30ba…` |
| `ui-plugin-manager` | `@deepseek-ai/dsh-client-ui-plugin-manager` | resident | ["ctx.provide"] | `45b59b65…` |
| `ui-connector-account` | `@deepseek-ai/dsh-client-ui-connector-account` | resident | ["ctx.provide"] | `2d02f3e3…` |
| `ui-conversation` | `@deepseek-ai/dsh-client-ui-conversation` | resident | ["ctx.inject"] | `1b945481…` |
| `ui-approval` | `@deepseek-ai/dsh-client-ui-approval` | asleep-candidate |  | `f06407bc…` |
| `message-quotes` | `@deepseek-ai/dsh-message-quotes` | asleep-candidate |  | `9a0c2d9e…` |
| `ui-chat` | `@deepseek-ai/dsh-client-ui-chat` | resident | ["ctx.inject"] | `24811d17…` |
| `ui-brand-official` | `@deepseek-ai/dsh-client-ui-brand-official` | asleep-candidate |  | `c950df1b…` |
| `ui-attachment` | `@deepseek-ai/dsh-client-ui-attachment` | asleep-candidate |  | `ced66e87…` |
| `ui-file-drag` | `@deepseek-ai/dsh-client-ui-file-drag` | asleep-candidate |  | `dc4301af…` |
| `ui-tool` | `@deepseek-ai/dsh-client-ui-tool` | asleep-candidate |  | `03c3a846…` |
| `ui-cordis` | `@deepseek-ai/dsh-client-ui-cordis` | asleep-candidate |  | `c2ce3565…` |
| `deliverable-file-references` | `@deepseek-ai/dsh-deliverable-file-references` | asleep-candidate |  | `1c8ad809…` |
| `ui-deliverables` | `@deepseek-ai/dsh-client-ui-deliverables` | resident | ["webServer.register"] | `0e721b18…` |
| `workspace-changes` | `@deepseek-ai/dsh-workspace-changes` | resident | ["ctx.on:agent/turn-stopping", "ctx.on:fs/delete-intent", "ctx.on:fs/edit-intent", "ctx.on:fs/write-intent", "ctx.on:session/disposed", "ctx.on:session/event", "ctx.on:tools/pre-execute", "ctx.provide"] | `b9228419…` |
| `action-cards` | `@deepseek-ai/dsh-action-cards` | resident | ["ctx.on:agent/pre-step", "ctx.on:loader/volatile-update", "ctx.provide"] | `e85d60bc…` |
| `client-ui-action-cards` | `@deepseek-ai/dsh-client-ui-action-cards` | asleep-candidate |  | `52debbf7…` |
| `creation-recommendations` | `@deepseek-ai/dsh-creation-recommendations` | session-lazy-candidate | ["ctx.on:agent/created", "ctx.on:agent/disposed"] | `16998963…` |
| `client-ui-creation-recommendations` | `@deepseek-ai/dsh-client-ui-creation-recommendations` | asleep-candidate |  | `40625cea…` |
| `plugin-recommendations` | `@deepseek-ai/dsh-plugin-recommendations` | resident | ["ctx.plugin", "ctx.provide"] | `f22f03b4…` |
| `client-ui-plugin-recommendations` | `@deepseek-ai/dsh-client-ui-plugin-recommendations` | asleep-candidate |  | `4320cb47…` |
| `ui-workspace` | `@deepseek-ai/dsh-client-ui-workspace` | asleep-candidate |  | `230bfe87…` |
| `ui-workflow-run` | `@deepseek-ai/dsh-client-ui-workflow-run` | asleep-candidate |  | `e0db8c13…` |
| `ui-input-trigger` | `@deepseek-ai/dsh-client-ui-input-trigger` | asleep-candidate |  | `e465ec97…` |
| `ui-commands` | `@deepseek-ai/dsh-client-ui-commands` | asleep-candidate |  | `52594de2…` |
| `ui-skill` | `@deepseek-ai/dsh-client-ui-skill` | asleep-candidate |  | `094ef85a…` |
| `ui-agent-team` | `@deepseek-ai/dsh-client-ui-agent-team` | asleep-candidate |  | `d0678834…` |
| `ui-subagent` | `@deepseek-ai/dsh-client-ui-subagent` | asleep-candidate |  | `957c9f9f…` |
| `ui-reference` | `@deepseek-ai/dsh-client-ui-reference` | asleep-candidate |  | `ea6a7540…` |
| `ui-secret-mask` | `@deepseek-ai/dsh-client-ui-secret-mask` | asleep-candidate |  | `086f09f7…` |
| `ui-jobs` | `@deepseek-ai/dsh-client-ui-jobs` | asleep-candidate |  | `a9c046a0…` |
| `ui-schedule` | `@deepseek-ai/dsh-client-ui-schedule` | asleep-candidate |  | `3807da10…` |
| `ui-session-panel` | `@deepseek-ai/dsh-client-ui-session-panel` | asleep-candidate |  | `65bd9999…` |
| `ui-goal` | `@deepseek-ai/dsh-client-ui-goal` | asleep-candidate |  | `11339530…` |
| `ui-message-feedback` | `@deepseek-ai/dsh-client-ui-message-feedback` | asleep-candidate |  | `694aa7ca…` |
| `ui-model-selection` | `@deepseek-ai/dsh-client-ui-model-selection` | asleep-candidate |  | `7840f391…` |
| `ui-permission` | `@deepseek-ai/dsh-client-ui-permission-presets` | asleep-candidate |  | `15d3602a…` |
| `ui-agent-preset` | `@deepseek-ai/dsh-client-ui-agent-preset` | asleep-candidate |  | `f642c232…` |
| `entry-customization` | `@deepseek-ai/dsh-client-ui-entry-customization` | asleep-candidate |  | `ced4634b…` |
| `ui-settings-session-log` | `@deepseek-ai/dsh-client-ui-settings-session-log` | asleep-candidate |  | `77f76b13…` |
| `ui-settings-shell` | `@deepseek-ai/dsh-client-ui-settings-shell` | asleep-candidate |  | `4a0ec6d3…` |
| `ui-settings-agent-loop` | `@deepseek-ai/dsh-client-ui-settings-agent-loop` | asleep-candidate |  | `b2dc3be2…` |
| `ui-settings-subagent` | `@deepseek-ai/dsh-client-ui-settings-subagent` | asleep-candidate |  | `0001da94…` |
| `ui-settings-web-search` | `@deepseek-ai/dsh-client-ui-settings-web-search` | asleep-candidate |  | `d3c7a2d3…` |
| `ui-plan` | `@deepseek-ai/dsh-client-ui-plan` | asleep-candidate |  | `56012c99…` |
| `ui-user-questions` | `@deepseek-ai/dsh-client-ui-user-questions` | asleep-candidate |  | `5da38906…` |
| `ui-trajectory` | `@deepseek-ai/dsh-client-ui-trajectory` | resident | ["ctx.on:session/disposed", "ctx.on:session/event", "ctx.on:tools/result", "ctx.provide"] | `3ad6bc3a…` |
| `agent-preset-registry` | `@deepseek-ai/dsh-agent-preset-registry` | native |  |  |
| `preset-standard` | `@deepseek-ai/dsh-agent-preset` | native |  |  |
| `preset-ptc` | `@deepseek-ai/dsh-agent-preset` | native |  |  |
| `preset-minimal` | `@deepseek-ai/dsh-agent-preset` | native |  |  |
| `preset-cordis` | `@deepseek-ai/dsh-agent-preset` | native |  |  |
| `dsh-tool-parity-probe` | `dsh-tool-parity-probe` | asleep-candidate |  | `c19946e7…` |

## Current limits

- This is decision data only. No composition row was mounted asleep in the proof, and compatibility mode preserved the existing activation behavior.
- Scoped preset child activations are recorded, but the boot scan covers composed rows, not rows nested inside declarative preset documents. Routing-scope reuse for those child rows remains part of the later wake-path integration. The routing key is process-assigned, so cross-boot reuse of scoped rows is not proven by this evidence.
- Rows with unevaluated `!!js` config conservatively stay awake because the approved key input is the resolved config hash. The scan does not evaluate plugin config expressions.
- `registrationOrder` is complete for capture kinds carrying callback identifiers. Configurable-provider directories and agent-preset captures are serialized in `captures` but do not yet carry order entries because the worker capture schema has no callback identifier for them.
- The scan reads package contents synchronously. The measured cold cost above must be solved or budgeted before asleep mounting can claim constant startup.
