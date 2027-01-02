# Native computer-use provider

English | [中文](README.zh.md)

This crate registers DSH's native computer-use tools and applies the chat's authorization before sending input to the [macOS helper](../../../computer-use/README.md). Keyboard aliases do not change which application or window receives input or whether it is sent in the background or foreground.

## Keyboard names

Modifier names are case-insensitive: `cmd`/`command`, `option`/`alt`/`opt`, `ctrl`/`control`, and `shift`. `press_key`, `hotkey`, and `gesture` also accept `fn`. The pointer tools `click` and `drag` take the four modifiers without `fn`.

`press_key` and `hotkey` accept names such as `Enter`/`Return`, `Escape`/`Esc`, `Backspace`/`Delete`, `ForwardDelete`/`Del`, `Page_Down`, `Left_Arrow`, `CapsLock`, and `F1` through `F20`. `right_shift`, `right_option`, `right_ctrl` and `right_cmd` are the modifier keys on the right. Keypad names such as `KP_5`, `Keypad5`, and `Numpad5` select the number pad, not the main number row; `NumpadEnter` is distinct from `Return`.

In a chord, `plus` and `+` both mean Shift with the base `=` key, and `minus` means `-`. Other shifted US symbols, such as `!` and `?`, also add Shift to their base keys. To hold or release a key in `gesture`, use the base key with the desired modifiers instead, such as `=` with `shift`; a raw transition never adds another key. Use `Backspace` for backward deletion in a gesture; raw `Delete` is forward delete, as in Live View.

## Control Center

The tools take "Control Center" like an application name, with the same question for access. Opening it presses its menu bar item in the background, so a menu bar without that item has none to open. The panel closes when the person clicks elsewhere, which the next action reports, and DSH closes it when the turn ends or is stopped. The action `show details` opens the details of a control, and `hide details` leads back to all controls.

Finder often runs without a window. Reading it then opens the home folder.

Reading an application without naming a window reads the one in front. A window without a title in which nothing can be pressed gives way to the one behind it: tips, such as Calculator's, are windows of their own. Dialogs have buttons and stay first, and the answer names the window that was passed over.

## Desktop, Dock and screen

`get_window_state` also takes `Desktop` and `Dock`, parts of Finder and of the Dock's process that macOS gives no window in accessibility. They need the access of that application, and their window is never counted among Finder's. `Screen` returns a picture of every display without DSH's windows and without those of applications set to Always deny. The person is asked once per chat, or not at all under full control (`src/provider/places.rs`).

## Questions to the person

Every permission is asked about by DSH itself, when the model calls the tool that needs it. The ids of these questions start with `cua-` and their intent is an approval, so the chat shows them as its permission card (`cua_authorize/approval.rs` in the app), also where the chat's other approval prompts are off. `src/access.rs` has them: access to an application, the real pointer, full control, parking, the screen, Python in Blender and the actions below.

## Parking

`park_window` moves a window, also a minimized one, onto a hidden display that the helper creates, after the person allowed it; they are asked each time. The display touches the person's screens in one corner only, so the pointer doesn't slip onto it. The window goes back when the turn ends, when the person presses Stop and when the helper exits. `DSH_DESKTOP_CONTROL=-park` takes the tool away.

## Actions that are asked about every time

`src/risky.rs` recognizes shortcuts and menu items that empty the Trash, delete files at once, lock the screen, log out, restart or shut down, and typed command lines that run a download, delete whole folders or write over a disk. DSH asks before each, also under full control, and sends nothing of the call when the person refuses. Menu items are recognized by their English names; macOS itself asks before most of them.

## Drawing

`draw` sends up to 400 strokes of a pen or mouse in one call, at most two minutes of them. A stroke is SVG path data or a curve through points; `box` drags across a rectangle for a shape tool, and `corners` clicks the corners of a closed shape and then the first one again, beginning at another corner when the shape before was closed at the first. The helper sends a position every 8 ms and slows down in tight bends, as a hand does. Pressure, tilt and rotation reach the application as those of a drawing tablet, also in the background.

With `canvas`, positions are units of the canvas instead of pixels of the window's picture. DSH puts the given place on the canvas's visible edges, remembers it for that window and chat, and compares pictures of the window to find it again after a zoom, a scroll or a resize. When it cannot tell where the canvas is, it sends nothing. The agent then reads the window again and gives the canvas for that picture. On a whiteboard, where the canvas has no visible edge, the canvas stays where it is while what it shows is in place in every part of it, whatever changes beside it; an empty part does as long as most of what surrounds it does.

The first stroke of several goes alone. DSH sends the rest once the window's picture shows a mark along it, unless `check` is false. The result names the strokes without a visible mark and says when the view moved during the call.

While strokes are drawn, the helper looks at the window up to 60 times a second and corrects the points that are still to come, without waiting for the model. It follows a canvas that moves, and stops before a stroke that would leave the window with it. After the first stroke along a still canvas it knows how far the brush trails the pen, as with smoothing, and leads the pen by that much. When the view changes in another way, such as a zoom, the rest waits until DSH has found the canvas again; when it cannot, the call ends and says how many strokes are drawn. Strokes that need no correction go exactly where they were planned. The pictures stay on the Mac and are not kept.

A step of `run_steps` takes `if`, which skips it unless a check holds, `until` and `times`, which repeat it, `each`, which runs it on every element with its role and name or on those in a given state, and `read`, which returns the window's rows with a text as they are after it. The `expect` of a repeated step is checked once, after its last run. `launch_app` answers with the window it opened, read as `get_window_state` reads it, and an action sent with `picture: false` still returns a picture when the window's rows show no change.

With `ahead`, the call answers once the first stroke shows and the rest is drawn while the agent plans. `run_steps`, `gesture` and `model_3d` take it too: they answer after 300 ms unless they are done by then. One such call of a chat goes on at a time: the chat's next computer use call waits for it and begins with its result. When it failed, or a message of the person ended it early, a call that would act is not sent; a read says so and goes on. The work keeps the permission checks of its call and ends when the person stops it, takes over or withdraws the application, and when the turn ends. It draws in the background only.

`closeup` in `draw` names the part of the window the result shows. The tool `closeup` returns a part of the window at the screen's own size, with rulers in units of the canvas or in pixels of the window's picture, and the colours at given points. It comes from the helper; when the helper cannot take it, DSH cuts it out of the window's picture.

Drawing needs Screen Recording. DSH takes the pictures it compares itself; the model gets only the one in the result.

## Modelling in Blender

`model_3d` runs the agent's Python in a Blender that DSH opens for the chat in the background. It is offered when Blender is in an Applications folder. Code can also read and change files, so DSH asks once per chat, apart from the question for Blender's window. A call returns what the code printed or its error, the objects with sizes and mesh faults, and pictures from the named views. It ends after five minutes or when the person stops it; what the code did before stays.

The bridge (`src/modelling/bridge.py`) connects to a socket in DSH's own folder on which only DSH listens, so no other program can send code to it. Its helpers draw strokes of Blender's own sculpt and paint brushes with size and pressure, join solids into one soft mesh, and give a sculpt clean faces, a texture layout and painted maps. Hair and grease pencil brushes take no strokes from code and need the pointer in Blender's window.
