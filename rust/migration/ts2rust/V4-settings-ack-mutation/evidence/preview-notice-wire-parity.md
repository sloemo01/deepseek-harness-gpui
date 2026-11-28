# Preview notice acknowledgement and settings mutation parity evidence

Lane: `vm5-visual4/V4-settings-ack-mutation`
Date: 2026-11-28
Scope: blocking first-run Preview Notice acknowledgement path and the native Settings/Models mutation transport that shares the same Typert Remote contract.

## Oracle-side failure reproduction

The TypeScript/browser client never sends positional RPC arrays for these endpoints. The Rust web-client oracle reference in `rust/crates/client/web/src/webclient/settings.rs` sends:

```json
// settings/mutate, lines 521-531
{"ns":"ui-settings-general","ops":[{"op":"set","path":["welcomeNoticeVersion"],"value":"2026-09-28.1"}],"expectedRevision":23}

// credentials/describe, lines 559-580
{"refs":["DEEPSEEK_API_KEY"]}

// credentials/set, lines 583-600
{"ref":"DEEPSEEK_API_KEY","value":"sk-live"}
```

The gateway rejects anything else before endpoint dispatch. `rust/crates/api/gateway/src/unary.rs:379` and `rust/crates/api/gateway/src/units/u001/host_api.rs:160` contain the exact validation failure:

```text
Remote payload must contain exactly one plain-object args field
```

Before this lane the GPUI paths still used positional arrays such as:

```json
["ui-settings-general", [{"op":"set","path":["welcomeNoticeVersion"],"value":"2026-09-28.1"}], 7]
```

That shape is not a plain-object `args` value and therefore explains the observed acknowledgement write never reaching persistence. The failure was protocol-local to the native client, not a reason to alter oracle copy/layout.

## Exact acknowledgement mutation now emitted

`rust/apps/dsh-gpui/src/main.rs:1704` centralizes `settings_mutate_args`. The unit test at `rust/apps/dsh-gpui/src/main.rs:13344` pins the exact first-run acknowledgement wire object:

```json
{
  "ns": "ui-settings-general",
  "ops": [
    {
      "op": "set",
      "path": ["welcomeNoticeVersion"],
      "value": "2026-09-28.1"
    }
  ],
  "expectedRevision": 23
}
```

The same helper is used by general settings persistence (`main.rs:4676-4688`), permission preset mutation (`main.rs:1712-1721` and `4121`), and the native Preview Notice scope (`main.rs:2313-2362`).

`rust/apps/dsh-gpui/src/models_settings.rs:60-89` projects remaining generated/positional editor calls onto the exact endpoint-specific objects. `rust/apps/dsh-gpui/src/models_settings.rs:2960-2988` pins examples for `settings/mutate`, `credentials/set`, and empty-object `settings/describe`.

`rust/apps/dsh-gpui/src/settings_integrations.rs:538-552` now uses `host_rpc_named_typed`; its read/write methods send object arguments for `llm/listProviders`, `llm/listConfigurableProviders`, `settings/describe`, `session/modelCatalog`, `credentials/describe`, `credentials/set`, `credentials/unset`, `settings/mutate`, and `llm/discoverModels` (`settings_integrations.rs:579-699`).

## Preview Notice persistence/readback state machine

Oracle source copies were captured read-only in `evidence/oracle-extracts/`:

- `oracle-WelcomeNotice.tsx.txt`
- `oracle-WelcomeNotice.module.css.txt`
- `oracle-OnboardingModal.tsx.txt`
- `oracle-OnboardingModal.module.css.txt`
- `oracle-welcome-store.ts.txt`

The oracle store (`oracle-welcome-store.ts.txt`) derives visibility from `ui-settings-general`, writes field `welcomeNoticeVersion` with exact version `2026-09-28.1`, treats missing/malformed values as unacknowledged, and reports error when the post-write recovered state still does not hold the exact acknowledgement.

The native implementation now mounts the u155c oracle-derived `WelcomeNoticeStore`/`WelcomeNotice` rather than the older u155b snapshot-driven host:

- store/scope contract: `rust/crates/client/ui-settings-models/src/units/u155c/welcome.rs`
- view: `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs`
- native scope: `rust/apps/dsh-gpui/src/main.rs:2204-2364`
- mount: `rust/apps/dsh-gpui/src/main.rs:5348-5380`

`NativeWelcomeSettingsScope` now:

1. loads `settings/describe` with `{}` arguments;
2. extracts namespace `ui-settings-general` and its revision;
3. sends revision-fenced `settings/mutate` with named-object arguments;
4. accepts only a returned namespace view whose `ns` matches;
5. folds the successful returned `value`/`revision` into the scope snapshot;
6. forwards successful mutation/describe values into the shell settings mirror through the bounded host-event channel;
7. performs a recovery `settings/describe` before settling refused, malformed, or transport-failed writes;
8. leaves the notice in an error state if the recovered snapshot still lacks exact acknowledgement, rather than dismissing on an unobserved write.

This matches the oracle ConfigForm behavior: optimistic local dismissal is not enough; settlement requires persistence/readback evidence.

## Static visual comparison for the blocking modal

Measured oracle CSS/TSX values versus Rust GPUI implementation:

| Surface | Oracle measurement | Rust GPUI measurement | Status |
|---|---:|---:|---|
| dialog max width | `width: min(600px, 100%)` | `max_w(px(600.))`, full width | match |
| narrow breakpoint | `max-width: 560px` | `window.viewport_size().width <= px(560.)` | match |
| content padding | `28px`, `24px` narrow | `p(px(if narrow { 24. } else { 28. }))` | match |
| title | `20px/28px`, weight 500, primary label | `text_size(20)`, `line_height(28)`, `FontWeight::MEDIUM`, primary alias | match |
| body | `14px/24px`, secondary label | `text_size(14)`, `line_height(24)`, secondary alias | match |
| paragraph spacing | `12px` between paragraphs | flex `gap(px(12.))` | match |
| body/actions separation | body margin-top `8px`; actions margin-top `24px` | `mt(px(8.))`; actions `mt(px(24.))` | match |
| error | margin-top `16px`, `14px/22px`, error alias | `mt(px(16.))`, `14/22`, error alias | match |
| primary button minimum width | `120px` | `min_w(px(120.))` | match |
| narrow primary button | width `100%` | `w_full()` under narrow | match |
| overlay side padding | modal viewport layout uses 24px side clearance | overlay `.px(px(24.))` | match |
| dismissal | no implicit close; Escape/close ignored | Escape prevented, no close control | match |
| focus behavior | title focus when no form control, root inert | title focused; shell supplies blocking overlay and focus restore | close; full keyboard inertness of every underlay command is not independently screenshot-proven |

Exact Rust locations: `welcome_view.rs:218` (button width), `245` (dialog width), `261` (padding), `266-267` (title), `277` (paragraph gap), `286` (error), `318-326` (overlay). Oracle locations are visible in the captured extraction files.

## Validation run

Commands run in this worktree with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2`:

```text
cargo check -p dsh-gpui
# Finished dev profile successfully; warnings only.

cargo test -p dsh-gpui wire_object
# 2 passed: welcome_acknowledgement_write_uses_exact_settings_wire_object
#           positional_settings_and_credentials_calls_use_exact_wire_objects

cargo test -p dsh-client-ui-settings-models welcome
# 2 passed: welcome_only_finishes_when_the_exact_version_is_held
#           every_supported_locale_has_its_own_welcome_copy
```

## Limitations of this evidence

No live GPUI screenshot or live backend request/response capture is claimed here. The backend composition/shell service remains outside this lane and may still be incomplete; this evidence proves the client-owned protocol defect and the corrected wire/state implementation statically and with unit tests. If the corrected object-shaped request still fails in a composed backend, capture the exact HTTP/envelope response and treat that as backend ownership evidence rather than masking it in UI.
