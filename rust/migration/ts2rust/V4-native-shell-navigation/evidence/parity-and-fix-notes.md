# V4 native shell navigation parity evidence

## Captured comparison inputs

- `oracle-first-run-1440x900.png` — TypeScript/React oracle first-run shell at 1440×900, copied unchanged from the existing VP-003 live capture.
- `native-before-1440x900.png` — native GPUI first-run shell before this lane, copied unchanged from the existing VP-003 live capture. It shows the reported red disconnected state and wrong sparse proportions.
- `web-reference-geometry-metrics.json` — prior mechanical geometry extraction retained as a reference; it is Web/Leptos evidence, not proof of native GPUI parity.

The native-before capture is intentionally retained as the reproduction baseline. No new live native-after screenshot is claimed in this file because the shared cargo target/build lane is contended and backend composition is not yet proven; see `validation.log` for the exact command failure.

## Exact oracle evidence traced for this lane

| Surface | Oracle authority | Native implementation after this lane |
| --- | --- | --- |
| Hero composer stack | `/Users/devin/repos/deepseek-harness/packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css:677-686`: hero stack `gap: 8px`, `padding-bottom: 32px`, width `min(card-max + 2 * side-clearance, 100%)` | native `main.rs:12001-12004` already mechanically matches these values (`gap 8`, bottom padding `32`, `card_max_width + 2 * SIDE_CLEARANCE`); this lane verified and intentionally preserved them after initially mistaking `HeroShell.module.css` for the outer composition owner |
| Workspace row | oracle `ConversationRoot.module.css:690-699`: `margin-top: 4px`, padding `0 16px 0 20px`, gap `2px` | native `main.rs:12048-12052` already matches (`mt 4`, left `20`, right `16`, gap `2`); this lane verified and intentionally preserved them |
| Composer card | oracle `InputBar.module.css:44`: max width `--dsh-composer-card-max-width`; `ConversationRoot` resolves content width `clamp(680px, 64%, 880px)` and card width `+32px` | native metrics already encode this in `rust/crates/client/ui-core/src/layout/metrics.rs`; no correction was needed in this lane |
| Welcome acknowledgement constants | oracle `packages/client/ui-settings-models/src/onboarding-copy.ts:5,11`: namespace field `welcomeNoticeVersion`, version `2026-09-28.1` | Rust already carries the same constants in `ui-settings-models`; this lane fixed the transport and projection path |
| Gateway wire shape | oracle gateway `packages/api/gateway/src/index.ts:1257`: payload must contain exactly one plain-object `args`; Rust gateway equivalent has same requirement | `rust/apps/dsh-gpui/src/main.rs:1961-2018` now projects legacy positional calls to exact named object arguments before transport |
| Settings mutate signature | oracle `packages/api/settings-controller/src/index.ts:152`: `mutate(ns, ops, expectedRevision)` | `settings/mutate` is now serialized as `{ns, ops, expectedRevision?}` instead of a positional JSON array |
| Terminal shell failure | oracle terminal guide renders localized empty/error/recovery copy rather than a blank rectangle | `rust/apps/dsh-gpui/src/main.rs:9889-9949` now suppresses misleading `No shells available` when a load error exists and exposes a localized retry control |

## Root-cause protocol defect reproduced from static wire contract

Before this lane `host_rpc_typed` sent:

```json
{"type":"client-request","rpcId":"...","method":"settings/mutate","payload":{"args":["ui-settings-general",[{"op":"set","path":["welcomeNoticeVersion"],"value":"2026-09-28.1"}]]}}
```

Both gateway implementations reject an array because `payload.args` must be a plain object. The Preview Notice therefore could not persist acknowledgement and stayed visible or errored. The corrected wire object is:

```json
{"ns":"ui-settings-general","ops":[{"op":"set","path":["welcomeNoticeVersion"],"value":"2026-09-28.1"}]}
```

with `expectedRevision` included whenever the caller supplied one. `settings/describe` now sends `{}` rather than `[]`.

## Product-state fixes made in this lane

1. **Welcome acknowledgement projection.** `NativeWelcomeNoticeHost::acknowledge` now republishes a successful `settings/mutate` result into the bounded shell host-event mirror (`main.rs:2254-2274`), so the settings readback projection closes the notice at the same commit point instead of waiting for an unrelated later describe.
2. **Disconnected semantics.** A settings/describe or settings-service failure no longer writes `ConnectionIndicatorState::Disconnected` (`main.rs:3880-3886`). The shell only shows disconnected when the typed session client is absent and the connection state is actually connecting/disconnected (`main.rs:8792-8796`, `main.rs:9259-9267`). Settings failures remain surface-local errors.
3. **Terminal/shell 404/error behavior.** A shell-list error no longer simultaneously claims `No shells available`; it renders the exact failure copy and a localized retry action (`main.rs:9889-9949`). Retry is bounded: it clears the current error and requests the shell list again; it does not grow unbounded state.
4. **First-run hero geometry audit.** The exact oracle owner is `ConversationRoot.module.css`, not the inner `HeroShell.module.css` alone. The native hero stack/workspace-row constants already matched the oracle (`8px` stack gap, `32px` float, card width plus two clearances, workspace row `margin-top 4` and padding `0 16px 0 20px`), so this lane reverted its initial incorrect geometry edit rather than hand-approximating away from the oracle.

## Explicitly not claimed as complete

- A new live native-after screenshot is not included because the validation build could not finish in the contended shared target.
- Right-sidebar browser/tool tabs, exact multiple rectangle surfaces, composer permission/model chips, and all narrow/compact states remain unresolved in this lane.
- The oracle screenshots in this directory establish the target; the before-native screenshot establishes the reproduced mismatch. Static code/geometry evidence documents the implemented corrections, but final pixel parity still requires a successful live GPUI capture.
