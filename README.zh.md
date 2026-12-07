# DeepSeek Harness GPUI 重写

[English](README.md) | 中文

> **进行中：** 本仓库是对 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) 的实验性原生 Rust 重写。**尚非完整或可直接替代的版本**。在实现、集成与对等验证持续推进期间，请预期功能不完整、破坏性变更、行为不稳定与快速迭代。目前没有已签名或已打包的发布版本。

## 计划中的产品

目标是围绕 Rust 重建完整的 DeepSeek Harness 应用：

- **原生 Rust 后端**：会话、agent、工具、工作流、子 agent、技能、持久化、终端、工作区文件、模型、提供方、设置、账户、权限与插件编排。
- **原生 GPUI 桌面应用**：目标与原始桌面 UI 逐像素、逐行为对等，包括图标、字体、主题、语言环境、键盘/鼠标行为、Settings、More、General、模型/提供方设置、agent 预设、内置插件、分支、转录用量浮层与工作区表面。
- **Rust 浏览器 Web UI**：用 Rust 编写，编译到 WebAssembly，由 Rust Axum 后端服务。
- **发布产品中没有 Electron shell。** 原始 TypeScript 树仅暂时作为迁移 oracle 存在。

## 插件兼容性架构

DeepSeek Harness 的万物皆插件架构是一等目标——包括第三方市场。完整市场目录（29,657 个插件仓库）已被完整下载、扫描并分类：约 25% 为纯后端插件（工具、模型、agent），约 20% 为干净的槽位渲染 UI 插件，约 55% 的 UI 插件使用原始 DOM、CSS 选择器、canvas/WebGL 或宿主 hack。

支持建立在三个渲染层级之上，由静态分类器在**安装时**按插件决定并缓存到零拷贝索引中，因此无论安装多少插件，启动成本保持恒定：

1. **原生提升**——静态主题、壁纸、字体、图标与纯令牌皮肤在安装时抽取，由 GPUI 直接渲染，完全不使用 Web 运行时。
2. **JSC 原生槽位**——干净的 React 槽位插件在 JavaScriptCore 中执行，输出栅格化到原生 GPUI 表面。
3. **内嵌 oracle 桥**——需要真实 DOM 的插件会得到一个：正版 oracle 客户端代码运行在单个共享透明 WebKit 叠加层中，合成在原生 shell 之上。因为执行的是 oracle 自己的代码，行为在构造上即与 oracle 一致。

每个 shell 区域（侧栏、composer、头部、会话）独立选择三种所有权状态之一：未触碰的区域以零成本的纯原生 GPUI 渲染；带附加叠加层的区域在其上合成插件内容；被插件破坏性重写的区域把像素交给叠加层中的 live oracle DOM，仅降级该区域——任何地方都不会低于 oracle 质量。

设计目标是明确的：无论插件数量多少启动时间恒定（500 个已安装插件是扩展标杆），冷启动 input-ready 低于 280ms，空闲内存低于 195MiB。完整推理见 [rust/apps/dsh-gpui-web/docs/architecture/](rust/apps/dsh-gpui-web/docs/architecture/)——总体规划、市场扫描报告、walls-and-breakthroughs 分析与零缺陷审计。

## 运维加固计划

重写明确围绕原始应用中用户报告的运维痛点设计，尤其是内存与进程行为。硬性产品目标是基础/轻度使用的原生应用低于 **150 MiB RSS**，无失控的内存溢出或隐藏增长：

- 有界的宿主历史与请求驻留；
- 有界的持久化、冷搜索、索引与重建工作；
- 有界的转录、终端、目录、回滚、媒体与诊断内存；
- 基于字节的流背压与取消传播；
- 受监管的进程树所有权、清理、关闭与中断会话恢复；
- 更低的空闲 CPU、生产环境无开发轮询，以及可观测的内存/队列/压力诊断。

详细运维需求见 [oom-and-operational-issue-research.md](rust/migration/fusion/oom-and-operational-issue-research.md)。

## 目前已可用的部分

已在打包的原生应用中以真实模型轮次验证：

- **端到端聊天**——会话、工作区、流式轮次、工具调用、markdown 转录、用量统计、权限 pill、交互式提问、会话标题与终端执行，均经由 live 提供方。
- **真实市场插件原生渲染**——多个独立的叠加层插件（吉祥物、浮动状态文本、字形工具栏、注入式小部件）在模型轮次完成的同时通过共享叠加层同时合成。之前不可见或被标记为不支持的插件现在能够渲染。
- **插件基础设施**——安装时分类、零拷贝层级索引、事件驱动的桥生命周期、持久化插件存储（localStorage/IndexedDB 通过确定性 origin 跨重启存活），以及单进程 WebContent 整合。
- **WASM 引擎中的内存纪律**——vendored GPUI crate 编译到 `wasm32-unknown-unknown`；浏览器客户端以约 14MiB 线性内存启动，在真实 LRU 字形图集逐出下数百次重绘零增长。
- **测量文化**——独立的冷启动基线已提交，速度/内存声明由外部验证而非自报。

## 尚未完成的部分

诚实的技术缺口，按大致优先级排序：

- **精确视觉对等**——许多表面已收敛但尚未与 oracle 逐像素一致；抽取/比对工具（`rust/tools/extract-ui-spec.mjs`、`rust/tools/diff-ui-specs.py`）逐元素测量并驱动修复。
- **已知缺陷**——对原生应用的详尽审计产生了 28 项零缺陷 mandate（[ZERO-BUG-MANDATE-AUDIT.md](rust/apps/dsh-gpui-web/docs/architecture/ZERO-BUG-MANDATE-AUDIT.md)），涵盖崩溃、泄漏、竞态与正确性缺陷，目前正按严重级别顺序修复。
- **破坏性插件 State 2 支持**——附加型叠加层插件已可渲染；深层 shell 重写部分支持，正在积极构建中。
- **冷启动与内存终局**——测量基线已存在；优化杠杆（Node 移出关键路径、进程内宿主平面、惰性 WebKit、Slim Anchor 内存节食）处于实施中期。
- **前 10 市场插件验证**——兼容性矩阵已定义；逐插件截图验证进行中。
- **Settings/预设/账户/工作流对等**、实时多客户端同步、打包与最终预算证明。

请使用上游 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) 仓库获取当前受支持的产品。

## 原始项目

DeepSeek Harness（`dsh`）是由 [DeepSeek AI](https://deepseek.com) 开发的开源 agent harness，构建于万物皆插件架构之上，由 [Cordis](https://github.com/cordiverse/cordis) 驱动。本仓库在进行原生 Rust 实现实验的同时保留原始项目的许可证与归属。

## 许可证

[MIT](LICENSE)

第三方依赖及其许可证在 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 中披露。
