# Conversion quality notes — Settings/More/General integrated refresh

Baseline: integrated head `57a22bc1c9747bb065bf72aa8a7435697f503641`. Oracle: `/Users/devin/repos/deepseek-harness`. This is a static source inventory: no compilation, no test execution and no git mutation.

## Headline conversion assessment

1. **The decisive product gap is composition, not merely translation quality.** `rust/apps/dsh-gpui/Cargo.toml:12-16` links only `dsh-ui-prelude`, `gpui`, `dsh-host` and `tokio`; `rust/apps/dsh-gpui/src/main.rs:23-33` registers only shell/conversation actions. None of the settings, account, models, preset, plugin-manager, remote-connection, sidebar-panel or entry-customization crates is reachable as a production surface.
2. Several migration units are substantial integrated-head evidence (`u155c` Models, `u154a/u154b` Agent presets, `u153a/u153b/u153c/u159a` Plugins, `u152b/u152c` Account, `u168a` Sidebar). They must not be confused with pre-integration facades/placeholders such as `u150a/u151a/u158b/u158c`; however, even substantial units remain library evidence until composed.
3. `u158a` Settings/General conversion contains concrete runtime-copy defects: four nonexistent keys (`developerTools.label`, `desktopChannel.*`, `version.label`, `hostRelease.body`) pass through an `expect("owned settings shell copy")`, so the rows would panic if mounted. It also hardcodes rows the oracle deliberately leaves to `settings.general.item` contributions.
4. Remote connection remains explicitly unimplemented at the integrated head: `u134c/mod.rs` is a three-line placeholder and `u134b` is also placeholder.
5. Plugin-manager conversion is broad but incomplete: its own unit READMEs say Host/transport adaptation, generated registration, assembled page rendering, fuzzy filtering, scroll/highlight, artwork/previews, focus/IME/Escape and pixel/keyboard comparison remain external or absent.

## Counts

- Matrix rows: **138** (120 behavior/infrastructure rows + 18 namespace copy-summary rows)
- Defect register entries: **25** (2 blocker, 7 critical, 15 major, 1 minor)
- Ownership entries: **78**; explicit integrated-head placeholder/scaffold entries: **45**
- Oracle localized keys in scoped namespaces: **912**; represented in scanned Rust data: **847**
- Matrix status counts: `{"data-parity--runtime-missing": 22, "defect-in-unit--runtime-missing": 6, "missing-at-runtime--no-unit": 5, "missing-at-runtime--placeholder": 7, "missing-at-runtime--unit-implemented": 41, "missing-at-runtime--unit-partial": 56, "placeholder-evidence-only": 1}`
- Matrix severity counts: `{"blocker": 3, "critical": 51, "major": 58, "minor": 26}`

## Localized key-set summary

| Namespace | Oracle keys | Rust-matched oracle keys | Missing |
| --- | ---: | ---: | ---: |
| `settings` | 65 | 65 | 0 |
| `settings.models` | 173 | 173 | 0 |
| `settings.agentPreset` | 47 | 47 | 0 |
| `pluginManager` | 297 | 297 | 0 |
| `settings.account` | 54 | 54 | 0 |
| `settings.remoteConnection` | 45 | 0 | 45 |
| `settings.shell` | 14 | 14 | 0 |
| `settings.subagent` | 35 | 35 | 0 |
| `settings.agentLoop` | 12 | 12 | 0 |
| `settings.webSearch` | 44 | 44 | 0 |
| `settings.sessionLog` | 4 | 4 | 0 |
| `settings.theme` | 25 | 25 | 0 |
| `settings.locale` | 1 | 1 | 0 |
| `settings.permission` | 12 | 12 | 0 |
| `shortcuts` | 56 | 36 | 20 |
| `actionCards` | 11 | 11 | 0 |
| `sidebar` | 10 | 10 | 0 |
| `entryCustomization` | 7 | 7 | 0 |

Exact translated strings were **not** diffed wholesale; the scan compares key coverage and manually cited rendering-key misuse. A follow-up validator should compare all eight dictionaries value-for-value and interpolation placeholders.

## Evidence epoch rules

- `rust_integrated_head_evidence` in the CSV is evidence read from the current integrated checkout `57a22bc1c9747bb065bf72aa8a7435697f503641`.
- `rust_pre_integration_evidence` identifies residue, placeholder or facade units. It is diagnostic only and never production proof.
- Oracle evidence is always TypeScript/React production source or oracle tests under `/Users/devin/repos/deepseek-harness`.

## Recommended validation oracle

Use the existing oracle tests as behavior references, then create assembled GPUI equivalents after composition:

- `apps/web/tests/settings-chrome.e2e.ts` and `settings-appearance.e2e.ts`
- `apps/web/tests/models-settings.e2e.ts` and `models-settings-recovery.e2e.ts`
- `packages/client/ui-settings-general/tests/settings-root.client.spec.tsx`, `shell.client.spec.ts`, `desktop-update.client.spec.tsx`, `desktop-channel.client.spec.ts`
- `packages/client/ui-agent-preset/tests/apply.client.spec.ts`
- `packages/client/ui-plugin-manager/tests/components.client.spec.tsx`, `config-ledger.client.spec.ts`, `manager-store.client.spec.ts`, versions/install/detail suites
- `packages/client/remote-connection/tests/apply.client.spec.ts`
- `packages/client/ui-sidebar/tests` and `packages/client/ui-entry-customization/tests`

Minimum acceptance gate: the production `dsh-gpui` binary visibly opens Settings, lists Account/General/Models/Plugins/Agent presets/Remote connection in oracle order, renders every General row, opens Plugins and More, performs one revision-checked write per form family, shows empty/loading/error/confirmation states, and passes value-for-value eight-locale copy comparison.
