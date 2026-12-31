# DSH：DeepSeek Harness 的原生重写

[English](README.md) | 中文

DSH 是一个用 Rust 编写的 Mac 编程智能体应用。它重写了 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness)，后者是用 TypeScript、React 和 Electron 构建的开源智能体应用。DSH 用 GPU 绘制自己的窗口，用同一份代码在浏览器中运行，能运行原版的 JavaScript 插件，还能把工作交给 Claude Agent、Codex 以及你设置的任意模型。

> **2026 年 12 月 31 日的状态：** 我每天都在自己的 Mac 上使用 DSH。它仍是实验性项目。目前没有可下载的版本，需要自行构建。只在 Apple 芯片上构建和测试过。已知的不足见[尚缺的部分](#what-is-missing)。

**目录：** [当前进展](#where-it-stands) · [功能](#what-it-does) · [Claude Agent](#claude-agent) · [Subagent](#subagents) · [插件](#plugins) · [浏览器与手机](#browser-and-phone) · [计算机操作](#computer-use) · [构成](#how-it-is-built) · [测量数据](#measurements) · [测试](#testing) · [尚缺的部分](#what-is-missing) · [接下来](#next) · [历程](#history) · [自行构建](#build-it-yourself) · [隐私](#privacy) · [文档](#documentation) · [许可证与致谢](#license-and-credits)

<a id="where-it-stands"></a>

## 当前进展

| 部分 | 状态 |
|---|---|
| Mac 应用 | 可用，每天在用 |
| Rust 后端：对话、agent loop（智能体循环）、工具、存储 | 可用。部分内置附加组件仍以原版的 JavaScript 运行 |
| 原版的 JavaScript 插件 | 可用。已将 283 个插件与原版对比，见[插件](#plugins) |
| 浏览器版本 | 在 Chromium 和 Safari 的引擎中可用，界面与 Mac 应用相同 |
| 手机（通过浏览器版本） | 可通过 Wi-Fi 或 Tailscale 使用。部分内容未在真实 iPhone 上测试 |
| Claude Agent | 可用，通过你自己的 Claude Code 运行 |
| Codex | 可用，使用 ChatGPT 套餐，可作为模型提供商，也可用于 subagent |
| Subagent | 可用。测试中一个对话启动了 5,000 个，并全部完成 |
| 计算机操作 | 可用，逐个应用授权，且必须经你许可 |
| 语言 | 英语、中文、日语、西班牙语、法语、德语、俄语和葡萄牙语 |
| 下载 | 目前没有 |
| Intel Mac、Windows、Linux | 未测试。正在尝试 Windows 版本 |

DSH 以原版 0.4.0-rc.2 为准。尚未采用的有：通过 SSH 使用另一台机器上的文件夹，QQ 和飞书聊天频道，以及插件可以绘制内容的一些新位置。DSH 附带的原版 JavaScript 软件包是 0.4.0-rc.2 的版本。

<a id="what-it-does"></a>

## 功能

| 领域 | 你可以做什么 |
|---|---|
| **对话** | 实时阅读回答及其步骤、代码、公式、差异和文件。发送消息以引导正在进行的回答。选择、引用和复制文本 |
| **查找对话** | 搜索所有对话的标题、提示、回答、思考和工具调用。置顶、归档、多选，以及从回收站恢复 |
| **侧边面板** | 打开文件并预览代码、Markdown、PDF、Word、Excel、PowerPoint、图片和 HTML，在代码文件中搜索，还可使用终端、浏览器、代码审查和旁支对话。把标签页拖出来，它就有自己的窗口 |
| **模型** | 在同一个菜单中选择，支持搜索、收藏、思考强度、速度和智能体协作。GMI Cloud 是内置的模型提供商。对话标题、翻译、Timeline 和自动审查可以各自使用单独的模型 |
| **图片** | 发送前可在图片上绘制，并为批注编号 |
| **自动化** | 安排定时任务并查看其历史。让对话在重启后继续 |
| **Git** | 在独立的 worktree 中开始对话，比较分支，暂存或恢复文件 |
| **工作区** | 一个工作区可以包含多个文件夹 |
| **语音** | 用说话代替打字，语音模型在你的 Mac 上运行 |

## Claude Agent

Claude Agent 是模型菜单中的一个提供商。DSH 通过 Anthropic 的 [Claude Agent SDK](https://code.claude.com/docs/en/agent-sdk/overview) 运行你自己的、未经修改的 Claude Code，并以普通 DSH 对话的形式显示其工作。

- **登录：** 可以使用 Claude 订阅或 Anthropic Console 账户。Claude Code 在你的浏览器中自行登录，并自行保管登录信息。DSH 从不读取、存储或发送它。
- **权限：** 与其他对话一样，有只读、工作区写入、完全访问和自动审查。对话运行时也可以切换。
- **卡片：** 权限请求、问题和计划会显示在对话中。
- **Ultracode：** 模型菜单中的开关让 Claude 把较大的任务分给多个智能体。新对话中默认关闭，因为它会消耗更多 token。
- **上下文：** 一个圆环显示上下文的占用程度、由什么占用，以及 Claude 何时压缩。
- **命令：** Claude 运行的命令列在对话顶部，附有输出和停止按钮。
- **设置：** 在“设置 → Claude Agent”中可以查看套餐剩余用量，也可以退出登录。

本仓库既不包含 Claude Code，也不包含 Agent SDK。构建脚本会从 npm 下载 SDK 的一个固定版本，并比对其校验和。

<a id="subagents"></a>

## Subagent

一个对话可以把任务交给 subagent，并为每个 subagent 选择模型和思考强度。DeepSeek 对话可以启动 Claude subagent，Claude 对话也可以启动 DeepSeek subagent。它们都留在启动它们的对话中。

在“插件 → Subagent”中设置同时工作的数量。其余的会等待，然后自动开始。完成的 subagent 会保存并离开内存，发送消息即可让它恢复。

终端中的 Claude Code 也可以使用这些 subagent。“设置 → Claude Agent”中的开关会把 DSH 作为 MCP 服务器添加给它，提供五个工具：列出模型、启动、查看、发送消息和停止。

12 月 28 日用一个几秒后作答的模拟模型进行了测试。这些 subagent 只作答，不读取文件：

| 一个对话启动的 subagent | 结果 |
|---|---|
| 1,000 | 64 秒后全部完成，没有错误，所有报告都到达主对话。DSH 最多占用 403 MB |
| 5,000 | 约 19 分钟后全部完成，没有错误，所有报告都到达主对话。DSH 最多占用 1.2 GB |

同一时刻最多有 136 个在工作。在 5,000 个的测试中，开始后不久有约 90 秒没有启动新的 subagent，因为 Claude Code 正忙于接收这些调用。之后可以重新打开含 5,000 个 subagent 的对话，没有出现错误。真实的服务商允许的同时请求数可能少于模拟模型。

会读取文件的 subagent 需要更多内存。启动 160 个这样的 subagent，两分钟后应用占用 445 至 529 MB，插件进程占用 205 至 241 MB，插件进程短时达到 326 MB。

<a id="plugins"></a>

## 插件

在原版中，几乎每项功能都是插件，人们还发布了数千个插件。12 月初，一次自动扫描对 29,657 个公开的插件仓库进行了分类。其中约 55% 的代码直接操作页面，例如查找或改动页面元素，而不是只使用为插件预留的位置。因此 DSH 原样运行插件，而不要求重新编写。

- **后台部分**在 DSH 旁边的 Node 进程中运行，并与 Rust 后端通信。
- **可见部分**在网页中运行，DSH 把该网页放进自己的窗口。
- **重建整个界面的插件**会得到原版的完整页面。DSH 通过读取插件代码来决定，你也可以切换回来。

12 月 26 日，283 个插件在 DSH 和原版（0.3.0-rc.4）中并排运行，环境是封闭的测试文件夹，没有互联网和账户，使用模拟模型。

| 测试 | 插件数 | 未发现 DSH 的问题 |
|---|---|---|
| Mac 应用，逐一点击 | 106 | 105 |
| Mac 应用，启动并打开每个页面 | 177 | 176 |
| Chromium 中的浏览器版本，逐一点击 | 106 | 106 |
| Safari 引擎中的浏览器版本，12 月 29 日逐一点击 | 106 | 106 |

这两个问题随后已修复。需要账户或付费服务的插件只测试到那一步。

12 月 28 日和 29 日，在浏览器版本和 Mac 应用中重新逐一点击了这 106 个插件，发现了第一次对比在两个版本中都漏掉的一个问题。`dsh-email` 和 `dsh-ppt` 共用一个显示更新的辅助程序，而 DSH 不允许插件启动这样的辅助程序。该问题已修复，并在两个版本中重新检查过。通过它安装更新尚未测试，因为测试文件夹没有互联网。

12 月 29 日还在 Safari 的引擎中逐一点击了这 106 个插件，没有留下插件方面的问题。这一轮发现，在宽窗口中，DSH 自己的 Safari 设置卡片会挡住发送按钮和模型选择器。现在卡片位于页面顶部。

`@ebony-vinyl/dsh-our-free-model` 启动后会立即检查自己的目录，它的页面要等检查完成。在空闲的 Mac 上，它在浏览器版本中现在 4.0 至 4.9 秒后出现，之前为 6.5 至 7.9 秒。

有些差异是有意保留的：

- DSH 不会告诉模型提供商你安装了哪些插件。
- 只有在你为某个插件开启之后，它才能回答权限请求。
- DSH 有自己的计算机操作工具，没有原版的 `cua` 和 `cua_run_code`。
- 重启后 DSH 打开新对话。原版打开上一个对话。

<a id="browser-and-phone"></a>

## 浏览器与手机

- 浏览器版本是同一份应用代码，编译为 WebAssembly。
- **在手机上使用**会显示一个二维码。扫码的手机会得到自己的密钥，你可以再将其移除。DSH 只存储它的哈希值。
- 在同一 Wi-Fi 下，只有在手机上安装 Mac 的证书之后，连接才会加密。DSH 为此提供了简短的设置流程。使用 Tailscale 时始终加密。
- 在手机上，侧边栏通过滑动打开，键盘只在你点按文本框时打开。

<a id="computer-use"></a>

## 计算机操作

经你许可后，智能体可以查看并使用 Mac 上的应用。它在一个基于 [trycua 的 Cua Driver](https://github.com/trycua/cua) 的辅助程序中运行。

- 你逐个允许应用，点击**撤销**按钮后 DSH 会重新询问。
- 它尽可能在后台工作。接管鼠标和键盘需要另行同意。
- 它可以用画笔绘画：带压力和倾斜的平滑曲线，一步可画数百笔。位置以画布为准，缩放后仍然准确。绘画时，DSH 会观察窗口并修正尚未画出的笔画：它会跟随移动的画布，并补偿画笔的滞后。矩形和多边形逐角绘制，位置精确。每一步都可以附带画布某一部分的清晰图像，DSH 仍在绘画时，智能体已经可以规划接下来的笔画。它看到的是单张图像，而不是视频。目前用一个小型绘画程序和 Excalidraw 测试过，尚未在 Photoshop 中测试。
- 它可以打开控制中心，使用其中的开关和滑块，例如 Wi-Fi、声音和亮度。与使用其他应用一样，DSH 会先询问您，并在智能体完成后将其关闭。
- **实时画面**显示智能体正在操作的窗口，以及它的指针和正在做的事。你可以将其关闭。这些图像只留在你的 Mac 上。智能体为完成工作而截取的屏幕截图会发送给你选择的模型。

<a id="how-it-is-built"></a>

## 构成

| 文件夹 | 内容 |
|---|---|
| `rust/apps/dsh-gpui-web` | 应用本身：Mac 和浏览器的所有界面 |
| `rust/apps/dsh-native` | 打开应用的 Mac 程序 |
| `rust/apps/web` | 两个版本共用的后端 |
| `rust/crates` | 原版各个包的 Rust 版本 |
| `rust/crates/cordis` | 插件系统及其 Node 进程 |
| `rust/crates/subagent/subagent-claude-code` | Claude Agent 的对话和 subagent |
| `rust/computer-use` | 计算机操作的辅助程序 |
| `rust/vendor/gpui`、`rust/vendor/gpui_platform` | DSH 自己的 GPUI 副本，包括 Mac 和浏览器部分 |
| `packages`、`apps` | 原版 TypeScript 应用，保留作为行为参考 |

- **应用只有一个进程。** 窗口、对话和 agent loop 在同一个进程中。插件使用第二个进程，计算机操作和 Claude Code 在各自的程序中运行。
- **不会有东西一直运行。** DSH 没有后台服务。退出 DSH 时，它启动的程序也会结束。
- **启动时没有替代画面。** 第一幅画面是实时绘制的，不取自已保存的副本。
- **限制内存占用。** 长对话、终端和图片只在内存中保留所需的部分。

<a id="measurements"></a>

## 测量数据

全部在配备 M3 Pro 和 18 GB 内存的 MacBook 上用 release 构建测得。每一行都注明日期，因为之后的构建可能不同。

| 内容 | 结果 | 日期 |
|---|---|---|
| 到第一幅画面的时间，450 个对话 | 0.15 至 0.16 秒 | 12 月 28 日 |
| 模拟闲置后打开应用，到可以输入的时间 | 0.21 至 0.28 秒 | 12 月 28 日 |
| 真实闲置五分钟后打开应用，一次启动 | 0.26 秒后可以输入，0.34 秒后出现第一帧画面 | 12 月 29 日 |
| 到所有附加组件就绪的时间，450 个对话 | Mac 空闲时 1.39 至 1.53 秒，同时有其他工作时 1.70 至 1.79 秒 | 12 月 28 日和 29 日 |
| 启动 20 秒后的内存，450 个对话 | 应用 126 至 129 MB，插件进程 127 至 129 MB | 12 月 30 日 |
| 打开一个虚构的 66.8 MB 对话时的内存，所有进程合计，各测一次 | 最多 0.92 GB，之前为 5.8 GB | 12 月 23 日 |
| 90 秒操作应用时窗口进程的能耗，两次的平均值 | 63 J，之前为 90 J | 12 月 23 日 |

macOS 会在新构建首次启动前检查一次。那次启动约用了 5.6 秒。

本页的早期版本给出过启动时间和内存的目标及早期测量值。此处的数字取代了它们。

<a id="testing"></a>

## 测试

| 检查 | 结果 |
|---|---|
| 已改动的 Rust 包的测试，12 月 31 日 | 4,266 项通过，0 项失败，58 项忽略 |
| 当天稍后为计算机操作和附件改动的包的测试 | 3,026 项通过，0 项失败，37 项忽略 |
| 含 DSH 改动的 GPUI 的测试 | 123 项通过，0 项失败 |
| 插件 | 已将 283 个与原版对比，见[插件](#plugins) |
| 外观 | 新界面会在运行中的应用里查看，包括浅色和深色、宽窗口和窄窗口 |

GitHub 的检查针对原版 TypeScript 应用，只在 pull request 上运行，也不编译 Rust 代码，因此 Rust 的结果来自我的 Mac。直接提交到主分支的改动只在那里测试过。GitHub 上有两项检查的时限很短，在较慢的机器上有时会失败。

<a id="what-is-missing"></a>

## 尚缺的部分

- **下载。** 旧版本已于 12 月 28 日撤下，新版本还没有准备好。`install.sh` 需要可下载的版本，因此在那之前无法使用。
- **经过签名和公证的应用。** 这需要付费的 Apple 开发者账户。
- **刚复制的应用的快速启动。** 应用闲置几分钟后，macOS 可能会再次检查复制来的应用，启动因此增加约一秒。我自己的安装脚本可以避免这一点，但它不在本仓库中。
- **数千个 subagent 时的速度。** 它们都能完成，但对话中的 subagent 越多，处理每份报告所需的时间就越长。
- **真实的 iPhone。** 证书设置和 WebGPU 尚未在真机上尝试。
- **真实账户。** Claude 的用量条、用量上限提示以及用 Console 账户登录是用虚构的回答测试的。
- **Anthropic 的标志。** 在 Anthropic 书面许可之前，Claude Agent 显示一个字母。
- **Python。** 原版自带 Python 和办公库。DSH 使用你 Mac 上的 Python。
- **隐藏的浏览器页面。** 有三个插件用它们来通过人机验证。DSH 有意不提供。
- **其他系统。** Intel Mac、Windows 和 Linux 未经测试。

<a id="next"></a>

## 接下来

1. 新的下载版本。
2. Windows 版本。

<a id="history"></a>

## 历程

| 时间 | 发生了什么 |
|---|---|
| 2026 年 11 月 27 日 | 重写开始。原版的包被划分为 Rust crate |
| 11 月底 | GPUI 通过 WebAssembly 在浏览器中绘制 |
| 12 月 1 日至 9 日 | Mac 应用有了侧边栏、对话、设置和侧边面板。JavaScript 插件可以运行 |
| 12 月 10 日至 13 日 | 仍为 JavaScript 的大部分后端移到 Rust。加入 Codex 和图片绘制 |
| 12 月 14 日至 18 日 | 带实时画面的计算机操作、语音输入、朗读和代码审查 |
| 12 月 19 日至 21 日 | Git 改动、worktree，一个 83 MB 对话的打开时间从 10 至 16 秒缩短到 1 至 2 秒 |
| 12 月 22 日至 26 日 | 插件与原版并排运行，并修复问题。浏览器版本赶上 Mac 应用。手机可以连接 |
| 12 月 26 日 | 采用 0.4.0-alpha.2 的改动 |
| 12 月 27 日 | 通过你自己的 Claude Code 使用 Claude Agent，终端中的 Claude Code 可以使用 subagent |
| 12 月 28 日 | 一个对话中运行数千个 subagent、ultracode，以及用 Anthropic Console 账户登录 |
| 12 月 29 日 | 重新对比这 106 个插件，也在 Safari 的引擎中对比。插件可以启动共用的辅助程序。对 Rust 代码进行一次错误排查后，修复了 13 个问题，还有 25 个较轻的问题待处理 |
| 12 月 30 日 | 采用原版 0.4.0-rc.2，上文列出的部分除外。Office 文件可以实时预览，标签页可以浮动。长时间运行的对话最多显示 2,048 行步骤，不再过早丢失。待处理的问题中只剩两个 |
| 12 月 31 日 | 插件区和自动化页面与原版 0.4.0-rc.2 一致。后台任务可以使用单独的模型。后续建议按你的输入习惯书写，适用于任何模型。最后两个待处理的问题已修复。附带的 JavaScript 软件包和模型列表采用 0.4.0-rc.2 的版本。打开长对话的 Trajectory 时不再卡顿。计算机操作可以用画笔绘画，边画边修正笔画，绘制精确的形状，也可以使用控制中心。在后台窗口中，它会替换输入框里的文字，而不是接在后面。从对话中启动第二个 DSH 不再会删除附件 |

<a id="build-it-yourself"></a>

## 自行构建

你需要一台配备 Apple 芯片、运行 macOS 13.5 或更高版本的 Mac，以及 Rust、Node.js 和 pnpm。

1. 按照 [PACKAGING.md](rust/apps/dsh-gpui-web/tools/PACKAGING.md) 操作。它会构建各个部分并组装 `DSH.app`。
2. 若要修改代码，请先阅读 [rust/AGENTS.md](rust/AGENTS.md)。其中列出了构建和测试命令以及改动规则。
3. 若只需要浏览器版本，请参阅[它的 README](rust/apps/dsh-gpui-web/README.md)。

根目录中的 `pnpm` 命令构建的是原版应用，而不是 DSH。

<a id="privacy"></a>

## 隐私

- 对话存储在你的 Mac 上。你发送的内容会发往你选择的模型提供商。
- 产品遥测已关闭。
- 与原版一样，为回答评分会把该对话的日志发送给 DeepSeek。如果不希望这样，请不要使用评分按钮，或在启动 DSH 之前设置 `DSH_TELEMETRY_DISABLED=1`。
- 与原版一样，新配置中默认开启**在使用官方模型 API 时上传 Session Log**。使用 DeepSeek 自己的 API 时，它会把对话的日志发送给 DeepSeek。你可以在“设置 → 通用”中关闭。

<a id="documentation"></a>

## 文档

- [rust/README.md](rust/README.md)：Rust 代码的文件夹
- [rust/AGENTS.md](rust/AGENTS.md)：如何构建、测试和修改
- [PACKAGING.md](rust/apps/dsh-gpui-web/tools/PACKAGING.md)：如何组装 Mac 应用
- [计算机操作](rust/computer-use/README.md)：辅助程序及其权限
- [原版的架构](docs/architecture.zh.md)：TypeScript 应用及其插件的工作方式

<a id="license-and-credits"></a>

## 许可证与致谢

[MIT](LICENSE)。第三方组件及其许可证列在 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 中。

DeepSeek Harness 由 [DeepSeek](https://deepseek.com) 开发，基于 [Cordis](https://github.com/cordiverse/cordis) 构建。GPUI 来自 [Zed](https://github.com/zed-industries/zed)。DSH 是独立项目。DeepSeek 和 Anthropic 均未制作或认可它。
