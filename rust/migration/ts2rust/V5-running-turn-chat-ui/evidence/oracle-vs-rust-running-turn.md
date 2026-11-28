# Oracle-vs-Rust running-turn evidence

## Oracle contracts reproduced

Source extracts are in this directory (`oracle-InputBar.tsx.txt`, `oracle-ChatFlow.tsx.txt`, `oracle-TurnTailNodeView.tsx.txt`, `oracle-TurnUsagePanel.tsx.txt`, `oracle-ReasoningRow.tsx.txt`, `oracle-message-chrome.ts.txt`).

- Stop primary/interruptible geometry: 16x16 SVG, rectangular stop glyph occupying x=3..13, y=3..13, rx=3, `fill=currentColor`; accessible copy `Stop generating`; double-Escape cancellation.
- Sending primary glyph: 16x16 circular spinner with opacity-0.35 ring and rotating quarter arc.
- Running row: 32px row, divider, 14x14 whale asset, visually hidden live `Deep diving`, visible `Deep diving for {duration} ···`; missing start collapses to `Deep diving`; holding reserves invisible space.
- Completed duration: floor whole seconds, no zero padding; numeric fragments use code/tabular styling.
- Terminal replacement: aborted/interrupted => `Stopped`; error => `Failed`; both omit elapsed; missing start/end means no elapsed; maxTokens still completed-with-elapsed.
- Tool rows: preparing/running/completed/failed phases, nested calls, arguments/results/error, disclosure expansion.
- Usage control: token summary trigger, dialog semantics, route, cache/input/output/reasoning exact counts.

## Mismatches found before implementation

1. Browser WASM transcript rendered only user/assistant text and one concatenated `N in · N out · N total · Completed in Ns` string. It had no running row, process footer states, reasoning row, nested tool rows, usage dialog, or stop control.
2. Browser stop control was absent; only a disabled send control existed while sending.
3. Browser running elapsed did not tick because there was no clock signal.
4. Native/GPUI `stop-fill` glyph occupied x=2.5..13.5 with a smaller corner radius, unlike oracle x=3..13/rx=3.
5. Browser static web assets did not include the running whale image.
6. `dsh-client-ui-chat` cannot be wasm-checked directly because the workspace Tokio `full` feature reaches unsupported `mio` networking on `wasm32-unknown-unknown`; the browser implementation therefore uses platform-neutral `dsh-client-ui-core` projection logic rather than adding a browser dependency on Tokio.

## Implemented Rust mapping

- `rust/crates/client/ui-core/src/chat/browser_transcript.rs`: bounded durable-event projection; assistant/reasoning/tool/turn correlation; exact whole-second terminal labels; exact running labels; 128-row/1MiB/256KiB bounds.
- `rust/crates/client/web/src/browser_app.rs`: Leptos transcript rows, usage dialog, running clock/tail, square stop SVG, sending spinner, stop click routing, and double-Escape routing.
- `rust/crates/client/web/src/browser_shell.css`: process/running/tool/reasoning/usage geometry and tabular numeric styling.
- `rust/crates/client/web/src/shell_copy.json`: locale-owned `input.stop` copy.
- `rust/crates/ui-prelude/src/generated/icons.rs`: `stop-fill` path corrected to the oracle x=3..13/rx=3 silhouette in regular and medium artwork.
- `rust/apps/web/assets/ui-chat/running-whale@2x.png`: browser static copy of the existing native whale asset.

## Fixture evidence

`fixture-status.txt` records the unit-test fixture matrix, including `Completed in 48s`, `Completed in 1m 5s`, running clamp/tick labels, `Stopped`, `Failed`, token correlation, and memory bounds.
