# Wave 2 verify/fix routing — baseline 7e08ea26f5

Workflow: `wfr-0e512ff174044526b9fe45c0802e05a8`

Eight shared/free verify-and-fix lanes are running. Production fixes are isolated in `vm3rem2/<lane>` branches from clean central `7e08ea26f5`; first-wave `vm3rem/*` branches are not integrated or reused here because primary orchestration owns their semantic integration.

| Lane | Defects | Objective |
| --- | --- | --- |
| `turn-elapsed-time-parity` | `UI-ELAPSED-001` | priority 1 exact running/completed/stopped/failed elapsed-time parity |
| `stats-projection-wiring` | `SP-001`, `SP-002`, `PS-004`, `SP-003`, `SP-004` | priority 2 StatsPills/ContextMeter projection wiring |
| `memory-budget-validation` | `PS-001`, `WTB-002` | priority 3 sub-150MiB base/light-use memory validation |
| `shortcuts-editor-parity` | `SMP-010` | shortcuts editor oracle parity |
| `models-settings-provider-catalog` | `SMP-005`, `PPM-009` | models settings/provider/catalog parity |
| `preset-plugin-settings-parity` | `SMP-006`, `PPM-010`, `PPM-012` | agent preset and built-in plugin settings parity |
| `onboarding-sequence-parity` | `SMP-003` | onboarding sequence parity |
| `session-branching-fork-parity` | `WTB-001` | session branching/fork parity |

Machine-readable routing: `wave2-routing.json`. Lane outputs will land under `lane-results/`.

## TS2RUST conversion-loss lanes

Workflow `wfr-f88b03c6655e430eb3b737620e975ab0` adds five conversion-fidelity lanes: JSX structure, style/tokens, assets/icons/fonts, locale/copy, and component state/hooks. Hand-approximated production UI is treated as a parity defect when a TS/React oracle exists.
