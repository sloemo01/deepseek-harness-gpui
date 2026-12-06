# Native inspection

Run `dsh-native` with any of these options on macOS:

| Flag | Equivalent environment variable | Output or input |
| --- | --- | --- |
| `--snap state.json` | `DSH_NATIVE_SNAP` | The state report used by the browser diagnostics hook |
| `--tree elements.json` | `DSH_NATIVE_TREE` | Elements in prepaint order, with type, scoped ID, parent index and window-local bounds |
| `--frame-dir frames` | `DSH_NATIVE_FRAME_DIR` | GPUI-rendered PNGs at device resolution, without desktop or window chrome |
| `--replay script.json` | `DSH_NATIVE_REPLAY` | Drive scripted events in the app, without OS input or manual focus |
| `--launch-trace trace.jsonl` | `DSH_LAUNCH_TRACE` | Append launch timestamps as JSONL |

An explicit flag overrides its environment variable. After the backend is
ready and the replay finishes, the app writes the snapshot, tree and
`frames/final.png` if requested. Each replay `shot` writes a numbered PNG
when frame capture is enabled. Exit normally after collecting the artifacts.
The app still requires a macOS graphical session; it does not need to be
frontmost for replay.

Replay accepts the step format used in [the walk scenarios](scenarios/):

```json
[
  {"wait": 1000},
  {"click": [550, 600]},
  {"type": "Example draft"},
  {"key": "backspace"},
  {"shot": "draft"}
]
```

`wait` takes milliseconds. Click, hover, drag and size use window-local logical
points. Scroll takes `[x, y, vertical_lines]`; `key` uses GPUI key syntax
(e.g. `cmd-a`).
`--launch-trace` also records `replay.click` immediately before the replayed
mouse-up, allowing click-to-content timings.
`DSH_DUMP_LINES=1` can be combined with these options for shaped-line output.
