# 原生电脑操作提供方

[English](README.md) | 中文

此 crate 注册 DSH 的原生电脑操作工具，并在将输入交给 [macOS 辅助程序](../../../computer-use/README.md) 前检查当前对话的授权。按键别名不会改变接收输入的应用或窗口，也不会改变前台或后台发送方式。

## 按键名称

修饰键名称不区分大小写：`cmd`/`command`、`option`/`alt`/`opt`、`ctrl`/`control` 和 `shift`。`press_key`、`hotkey` 和 `gesture` 还接受 `fn`。指针工具 `click` 和 `drag` 只接受前四种修饰键。

`press_key` 和 `hotkey` 接受 `Enter`/`Return`、`Escape`/`Esc`、`Backspace`/`Delete`、`ForwardDelete`/`Del`、`Page_Down`、`Left_Arrow`、`CapsLock` 以及 `F1` 至 `F12` 等名称。`KP_5`、`Keypad5` 和 `Numpad5` 指数字小键盘，而非键盘上方的数字行；`NumpadEnter` 与 `Return` 是不同的键。

在组合键中，`plus` 和 `+` 都表示按住 Shift 按下 `=` 键，`minus` 表示 `-`。`!`、`?` 等其他美式键盘上的上档符号也会为对应的键加上 Shift。在 `gesture` 中按住或松开按键时，请直接指定按键和所需的修饰键，例如 `=` 和 `shift`；单个按键事件不会自动补上另一个键。在手势中使用 `Backspace` 向后删除；和实时视图一样，`Delete` 表示向前删除。
