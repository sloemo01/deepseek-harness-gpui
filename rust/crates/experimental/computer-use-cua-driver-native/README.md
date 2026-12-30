# Native computer-use provider

English | [中文](README.zh.md)

This crate registers DSH's native computer-use tools and applies the chat's authorization before sending input to the [macOS helper](../../../computer-use/README.md). Keyboard aliases do not change which application or window receives input or whether it is sent in the background or foreground.

## Keyboard names

Modifier names are case-insensitive: `cmd`/`command`, `option`/`alt`/`opt`, `ctrl`/`control`, and `shift`. `press_key`, `hotkey`, and `gesture` also accept `fn`. The pointer tools `click` and `drag` take the four modifiers without `fn`.

`press_key` and `hotkey` accept names such as `Enter`/`Return`, `Escape`/`Esc`, `Backspace`/`Delete`, `ForwardDelete`/`Del`, `Page_Down`, `Left_Arrow`, `CapsLock`, and `F1` through `F12`. Keypad names such as `KP_5`, `Keypad5`, and `Numpad5` select the number pad, not the main number row; `NumpadEnter` is distinct from `Return`.

In a chord, `plus` and `+` both mean Shift with the base `=` key, and `minus` means `-`. Other shifted US symbols, such as `!` and `?`, also add Shift to their base keys. To hold or release a key in `gesture`, use the base key with the desired modifiers instead, such as `=` with `shift`; a raw transition never adds another key. Use `Backspace` for backward deletion in a gesture; raw `Delete` is forward delete, as in Live View.
