# V10 plugin settings cards parity evidence

Base: `79f9f666bd07bdb561e93df4d15481bf9028ec9e` (tree identical to original base `32d8902bcc`).

## Oracle sources

- `packages/client/ui-settings/src/client/config-form.ts`: complete `settings/describe` replacement owns `whileServed`; accepted namespaces carry root `writable`, namespace `value/base/user/revision`; mutation responses update accepted state without treating value equality as override state.
- `packages/client/ui-primitives/src/settings-form/form-model.ts`: staged drafts, invalid numeric copy, atomic per-form mutation op arrays, revision fencing, unset-on-empty/unset-on-base-value, preserved drafts and recovery `settings/describe` after refusal.
- `packages/client/ui-settings-agent-loop/src/client/AgentLoopCard.tsx`: one numeric `maxParallelToolCalls` field in shared form chrome.
- `packages/client/ui-settings-shell/src/client/ShellCard.tsx`: numeric `timeoutMs` and `maxOutputBytes` fields in shared form chrome.
- `packages/client/ui-settings-subagent/src/client/SubagentCard.tsx` and controllers: one shared footer coordinating limits and model-selection forms; enabled toggle, catalog states/retry/partial/conflict, authorization choices, one mutation containing `enabled` and `allowedModels`.
- `packages/client/ui-settings-web-search/src/client/WebSearchCard.tsx` and controller: provider choices/panels, billing choices and advanced override lock, API count, legacy endpoint/maxUses/key-reference secret, catalog retry/failure, API/legacy saves before provider selection, credential write/readback.

## Root cause fixed

The native GPUI shell already had plugin inventory loading and the `ui-plugin-manager` page already consumed `SlotContent` (`item_summaries`, `item_pages`, row/detail slot maps), but `rust/apps/dsh-gpui/src/plugin_manager.rs` always passed `SlotContent::default()`. Settings data also stayed in the main settings feature and was never folded into the four settings-card controllers. Consequently even correct controllers/renderers in `ui-settings-*` were unreachable.

## Implemented native reachability/composition

- `rust/apps/dsh-gpui/src/main.rs` forwards complete `settings/describe` directories, later namespace responses, and relevant host invalidations into `PluginManagerSurface` (`apply_settings_directory`, `accept_settings_namespace`, `web_providers_changed`, `web_credential_changed`, `subagent_catalog_changed`).
- `rust/apps/dsh-gpui/src/plugin_manager.rs` mirrors the oracle's served-settings lifecycle into native controllers, including removal when a namespace leaves a complete describe result, user-layer-presence override booleans, revisions, and read-only state.
- The same file constructs served official `plugins.item` ledger entries and now passes non-empty `SlotContent` to the real `render_plugin_manager_page` pipeline instead of `SlotContent::default()`.
- Native `ComposerInput` entities back editable card-local fields through the four card `Input` traits. Read-only/unavailable rendering uses bounded ellipsized text rather than editable composer state.
- Remote reads are bounded before parsing: provider entries <=128/capability, catalog groups <=64, models <=256/group, and bounded string lengths. Mutation responses are forwarded as host events; failures trigger a recovery `settings/describe` before clearing pending state.
- `web/listProviders`, `credentials/describe`, `credentials/set`, `session/modelCatalog`, `web/providers-changed`, `credentials/reference-updated`, `llm/adapters-updated`, and `settings/document-updated` are wired into the GPUI shell adapter.

## Oracle behavior matrix

| Oracle card/control/state | Status | Native evidence |
|---|---:|---|
| Agent Loop card appears only while `agent-loop` settings are served | implemented | served set replacement plus `rebuild_official_items`; removal withdraws item |
| Agent Loop title/summary/form shell, unavailable/read-only/save/saving/save-failed copy | implemented | existing `ui-settings-agent-loop` renderer plus mounted page slot |
| `maxParallelToolCalls` numeric staging, reset-to-default, overridden tag, invalid draft, empty clears user layer | implemented | existing controller tests and `publish_settings_namespace` user-layer derivation |
| Agent Loop revision-fenced set/unset mutation and preserved draft on refusal | implemented | `save_agent_loop` sends `settings/mutate` with captured revision; recovery describe on failure |
| Shell card platform namespace choice (`pwsh-sandbox` preferred over `bash-sandbox`) | implemented | existing controller behavior plus adapter active-namespace selection |
| Shell `timeoutMs`/`maxOutputBytes` staging/reset/overridden/invalid/empty-clear | implemented | existing shell controller and adapter field snapshots |
| Shell atomic two-op revision-fenced save/refusal recovery | implemented | `save_shell` groups both edits in one mutation |
| Subagent card appears when either subagent namespace is served | implemented | served-set condition in `rebuild_official_items` |
| Subagent limits fields, help copy, minima, reset/overridden/invalid states | implemented | existing `ui-settings-subagent` controller/renderer, mounted input |
| Subagent model enable toggle and bounded catalog groups/models | implemented | controller adapter parses bounded `session/modelCatalog` |
| Catalog loading/failure/retry/partial/unavailable saved choices/conflict state | implemented | existing controller states plus remote read/invalidation wiring |
| Subagent shared footer invokes model save then limits save, discard blocked while saving | implemented | `save_subagent` mechanically follows oracle order |
| Subagent model save sets `enabled` and `allowedModels` in one revision-fenced mutation | implemented | `save_subagent_models` emits exactly one two-op mutation |
| Web Search card appears while `web` is served | implemented | served-set condition in `rebuild_official_items` |
| Provider list remote load/failure/retry and missing retained selection | implemented | bounded `web/listProviders` adapter plus existing controller |
| Provider selection across search/fetch, auto behavior, official providers first | implemented behaviorally | existing controller and renderer; native control is pill-button group rather than oracle dropdown menu |
| DeepSeek panels, count field, advanced endpoint/key override tags/locking | implemented behaviorally | existing renderer/controller plus snapshots; native field geometry is a themed input seat, not pixel-identical DOM input |
| Billing auto/account/api-key states and advanced override lock | implemented behaviorally | existing controller/renderer; native control is segmented/pill buttons rather than oracle dropdown menu |
| Legacy endpoint/maxUses/key-ref fields and reset/overridden state | implemented | existing controller/renderer plus adapter snapshots |
| Credential configured/write/readback behavior | implemented behaviorally | `credentials/describe` and `credentials/set` wiring; configured state re-read after write |
| Web save ordering: API/legacy form mutations before selection/provider and credential write | implemented | `save_web_search` groups namespace op arrays and executes API, legacy, provider, then credential |
| Revision conflict/refusal preserves drafts and recovery read | implemented | shared mutation settlement recovery plus controllers' `finish_save(false)` behavior |
| Search guide external link | partial | existing native copy/panels are mounted, but no browser-open action was added in this lane |
| Exact dropdown menus and exact DOM geometry/copy spacing | partial | behavior and structure are mounted through native GPUI elements; provider/billing controls remain native pill/segmented controls and no screenshot/pixel pass was performed |
| Secret masking parity | partial | secret draft is stored/written and `secret` metadata exists, but GPUI `ComposerInput` has no password masking mode; the input displays typed text |
| Schema-validation-driven availability nuance | partial | adapter requires object-shaped namespace values; it does not evaluate full plugin schemas |
| Locale-specific provider description object resolution | partial | bounded parser accepts plain strings and `en`/`english` object fields, not the oracle's full locale fallback chain |
| Dynamic third-party `plugins.row.config`/`plugins.bundle.config` forms | missing | this lane mounted the four official `plugins.item` cards through the real page slot pipeline; no generic native Cordis slot registry or arbitrary bundle/row form renderer exists in GPUI |

## Validation

All commands used `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target` and `CARGO_BUILD_JOBS=2` where cargo compilation was involved; no cargo clean/private target was used.

- `cargo fmt --all --check` — PASS.
- `cargo test -p dsh-client-ui-settings-agent-loop -p dsh-client-ui-settings-shell -p dsh-client-ui-settings-subagent -p dsh-client-ui-settings-web-search -p dsh-client-ui-plugin-manager --lib` — PASS: plugin manager 55/55, agent-loop 2/2, shell 3/3, subagent 3/3, web-search 3/3.
- `cargo check -p dsh-client-ui-settings-agent-loop -p dsh-client-ui-settings-shell -p dsh-client-ui-settings-subagent -p dsh-client-ui-settings-web-search -p dsh-client-ui-plugin-manager` — PASS.
- `cargo check -p dsh-gpui` — PASS.

No interactive screenshot evidence was produced: validation was compile/unit focused and the lane prioritized reachable behavior over static screenshots, as requested.
