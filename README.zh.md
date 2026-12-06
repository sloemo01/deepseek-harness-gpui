# DeepSeek Harness GPUI 重写

[English](README.md) | 中文

> **进行中的工作：** 本仓库是 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) 的实验性原生 Rust 重写。它**尚不是完整或可直接替换的产品**。在实现、集成与对等验证继续推进期间，预期会有不完整的功能、破坏性变更、不稳定的行为与快速强力的迭代。

## 规划中的产品

目标是一个围绕 Rust 重建的、不可区分于原版的完整 DeepSeek Harness 克隆：

- **原生 Rust 后端**，覆盖会话、agent、工具、工作流、子代理、技能、持久化、终端、工作区文件、模型、提供方、设置、账户、权限与插件编排。
- **原生 GPUI 桌面应用**，目标与原始桌面 UI 达到逐像素、逐行为的对等，包括图标、字体、主题、语言环境、键鼠行为、Settings、More、General、模型/提供方设置、agent 预设、内置插件、分支、转录用量弹出层与工作区表面。
- **Rust 浏览器 Web UI**，用 Rust 编写，编译到 WebAssembly，由 Rust Axum 后端提供服务。规划中的浏览器客户端使用 Leptos/WASM，以及与桌面应用相同的后端/会话/协议。
- **交付产品中不含 Electron、React、Vite、WebView 外壳或 TypeScript 运行时。** 原始 TypeScript 树只是暂时作为迁移 oracle 存在。

## 插件兼容性计划

DeepSeek Harness 的万物皆插件架构在范围内。核心与内置插件正在用原生 Rust 重新实现。现有与第三方 `cordis.yml` / `!!js` 插件计划通过狭窄的 JavaScript 兼容桥与 API 垫片运行；依赖非常规 Node 或 Electron 内部的插件可能需要额外的垫片，这些缺口按对等缺陷处理。

## 运维加固计划

重写明确围绕用户报告的原始应用运维痛点设计，尤其是内存与进程行为。硬性产品目标是基础/轻度使用的原生应用低于 **150 MiB RSS**，没有失控的内存外溢或隐蔽增长：

- 有界的 Host 历史与请求驻留；
- 有界的持久化、冷搜索、索引与重建工作；
- 有界的转录、终端、目录、滚动回退、媒体与诊断内存；
- 基于字节的流背压与取消传播；
- 受监督的进程树所有权、清理、关闭与被中断会话恢复；
- 更低的空闲 CPU、生产环境无开发轮询，以及可观测的内存/队列/压力诊断。

详细的运维需求见 [oom-and-operational-issue-research.md](rust/migration/fusion/oom-and-operational-issue-research.md)。

## 迁移与验证计划

- TypeScript/React 源码、测试、样式、资源、语言环境与运行中的 UI 行为被视为对等 oracle。
- 确定性的 TypeScript 到 Rust 抽取流水线生成机器可读的 IR、类型/函数骨架、JSX 映射与转换包，供实现通道使用。
- UI 逻辑正被分离为平台中立的状态/视图模型，使 GPUI 与 Leptos 适配器不会分叉。
- 验证包括 Rust 编译/格式检查、oracle 派生的行为测试、Settings/More/插件/模型对等矩阵、占位/浅移植扫描、浏览器安全检查、免密钥会话回放，以及端到端桌面/浏览器录屏。
- TypeScript oracle 树将在迁移验证后移除或隔离，使仓库以 Rust 为绝对主体。

## 当前进展

这**还没有达到可供用户使用的状态**，但重写已经超越了脚手架阶段：

- **gpui 到 wasm 引擎里程碑 0–3 是核心的且已独立验证**：vendored gpui 0.2.2 以新的 Web 平台后端（画布/窗口/渲染器/着色器/图集/分发器/事件/计时器，约 4,200 行）编译到 `wasm32-unknown-unknown`，浏览器现在**通过 gpui 本身**渲染真实的应用主页 hero——工作区 chip、模式 chip 与 composer 由已认证的 Rust 后端经现有线协议实时驱动。已验证的测量：后端连接的启动占用约 14.3MiB wasm 线性内存，**300 次重绘增长 0 字节**（对照原生 shell 渲染同一 hero 约 190MiB RSS），4MiB 字形图集上限经受了真实的 LRU 逐出（5,138 个瓦片）且零内存增长——内存效率使命正在产物中被证明，而不只是声称。原生 macOS/Linux/Windows 构建通过 vendored crate 保持绿色；Leptos 浏览器客户端在 gpui-wasm 客户端达到完全对等前保留。里程碑 4 也是核心的且已独立验证：浏览器中免密钥的端到端 composer 轮次——键入、IME 组合、粘贴、聚焦、Enter 提交并验证确切 prompt、流式助手文本绘入可滚动转录、滚轮滚动——轮次内存增长约 6.5MB，其每轮平台行为是下一个待测量问题。剩余引擎工作：重复轮次内存验证，然后全表面对等。
- 最近的核心里程碑：**零目测抽取工具是核心的且已被各通道采用**——`rust/tools/extract-ui-spec.mjs` 把每个可见元素的精确计算样式、亚像素几何、SVG 图标几何/填充/描边、伪元素、1,051 个 CSS 设计令牌变量、57 个关键帧动画、交互状态探针与动效计时，从 live oracle 导出为机器可读规格，`rust/tools/diff-ui-specs.py` 逐元素数值比对 oracle 与克隆的规格，使间距/颜色/图标/文本/动效对等由机器验证而非目测；第 3 轮验证录屏确认了浏览器完成铬件收敛（可展开的 Ran commands 带 Bash 输出、正确的模型标签、用量页脚）并浮现了当前 fleet 波次的目标：首个浏览器轮次的 `INVALID_RETRY_POLICY`、原生 `commands/list` 404、原生空的 Completed 展开，以及工作区标识正确性；**第二次 Fusion 审计修复波次是核心的**——交互式 Ask 提问在原生应用中端到端工作（模型提问、用户在 composer 中回答、模型继续，带 oracle 回答气泡），Workspace Write 权限 pill 真正执行（Read Only 阻止真实的 Bash 写入），Think 行折叠与展开都与 oracle 一致（经录制会话回放验证），自动生成的会话标题、锁定的 Standard 模式头部 chip、Environment 面板、真实模型标签、Settings › Models 中可实时应用的提供方行，以及回答复制功能全部落地，每一项都对 live oracle 运行时验证；第一个 **Fusion 审计修复波次**——`Completed in Xs` 现在折叠在轮次顶部，带与 oracle 完全一致的嵌套 Ran-commands/Bash 披露，已完成的原生轮次重新渲染（转录布局恢复），右侧栏 Start 面板渲染 oracle 图案与颜色，浏览器模型目录/Files 工作区路径恢复，两个启动崩溃回归被修复并带回归测试，每个修复在提交前都对 live oracle 运行时验证；在此之前，**vm4 后端修复 wave-4 深度合并是核心的**（`baea3d31c2`）——在完整的跨分支集成修复之后，它携带会话控制器加固、带选择器目录与 composer 兜底的模型目录组合、端点表面扩展、Web 后端组合修复与终端/工作区深化，经 gpui/web/desktop 应用全绿 cargo 检查验证；**两个 Fusion 审计修复 agent 正在对 live oracle 进行持续的比对即修复 passes**，覆盖原生 GPUI 应用与浏览器 WebUI，走遍每个用户可见表面（包括可滚动的设置内容、右侧栏面板、深色模式、工作中轮次状态与动画），并以小的 rebase 提交修复每个验证过的差异；更早的里程碑：**真实的工具使用轮次端到端执行**，经由 live NIM 流水线（oracle `write`/`bash` 工具运行，不只是文本回复）；浏览器 WebUI 运行时挂起已修复并验证；会话重选正确恢复转录，带 oracle hero/安定阶段；转录键入/markdown 渲染与 oracle 对齐并运行时验证（粗体 markdown 正确渲染）；内存启动爆炸已根因并修复；沙箱宿主一元对等矩阵通过；Web 设置变更/组合、composer Enter 行为、插件设置卡片与轮次后帧对等（会话头部、Chat/Trajectory 标签、Environment 面板、模型+effort 标签、轮次计数）已合并；浏览器右侧栏现在渲染其真实 oracle 内容（Workspace files、New terminal、shell 选择器、Browser、More tools、分栏/全屏/折叠控件）；左下角侧栏项在两个应用中都正确显示 `More`；**dsh-plugin.org 注册表兼容性矩阵 20/20 插件可安装、16/20 可激活**，其中多个真实调用通过，剩余失败类别在积极修复中；集成验证在每次合并时通过 cargo 检查与 pre-push typecheck 5/5；新的运行时验证确认 Bash/工具转录行在浏览器 WebUI 中渲染（轮次中实时、完成后可展开），hero 表面渲染 oracle 居中的 `Into the Unknown` 主页带工作区/模式 chips，`Completed in Xs` 层级位于轮次输出顶部，上下文注入行在轮次中投影，原生会话框架与 open-in 选择器存在，轨迹泳道重建与折叠轨道表面已在原生应用落地——而浏览器客户端对其中若干表面的接线、会话标题生成、用量统计完整性与确切转录操作铬件仍在积极修复中；
- Rust 工作区包含迁移的后端、会话/持久化、工具、提供方、插件、工作区、终端、设置、聊天与 GPUI/Web UI crate 家族；
- 原生 GPUI 应用外壳与 Rust/Leptos/WASM 浏览器外壳存在，并共享 Rust 后端方向；
- 工作区/会话创建、列表、重命名/follow 行为、持久化基础、会话投影、live Agent 对象、控制器 facade、token 统计，以及设置/工作区/终端/插件表面的大部分已在 Rust 中实现；
- 生产 composer 执行已通过 Rust `session/prompt` → agent facade → AgentLoop 路径接线，并已对 NVIDIA NIM 用 `nvidia/nemotron-3.5-bolt-e4b` 冒烟测试；验证的轮次流式输出可见的助手文本，记录了真实用量统计，并在开发冒烟中约半秒完成；
- 会话持久化/迁移目录工作、DeepSeek 提供方生命周期工作、插件生命周期工作、工作区服务行为与进程管理基础已集中合并；
- 聚焦的桌面开发测量目前显示原生 GPUI 进程启动约**快 4.8×**，内存占用远低于原始 Electron 开发树，但这些是不完整的开发构建测量，而非最终产品基准；
- 完整的 sidebar-files Rust 测试套件目前通过，包括取消与子树清理生命周期覆盖；
- 第一波验证/修复 remediation 已集中合并：本地化/资源清理、有界转录行投影、设置外壳行为、终端样式化渲染/滚动回退所有权、ask-user 工具错误契约、工作区行操作/远程搜索，以及原生统计/compaction 表面修复。其集成验证包括 ui-core、settings-general、terminal-controller、ask-user 与 ui-prelude 的聚焦通过测试，以及 GPUI/chat/core crate 的编译验证；
- 第一个 38 通道后端修复 fleet 也已集中合并：包括原生服务工厂、会话投影/发布工作、系统提示/人设组合、工具批处理与取消修复、持久化迁移/运行时工作、提供方/目录工作、插件生命周期修复、内存预算加固，以及第一批桌面连接/组合接线。随后的启动组合修复集中移除了之前的 Tokio 运行时崩溃与缺失的原生工具执行器工厂，因此桌面后端现在能达到 `Ready`，shell 在最新的原生运行时验证中无需手动恢复即可连接；
- 38 通道产品/Web 验证修复 fleet 也已集中合并，覆盖广泛的桌面/浏览器产品表面修复，横跨会话/composer UI 行为、设置/控制器集成、工作区/终端表面、可访问性/本地化端到端修复，以及 Web Host 组合；
- 第一个精确视觉对等集成是核心的：oracle 派生的浏览器首启外壳与原生 GPUI 首启几何/侧栏/composer 对等已合并，Rust/WASM 依赖隔离已验证；
- 下一波视觉波次也是核心的：浏览器首启续篇、oracle 派生的 Settings 模态框/主题/控件改进，以及第一个原生右侧栏面板对齐已合并。新的截图比对显示真实收敛——Rust 外壳现在有右侧终端面板/chip 与更接近的 Settings 模态框——但它仍明显不完整，而非不可区分；
- 该视觉波次的聚焦验证通过：Rust 格式化、原生 GPUI 检查、32/32 原生 shell 测试、原生与 wasm32 `dsh-client-web` 检查，以及仓库 pre-push typecheck 门禁；
- 内存加固现在有了第一个测量基线：调试全进程树 RSS 峰值 **177.8 MiB**，静止增长仅 **0.1–0.2 MiB**，在两个无界通知通道被定界后进程树清理通过。这不构成发布合规：150MiB 以下目标适用于优化的 release 构建，仍须测量，且交互式转录/终端/工作区内存覆盖仍不完整；
- 浏览器聊天切片现在有了第一个核心的运行中轮次对等 pass：oracle 形状的方形停止控件、动画运行/计时状态、初始 token/计时完成行、空白会话复用、确切的浏览器工具调用边缘状态保留、用量明细统计、经 `session/follow` 的 websocket 驱动 live 助手流式，以及显式的被中断轮次终止标记；
- 合并的后端波次现在包括 Host 启动就绪、会话挂接/follow、终端进程平面组合、LLM 提供方发现、助手流桥接、桌面 prompt 执行，以及 fork/attachment/update-queue 命令平面工作；
- 真实的停止/取消在浏览器后端端到端证实：prompt 被接纳，`session/cancel` 被接受，持久会话在返回 `running:false` 前把 `turn/end` 记录为 user-aborted；
- 原生 GPUI composer 现在到达真实后端/模型路径：一次新的开发构建测试完成了一个 NVIDIA NIM/Nemotron 轮次，带助手文本与正确的用量统计（`20 input / 8 output / 28 total`），Preview Notice 确认现在持久化；原生 live 轮次现在跨选择渲染与恢复，第二个 prompt 能成功完成；启动现在干净连接，会话重选在最新快速验证中恢复了已完成的转录，终端创建已端到端修复到 live bash prompt 能运行 `echo hi`；原始内部 control/status/requestConfig/usage/timing JSON 在类型化投影修复后不再渲染在原生转录中，新构建运行时验证确认粗体 markdown 正确渲染；剩余阻塞项是转录行类型对等（Completed 头部位置、Think/Tool/Ask-question 披露行）、不完整的终端/面板对等，以及更广泛的精确视觉对等。

活跃的共享 VM 验证与修复 fleets 正在持续检查并修复对等，而不只是清点缺口。最新的原生运行时审计有实质改善，但仍有意阻止发布宣称：后端启动达到 `Starting → Ready`，shell 无需手动恢复即可连接，Preview Notice 确认持久化，真实 NIM/Nemotron prompt 能完成，会话重选在快速验证中恢复了转录，bash 终端创建现在能打开可执行输入的 live prompt。浏览器 prompt 执行也有经 Rust 后端、AgentLoop 与 NIM 适配器的真实工作路径，带 live websocket 流式、用量/计时显示与显式停止/中断标记。这些仍是过渡组合：浏览器 prompting 仅文本，尚未暴露完整生产工具注册表/提供方目录/设置变更平面；原生转录不再倾倒之前观察到的原始内部 JSON，但仍有不正确的未知系统行与 markdown 渲染对等缺陷；右侧栏仍缺少精确的 oracle Start/workspace/browser/tool 面板对等；Settings、插件、预设、账户、工作流表面与终端行为仍不完整。主要未完成区域包括跨每个 UI 状态的精确 TypeScript 派生视觉对等、完整 Settings/More/账户/预设/插件对等、完整的旧版 JavaScript 插件兼容性、实时多客户端同步、转录/工具/工作流边缘情况、打包、最终内存预算证明，以及端到端桌面/浏览器录屏。

当前受支持的产品请使用上游 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) 仓库。

## 原始项目

DeepSeek Harness（`dsh`）是由 [DeepSeek AI](https://deepseek.com) 开发的开源 agent harness，构建于万物皆插件架构之上，由 [Cordis](https://github.com/cordiverse/cordis) 驱动。本仓库在实验原生 Rust 实现的同时，保留原始项目的许可证与署名。

## 许可证

[MIT](LICENSE)

第三方依赖及其许可证在 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 中披露。
