# L10n coverage diff summary

## Generated table drift (verified: common/sidebar/conversation)

| namespace | lang | ts keys | rust keys | missing in rust | extra in rust | value mismatches |
|---|---|---|---|---|---|---|
| common | en | 41 | 41 | 0 | 0 | 0 |
| common | zh | 41 | 41 | 0 | 0 | 0 |
| common | ja | 41 | 41 | 0 | 0 | 0 |
| common | es | 41 | 41 | 0 | 0 | 0 |
| common | fr | 41 | 41 | 0 | 0 | 0 |
| common | de | 41 | 41 | 0 | 0 | 0 |
| common | ru | 41 | 41 | 0 | 0 | 0 |
| common | pt | 41 | 41 | 0 | 0 | 0 |
| sidebar | en | 10 | 10 | 0 | 0 | 0 |
| sidebar | zh | 10 | 10 | 0 | 0 | 0 |
| sidebar | ja | 10 | 10 | 0 | 0 | 0 |
| sidebar | es | 10 | 10 | 0 | 0 | 0 |
| sidebar | fr | 10 | 10 | 0 | 0 | 0 |
| sidebar | de | 10 | 10 | 0 | 0 | 0 |
| sidebar | ru | 10 | 10 | 0 | 0 | 0 |
| sidebar | pt | 10 | 10 | 0 | 0 | 0 |
| conversation | en | 400 | 398 | 2 | 0 | 0 |
| conversation | zh | 400 | 398 | 2 | 0 | 0 |
| conversation | ja | 400 | 400 | 0 | 0 | 0 |
| conversation | es | 400 | 398 | 2 | 0 | 0 |
| conversation | fr | 400 | 398 | 2 | 0 | 0 |
| conversation | de | 400 | 398 | 2 | 0 | 0 |
| conversation | ru | 400 | 398 | 2 | 0 | 0 |
| conversation | pt | 400 | 398 | 2 | 0 | 0 |

- **conversation**: 2 zh source-of-truth keys absent from the Rust zh table

## TS oracle internal completeness
- files with language gaps vs zh/en base: 3 of 78

## Namespace coverage
- resolved TS namespaces: 63; register sites: 66; unresolved sites: 1
- rust generated-table namespaces: ['common', 'conversation', 'sidebar']

| namespace | packages | approx keys | in rust generated table |
|---|---|---|---|
| account.notifications | ui-account-notifications | 1 | no |
| actionCards | ui-action-cards | 11 | no |
| agent-team | ui-agent-team | 34 | no |
| approval | ui-approval | 7 | no |
| chat | ui-chat | 0 | no |
| command | ui-commands | 28 | no |
| common | locale | 42 | yes |
| connectorAccount | ui-connector-account | 5 | no |
| contextMenu | ui-context-menu | 0 | no |
| conversation | ui-conversation | 400 | yes |
| creationRecommendations | ui-creation-recommendations | 52 | no |
| deliverables | ui-deliverables | 57 | no |
| directory-browser | ui-directory-picker-browse | 0 | no |
| documentHtml | ui-sidebar-documentpreview | 64 | no |
| documentMarkdown | ui-sidebar-documentpreview | 64 | no |
| entryCustomization | ui-entry-customization | 7 | no |
| feedback | ui-message-feedback | 20 | no |
| fileActions | ui-file-actions | 12 | no |
| fileDrag | ui-file-drag | 1 | no |
| goal | ui-goal | 12 | no |
| job | ui-jobs | 40 | no |
| model | ui-model-selection | 23 | no |
| open-in-app | ui-open-in-app | 29 | no |
| permission.access | ui-permission-presets | 21 | no |
| plan | ui-plan | 16 | no |
| pluginManager | ui-plugin-manager | 297 | no |
| pluginMarket | ui-plugin-market | 95 | no |
| pluginRecommendations | ui-plugin-recommendations | 24 | no |
| question | ui-user-questions | 31 | no |
| reference | ui-reference | 17 | no |
| remoteConnection | remote-connection | 45 | no |
| schedule.manager | ui-schedule | 257 | no |
| secretMask | ui-secret-mask | 2 | no |
| sessionPanel | ui-session-panel | 7 | no |
| settings | ui-settings-general | 65 | no |
| settings.account | ui-settings-account | 93 | no |
| settings.agentLoop | ui-settings-agent-loop | 12 | no |
| settings.agentPreset | ui-agent-preset | 47 | no |
| settings.locale | locale | 42 | no |
| settings.models | ui-settings-models | 173 | no |
| settings.permission | ui-permission-presets | 21 | no |
| settings.shell | ui-settings-shell | 14 | no |
| settings.subagent | ui-settings-subagent | 35 | no |
| settings.theme | ui-theme | 25 | no |
| settings.webSearch | ui-settings-web-search | 44 | no |
| shortcuts | ui-shortcuts | 56 | no |
| shortcuts.layout | ui-layout | 1 | no |
| sidebar | ui-sidebar | 10 | yes |
| sidebarBrowser | ui-sidebar-browser | 26 | no |
| sidebarCodePreview | ui-sidebar-documentpreview | 64 | no |
| sidebarExcel | ui-sidebar-documentpreview | 64 | no |
| sidebarFiles | ui-sidebar-files | 53 | no |
| sidebarImage | ui-sidebar-documentpreview | 64 | no |
| sidebarOffice | ui-sidebar-documentpreview | 64 | no |
| sidebarPdf | ui-sidebar-documentpreview | 64 | no |
| sidebarRight | ui-sidebar-right | 38 | no |
| sidebarTerminal | ui-sidebar-terminal | 33 | no |
| skill | ui-skill | 8 | no |
| slash.menu | ui-input-trigger | 9 | no |
| subagent | ui-subagent | 46 | no |
| trajectory | ui-trajectory | 199 | no |
| workflowRun | ui-workflow-run | 18 | no |
| workspace | ui-workspace | 130 | no |

## Per-unit comparisons (inference: package-level key attribution)

| rust table file | ts package | ts keys | rust keys | missing in rust | extra in rust |
|---|---|---|---|---|---|
| crates/client/ui-agent-preset/src/units/u154a/locales_data.rs :: MESSAGES | ui-agent-preset | 47 | 47 | 0 | 0 |
| crates/client/ui-agent-preset/src/units/u154b/locales_data.rs :: KEYS | ui-agent-preset | 47 | 47 | 0 | 0 |
| crates/client/ui-agent-preset/src/units/u154b/locales_data.rs :: GUIDE_KEYS | ui-agent-preset | 47 | 19 | 28 | 0 |
| crates/client/ui-plugin-manager/src/units/u153c/locales.rs :: ZH | ui-plugin-manager | 297 | 68 | 229 | 0 |
| crates/client/ui-plugin-manager/src/units/u153c/locales.rs :: EN | ui-plugin-manager | 297 | 68 | 229 | 0 |
| crates/client/ui-plugin-manager/src/units/u153c/locales.rs :: JA | ui-plugin-manager | 297 | 68 | 229 | 0 |
| crates/client/ui-plugin-manager/src/units/u153c/locales.rs :: ES | ui-plugin-manager | 297 | 68 | 229 | 0 |
| crates/client/ui-plugin-manager/src/units/u153c/locales.rs :: FR | ui-plugin-manager | 297 | 68 | 229 | 0 |
| crates/client/ui-plugin-manager/src/units/u153c/locales.rs :: DE | ui-plugin-manager | 297 | 68 | 229 | 0 |
| crates/client/ui-plugin-manager/src/units/u153c/locales.rs :: RU | ui-plugin-manager | 297 | 68 | 229 | 0 |
| crates/client/ui-plugin-manager/src/units/u153c/locales.rs :: PT | ui-plugin-manager | 297 | 68 | 229 | 0 |
| crates/client/ui-plugin-manager/src/units/u159a/keys.rs :: enum_keys | ui-plugin-manager | 297 | 297 | 0 | 0 |
| crates/client/ui-plugin-recommendations/src/units/u153c/locales.rs :: ZH | ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| crates/client/ui-plugin-recommendations/src/units/u153c/locales.rs :: EN | ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| crates/client/ui-plugin-recommendations/src/units/u153c/locales.rs :: JA | ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| crates/client/ui-plugin-recommendations/src/units/u153c/locales.rs :: ES | ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| crates/client/ui-plugin-recommendations/src/units/u153c/locales.rs :: FR | ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| crates/client/ui-plugin-recommendations/src/units/u153c/locales.rs :: DE | ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| crates/client/ui-plugin-recommendations/src/units/u153c/locales.rs :: RU | ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| crates/client/ui-plugin-recommendations/src/units/u153c/locales.rs :: PT | ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| crates/client/ui-settings-account/src/units/u152c/locales.rs :: EN | ui-settings-account | 93 | 93 | 0 | 0 |
| crates/client/ui-settings-account/src/units/u152c/locales.rs :: ZH | ui-settings-account | 93 | 93 | 0 | 0 |
| crates/client/ui-settings-account/src/units/u152c/locales.rs :: JA | ui-settings-account | 93 | 93 | 0 | 0 |
| crates/client/ui-settings-account/src/units/u152c/locales.rs :: ES | ui-settings-account | 93 | 93 | 0 | 0 |
| crates/client/ui-settings-account/src/units/u152c/locales.rs :: FR | ui-settings-account | 93 | 93 | 0 | 0 |
| crates/client/ui-settings-account/src/units/u152c/locales.rs :: DE | ui-settings-account | 93 | 93 | 0 | 0 |
| crates/client/ui-settings-account/src/units/u152c/locales.rs :: RU | ui-settings-account | 93 | 93 | 0 | 0 |
| crates/client/ui-settings-account/src/units/u152c/locales.rs :: PT | ui-settings-account | 93 | 93 | 0 | 0 |
| crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs :: EN | ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs :: ZH | ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs :: JA | ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs :: ES | ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs :: FR | ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs :: DE | ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs :: RU | ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs :: PT | ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| crates/client/ui-settings-models/src/units/u155c/copy.rs :: EN | ui-settings-models | 173 | 173 | 0 | 0 |
| crates/client/ui-settings-models/src/units/u155c/copy.rs :: ZH | ui-settings-models | 173 | 173 | 0 | 0 |
| crates/client/ui-settings-models/src/units/u155c/copy.rs :: JA | ui-settings-models | 173 | 173 | 0 | 0 |
| crates/client/ui-settings-models/src/units/u155c/copy.rs :: ES | ui-settings-models | 173 | 173 | 0 | 0 |
| crates/client/ui-settings-models/src/units/u155c/copy.rs :: FR | ui-settings-models | 173 | 173 | 0 | 0 |
| crates/client/ui-settings-models/src/units/u155c/copy.rs :: DE | ui-settings-models | 173 | 173 | 0 | 0 |
| crates/client/ui-settings-models/src/units/u155c/copy.rs :: RU | ui-settings-models | 173 | 173 | 0 | 0 |
| crates/client/ui-settings-models/src/units/u155c/copy.rs :: PT | ui-settings-models | 173 | 173 | 0 | 0 |
| crates/client/ui-settings-session-log/src/units/u152c/locales.rs :: EN | ui-settings-session-log | 4 | 4 | 0 | 0 |
| crates/client/ui-settings-session-log/src/units/u152c/locales.rs :: ZH | ui-settings-session-log | 4 | 4 | 0 | 0 |
| crates/client/ui-settings-session-log/src/units/u152c/locales.rs :: JA | ui-settings-session-log | 4 | 4 | 0 | 0 |
| crates/client/ui-settings-session-log/src/units/u152c/locales.rs :: ES | ui-settings-session-log | 4 | 4 | 0 | 0 |
| crates/client/ui-settings-session-log/src/units/u152c/locales.rs :: FR | ui-settings-session-log | 4 | 4 | 0 | 0 |
| crates/client/ui-settings-session-log/src/units/u152c/locales.rs :: DE | ui-settings-session-log | 4 | 4 | 0 | 0 |
| crates/client/ui-settings-session-log/src/units/u152c/locales.rs :: RU | ui-settings-session-log | 4 | 4 | 0 | 0 |
| crates/client/ui-settings-session-log/src/units/u152c/locales.rs :: PT | ui-settings-session-log | 4 | 4 | 0 | 0 |
| crates/client/ui-skill/src/units/u154c/locales.rs :: KEYS | ui-skill | 8 | 8 | 0 | 0 |

## Aggregated per-package rollup (inference: crate package == TS package)

| package | ts keys | rust keys (union) | missing in rust | extra in rust |
|---|---|---|---|---|
| ui-agent-preset | 47 | 47 | 0 | 0 |
| ui-plugin-manager | 297 | 297 | 0 | 0 |
| ui-plugin-recommendations | 24 | 24 | 0 | 0 |
| ui-settings-account | 93 | 93 | 0 | 0 |
| ui-settings-agent-loop | 12 | 12 | 0 | 0 |
| ui-settings-models | 173 | 173 | 0 | 0 |
| ui-settings-session-log | 4 | 4 | 0 | 0 |
| ui-skill | 8 | 8 | 0 | 0 |
