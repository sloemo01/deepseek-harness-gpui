---
name: computer-use
description: Use when operating applications on the user's Mac with the cua_driver_native__ tools, such as opening an app or a recent file, working in menus and dialogs, modelling in 3D, driving a canvas app, drawing or painting in an app such as Photoshop, choosing between background input and the real pointer, or when an action keeps failing. Not needed for files, code or the shell.
---

# Operating Mac applications

The `cua_driver_native__` tools act on one application window at a time. The person may watch that window in Live View and take it over.

## Read, act, check

1. Read the window with `get_window_state` and the app name. The answer lists the controls as rows `[N]` and usually includes a picture of the window.
2. Act on a row through its `element_token` `<snapshot_id>:N`. Prefer `set_value` for fields, sliders and pop-up buttons, and `invoke_menu` for the Mac menu bar.
   A row lists what else it can do in `actions=[...]` and `custom_actions=[...]`: give one of those names as `action` to `click` with the row's `element_token`, for example `increment` on a stepper or an application's own "Delete" action on a list row. `raise` is not offered: use `bring_to_front`.

   To select text, for example to format a word or to type at a place in a document, call `set_value` with the text element's `element_token`, `value` set to the words, and `select: {}`. Nothing is written. Add `prefix` or `suffix` when the words appear more than once, and `type: "cursor_before"` or `"cursor_after"` to place the cursor there and then `type_text`.
3. Put actions whose outcome you can predict in one `run_steps` call, with `expect` on the step whose result matters.
   Plan the whole way to the goal as one batch, over several screens, instead of looking after each action. Name elements by role and name, which are found when the step runs, and let the steps decide on the way:
   - `if` runs a step only when something shows, such as a cookie banner or a dialog that may come.
   - `until` repeats a step until something shows, such as scrolling to a row; `times` alone repeats it that often.
   - `each` runs a step on every element with that role and name, such as `{"tool": "click", "args": {"role": "checkbox"}, "each": {"selected": false}}` to tick all that are not ticked. They are found when the step starts, 50 at most; `{}` means all of them.
   - `read` returns the rows with a text as they are after that step, for what a later screen replaces.
   - `invoke_menu` can be a step too.

   When the next call does not depend on what this one shows, add `ahead: true` to `run_steps`, `gesture`, `draw` or `model_3d`. The call answers at once and goes on while you plan. Your next call waits for it and begins with how it went, with the window as it is then. If it failed, or the person sent a message, that next input is not sent, so plan again from what it says. Leave `ahead` out of the last call: nothing would tell you how it ended.
4. The first line of an action's result says what DSH saw: what changed, that nothing changed on screen, or that it is confirmed. "Sent" alone means that nobody checked.
5. Read again only for what you still need: `since: "latest"` returns only what changed.

## Pictures

- A full read includes a picture of the window. Each control of that read has a numbered box on it, with the number beside a small one; the number is the row `[N]`, so look at the picture and act with `element_token` `<snapshot_id>:N`, which lands more precisely than a pixel.
- An action's result has a picture of the window too. `picture: false` leaves it out, on an action or a read.
- Diff reads (`since`) and queries have no picture: add `picture: true` whenever the rows may miss or misplace what is drawn, before clicking by position, or to check a result. Do not rely on the rows alone when the screen matters.
- In a window with few controls, the picture also comes with the text on it and each label's centre in picture pixels. Click a label there by that `x` and `y`.
- Click, drag and scroll by `x` and `y` in pixels of the latest picture of that same window only where nothing is marked, such as a 3D viewport.
- `normalized: true` on `click`, `drag`, `scroll`, `move_cursor` or `gesture` reads positions as 0 to 999 thousandths of the window instead of pixels. The window must have been read once.
- Pictures come only from these tools. Never take screenshots with shell commands such as `screencapture`, and never read screen captures from temporary files.

## Input modes

Every action has a `delivery_mode`.

**Background** is the default. The action goes to the window without moving the person's pointer, taking the keyboard or bringing the window forward, so the person can keep working. It needs no approval beyond access to the application. Most applications accept it, also ones that draw their own interface, such as Blender: there you have a pointer of your own, and clicks, keys, shortcuts, drags and scrolling act where it is. Games that read the mouse hardware do not take background input, and some web content ignores background keys. A background action that was sent may still have done nothing, so check its result.

**Foreground** uses the person's real pointer and keyboard: it brings the window forward, moves the pointer and sends input as a mouse and keyboard would. It needs a `window_id`. DSH asks the person before the first one; do not ask them yourself, and do not get around a refusal. Their answers:

- **Allow once**: this one action.
- **Allow this window** or **this app for 10 minutes**, where offered.
- **Allow full control for this chat**: foreground input in any window, and any application they have not denied, runs without asking, also in later turns, until they press Stop or an hour passes without foreground input. DSH shrinks to a small chat window at the top right, a blue glow runs around the screen's edges, every read includes a picture, and the window you work in stays the active one between your actions.

The chat's file and approval mode, such as Full access, does not give full control: only that answer does. When the person tells you to ask for full control, make a foreground call. `bring_to_front` brings a window forward and leaves it there; it asks too.

DSH never switches to foreground by itself. When background actions fail twice in a row in one window, it asks the person and tells you whether to redo the step in foreground. It never repeats the action for you.

**Parking** is `park_window`: it moves a window, also a minimized one, onto a hidden display only you use, so background input works there without covering the person's screens. Use it when they ask for a hidden or virtual display, or want the window out of their way; open the application first if it is not running. It asks every time, and the window goes back when the turn ends or the person stops you.

**The clipboard is the person's.** Do not write to it, with `pbcopy`, a script or a copy shortcut, unless they ask for something to be copied: what they had there is lost. Type text with the typing tools, and draw with `draw` instead of pasting a drawing in.

## Gestures

`gesture` does what a person does with a mouse, trackpad and keyboard, event by event. Use it for what the other tools cannot do:

- Hold a mouse button across moves: `down`, one or more `move`, `up`. For example Blender's Shift with middle-drag to pan, or a long press with a `wait` between `down` and `up`. A held button moves in steps and pauses before it is let go, so a drop target sees it arrive.
- Draw a curve that other events must surround: `down` at its start, a `move` for every point along it, `up` at its end. Give it 10 or more points; the pointer goes straight from one to the next. For drawing and painting use `draw` instead.
- Hold keys across other events: `key_down`, the events, `key_up`.
- Turn the view in a game or 3D view that captures the mouse: `move_by` with `x` and `y`, whole pixels right and down (negative for left and up). The pointer stays where it is. Use it only for applications that read relative motion; for ordinary windows and menus use `move` or element tokens. In foreground the pointer must be over the window, so put a `move` first.
- Swipe with two fingers: `scroll` with `dx` and `dy`, the pixels the content moves; positive `dy` moves it down, as fingers moving down do. In Blender a two-finger swipe orbits, with Shift it pans, and with ctrl it zooms.
- Pinch with two fingers: `pinch` with `amount`, the change in scale; 0.5 zooms in by half, negative zooms out. Rotate with `rotate` and `degrees`, counterclockwise positive. Preview, Maps, Photos and Blender take them.
- Press like a drawing-tablet pen: give `pressure`, 0 to 1, on `down`, `move` and `up`, for brushes that follow pressure, such as sculpting and painting. The stroke keeps its last pressure until `up`, and moves between two pressures change smoothly. `tilt` and `rotation` lean and turn the pen, and `eraser: true` uses its other end.
- Use a mouse's side buttons: `button` `back` or `forward`.
- Choose in one press from a pop-up button or menu: `down` on it, `move` to the item, `up`.
- Move a window: `down` on an empty part of its title bar, `move`, `up`.
- Point without pressing: `move` alone. In a web page of Safari or another application this shows what hovering shows once you clicked somewhere in that page. Native Mac windows in the background show no tooltip or hover effect, because macOS reads those from the person's pointer; the window's tree has the help text instead.
- `wait` up to 3000 ms between events.

Positions are pixels of the latest picture of the call's window, so read the window first; an event without `x` and `y` stays where the last one was. Anything still held when the gesture ends is let go. It returns a picture of the call's window, unless nothing changed in it: check it.

One gesture may take up to 60 seconds, so a long drawing can be a single call. `run_steps` takes `gesture` as a step, in the call's window only.

It runs in the background unless `delivery_mode` is `foreground`, which moves the real pointer and needs the person's approval like other foreground input. Chrome, other Chromium browsers and desktop applications built on Chromium (Figma, Slack, VS Code) take background button presses, so draw and drag there without `foreground`, also in a parked window. Some pages check on every move whether the button is really held, which background input cannot show them: if a press arrives but the stroke or drag leaves nothing, as on most web sliders, use `set_value`, a typed value or keys, or else `foreground`.

To drag something into another application, such as a file from Finder into a Mail message, read both windows, then send one gesture from the first window whose later events name the other window with `window_id`; their `x` and `y` are pixels of that window's picture. In the background nothing may cover the other window where you drop: macOS gives a drop to whatever is on top. Park both windows, and DSH makes room between them. The same holds for a drag and drop within one window. DSH says so when it let go without dropping, and asks you to read a window again when it changed size. With `foreground`, DSH asks the person for full control of the chat first, unless it has it. Read the destination window afterwards to check the drop.

## Drawing and painting

`draw` sends many strokes and shapes in one call and returns a sharp picture of the canvas with rulers. `closeup` looks at a part of it at the screen's full sharpness and gives exact colours. Both work in the background where the application takes it.

**Find the canvas once.** Read the window with a picture, then give `canvas` on the first call: `x`, `y`, `w` and `h` of the whole canvas in pixels of that picture, and `width` and `height`, the document's own size. From then on positions are units of the document, and DSH follows the canvas when you zoom, scroll or resize. When it cannot tell where the canvas is, it sends nothing and says so: read the window again and give `canvas` again. Give only the drawing itself as the canvas, not the whole window with its toolbars.

```json
{ "pid": 501, "window_id": 70,
  "canvas": { "x": 412, "y": 96, "w": 900, "h": 900, "width": 2000, "height": 2000 },
  "strokes": [
    { "keys": ["b"], "path": "M300 900 C500 600 900 560 1200 820", "pressure": [0.2, 0.9, 0.4] },
    { "points": [[620, 700], [700, 660], [790, 690]], "pressure": 0.5, "speed": "slow" },
    { "keys": ["]", "]"], "points": [[1000, 1000]], "pressure": 1 }
  ] }
```

- An item runs in this order: `click`, `keys`, `wait`, then its stroke. So one call can change the brush, its size, its opacity or the colour between strokes. `click` is in pixels of the window's picture, everything else in units of the canvas.
- **Shapes:** with a rectangle or ellipse tool, `box` drags across `[x, y, width, height]`. With a line, polygon or lasso tool, `corners` clicks each corner in turn and then the first again, so the shape is closed and does not join the next one. One item is one shape; do not click corners one by one.
- **Colours:** to type a colour code, `click` its field, then `keys`: `cmd+a`, the code's characters, `return`. A swatch that was found in an earlier picture may have moved once a panel opened.
- **Look in the same call:** `closeup` in `draw` takes `area`, `colors_at` and `units` like the tool of that name and shows that part when the strokes are done. A `closeup` call right after `draw` is then not needed.
- **Plan ahead:** with `ahead: true` the call answers once the first stroke shows, and the rest is drawn while you work out the next strokes. Your next call waits for it and begins with how it went; if it failed, your call is not sent. Use it for every group that another one follows and that does not depend on seeing this one, and look with `closeup` every few groups. Draw the last group of a turn without it: strokes that are still to come end with your turn.
- The first stroke goes alone. When it leaves no mark, the rest is not sent: check the tool, layer, colour and selection. `check: false` goes on without a mark, for a stroke in the colour that is already there.
- The result names strokes that left no visible mark. Look at them before going on.
- A stroke may start outside the canvas only where nothing else would take the press.
- Pressure works when the brush uses it: turn on the brush's own pen pressure for size or opacity first. `tilt` and `rotation` matter only to brushes that read them.

**Work as a painter does.** The common failure is a soft, airbrushed look: too few strokes, all with a large soft brush.

1. Look at the subject with `closeup`: its big shapes, where its edges are hard and where they are soft, where the light comes from. For a reference photo beside the canvas use `units: "window"`, and take its colours with `colors_at`.
2. Block in the large shapes with a large, hard brush at full opacity, in the subject's own colours, with `pressure: 1` so that filled shapes have no gaps. Compare the proportions with the subject and correct them now; later it costs much more.
3. Add shadow and light as separate shapes with clear edges, then smaller shapes in smaller brushes. Follow the form: strokes run along a cheek, a fold or a hair, not across it.
4. Soften only the edges that are soft in the subject.
5. Put detail and the sharpest contrast last, where the eye goes, such as eyes and highlights. Hair, fur and grass are many thin strokes that start with pressure and end in none.

Send 20 to 80 strokes a call, by area, with that area as the call's `closeup`, compare it with the subject and correct what is off before the next area. Undo a bad group with the application's undo instead of painting over it. Work on layers when the application has them.

## Control Center

Control Center is used like an application: name it "Control Center" in `get_window_state` and it opens. Its rows are the switches, buttons and sliders for Wi-Fi, Bluetooth, AirDrop, Focus, screen mirroring, display brightness, sound and what is playing.

- A row's switch acts at once and for the whole Mac. The custom action `show details` opens the list behind a control instead, such as the Wi-Fi networks, without switching it.
- Turning Wi-Fi off ends the connection you may need yourself: do it only when the person asked for exactly that.
- The panel closes when the person clicks somewhere else. Read it again by name and it opens again. DSH closes it when your turn ends.
- For volume and brightness, `system_key` with `special` needs full control of the chat; the sliders here do not.

## The desktop, the Dock and the whole screen

`get_window_state` takes three names that are no application:

- `Desktop`: the icons on the desktop, which belong to Finder. `click` with `action: "open"` opens one.
- `Dock`: what is in the Dock, with the minimized windows and the Trash. Pressing an icon brings that application to the front, over the person's work: to only use an application, read it by its name instead.
- `Screen`: a picture of every display, for what several applications show together or to see where things are. DSH asks the person once per chat. Nothing can be pressed in it, and DSH itself is left out: act in the application's own window.

Neither the desktop nor the Dock comes with a picture. Look for an icon with `query`: after a press, the answer repeats only what you last read there. `list_windows` names the window that opened.

## System gestures

`system_gesture` makes what a person does with three or four fingers or the function keys, and asks for full control of the chat first unless it has it: `mission_control`, `app_windows` (the front application's windows), `show_desktop`, `launchpad`, `space_left` or `space_right` to move to the next Space, and `spotlight`. Make the same Dock gesture again to close it. Moving between Spaces and Spotlight use the person's own shortcuts and are refused when they turned the shortcut off. The result says whether the screen changed; when it did not, the gesture is not available or there is no Space that way. Read or list windows afterwards to see where you are.

## Keys for the whole Mac

`press_key`, `hotkey` and `type_text` go to one application, so system shortcuts never see them. `system_key` presses keys the way the person's keyboard does, and asks for full control of the chat first unless it has it:

- `keys`: a combination on the real keyboard, which system shortcuts see and the front application gets otherwise. For example `["cmd", "space"]`, `["cmd", "tab"]`, `["cmd", "shift", "4"]`.
- `special`: one of the keyboard's special keys: brightness, volume, mute, media and the keyboard light.

## What DSH asks about first

DSH asks for every permission of computer use itself, on a card in the chat, when you call the tool that needs it: an application, the real pointer, full control, parking, the whole screen, Python in Blender and the actions below. The card also comes in a chat whose other approval prompts are disabled, such as one with Full access. So never use `ask_user_question` for a permission, or because you expect a tool to be refused or turned off: call the tool and go by the answer.

DSH asks the person before an action that empties the Trash, deletes files without it, locks the screen, logs out, restarts or shuts down, and before text is typed that runs a downloaded script, deletes whole folders or writes over a disk. It asks every time, also under full control. Do not ask them yourself first. When they refuse, nothing of that call was done: do not get there another way.

## Live View and the person

- The person can watch the window you work in and press **Take over** to use it themselves. While they control it, your actions there are refused with "A person is controlling this application": do not retry. When they hand it back, read the window again before acting; your earlier rows may be stale.
- **Stop**, or the stop shortcut, ends your actions at once, and with them full control and every grant.

## 3D

`model_3d`, where it is offered, makes and changes 3D models: it runs Python in Blender, and its pictures and mesh checks show what came out. Read the reference for the work first:

- [references/3d.md](references/3d.md): planning, building and checking any model.
- [references/3d-people.md](references/3d-people.md): faces, heads and people, sculpted with brush strokes.
- [references/3d-skin.md](references/3d-skin.md): turning a sculpt into a finished model with clean faces, a texture layout and painted skin.

The other tools work in the same window. Use clicks, `gesture` and `draw` there for what needs a real pointer, such as combing hair, for what the person wants to see done by hand, and for a Blender they already have open.

## Canvas applications

Some applications draw their working area themselves, so their controls are not in the accessibility tree. Blender is one: its menus, panels, viewport and file browser are pixels, and its Mac menu bar holds only a few items. Others are game engines, 3D, video and music applications.

- DSH adds a picture of such a window to every read, with the text on it. After an action you get a new picture when something changed, with the text that is new or has moved. Look at it before each step.
- `type_text` there sends each character as the key that types it, so a field the application opened for editing, such as a Blender number field, gets the text. Open the field first, for example with a double click, and end with `return`.
- They send each key and click to the area under the pointer. Before a shortcut such as `S` or `Shift+D`, move your pointer over the right area with `move_cursor`, check in the picture that it is the area you mean, then press. Your pointer stays there until you move, click, drag or scroll elsewhere, and the person's own pointer does not count. Work in the background: use `foreground` only when the picture shows that an action did nothing there.
- Prefer the application's own keyboard shortcuts when you know them, or its search: in Blender, `F3`, type the operator's name, `return`.
- Drag with `button: "middle"` and `modifier` to move a 3D view: in Blender, middle orbits, Shift with middle pans and Control with middle zooms.
- Open menus and dialogs one step at a time, and check the new picture before choosing an item.

### Checked batches

`run_steps` can tell only that a step was sent, not what it did there. A batch of several actions in a canvas application is refused unless every action step has a `look`, a check of the window's picture after it:

- `changed: true`: the picture, or its `region`, changed.
- `text`: text that must show, such as `Scale` in Blender's header after `S`.
- `no_text`: text that must not show, such as `Save As`.
- `region`: `{x, y, w, h}` in pixels of the window's picture, to check only that part.
- `timeout_ms`: how long to wait for the look to hold, up to 5000; default 1500.

DSH then runs the steps one at a time, checks each look, and stops at the first step or look that fails. You get one line a step, the pictures after the steps side by side, and the latest picture. Steps after a failure did not run: look at the picture before going on. A batch in any application can use `look`.

Move the pointer over the viewport with `move_cursor` first, then for example:

```json
{ "window_id": 70, "steps": [
  { "tool": "press_key", "args": { "key": "s" }, "look": { "text": "Scale" } },
  { "tool": "press_key", "args": { "key": "2" }, "look": { "changed": true } },
  { "tool": "press_key", "args": { "key": "return" }, "look": { "no_text": "Scale" } }
] }
```

## When an action keeps failing

After three failed actions in a row in one window, the error says so. Read that window with `get_window_state` and `picture: true`, look at it, and change the approach instead of repeating the same call.
