# Remediation assignments — integrated audit `fe4a6a311b`

Machine-readable source: `assignments.json`. Execution scopes only; no production files were edited.

## Counts

- Source defects: 95
- Active original defects covered: 93
- Additional newly identified gap: `GAP-COMPOSER-001` (production composer/agent-loop execution composition)
- Stale/externally owned: `WEB-UI-001` fixed after audit by `b9d3c7dc24`; `WEB-UI-002` owned by `devin/web-backend-composition`
- Assignment lanes: 54
- Fleet split: vm4 24, vm5 30

## Lane order

| Lane | Phase | Fleet | Size | Defect references | Dependencies |
|---|---:|---|---|---|---|
| `F00-stopship-shell-correctness` | 0 | vm5 | small | `WTB-002`, `SMP-001` | — |
| `F01-canonical-tool-wire-contracts` | 1 | vm4 | large | `PS-002` | — |
| `F02-core-tool-registration-adapter` | 2 | vm4 | large | `PS-003` | `F01-canonical-tool-wire-contracts` |
| `F03-session-surface-contract-unification` | 1 | vm4 | large | `TS2RUST-FE4A6A311B-002`, `TS2RUST-FE4A6A311B-003`, `TS2RUST-FE4A6A311B-005` | — |
| `F04-session-persistence-composition-core` | 1 | vm4 | large | `WTB-010` | `F03-session-surface-contract-unification` |
| `F05-jsonl-generation-migration-catalog` | 2 | vm4 | large | `WTB-011`, `WTB-012` | `F04-session-persistence-composition-core` |
| `F06-session-projection-registry-publication` | 1 | vm4 | large | `PS-004`, `SP-003`, `SP-009` | `F03-session-surface-contract-unification`, `F04-session-persistence-composition-core` |
| `F07-token-meter-projection-semantics` | 2 | vm4 | large | `SP-004`, `SP-008` | `F06-session-projection-registry-publication` |
| `F08-settingsforms-service-boundary` | 1 | vm4 | large | `TS2RUST-FE4A6A311B-001` | — |
| `F09-workspace-service-composition` | 1 | vm4 | medium | `TS2RUST-FE4A6A311B-009` | — |
| `F10-llm-runtime-plane-unification` | 1 | vm4 | large | `PPM-001` | — |
| `F11-deepseek-provider-lifecycle` | 2 | vm4 | large | `PPM-003`, `TS2RUST-FE4A6A311B-004` | `F10-llm-runtime-plane-unification` |
| `F12-pi-ai-provider-adapter-auth` | 2 | vm4 | large | `PPM-002` | `F10-llm-runtime-plane-unification` |
| `F13-pi-ai-catalog-metadata-completion` | 3 | vm4 | large | `PPM-007` | `F12-pi-ai-provider-adapter-auth` |
| `F14-native-composition-inventory-factory-interface` | 1 | vm4 | medium | `PS-001`, `PPM-008` | — |
| `F15-native-core-plugin-factories` | 2 | vm4 | large | `PS-001`, `PPM-008` | `F14-native-composition-inventory-factory-interface`, `F01-canonical-tool-wire-contracts`, `F03-session-surface-contract-unification`, `F04-session-persistence-composition-core`, `F06-session-projection-registry-publication`, `F10-llm-runtime-plane-unification` |
| `F16-native-product-plugin-factories` | 2 | vm4 | large | `PS-001`, `PPM-008` | `F15-native-core-plugin-factories` |
| `F17-system-prompt-persona-registration` | 2 | vm4 | medium | `PS-005`, `PPM-006` | `F15-native-core-plugin-factories` |
| `F18-session-checkpoint-waterfall` | 2 | vm4 | medium | `PS-006` | `F04-session-persistence-composition-core`, `F06-session-projection-registry-publication` |
| `F19-plugin-lifecycle-backend-service` | 2 | vm4 | large | `PPM-011` | `F16-native-product-plugin-factories` |
| `F20-win32-process-contract-parity` | 3 | vm4 | large | `TS2RUST-FE4A6A311B-008` | — |
| `F21-agent-preset-runtime-composition` | 2 | vm4 | large | `PPM-004`, `PPM-005` | `F16-native-product-plugin-factories`, `F17-system-prompt-persona-registration` |
| `F22-composer-turn-execution-composition` | 3 | vm4 | large | `GAP-COMPOSER-001` | `F01-canonical-tool-wire-contracts`, `F02-core-tool-registration-adapter`, `F03-session-surface-contract-unification`, `F04-session-persistence-composition-core`, `F06-session-projection-registry-publication`, `F10-llm-runtime-plane-unification`, `F11-deepseek-provider-lifecycle`, `F15-native-core-plugin-factories`, `F17-system-prompt-persona-registration` |
| `D01-settings-shell-infrastructure` | 4 | vm5 | large | `SMP-004`, `SMP-016`, `SMP-017`, `SMP-018`, `SMP-019` | `F08-settingsforms-service-boundary` |
| `D02-general-settings-core-controls` | 4 | vm5 | large | `SMP-008`, `SMP-009`, `SMP-011`, `SMP-012`, `SMP-013` | `D01-settings-shell-infrastructure` |
| `D03-settings-shortcuts-editor` | 4 | vm5 | large | `SMP-010` | `D02-general-settings-core-controls` |
| `D04-settings-updates-remote-polish` | 4 | vm5 | medium | `SMP-014`, `SMP-007`, `SMP-015`, `SMP-021`, `SMP-022` | `D01-settings-shell-infrastructure` |
| `D05-models-settings-mount-and-catalog` | 4 | vm5 | large | `SMP-005`, `PPM-009` | `D01-settings-shell-infrastructure`, `F11-deepseek-provider-lifecycle`, `F13-pi-ai-catalog-metadata-completion` |
| `D06-models-settings-mutation-editors` | 4 | vm5 | large | `SMP-005` | `D05-models-settings-mount-and-catalog` |
| `D07-presets-plugins-settings-integration` | 4 | vm5 | large | `SMP-006`, `PPM-010`, `PPM-012` | `D01-settings-shell-infrastructure`, `F19-plugin-lifecycle-backend-service`, `F21-agent-preset-runtime-composition` |
| `D08-account-more-launcher-shell` | 4 | vm5 | large | `SMP-002`, `SMP-020` | `D01-settings-shell-infrastructure` |
| `D09-account-auth-settings-flows` | 4 | vm5 | large | `SMP-002` | `D08-account-more-launcher-shell`, `F11-deepseek-provider-lifecycle` |
| `D10-settings-onboarding-flow` | 4 | vm5 | large | `SMP-003` | `D05-models-settings-mount-and-catalog`, `D07-presets-plugins-settings-integration`, `D09-account-auth-settings-flows` |
| `D11-workspace-browser-controller-integration` | 4 | vm5 | large | `WTB-003`, `WTB-004`, `WTB-005` | `F09-workspace-service-composition`, `F04-session-persistence-composition-core` |
| `D12-workspace-ownership-file-context` | 4 | vm5 | large | `WTB-003`, `WTB-006` | `D11-workspace-browser-controller-integration` |
| `D13-session-branching-ui` | 4 | vm5 | large | `WTB-001` | `F03-session-surface-contract-unification`, `F04-session-persistence-composition-core` |
| `D14-terminal-controller-integration` | 4 | vm5 | large | `WTB-007`, `WTB-008` | — |
| `D15-terminal-rendering-scrollback` | 4 | vm5 | large | `WTB-007`, `WTB-009` | `D14-terminal-controller-integration` |
| `D16-statspills-contextmeter-composer` | 4 | vm5 | large | `SP-001`, `SP-002`, `TS2RUST-FE4A6A311B-006` | `F06-session-projection-registry-publication`, `F07-token-meter-projection-semantics` |
| `D17-turn-tail-accounting-integration` | 4 | vm5 | large | `SP-005`, `SP-007` | `F07-token-meter-projection-semantics`, `D13-session-branching-ui` |
| `D18-conversation-fidelity-cleanup` | 4 | vm5 | large | `SP-006`, `TS2RUST-FE4A6A311B-007`, `TS2RUST-FE4A6A311B-010` | `D17-turn-tail-accounting-integration` |
| `D19-shared-ui-asset-and-store-dedupe` | 4 | vm5 | medium | `PS-011`, `PS-012`, `PS-013`, `PS-014` | — |
| `D20-stats-table-experimental-ui` | 4 | vm5 | large | `PS-008` | `F06-session-projection-registry-publication` |
| `D21-voice-input-capture-state` | 4 | vm5 | large | `PS-009` | — |
| `D22-voice-input-transcription-ui` | 4 | vm5 | large | `PS-009` | `D21-voice-input-capture-state` |
| `W01-web-transport-route-completion` | 5 | vm4 | large | `WEB-UI-004`, `WEB-UI-005`, `WEB-UI-006`, `WEB-UI-007` | `F22-composer-turn-execution-composition`, `F04-session-persistence-composition-core`, `F09-workspace-service-composition` |
| `W02-web-boot-routing-assets` | 5 | vm5 | medium | `WEB-UI-003` | `W01-web-transport-route-completion` |
| `W03-web-composition-architecture-foundation` | 5 | vm5 | large | `WEB-UI-009` | `W01-web-transport-route-completion` |
| `W04-web-conversation-navigation-parity` | 5 | vm5 | large | `WEB-UI-008`, `WEB-UI-010`, `WEB-UI-009` | `W03-web-composition-architecture-foundation`, `F06-session-projection-registry-publication`, `F07-token-meter-projection-semantics` |
| `W05-web-interactions-feedback-queue` | 5 | vm5 | large | `WEB-UI-013`, `WEB-UI-009` | `W04-web-conversation-navigation-parity` |
| `W06-web-settings-account-models-presets` | 5 | vm5 | large | `WEB-UI-011`, `WEB-UI-009` | `W03-web-composition-architecture-foundation`, `D05-models-settings-mount-and-catalog`, `D07-presets-plugins-settings-integration`, `D09-account-auth-settings-flows` |
| `W07-web-files-terminal-openinapp` | 5 | vm5 | large | `WEB-UI-012`, `WEB-UI-009` | `W03-web-composition-architecture-foundation`, `D12-workspace-ownership-file-context`, `D14-terminal-controller-integration` |
| `W08-web-deployment-security-host` | 5 | vm4 | large | `WEB-UI-014`, `PS-007`, `PS-010` | `W01-web-transport-route-completion` |
| `W09-web-localization-accessibility-styling` | 5 | vm5 | medium | `WEB-UI-015`, `WEB-UI-016` | `W03-web-composition-architecture-foundation` |

When one defect appears in multiple lanes, each lane covers only the portion named by its objective; `coverage` is explicit in `assignments.json`. Composer execution gap details are in `composer-execution-addendum.json`.
