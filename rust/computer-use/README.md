# DSH computer use helper

`dsh-computer-use` runs computer use for DSH on macOS with [trycua's Cua Driver](https://github.com/trycua/cua) Rust SDK. DSH starts it when a task first uses computer use and stops it after five minutes without a call. It is a program of its own so that a failure in macOS accessibility or screen capture code cannot end DSH. It is packaged as `DSH.app/Contents/Helpers/dsh-computer-use`; macOS treats it as part of DSH, so the Accessibility and Screen Recording permissions belong to DSH.

The consent rules, model-facing schemas and attachments are in `../crates/experimental/computer-use-cua-driver-native/`. That provider requests accessibility first, chooses any visual fallback itself, and requires a separate affirmative answer for foreground input. The native chat owns the optional ScreenCaptureKit stream; the helper never starts a Live View stream. A separate `live` request is reserved for human input on a validated window after takeover. Its strict background gestures use fractions of the displayed frame instead of the model’s screenshot scale. Neither that method nor `dsh_live_frame` is a model tool.

## Build

This directory is a Cargo workspace of its own, so its dependencies do not enter DSH's lock file.

```bash
cd rust/computer-use && cargo build --release --locked
```

`catalog.sh` writes the driver's tool list to the test fixture of the provider crate. Run it after an update of the driver.

## Commands

| Command | Result |
| --- | --- |
| `permissions` | Whether macOS allows Accessibility and Screen Recording, without asking the user. |
| `request accessibility` or `request screenRecording` | Asks macOS to show its permission prompt. |
| `icons PATH…` | A PNG data URL for each application path. |
| `serve` | Reads one JSON request per line and writes one JSON answer per line. It ends when its input closes. |

## Vendored driver

`vendor/cua-driver/` is a copy of the Rust workspace of Cua Driver, tag `cua-driver-rs-v0.81.1`, commit `feb50f0db82006a4253d083696acafbe4ed3af5b`, under the MIT license in `vendor/cua-driver/LICENSE.md`. The import omits tests, examples, fixtures, benchmarks and their dependencies; Windows and Linux dependencies and SDK features; the `cdylib` output; and `cua-contract-gen`.

Reapply these DSH changes when updating the vendor tree:

- `cursor-overlay` and `platform-macos/src/cursor/overlay.rs`: opt-in nonwaiting 8 ms trajectory, one-frame directional blur, system Reduce Motion. Nothing waits for a paint to deliver input.
- `cursor-overlay/src/pointer_art.rs` with its uses in `render_state.rs`, `session_badge.rs` and `platform-macos/src/cursor/overlay.rs`: DSH's own glowing pointer and the box beside it that names the action, on with `CursorConfig::pointer_art`. Theme, session colours and session badge are off with it. Tested in `src/pointer_tests.rs`.
- `platform-macos/src/tools/{click,scroll,drag,px_frame}.rs`: reuse the viewer’s geometry for manual events. Reject mismatched identity, session label, mode, bounds or stale frame mapping. Use raw dimensions for ordinary pixel-frame validation, not a PNG encode.
- `platform-macos/src/{capture,input/mouse,tools/drag}.rs` and `src/tools/drag/`: bounded, native-only motion samples for eligible window drags. Reuse the validated source filter, crop before RGBA conversion and adapt pacing only; never change the requested endpoint or return those samples to the model. Ordinary evidence checks still apply. A system capture already in flight may finish after cancellation; its result is discarded.
- `platform-macos/src/input/mouse.rs`, foreground drag: cancellation, or a dispatch the desktop no longer admits, lifts the held button where it is; DSH pacing between events. After a warp, two moves at the new point, for applications that press where the pointer last moved (Blender).
- `platform-macos/src/input/{mouse,interactive}.rs` and `src/tools/mod.rs`: background clicks and drags in a Chromium browser start with a hover, posted as a drag event, instead of a `mouseMoved` and the off-screen primer click, which Chrome delivers late, inside the drag. `browser_pointer` posts an interactive session's pointer events the same way.
- `platform-macos/src/{input/mouse,input/skylight,tools/drag,browser/electron_js,windows}.rs`: an Electron application gets the background drag of a Chromium browser when it opens no Node inspector, instead of a refusal. Its page sees the press and the release, but no held button during the moves. The drag selects its window first (`select_window`), since an unselected one takes the press only to select itself. A drag-and-drop session in a page ends with the release: the drag image disappears at once after a drop and slides back otherwise, which tells the two apart. The window is then made key again (`rekey_window`), because WindowServer takes the key focus with the session and the page would get no press afterwards.
- `platform-macos/src/{windows,input/mouse,tools/drag}.rs` and `cua-driver-core/src/recovery_hint.rs`: a background drag and drop whose drop point another application's window covers is let go on no screen and reported as `drop_point_covered`, because the drop would land in that window.
- `platform-macos/src/input/skylight.rs`: `set_keep_front` leaves the target in front after foreground actions under full control.
- `cua-driver-core/src/stage_times.rs`, with its uses in `image_utils.rs` and `platform-macos/src/tools/get_window_state.rs`: durations of the capture, tree walk, scaling and encoding of one call, which `serve` adds to its answer as `dsh_stages`.
- `cua-driver-core/src/batch_stop.rs`, with its use in `batch_tools.rs`: a host can end a `run_steps` batch after or inside a step and still get the report of the steps that ran.
- `cua-driver-core/src/desktop_state/focus.rs` and `batch_tools.rs`: a batch gives borrowed focus back between two steps after one second, or when a limit is reached between steps, and borrows it again for the next step. It ends instead when the user used the mouse or keyboard meanwhile. The two second and 250 ms limits of one loan are unchanged.
- `platform-macos/src/tools/type_text.rs`: the `key_codes` option sends real key codes while the target window keeps focus.
- `platform-macos/src/input/{keyboard,interactive}.rs` and `src/tools/{hotkey,press_key,menu_equivalent}.rs`: shared chord resolution across PID and HID delivery, distinct keypad codes, and raw key transitions that never add implicit Shift. See the [provider's keyboard names](../crates/experimental/computer-use-cua-driver-native/README.md#keyboard-names).
- `cua-driver-core/src/security_prompt.rs` and `platform-macos/src/{security_prompt,input/mouse}.rs`: a drag is checked along its whole path, real keys also against a floating panel that has the keyboard, and a refusal says how the prompt was in the way; `prompt_frames` gives the host the frames of the prompts on screen.
- `platform-macos/src/tools/set_value.rs`: a page's own button with `aria-haspopup` is not treated as a `<select>`, so a background press opens it, and `tools/click.rs` does not wait for a native menu there.
- `platform-macos/src/tools/web_select.rs`, used in `set_value.rs`: an option of a closed `<select>` in Safari or another WebKit page is chosen by typing, as in Chromium, instead of by a script, which Safari refuses unless a developer setting is on. A popup without the wanted option answers with the code `no_such_option`.
- `platform-macos/src/input/{interactive,skylight}.rs`: a foreground input stream waits up to 400 ms until its window has the keyboard, not only until its application is in front.
- `cua-driver-core/src/{desktop_state,window_observation}.rs`: a window change without a window id is not reported as window 0.
- `platform-macos/src/ax/tree.rs` and `tools/{get_window_state,click}.rs`: title bar buttons without a title are named from their subrole.
- `platform-macos/src/ax/tree.rs`: the row of a switch, checkbox or disclosure triangle shows its state, that of a slider its value and range, and a selected row says so. Upstream has these only in the structured `elements`.
- `platform-macos/src/ax/actions.rs`, used in `tools/click.rs`: a refused `action` names the custom actions of that row, and an answer names a custom action by its name alone.
- `platform-macos/src/tools/set_value.rs`: a text field gets a number as text, because a page accepts a number there and ignores it. A slider's number is read back. A slider that refuses or ignores it, as one in a Chromium page does, is moved there with its increment and decrement actions, and a text value a page did not take leads to typing it.
- `platform-macos/src/tools/click.rs`: a press on any text field of a page says whether the field has the keyboard focus afterwards.
- `platform-macos/src/ax/select_all.rs`, used in `tools/{press_key,hotkey}.rs`: Command-A for a window in the background selects the text of its focused field through accessibility, because the key alone selects nothing in a browser there. When the application names no focused field, as WebKit pages do in the background, the window is searched for the one field that says it has the focus. A covered page is asked for its pending changes before the text is measured and read back. The key is sent when no field takes the selection.
- `platform-macos/src/ax/enablement.rs`, used in `tools/get_window_state.rs`: a read without the accessibility tree has a browser offer its pages to accessibility in the background, because Chrome names the focused field only when the focus moved after that.
- `platform-macos/src/ax/exact_target.rs`, with its uses in `tools/{type_text,press_key,hotkey}.rs`: keys for a window with an open dialog that lacks the keyboard are refused, and text for a browser's own save sheet goes to the sheet.

- `cua-driver-core/src/interactive_input.rs` and `platform-macos/src/input/interactive.rs`: the event `RelativeMove` sets a mouse event's delta fields without moving the pointer, for games that capture the mouse.
- `platform-macos/src/input/ax_actions.rs`: `click` also takes the actions `increment` and `decrement`, which element rows list.
- `platform-macos/src/tools/select_text.rs` and `set_value.rs`: `set_value` with `select` selects a passage in an element's text, or puts the cursor beside it, and reads the selection back.
- `cua-driver-core/src/interactive_input.rs` and `platform-macos/src/input/{interactive,mouse}.rs`: a pointer event may carry a `Pen` with pressure, tilt and rotation, also in the background, where the pen's proximity event goes to the window. An interactive session posts each pointer, scroll and pinch event by one route instead of two, so a press and a scroll arrive once, and gives each event the time it is sent.
- `platform-macos/src/apps/mod.rs`: the list of installed applications also holds those one folder down, such as Photoshop's, as opening one by name already did.
- `platform-macos/src/control_center.rs`, with its uses in `apps/mod.rs` and `tools/launch_app.rs`: Control Center is listed as an application by the name "Control Center", also where macOS spells it differently, and `launch_app` opens its panel through its menu bar item. In a window list (`tools/list_windows.rs`) the panel has the `kind` `control_center`, because its level is that of menus, which DSH leaves out. The panel accepts the action `hide details` without leaving a control's details, so `click` then presses the menu bar item, which does. DSH closes it with the `serve` request `close_control_center`.
- `platform-macos/src/capture/frames.rs`, with `admitted_plan` in `capture/live.rs`: the brightness of a window at up to 60 pictures a second for `src/follow.rs`. Without Full Disk Access macOS's list of capture approvals cannot be read; a picture that came back then counts as the approval (`admit_by_picture` in `capture_consent.rs`). Live View and `damage_watch.rs` still need the list.
- `platform-macos/src/surface.rs`, with its uses in `windows.rs`, `ax/{tree,exact_target,enablement}.rs` and `tools/{mod,list_windows,click}.rs`: Finder's desktop and the Dock are windows of kind `desktop` and `dock`, whose controls hang off the application itself. Before, a read found none and looked on other Spaces for seconds. In the background their controls take a press or an open by element, and nothing by position; a press in the Dock brings its application to the front. `windows::process_of_window` names the process of the desktop's window too, for the check of which application a call reaches.
- `platform-macos/src/capture.rs`: `screenshot_displays` returns every display without the windows of given processes, for the helper's request `displays`.
- `platform-macos/src/ax/ahead.rs`, with its use in `ax/tree.rs`: two further readers ask for the next elements of a walk while the walker works on the current one, so the application never waits for a question. Order, rows and limits stay the same.
- `platform-macos/src/windows.rs` `describe_for_read` and `describe_in_read`, used in `ax/tree.rs`, `surface.rs` and `tools/get_window_state.rs`: one WindowServer answer about the window serves the whole read instead of six.
- `platform-macos/src/tools/get_window_state.rs`: the `background_input` report is gathered only for an answer that keeps it. It took about a seventh of each read.
- `platform-macos/src/focus_arbiter.rs`: `key_and_mouse_ages` tells the host, apart from each other, how long ago the person last pressed a key and used the mouse.
- `platform-macos/src/tools/set_value.rs`: a text field of a WebKit page gets the cursor before its value is written, because WebKit writes into the field that has the cursor: a form filled field by field had each value first in the field before it. With another field keeping the cursor, nothing is written.
- `cua-driver-core/src/{step_pacing,batch_tools}.rs`, used in `platform-macos/src/ax/web_effect.rs` and `tools/click.rs`: a step whose follower finds a target of its own watches a page for 150 ms instead of 500 and then claims nothing about it.
- `platform-macos/src/window_change_detector.rs`: time spent watching the page after a press counts for its windows too.
- `platform-macos/src/input/skylight.rs`: a window made key for a press or for keys within the last second is not waited for again, unless the front application or the key window changed since.
- `platform-macos/src/input/skylight.rs` and `tools/click.rs`: a background press also posts the make-key records, unless it is in a menu or another window of the application has the focus. Behind some applications, such as Chrome, the focus record alone makes the application active but not its window key, and the action of a control without a target was lost.
- `cua-driver-core/src/batch_tools/control.rs`, with its uses in `batch_tools.rs` and `locate.rs`: a step of a batch takes `if` (skip it unless a check holds), `until` and `times` (repeat it), `each` (run it on every element with its role and name) and `read` (return the window's rows with a text as they are after it). The `expect` of a step that runs more than once is checked once, when all its runs are done. `invoke_menu` runs as a step too.
- `cua-driver-core/src/batch_tools.rs` and `batch_tools/locate.rs`: a step's line names its target once. It leaves out the element when the action's own words name it, and the window when the caller gave its number; what the row said of itself before the action stays (`it was value="0"`).
- Taken from `cua-driver-rs-v0.91.1`, whose rewritten core this tree does not have: `platform-macos/src/ax/bindings.rs` `lossy_string`, used for all text read from applications and their bundles, because an emoji cut in half ended the read (#11541); `platform-macos/src/{security_prompt,windows}.rs` ignore UserNotificationCenter's invisible helper window, which made every alert count as a consent prompt (#11610, without its rule for alerts an application does not list); `platform-macos/src/tools/{click,type_text}.rs` give the parts of a page's date and time fields the keyboard and send them real key codes (#11139). Drop these with the next full update.

Build and package the native client and helper together. The Live View bridge is local to an embedded host, not the remote or separate-process backend. Tests can run without screen or input access with `cargo test --locked -p dsh-computer-use` from this directory.
