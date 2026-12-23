# DeepSeek Harness GPUI 重写

[English](README.md) | 中文

> **进行中：** 本仓库是对 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) 的实验性原生 Rust 重写。**尚非完整或可直接替代的版本**。在实现、集成与对等验证持续推进期间，请预期功能不完整、破坏性变更、行为不稳定与快速迭代。目前没有已签名或已打包的发布版本。

## 这是什么

DeepSeek Harness 是一个构建于万物皆插件架构（Cordis）之上的开源 agent harness。它以 Electron 式 TypeScript/React 应用的形式发布——即"oracle"——整个 UI 是一个 Web 应用，每一个功能，直到聊天 composer，都是插件。

本仓库是对该产品在**原生 Rust** 中的从零重写，驱动力是一个简单的观察：oracle 的架构使其永久缓慢且沉重。每个像素都是 DOM。每个插件始终在唯一共享的 Web 运行时中以全成本执行。启动时间随插件数量扩展。内存在你输入第一个字之前就是数百 MB。重写的论点是：你可以保留整个产品——每个功能、每个插件、每一像素行为——同时让大部分内容以原生速度运行，并且可以用测量而非宣称来证明。

最终目标是一个在能力与行为上与 oracle **无法区分，并在每个可测量维度上决定性更好**的原生应用：启动时间、输入延迟、内存占用、空闲 CPU，以及随插件数量的扩展性。

## 产品计划

- **原生 Rust 后端**：会话、agent、工具、工作流、子 agent、技能、持久化、终端、工作区文件、模型、提供方、设置、账户、权限与插件编排。后端拥有 agent 循环、会话事件日志，以及所有客户端共享的线协议。
- **原生 GPUI 桌面应用**：目标与原始桌面 UI 逐像素、逐行为对等：图标、字体、主题、语言环境、键盘/鼠标行为、Settings、More、General、模型/提供方设置、agent 预设、内置插件、分支、转录用量浮层、工作区表面、终端、浏览器面板。
- **Rust 浏览器 Web UI**：编译到 WebAssembly，由 Rust Axum 后端服务——同样的线协议、同样的会话、同样的 agent 循环，在浏览器标签页中。
- **发布产品中没有 Electron shell。** 原始 TypeScript 树仅暂时作为迁移 oracle 存在。

## 插件问题，用数据说话

这次重写最难的部分不是 shell——而是插件。DeepSeek Harness 的万物皆插件架构意味着产品*就是*其插件表面，而第三方市场庞大且狂野。我们没有猜测插件需要什么，而是下载并分析了整个市场：**29,657 个目录仓库，29,454 个完整检查（占总星数的 99.96%），203 个已失效或私有**。每个仓库都按其代码的实际行为分类。市场的真实面貌：

| 类别 | 插件行为 | 仓库占比 | 星数占比 |
|---|---|---|---|
| A——纯后端 | 工具、模型、agent、频道——无 UI | 24.7% | 20.7% |
| B——令牌主题 | 仅 CSS 变量覆盖 | 0.2% | 1.8% |
| C——干净槽位 UI | 声明槽位中的 React 组件 | 20.5% | 6.4% |
| D——原始 DOM / 宿主 hack | querySelector、index-inject、MutationObserver、canvas、WebGL、iframe、直接操作 body | **54.5%** | **71.2%** |

细节至关重要，因为它摧毁天真的计划。针对选择器的 CSS 出现在**所有仓库的 46.4%** 中。13,707 个插件直接 append 到 `document.body`/`head`。9,767 个使用 `querySelector`。7,174 个读取 `getBoundingClientRect`。4,140 个运行 `MutationObserver`。6,804 个使用 `localStorage`。1,834 个使用 canvas，524 个使用 WebGL，553 个注入 iframe。市场中最流行的插件槽位是 `settings.section`（6,382 个插件）、`shell.overlay`、`sidebar.panellist`、`sidebar.footer.action`、`conversation.input.dock` 和 `conversation.view`。

架构建立的结论：**DOM 不是边缘情况——它就是市场。** 任何只支持干净 React 槽位的设计都抛弃了用户实际安装内容的大多数。完整数据见 [MARKET-SCAN-REPORT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/MARKET-SCAN-REPORT.md)。

## 插件架构：三个渲染层级，三种所有权状态

### 安装时分类

每个插件在**安装时一次性**被静态分类器解剖：读取其源码并决定它使用哪些机制——挂载到哪些槽位、是否注入文档根、是否使用原始 DOM API、CSS 是纯令牌还是针对选择器、是否使用 canvas/WebGL/iframe、是否可以完全脱离真实 DOM 运行。判定写入零拷贝二进制索引（`plugin-tier-index`），启动器通过内存映射在**0.5ms 以内**读取——因此启动时不扫描、不解析、不分析任何东西，无论安装多少插件。分类器还检测 **"Fake D"** 插件：乍一看像重度 DOM，但实际只使用可由原生服务模式的插件，把它们完全拉出 Web 运行时。

### 三个渲染层级

1. **原生提升（tier 0）。** 静态内容——主题、壁纸、字体、图标、纯令牌皮肤——在运行时根本不作为代码执行。它在安装时被抽取为扁平数据，原生 GPUI 渲染器直接读取。壁纸或主题在启动的第 1 帧就应用，在任何插件运行时存在之前，零成本。

2. **JSC 原生槽位（tier 1）。** 干净的 React 槽位插件在 JavaScriptCore 中执行——真实的 JS 引擎而非浏览器——其组件输出栅格化到原生 GPUI 表面。没有 DOM、没有 WebKit 进程、没有合成器。配合一小组 shim（自作用域 `<style>` 编译、`localStorage` shim、简单 append 拦截），审计预测大约 **40–55% 的 UI 可见插件**可以这种方式服务——以真正的原生速度进行真正的原生渲染。

3. **内嵌 oracle 桥（tier 2）。** 真正需要 DOM 的插件得到一个真实的 DOM：正版 oracle 客户端代码在**一个共享的、窗口大小的、透明的 WebKit 叠加层**中执行，像素对齐地合成在原生 shell 之上。这是关键的设计决策：它不是插件行为的重新实现或近似——而是 oracle 自己的代码在运行，因此行为在构造上即与 oracle 一致。注入脚本、MutationObserver、选择器 CSS、canvas、WebGL——市场做的一切都能工作，因为它运行在市场为之编写的同一环境中。

### 三态逐区域所有权

shell 不是全有或全无。每个区域——侧栏、composer、头部、会话视图——独立选择三种所有权状态之一，按插件配置决定：

- **State 0——未触碰：** 纯原生 GPUI。Web 运行时根本不存在。120fps 原生滚动、原生文本渲染、原生输入。这是常见情况，也是任何 Web 应用永远无法匹敌的速度。
- **State 1——附加叠加层：** 区域保持原生，插件内容（吉祥物、浮动状态文本、字形装饰、注入小部件）以同步几何合成在顶部。成本是共享叠加层的内存而非速度——在 GPU 上合成一个大部分透明的层几乎免费。
- **State 2——破坏性变异：** 重写区域 DOM 的插件（侧栏重写、深层 UI 改造）导致*仅该区域*把像素交给叠加层内的 live oracle DOM。该区域降级到 Web 级——这正是 oracle 对每个用户始终在每个地方交付的质量——而其他一切保持原生。你永远不会低于 oracle。如果一个插件真的重写了一切，最坏情况是整个应用处于 oracle 质量：完全正确性、零原生优势、永远不会比用户今天的体验更差。

### 已安装 ≠ 已挂载 ≠ 运行中

500 插件扩展标杆通过严格惰性达成。急切挂载 500 个插件在物理上不可能（数十 MB 的 JS、数万个 DOM 节点、15–50 秒启动、600–1200MB 内存）。取而代之：关闭面板后的插件 UI 在打开前不存在；屏外插件表面按 LRU 卸载并挂起其动画帧；后端插件的 Node 侧按能力在首次使用时加载。结果：**500 个已安装插件同时约 10–15 个可见的成本与 15 个已安装相同**——恒定启动、有界内存。

## 性能工程

本项目中每个性能声明都在打包的应用中测量，而非断言。独立的冷启动基线已提交到仓库，测量由外部验证而非由实现者自报。对照 opencode-rune（最接近的可比产品）与 oracle 的目标：

| 指标 | 目标 | opencode-rune | 状态 |
|---|---|---|---|
| 冷启动到 input-ready | ≤ 280ms | 557ms | 当前构建实测 272ms |
| 热启动到 input-ready | ≤ 150ms | 477ms | 验证中 |
| 空闲内存（总计） | ≤ 195MiB | 300–430MiB | 节食实施中 |
| 活跃内存（含叠加层） | ≤ 260MiB | — | 单 WebContent 整合已落地 |
| 启动随插件数量扩展 | 恒定 | — | 层级索引读取 <0.5ms |

冷启动预算诚实地分解：约 280ms 的动态链接与二进制缺页是大部分固定的成本，然后是 Metal 着色器编译、字体加载与运行时启动。正在实施的五个杠杆：Node.js 插件宿主 100% 移出冷路径（没有任何东西等它；它在后台预热）；宿主平面移入主二进制进程内，而非第二个 45MB 可执行文件并行冷缺页；WebKit 在第 1 帧后惰性 dlopen，配合预编译着色器库；100ms 引导轮询循环被事件驱动唤醒替代；插件叠加层严格在第一帧呈现后生成，几何从第 1 帧预留，因此没有重排——内容只是就地出现。

## 内存工程

硬性产品目标是基础/轻度使用的原生应用低于 **150 MiB RSS** 且无失控增长：

- 有界的宿主历史与请求驻留；
- 有界的持久化、冷搜索、索引与重建工作；
- 有界的转录、终端、目录、回滚、媒体与诊断内存；
- 基于字节的流背压与取消传播；
- 受监管的进程树所有权、清理、关闭与中断会话恢复；
- 无生产轮询循环、无空闲 CPU 消耗；
- WebKit 内存处于硬上限之下，包括 **Slim Anchor Mode**：当没有插件区域处于 State 2 时，完整的 oracle React 客户端根本不挂载——叠加层只服务插件实际注入的内容，削减 Web 运行时成本的主要部分。

WASM 引擎以缩影展示了这种纪律：浏览器客户端以约 14MiB 线性内存启动，**300 次重绘零字节增长**，在 4MiB 字形图集上限下经受真实 LRU 逐出（5,138 个瓦片）而无泄漏。内存效率在产物中被证明，而非在文字中断言。

## 正确性工程：零缺陷 mandate

一次详尽的审计——原生应用、宿主与 Web 桥的全部 136 个源文件、83,696 行——产生了已提交的 [ZERO-BUG-MANDATE-AUDIT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/ZERO-BUG-MANDATE-AUDIT.md)：28 个具体缺陷，带文件、行号、严重级别与修复方向，正按严重级别顺序执行。审计捕获了真实的缺陷类别：可通过 CJK/emoji 提及编辑触发的多字节字符串 panic、UI 线程阻塞的同步存储写入、表面在宿主连接前挂载时的无限动画帧循环、跨长会话永远增长的无界缓存，以及压塌插件表面的几何测量缺陷。修复它们不是可选的打磨——而是 mandate。

## 工程上与 oracle 的差异

这些是深思熟虑的架构偏离——在这些地方，重写不是复制而是纠正。

**永远没有守护进程。** 每次启动都是自包含的。没有持久后台服务、没有自动重生、没有隐藏进程保持状态温热。用户退出时，一切消失。opencode-rune 的热启动数字有守护进程加持；本项目的没有。

**没有缓存或预制内容。** 首帧是真实的新鲜执行——没有陈旧帧、没有伪装成内容的骨架屏、没有虚假的输入就绪。如果插件的 UI 需要 300ms 执行，其几何从第 1 帧预留，真实内容就地出现；永不展示任何伪造物。

**前置 Host 的 composer。** 在 oracle 中，输入框只有在整个 JavaScript 后端启动、插件运行时水合、UI 挂载之后才存在——数秒的死时间。这里的 composer 是原生的，实测热启动约 278ms / 冷启动 272ms 即接受击键，此时后端甚至尚未启动；输入被缓冲，在会话上线的那一刻发出。输入永远不会被基础设施阻塞。

**会话打开点击到内容 23.5ms。** opencode-rune 对同一操作测量为 552ms。会话转录由 Rust 后端增量投影并渲染为原生行；不存在每次会话切换时 Web 应用的重新水合。

**不向 UI 线程征税的流式输出。** 在 oracle 中，每个流式 token 都经过共享 Web 运行时。这里，流式增量追加到有界的原生行投影中；长生成期间渲染器保持 60–120fps，回滚内存是窗口化的而非累积的。

**正确实现的回收站语义。** 永久删除只在会话日志删除被确认之后才剥离 pin/侧栏元数据——oracle 的顺序在失败时可能留下孤儿元数据。永久删除相对于其元数据是原子的，遵循明确的正确性规范。

**一切皆有界。** 转录行、终端回滚、目录缓存、媒体、诊断、宿主历史、请求驻留——应用中每个增长点都有明确界限，因为 oracle 的无界增长正是激发这次重写的运维痛点。oracle 在长时浸泡中每轮泄漏约 5.5MB 并白屏；本项目把泄漏视为有负责人和判定流程的缺陷。

**事件驱动，而非轮询。** 桥、引导与插件生命周期都是事件驱动的。没有消耗空闲 CPU 的生产轮询循环——审计中发现的轮询循环被视为要删除的 bug，而非要保留的机制。

**负面结果永久记录。** 当一个优化想法被测量并发现无价值时，测量结果被提交，使该想法永远不会被重新提出。示例：多调用 Mach-O 预加载（约 8–16ms 上限）与 order-file/F_RDADVISE（约 16ms 上限）是被记录的死路——团队不会重新争论它们。

## 工程笔记

测量优先文化的具体产物，每一项都在打包应用中验证：

- **带提交级证据的内存削减**：宿主 worker 中的 V8 年轻代上限将后端 RSS 削减 457→356MB，零启动成本；GPU 背景逐出与区域复制、紧凑字形实例、紧凑元素状态键、按需尺寸单色图集与场景图元索引将 shell 内存从 70+MB 削减到约 45MB；背景模糊通道融合并降采样。
- **奠定架构的 JSC 尖峰实验**：40 个代表性插件横跨 120 个槽位，在嵌入式 JavaScriptCore 中求值共 **7.5ms、占用 9MB**——这项测量在任何一行代码写出之前证明了 tier-1 原生插件渲染在物理上可行。
- **首帧处于硬件地板**：热启动约 160ms，处于该机实测的 AppKit 窗口地板；诚实的不可能性被写下——purge-cold 低于约 220ms 不可能，因为 OS/dyld 地板在一个 70KB 空二进制上实测为 220ms，此时任何应用代码尚未执行。
- **抽取流水线**：`rust/tools/extract-ui-spec.mjs` 把 live oracle 的每个可见元素——精确计算样式、亚像素几何、SVG 图标几何/填充/描边、伪元素、1,051 个 CSS 设计令牌变量、57 个关键帧动画、交互状态探针、动效计时——导出为机器可读规格，`rust/tools/diff-ui-specs.py` 逐元素数值比对 oracle 与克隆。视觉对等是数字而非观点。
- **规范基准线束**：`tools/launch-bench.py` 与 `tools/warm-gate.py` 产生每个速度声明引用的计时标记，以 `shell.live` 为一等门禁；插件群组基准用真实插件而非合成插件测量插件加载税。
- **正确性考古**：审计线索包括一个在 em-dash/CJK/emoji 边界杀死整个应用的多字节预览文本切片 panic、由 Apple Color Emoji 非线性侧承间导致的 emoji 裁剪（通过测量精确栅格尺寸修复）、完全阻止发送的遗留 `US/Pacific` 时区别名，以及丢弃用户选择的权限预设翻转——每个都被根因、修复并配有回归测试。
- **项目自我要求的门禁**：input.ready 热启动 200ms / purge-cold 450ms p90；shell.live/content.live 300/650ms；首个 tier-2 插件像素 500/1000ms；发送就绪 600/1200ms；宿主树无 JS 平面空闲 45MB、有则 120MB；50 个插件对比 0 个在每个标记上必须处于噪声范围内。

## 目前已可用的部分

已在打包的原生应用中以真实模型轮次对照 live 提供方验证：

- **端到端聊天**——会话创建、工作区、流式轮次、带 oracle 形状披露行的工具调用、markdown 转录、带缓存命中显示的用量统计、权限执行（Workspace Write pill 在 Read Only 下真正阻止写入）、交互式提问流程、自动会话标题、分支。
- **真实市场插件在原生应用中渲染**——多个独立的叠加层插件（吉祥物、浮动状态文本、中文字形工具栏装饰、注入小部件）在模型轮次于其下完成的同时，通过共享叠加层同时合成。之前渲染不出来的插件现在能渲染。
- **插件基础设施**——安装时分类、零拷贝层级索引、事件驱动且拆卸安全的桥生命周期、持久化插件存储（localStorage/IndexedDB 通过确定性 origin 跨重启存活）、单进程 WebContent 整合。
- **终端执行**——原生应用中真实 shell 进程与 live prompt。
- **WASM 浏览器引擎**——vendored GPUI 编译到 `wasm32-unknown-unknown`，应用通过 GPUI 本身在浏览器中渲染，免密钥端到端 composer 轮次，含 IME 组合、粘贴与流式转录。
- **在多处超越 oracle 的 UX 深度**——转向提交（流式中发送立即显示）、聊天中的内联压缩摘要、composer 幽灵文本中的 tab 功能 chip、横跨设置/权限/对话框/滚动条的 oracle 间距对等 pass。
- **测量工具**——oracle UI 抽取（`rust/tools/extract-ui-spec.mjs` 从 live oracle 导出每个元素的计算样式、亚像素几何、SVG 图标几何、1,051 个设计令牌、57 个关键帧动画）与数值比对（`rust/tools/diff-ui-specs.py`），使视觉对等逐元素机器验证而非目测。

## 尚未完成的部分

诚实的技术缺口，按大致优先级排序：

- **精确视觉对等**——表面已收敛但尚未在每个状态逐像素一致；抽取/比对工具测量剩余差异。
- **零缺陷 mandate**——28 个已审计缺陷正在按严重级别顺序执行。
- **破坏性插件 State 2 支持**——附加型叠加层插件已可渲染；深层 shell 重写部分支持，正在积极构建中。
- **冷启动与内存终局**——基线已测量；优化杠杆处于实施中期。
- **前 10 市场插件验证**——兼容性矩阵已定义；逐插件截图验证进行中。
- **Settings/预设/账户/工作流对等**、实时多客户端同步、打包、签名与最终预算证明。

## 文档

架构文档位于 [rust/apps/dsh-gpui-web/docs/architecture/](https://github.com/sloemo01/deepseek-harness-gpui/tree/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/)：

- [MASTER-PLAN.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/MASTER-PLAN.md)——总体实施计划与架构裁决
- [MARKET-SCAN-REPORT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/MARKET-SCAN-REPORT.md)——完整的 29,657 仓库市场分析
- [WALLS-AND-BREAKTHROUGHS.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/WALLS-AND-BREAKTHROUGHS.md)——八堵性能墙及各自的突破方式
- [NEON-WIRING-BLUEPRINT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/NEON-WIRING-BLUEPRINT.md)——共享叠加层接线蓝图
- [ZERO-BUG-MANDATE-AUDIT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/ZERO-BUG-MANDATE-AUDIT.md)——详尽的缺陷审计
- [MARKET-TOP10-MATRIX.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/MARKET-TOP10-MATRIX.md)——前 10 插件兼容性矩阵
- [COLD-START-BEFORE-BASELINE.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/COLD-START-BEFORE-BASELINE.md)——独立速度基线

请使用上游 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) 仓库获取当前受支持的产品。

## 原始项目

DeepSeek Harness（`dsh`）是由 [DeepSeek AI](https://deepseek.com) 开发的开源 agent harness，构建于万物皆插件架构之上，由 [Cordis](https://github.com/cordiverse/cordis) 驱动。本仓库在进行原生 Rust 实现实验的同时保留原始项目的许可证与归属。

## 许可证

[MIT](LICENSE)

第三方依赖及其许可证在 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 中披露。
