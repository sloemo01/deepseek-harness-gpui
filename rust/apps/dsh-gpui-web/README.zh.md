# dsh-gpui-web

[English](README.md) | 中文

DSH GPUI 客户端的浏览器构建。在 `wasm32-unknown-unknown` 上，库会把 gpui 的 Web 后端（`rust/vendor/gpui_platform/src/web`）启动到一个 `<canvas id="dsh-gpui">` 中；在原生目标上它为空。设计、依赖裁剪图与里程碑见 [`rust/vendor/GPUI-WASM-PLAN.md`](../../vendor/GPUI-WASM-PLAN.md)。

在此 crate 达到对等之前，Leptos 客户端（`apps/web`、`crates/client/web`）仍是交付的浏览器客户端。

## 目录

- [构建](#build)与[对 dsh-web 运行](#run-against-dsh-web)
- [冒烟测试](#smoke-test)与[测量数据](#measurements)
- [客户端功能](#client-features)：composer 菜单、侧栏、工作区、设置、文件、终端、浏览器
- [全局面板](#global-panels)：回收站、选择模式、插件、自动化、轨迹、账户
- [PTC 冒烟测试](#ptc-smoke-test)
- [与原始客户端的对等](#parity-with-the-original-client)
- [机密](#secrets)
- [故障排查](#troubleshooting)

## 构建

需要 `wasm32-unknown-unknown` 目标，以及与 `rust/Cargo.lock` 中 `wasm-bindgen` 版本匹配的 `wasm-bindgen` CLI（或用 `WASM_BINDGEN` 指向一个）。

```bash
cargo run -p dsh-gpui-web --bin dsh-gpui-web-build -- --profile dev
```

构建器编译到 `rust/target/wasm`，并把 `index.html`、`gpui.css`、wasm-bindgen 胶水和 wasm 模块写入 `<dist>/gpui/`，其中 `<dist>` 默认为 `DSH_WEB_DIST` 或 `apps/web/dist`。产物不含任何手写 JavaScript；胶水代码会自行启动模块。

hero 使用共享的 GPUI 主题、语言环境、工作区 chip、agent 预设席位与 composer。浏览器在共享的 Montserrat 字体外，还注册了随附的 Inter Latin 400/500/600 与 JetBrains Mono Latin 400 字体（Fontsource 5.2.8，OFL）。四个压缩资源共 93,556 字节。

## 对 dsh-web 运行

构建两个 dist 入口，并从 Rust 工作区启动后端。

```bash
CARGO_TARGET_DIR="$PWD/target/wasm" cargo run -p dsh-app-web --bin dsh-web-build -- --profile dev
cargo run -p dsh-gpui-web --bin dsh-gpui-web-build -- --profile dev
cargo build -p dsh-app-web --bin dsh-web
target/debug/dsh-web --port 3080
```

先打开 `dsh-web` 打印的携带 token 的 URL 以建立登录 cookie，然后在同一源上访问 `http://127.0.0.1:3080/gpui/`。hero 通过 `agentPresets/list` 读取预设，并经远程 mux 跟随 `workspace/follow` 与 `$events`。

## 冒烟测试

把启动器 URL 放入私有文件，用 `--entry-url-file` 传入。

```bash
node apps/dsh-gpui-web/smoke/smoke.mjs --url http://127.0.0.1:3080/gpui/ \
  --entry-url-file /tmp/dsh-entry-url --frames 300 --screenshot /tmp/gpui.png
```

冒烟测试等待 Host 事件流、工作区基线、预设名册与首次绘制。然后它执行预热重绘，等待 wasm 线性内存在间隔 500 毫秒的三个采样中保持不变，驱动指定次数的重绘，并报告启动时、首次绘制后、稳定后以及稳态下的线性内存与 GPU 计数器。首次绘制与稳定采样之间的增长报告为 `warmupGrowthBytes`；默认情况下，门禁在页面错误、掉帧或稳定采样之后仍有任何线性内存增长时失败。当 Playwright 自带的浏览器不可用时，用 `--chromium` 指定 Chromium 可执行文件。

## 测量数据

里程碑 1 启动面（动画四边形在每帧渲染时请求帧），无头 Chromium 1280×800、设备像素比 1：

| 测量项 | Release（字节） | Dev（字节） |
| --- | --- | --- |
| 启动时线性内存 | 6,946,816 | 7,405,568 |
| 首次绘制后线性内存 | 6,946,816 | 7,405,568 |
| 约 300 帧后续动画帧后线性内存 | 6,946,816 | 7,405,568 |
| 稳态增长 | 0 | 0 |
| GPU 实例缓冲 | 8,192 | 8,192 |
| 每帧上传的实例字节 | 1,264 | 1,264 |
| wasm 模块（无 wasm-opt） | 4,135,874 | 47,867,598 |

里程碑 2 主页 hero，dev profile，1280×800、设备像素比 1。浏览器使用无头 Chromium 156 与 SwiftShader，已认证的 `dsh-web` 连接，工作区通过 Host API 创建。Linux 原生对照使用 Xvfb 上的 `dsh-gpui` 与 lavapipe，在未连接桌面 Host 的桌面 shell 中显示空白会话 hero。

| 测量项 | 字节 |
| --- | ---: |
| 启动时浏览器线性内存 | 16,908,288 |
| hero 加载后浏览器线性内存 | 16,908,288 |
| 再过 300 次重绘后浏览器线性内存 | 16,908,288 |
| 浏览器稳态增长 | 0 |
| GPU 实例缓冲 | 16,384 |
| GPU 图集纹理 | 1,048,576 |
| GPU 中间路径目标 | 0 |
| 浏览器线性内存加受跟踪的渲染器 GPU 分配 | 17,973,248 |
| Linux 原生进程 RSS | 190,824,448 |
| GPUI wasm 模块（无 wasm-opt） | 59,214,958 |

GPU 计数器覆盖 GPUI 渲染器跟踪的分配。浏览器数值不含 Chromium 进程与合成器的占用。原生 RSS 为 `VmRSS` 采样，由 KiB 换算为字节。

### 文本与图集验证

在已认证的冒烟命令中加 `--text true`，可渲染文本夹具、搅动字形图集、比对恢复的文本像素，并对 32 行表面重绘 300 帧。Linux 参照使用相同的文本与字体文件。

```bash
cargo build -p dsh-gpui-web --features native-text-fixture --example dsh-gpui-web-text-native
target/debug/examples/dsh-gpui-web-text-native
```

在 1280×800、设备像素比 1 下，参照练习了拉丁字距、连字、显式分解的尖音符以及三种字重下的分数位置。以 50% 亮度测量的五个墨水矩形在每条边的一个像素内匹配。五条底边全部匹配。两个光栅化器产生的抗锯齿覆盖率略有不同。

| 测量项 | 字节 |
| --- | ---: |
| 图集压力前浏览器线性内存 | 16,908,288 |
| 图集压力后浏览器线性内存 | 19,070,976 |
| 300 次文本密集重绘后浏览器线性内存 | 19,070,976 |
| 文本密集稳态增长 | 0 |
| 压力后的单色 GPU 图集 | 4,194,304 |
| 文本密集重绘期间的 GPU 实例缓冲 | 266,240 |
| 渲染器实例与路径暂存容量 | 5,896 |

测试逐出了 5,138 个瓦片。重新打包后，参照裁剪区中有五个像素在一个 8 位通道上变化了一级。稳态 GPU 与渲染器暂存分配保持恒定。

### Composer 轮次

GPUI shell 用 `session/create` 创建会话，等待初始 `session/follow` 快照，然后用 `session/prompt` 提交。它从有界会话投影渲染用户与助手文本，并在助手增量到达时显示。

构建好 dist 后，从 `rust/` 运行免密钥浏览器测试：

```bash
cargo build -p dsh-app-web --bin dsh-web
cargo build -p dsh-gpui-web --features composer-e2e --bin dsh-gpui-web-llm-mock
node apps/dsh-gpui-web/smoke/composer-e2e.mjs --screenshot /tmp/gpui-turn.png
```

测试以隔离的 profile 和仓库的 mock LLM 服务器启动 `dsh-web`。它点击 composer、键入、提交一次 IME 组合、通过 Chromium 剪贴板粘贴、失焦再聚焦编辑器，并用 Enter 提交。它检查线上的确切 prompt，验证助手文本在轮次完成前绘制，检查完成的 7,305 字节回复，并用滚轮滚动转录。

| 测量项 | 轮次前（字节） | 流式期间（字节） | 轮次与滚动后（字节） |
| --- | ---: | ---: | ---: |
| Wasm 线性内存 | 16,908,288 | 16,908,288 | 23,396,352 |
| GPU 实例缓冲 | 16,384 | 40,960 | 532,480 |
| GPU 图集纹理 | 1,048,576 | 1,048,576 | 1,048,576 |
| GPU 中间路径目标 | 0 | 0 | 0 |
| Wasm 线性内存加受跟踪的渲染器 GPU 分配 | 17,973,248 | 17,997,824 | 24,977,408 |

线性内存在这一轮中增长了 6,488,064 字节。图集保持为一张 1,048,576 字节的单色纹理。

#### 重复轮次

免密钥测试默认在同一会话中进行十轮。用 `--turns 40` 做更长的运行，用 `--color-scheme light|dark` 设置浏览器的 `prefers-color-scheme`。mock 重复同一段流式回答，每轮验证 prompt 与累积的助手字节数。测试在要求第 3 轮之后线性内存零额外增长之前，把每轮的 WASM 与渲染器分配打印到 stderr。

转录通过 GPUI 的变高 `ListState` 渲染，带有 512 像素的过度绘制，因此只有靠近视口的行会被布局与绘制。变化的行会被重新测量。滚动锚点在其行存活于变化时保持偏移。

在 Linux 无头 Chromium 158 与 SwiftShader 上，40 轮运行在两种主题下都保留了 292,200 字节助手文本。每种主题在第 2 轮达到分配器高水位，并保持到第 40 轮：

| 测量项 | 浅色（字节） | 深色（字节） |
| --- | ---: | ---: |
| 第一轮前 WASM 线性内存 | 18,022,400 | 18,022,400 |
| 第 1 轮后 WASM 线性内存 | 21,495,808 | 21,037,056 |
| 第 2 至 40 轮 WASM 线性内存 | 22,216,704 | 21,757,952 |
| 第 40 轮 GPU 实例缓冲 | 532,480 | 536,576 |
| 第 40 轮 GPU 图集纹理 | 1,048,576 | 1,048,576 |
| 第 40 轮渲染器暂存容量 | 5,608 | 5,608 |

两种分配模式曾间歇性地破坏此门禁。GPUI 的 `#[stacksafe]` 布局递归在 wasm32 上为每个最外层调用分配 2 MiB 栈段，场景的稳定排序每帧为每个原语列表分配一半大小的暂存缓冲。小型长寿命分配落入被释放的块中，因此后续请求需要新的线性内存：在不可预测的某轮增长 2,162,688 字节，或在一次深色运行第 24 轮增长 327,680 字节。客户端分配器现在保留一个释放的栈段以供复用，Web 场景就地排序。

之前急切渲染转录的同一深色运行未通过门禁：线性内存在第 2 轮为 22,282,240 字节，到第 33 轮达到 24,444,928 字节，因为每一帧都布局了所有保留的行。

## 客户端功能

每个小节注明拥有该功能的源文件以及检验它的冒烟标志。

### Composer 菜单

在会话中输入 `/` 会在 composer 上方打开 oracle 命令菜单。Add 列出 File、Goal、Plan 与 Feedback；Commands 列出 Compact、Permission、Model 与 Export；Skills 列出 Host 技能目录。Host 行来自 `commands/list` 与 `skills/list`；File 与 Model 是客户端行。查询过滤行，方向键与 Enter 选择，Escape 解散菜单直到草稿变化。带输入的命令（如 `/goal`）会被认作链接色的 token，其参数提示以内联幽灵文本显示；此时 Enter 通过 `commands/execute` 发送该行。无参数命令立即执行。技能插入 `/name `。`+` 按钮打开同一菜单，但不含技能。

输入 `@` 通过 `workspaceFiles/list` 列出一个工作区目录，文件夹在前，随后是其他列出的会话。Tab 或行箭头进入文件夹，头部面包屑返回上级。文件或文件夹插入 `@path` 提及，会话插入规范的 `@[title](dsh-session:…)` 提及。Rust Host 既不导出 `fileReferences/list` 也不导出 `sessionReferenceResolver/candidates`，因此客户端自行过滤目录列表与会话列表。

免密钥测试输入 `/`，检查至少打开八行，过滤到 Compact，用 Escape 解散，重新打开，并通过 `commands/execute` 运行 `/compact`。

### 会话侧栏

在转录上拖动以选择文本，双击选词、三击选行；Cmd+C 或 Ctrl+C 复制。在展开的工作组中滚动跳转后按 Shift 点击，复制前会补齐选区内未绘制的工作项。从未绘制过的完整转录行仍可能不在副本中。

会话运行时，新到的步骤会复用未变动的转录行和面板。外观或语言等全局变化仍会重绘。打开的工具卡片和正在收起的行仍会随转录重绘，以释放不再使用的内容。

展开的大型工作组保留滚动条的完整范围，但只绘制可见区域附近的工作项。运行中的组会跟随最新一项，直到用户向上滚动。视口上方的内容高度变化时，当前顶部的工作项保持在原位。

使用滚轮滚动桌面会话侧栏、工作组、工具卡片或菜单时，只重绘该滚动区域，不重新构建静止的转录和其他面板。拖动滚动条滑块时，其他面板也保持不变。

拖动右侧分栏的分隔条时，分隔条跟随指针，不重新构建静止的转录或侧栏。松开分隔条不会发布空的转录引用更新。

滚动或翻页查看草稿附件时，只更新输入框，不重新构建静止的面板。附件卡片滑过指针时，卡片按钮仍会淡入或淡出。

对话的轮次导轨独立于转录滚动。导轨到达端点后，继续向外滚动不会改变其位置。

拖动思考强度滑块时，滑块和动画会持续移动，不会重新构建静止的面板。松开滑块后才会应用选定的强度。

转录达到窗口上限并移除较早的行时，需要重新布局的相邻行会一起测量。不同变化范围之间的行会保留已有测量结果。

新到的步骤和流式回复可以只更新已建立的最后一轮对话，无须重新构建已完成的轮次。历史记录变化或事件可能影响较早的轮次时，将重新生成完整转录。

窗口以每个会话 32 MiB 为已加载历史文本的目标。需要释放大量不在视野内的工具结果正文时，窗口会分帧处理，保留标题及顺序；打开结果时重新加载原始事件。可见或打开的卡片以及会话所需的输入和结果优先保留。

Sessions 控件从 Host 加载最近 128 个会话。选择 New session 返回 hero，或选择一个已保存的会话恢复其转录。浏览器保持一条活跃的会话 follow 流。用 `--sessions true` 运行免密钥测试以验证两条路径。

转录左侧为每一轮以及该轮中后来送达的人类消息显示标记。扣除右侧面板占用的宽度后，文字旁有足够空间才会显示标记。悬停可查看消息和最后一条已确定的回复。点击较早的标记会加载中间的历史，并定位到那条消息，而不是只定位到所在的轮次。待发送的消息在送达后才出现标记。使用旧版 Host 时，额外的标记只覆盖窗口中已经加载的消息。

编辑行在一行中列出文件路径，放不下时只在末尾显示一个省略号。行尾仍显示大小和变更行数。编辑完成后，只有可打开文件名的可见部分带下划线并可点击；点击逗号或行内空白处仍会展开或收起编辑详情。

新打开的会话尚未读到自己的访问模式时，消息框保留上一个访问标签。读到会话的模式时立即替换，文字不滑动。暂时保留的标签不会勾选菜单选项或改变会话权限。读取失败后隐藏按钮，直到之后读取成功。

加载已保存的会话时，模型和推理强度也保留上次显示的模型，不重新使用目录默认值。读到会话的设置后直接替换，文字不在会话之间滑动。较晚出现的计划、代理模式、绘图笔和 Codex 控件会逐帧腾出空间；宽度足够时，选择不同模型不会移动左侧的主要控件。

### 工作区切换

从 hero chip 选择工作区。所选工作区限定侧栏历史的范围，并为下一个会话提供 `workspaceId`。用 `--workspaces true --sessions true` 检验工作区选择器，并用 mock 从所选工作区恢复一个会话。

Linux 工作区与侧栏运行在该轮之后以及重新打开转录之后使用了 21,233,664 字节 WASM 内存。渲染器在两个采样中都使用了 532,480 字节 GPU 缓冲、1,048,576 字节图集纹理与 3,052 字节暂存容量。

### 设置

设置模态框从 Host 读取 profile 的外观偏好，并用命名空间修订写入 Light、Dark 或 System。浏览器在启动时从 Host 重新加载偏好。在免密钥运行中加 `--settings true` 以验证写入、Escape 解散以及跨页面重载的持久化。

在 Linux 上，应用 Dark 时 WASM 线性内存保持为 21,233,664 字节。渲染器使用了 532,480 字节 GPU 缓冲、1,048,576 字节图集纹理与 3,088 字节暂存容量。

### 文件与预览面板

Files 页面用 Host 上的 ripgrep 搜索整个工作区。`dsh-web` 在自身旁边查找可执行文件——`dsh-web-rg`、`rg` 或 `resources/ripgrep/rg`——绝不使用 `PATH` 中的。从 `@vscode/ripgrep-<platform>` 包复制一个；没有它，页面会报告搜索失败。

选中会话时，Files 打开该会话的工作区目录。打开文件夹就地列出，或打开文件查看。页面最多绘制 2,000 行。文件预览的文件夹按钮在文件旁显示同一棵树；拖动其左缘调整大小。方向键在搜索框与行之间移动，打开的文件夹在磁盘上变化时树会重新加载。文件每次加载 400 行；Load more 取下一部分。PNG、JPEG、GIF、WebP、BMP、ICO 与 SVG 文件在带缩放和平移的图像查看器中打开；GIF 显示第一帧。关闭面板会释放两者。Host 从会话 ID 解析文件范围。

文件以渲染的 Markdown、带行号的高亮代码或纯文本打开。查看器菜单在适合该文件的几种之间切换；头部还有行折行、重新加载与文件树。在转录中点击文件打开同一预览。前导 YAML front matter 显示为字段框。HTML 文件在沙盒框架中运行，服务器将其托管在 `/preview/html/` 下并使用其自身的内容安全策略，连同它们引用的本地样式与脚本；开发者工具关闭时，框架显示不含脚本的页面。服务器绘制 PDF 页面（`/api/workspace-file.pdf`），客户端保留靠近可见部分的图片；其文本不可选择。XLSX、XLS、CSV 与 TSV 文件在带工作表标签、冻结窗格、缩放与复制的只读网格中打开；公式显示其保存的结果。Word 与 PowerPoint 文件尚无查看器。

文件在 Host 上变化时会自动重新读取；消失的文件在带有 Reload 的横条下保留其内容。无法读取或显示的文件会说明原因。当 Host 有桌面时，头部按钮在其默认应用中打开文件，其菜单列出其他应用与文件管理器（`session/workspacePathApplications`、`session/openWorkspacePath`）。

```bash
node apps/dsh-gpui-web/smoke/composer-e2e.mjs --sessions true --workspaces true --settings true --panels true
```

Linux 面板测试打开了一个目录和一个 40 字节文本预览。稳定后的转录、Files 与 Preview 采样各自测得 21,233,664 字节 WASM 线性内存、532,480 字节 GPU 缓冲、1,048,576 字节图集纹理与 3,088 字节渲染器暂存容量。

### 终端

起始页的 **New terminal** 卡片与 `Control+backtick` 打开终端标签页（`src/app/terminal.rs`）；卡片标题旁的箭头选择 shell。面板用与原生客户端共享的 `TerminalEmulator` 模拟屏幕，并持有两条 `remote.mux` 流：`terminal/retain` 为此窗口保留进程，`terminal/attach` 向下传输输出、向上传输编号的输入。连接丢失后，它从完整快照重新挂接，绝不重放先前的输入。关闭标签页结束进程。双击标签页重命名其终端。

### 浏览器

右侧栏的布局按会话保存在浏览器存储中（`src/app/panels/store.rs`，键 `dsh.sidebar-right.gpui.v1.<session>`），因此重载会恢复打开的标签页、分栏、浮动面板、浏览器地址以及 Host 仍在运行的终端。Plan 与 compaction 标签页不保留。新会话尚不存在时，文件与终端使用 `workspace:<workspaceId>` 范围，Host 仅为已注册的工作区解析它。

会话的聊天可以留在右侧栏标签页中（`src/app/side_chat.rs`）：在会话面板中对子代理使用 "Open in sidebar"，或把会话行从左侧栏拖到右侧。该标签页持有第二个 `Hero`，只绘制聊天列；从中打开的文件、diff、链接与其他会话进入窗口自己的 `Hero`。窗口快捷键留在主聊天。子代理的消息框接受图片，但不接受其他文件、命令或引用，也没有模型菜单；其图片随 `subagents/prompt` 内部传输。

Word 与 PowerPoint 文件以 PDF 页面显示。打开 Office 预览时，Host 先在其可执行文件旁的 `dsh-web-office` 中查找原生辅助程序的 `prebuilds.json`。独立运行 `dsh-web` 时，可以把引擎包复制或通过符号链接放到这里。如果这里没有有效的清单，Host 会查找 `$DSH_RUNTIME_DIR/node_modules/@deepseek-ai/libreoffice-kit-<platform>`。已安装的 macOS 应用将 `DSH_RUNTIME_DIR` 设为应用包内的 Resources 目录。两个位置都没有有效清单时，预览会提示 Office 预览不可用。文档指定但无已安装字体提供的字体（`apps/web/src/office_fonts.rs`）会被替换为已安装的近亲，并列在预览工具栏的警告按钮下。

起始页的 **Browser** 卡片与 `Option+Command+T` 打开浏览器标签页（`src/app/browser.rs`）。导航、地址验证与历史来自 `dsh-client-ui-sidebar-browser`；页面是放置在画布上方的沙盒 iframe。每一帧，面板把 iframe 移动到其视口，并用 `clip-path` 裁掉 GPUI 在前方绘制的阻挡鼠标的元素与提示（`Window::occlusions_above`）。切换标签页或会话会隐藏 iframe 并保留其文档。Host 的 `frame-src http: https:` 策略允许这些页面，禁止内嵌的站点保持空白。浏览器重载后页面不恢复。

### 相对 oracle 的已知差距

- 审批、提问、计划评审、todo、goal、计划 chip 与反馈卡片遵循 oracle 源码，但尚未与 oracle 实际截图比对。`composer-e2e.mjs` 只断言普通轮次后 `cards` 计数器保持不动。
- 点击已编辑文件卡片或文件行，会在右侧栏以纯 `+`/`-` 行打开该文件的轮次 diff（`workspaceChanges/diff`）。没有分栏视图，也没有悬停预览。冒烟未检验 diff 与计划标签页。
- "View full plan" 在侧栏标签页中打开计划 Markdown。
- `composer-e2e.mjs --turns 3` 与 `--turns 40`（浅色与深色）通过。一次较早的深色运行未通过线性内存增长检查，三次重跑通过，因此该门禁间歇性不稳定。

## 全局面板

会话与工作区通过拖动行重新排序。会话在其组内移动，置顶的在彼此之间移动，第一次移动会把视图切换为手动顺序。该顺序与视图选项一起保存在浏览器中（`src/app/session_order.rs`，键 `dsh.workspace.view.v5`）。工作区通过 `workspace/insertBefore` 在同一父级的工作区之间移动，因此 Host 保持其位置。双击会话标题重命名。

原始客户端没有的功能：会话回收站、带批量归档与批量删除的选择模式，以及行菜单和头部 `…` 菜单中的 Delete session。

Delete session（行菜单、头部菜单与选择栏）在注明保留期的确认后，把会话移入回收站。`session/delete` 与 `session/deleteMany` 停止会话、其子代理及其后台任务，然后把会话记录为已丢弃；其日志、工作区条目与顺序保留，并从每个列表中消失。toast 提供 Undo，调用 `session/restoreMany`。侧栏中的回收站行（`src/app/trash.rs`）显示已丢弃会话的数量并打开回收站页面：标题、来自 `session/trashList` 的保留期，以及每个会话一行——含其工作区、删除时间与剩余天数。行有复选框（Shift-click 选择范围），悬停时有 Restore 与 Delete forever，全选栏对所选项有 Restore 与 Delete forever，未选择时有 Restore all 与 Empty trash。Escape 清除选择；Delete 或 Backspace 请求永久删除所选项。Delete forever、Empty trash 与自动清除调用 `session/purge` 或 `session/purgeMany`，它们移除会话及其子代理的日志、其计划行、溢出文件与终端，然后移除不再有任何日志引用的附件对象。fork、其他会话与工作区文件保留。Host 在启动时与每天一次清除丢弃时间超过 `DSH_TRASH_RETENTION_DAYS`（默认 30）的会话，并保留比 `DSH_ATTACHMENT_SWEEP_GRACE_SECONDS`（默认 86400）更年轻的无引用附件对象。

清除对仍在运行的工作是安全的。已丢弃的会话及其下的每个子代理会以 `session/trashed` 拒绝 `session/prompt`、`session/selectModel`、`session/updateQueue`、`session/fork` 与 `subagents/prompt`，因此仍显示它的客户端无法重启其代理。清除停止会话树，然后先于父级删除子代理，并在删除根之前重新读取树，因此在清除期间创建的子代理也会被移除。写入者仍在关闭的日志会带退避重试；被迟到的写入重新创建的日志会再次删除。回收站条目最后删除，因此被失败或崩溃中断的清除会把会话留在回收站，下一次清除将其完成。原始客户端完全不能删除会话。

选择模式（视图菜单，Select sessions）在侧栏中勾选会话；其栏有带计数的全选复选框、Archive 或 Unarchive、Delete（到回收站）与关闭。

发送的消息立即出现在转录中并离开 composer。当会话日志或引导收件箱持有相同请求 id 的消息时，本地副本消失。如果 Host 拒绝请求，文本返回到 composer，位于此后输入的任何内容之上。已提交的提问卡片留下一个气泡，含每个问题及其答案。引导的消息作为气泡等待在运行状态之下，直到 agent 读取它们。Stop 让引导与排队的消息继续等待；下一条消息启动读取它们的轮次。

侧栏的 Plugins 与 Automation tasks 行在主列打开整页面板（`src/app/pages.rs`）；打开会话返回对话。Plugins 页面（`src/app/plugins_page.rs`）在 `pluginManager/*`、`pluginInventory/list`、`settings/describe` 与 `settings/mutate` 之上运行共享的插件管理器 reducer 与页面。Automation tasks 页面（`src/app/automation_page.rs`）读取 `schedule/catalog`，写入 `schedule/create`、`schedule/edit`、`schedule/run`、`schedule/deleteInactive` 与 `schedule/history`。`window.dshGpui.pages()` 报告活跃面板、包与任务计数以及打开的菜单行。

自动化编辑器（`src/app/automation_page/editor.rs`）用 `ComposerInput` 实体填充共享的字段外壳——名称、指令与自定义规则，并通过 `render_task_editor_fields_with` 在被点击的触发器处打开选择、日期与时钟弹出层。弹出层悬挂在点击时的指针位置，而不是触发器的边界，其表面被压平到页面基底上。

轨迹标签页（`src/app/trajectory.rs`）承载来自 `dsh-client-ui-trajectory` 的 `TrajectoryView`：工具栏、时间线、台账与检查器。标签页打开时跟随会话本身。`src/app/trajectory_feed.rs` 通过 crate 的事件定义重放持久事件与实时的助手增量，至多每 80 毫秒一次，覆盖最近 400 条消息；更早的历史不加载。composer 浮在台账之上，其测量高度就是台账在末尾留出的空间。时长与 JSON 字符串折行以原始客户端的键持久化在本地存储中。在工具卡片上 Inspect 会打开对应该调用的标签页。

底部账户菜单的 Sign in 打开共享的 `AccountUi` 对话框（`src/app/account.rs`）。它驱动 `account/getState`、`account/startSignIn`、`account/cancelSignIn` 与 `account/signOut`，在尝试打开期间每秒轮询一次 `account/getState`，并在新标签页中打开授权 URL。头像、资料与余额读取以及 `$events` 账户流未接线。

`composer-e2e.mjs --pages true` 打开 Plugins 与 Automation tasks，并断言 `pluginInventory/list` 与 `schedule/catalog` 应答 ok。然后它驱动创建菜单、手动编辑器输入、每个弹出层、More 菜单、账户菜单以及 Sign in 对话框的 `account/startSignIn` 请求，断言每一步都重绘。加 `--debug-shots <dir>` 保存截图。

`failure-e2e.mjs` 对每个 Host 运行一组 mock 模型场景：带 `retry-after` 的 429 然后成功、流中断、重复 5xx、401、配额、上下文溢出与 max tokens。它断言 `retryRows`、`turnErrorRows` 与 `maxTokensRows` 计数器。最后一组场景杀死 Host 并在同一端口重启，断言 `connectionPill` 计数器出现并消失。页面以 `src/app/connection.rs` 中的退避重连（500 毫秒倍增到 10 秒，50-100% 抖动）。侧栏 pill 显示 Reconnecting，然后 Connected 两秒。重启的 Host 签发新的启动 token，因此脚本在期待恢复前重新登录。先运行 `cargo build -p dsh-gpui-web --features composer-e2e --bin dsh-gpui-web-llm-mock`；`--only <name>`、`--color-scheme dark` 与 `--debug-shots <dir>` 可缩小运行范围。

### 自定义提供方（NVIDIA NIM）

`dsh-web` 像 TypeScript Host 一样读取 profile 补丁层 `$DSH_HOME/profiles/web/cordis.patch.yml`，因此自定义 OpenAI 兼容提供方不需要改动代码。没有此条目时，`session/selectModel` 对 NIM 模型应答 `session/model-unavailable`，因为目录只列出 DeepSeek 提供方。下面的条目添加该提供方，且必须为 Host 进程设置 `NVIDIA_NIM_API_KEY`：

```yaml
- id: llm-pi-ai
  config:
    providers:
      nvidia:
        displayName: NVIDIA NIM
        apiKeyEnv: NVIDIA_NIM_API_KEY
        api: openai-completions
        baseURL: https://integrate.api.nvidia.com/v1
        models:
          - id: nvidia/nemotron-3.5-bolt-e4b
            name: Nemotron 3.5 Bolt E4B
            input: [text]
```

用 `provider: nvidia` 调用一次 `session/selectModel`，会把它保存为新会话的默认值。

### 已知差距

- Models：页面是共享的 `dsh-client-ui-settings-models` 部分。OAuth 登录卡片只对 Host 报告为支持 OAuth 的提供方出现。
- 远程连接：只显示访问地址与一次性登录二维码。配对请求、取消 ticket 与 ticket 过期未移植。
- 快捷键：对话框列出此客户端实现的命令（`src/app/shortcuts_web.rs` 中的 `COMMANDS`），因为 `dsh-client-shortcuts` 不为 wasm 构建。

## PTC 冒烟测试

`smoke/ptc-e2e.mjs` 对免密钥 mock 模型运行 `ptc` 预设。mock 的 `run_code_success` 行为（`--run-code-calls <n>`）发出一个 `run_code` 调用，其程序进行 `n` 个顺序的 `tools.bash` 子调用。测试断言持久的 `tool/ptc-dispatch-start` 与 `tool/ptc-dispatch` 事件（`<callId>:ptc:<n>` 子调用 id，按提交顺序的 settle 事件），并用 `--shots <dir>` 写出嵌套转录行的浅色或深色截图。

```bash
cargo build -p dsh-gpui-web --features composer-e2e --bin dsh-gpui-web-llm-mock
node apps/dsh-gpui-web/smoke/ptc-e2e.mjs --calls 3 --color-scheme dark --shots /tmp/ptc-shots
node apps/dsh-gpui-web/smoke/ptc-e2e.mjs --sandbox unavailable
```

默认运行设置 `DSH_PERMISSION_MODE=danger-full-access`。`--sandbox unavailable` 保持 `workspace-write` 默认值，并期待在没有 bubblewrap 或 Landlock 的主机上出现 `code run failed (sandbox-unavailable)`，与 TypeScript 执行器报告的失败相同。

## 与原始客户端的对等

TypeScript Web 客户端（`apps/cli` `web`，即 oracle）是布局、文案、动效与 Host 调用的参照。[`parity/README.md`](parity/README.zh.md) 描述了用相同输入驱动两个客户端并并排摆放截图的脚本；[`parity/KEYFRAMES.md`](parity/KEYFRAMES.md) 列出 oracle 的 CSS 动画。

一次典型的比对运行：

1. 启动 mock 模型：`node apps/dsh-gpui-web/parity/mock.cjs`（端口 3099）。
2. 给每个客户端自己的 `DSH_HOME`，其 `profiles/web/cordis.patch.yml` 添加一个 `mock` 提供方（`api: openai-completions`，`baseURL: http://127.0.0.1:3099/v1`，`contextWindow` 至少 16,000），并用 `agent-default-model` 选择它。
3. 在端口 3091 启动 oracle，输出到 `$PARITY_DIR/ref.log`；在端口 3092 启动 `dsh-web`，输出到 `$PARITY_DIR/lab.log`。
4. 对每个客户端运行相同操作：`node parity/wc.cjs ref <tag> <ops…>` 与 `node parity/wc.cjs lab <tag> <ops…>`，然后比对 `$PARITY_DIR/cmp/` 中的截图。

mock 只会说 `/chat/completions`，因此使用另一协议的 DeepSeek 提供方在每次轮次结束时都会报告流错误。无头 Chromium 隐藏原生滚动条；只在 GPUI 客户端可见的自定义滚动条不算差异。

oracle 没有的新增功能列在[全局面板](#global-panels)下：会话回收站、带批量归档与删除的选择模式，以及行菜单和头部菜单中的 Delete session。

## 机密

`dsh-web` 遵循 oracle 对密钥与其他机密的处理。Host 侧的细节见 [`../web/README.md`](../web/README.zh.md#secrets)。

- 设置读取绝不包含机密值。机密字段从 `settings/describe` 与命名空间读取中移除，只报告为 `{ path, set }`。
- 在 Settings 中输入的 API 密钥进入凭据存储，绝不进入 `settings.json`。客户端显示密钥已设置而不读回它。
- 设置、账户存储与凭据存储以 `0600` 模式原子写入。
- 模型路由按引用读取密钥（`apiKeyEnv` 或凭据引用），因此 profile 文件保存名称而非值。

## 故障排查

- **重建的客户端没有变化。** `dsh-web` 把 dist 目录保存在内存中；每次 `dsh-gpui-web-build` 后重启它。如果 cargo 在编辑后报告无事可做，`touch` 被编辑的文件再构建。
- **构建期间 "No space left on device"。** 删除 `rust/target/*/incremental` 与 `rust/target/wasm/*/incremental`；它们按需重建。一次性测试运行设置 `CARGO_INCREMENTAL=0`。
- **mock 模型在模型菜单中被拒绝。** 提供方条目需要 `api: openai-completions`；Settings → Models 页面显示验证错误。
- **每个 mock 轮次都以 `CONTEXT_WINDOW_EXCEEDED` 结束。** 调大 mock 模型的 `contextWindow`；8,000 对系统提示太小。
- **页面只显示画布背景。** 先打开 `dsh-web` 打印的携带 token 的 URL 再访问 `/gpui/`；客户端需要登录 cookie。
- **Browser 标签页中的站点保持空白。** 该站点禁止内嵌；客户端无法显示它。
