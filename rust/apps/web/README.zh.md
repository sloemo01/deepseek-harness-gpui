# Rust 浏览器 Web UI

[English](README.md) | 中文

浏览器产品切片是一个编译到 WebAssembly 的 Rust/Leptos 客户端和一个 Rust/Axum Host。没有手写的 JavaScript、TypeScript、React、Electron 或 WebView 运行时。所交付 dist 中唯一的 JavaScript 产物是 `wasm-bindgen` 生成的胶水，其哈希寻址的模块引导由 Rust 构建工具追加。

## 构建浏览器客户端

从 `rust/`：

```sh
cargo run -p dsh-app-web --bin dsh-web-build
```

这会运行 `cargo build -p dsh-client-web --target wasm32-unknown-unknown
--release`，调用 `wasm-bindgen` CLI，对生成的胶水/WASM/CSS 资源做哈希，并默认把完整的静态 dist 写入 `apps/web/dist`。用 `--dist <directory>` 或 `DSH_WEB_DIST` 选择其他输出。`--profile dev`（或 `DSH_WEB_BUILD_PROFILE=dev`）选择调试 WASM 构建。

机器必须装有 `wasm32-unknown-unknown` Rust 目标和与 Cargo 锁文件中 `wasm-bindgen` crate 版本匹配的 `wasm-bindgen` CLI。如需要，用 `cargo install wasm-bindgen-cli --locked` 安装；该二进制是本地构建工具，绝不提交或作为运行时交付。

## 启动 Host

从 `rust/`：

```sh
cargo run -p dsh-app-web --bin dsh-web -- --port 0
```

启动器打印确切的携带 token 的 URL，例如 `dsh web: http://127.0.0.1:49152/?token=...`。严格按打印打开该 URL；token 引导浏览器 cookie。按 Ctrl+C 优雅关闭。

配置可通过 CLI 标志或环境变量提供：

| CLI | 环境变量 | 默认值 |
| --- | --- | --- |
| `--host <ipv4-or-ipv6>` | `DSH_WEB_HOST` | `127.0.0.1` |
| `--port <port>` | `DSH_WEB_PORT` | `3080` |
| `--dist <directory>` | `DSH_WEB_DIST` | `apps/web/dist` |
| `--trusted-host <authority>` | 无 | 无 |

通配绑定地址（如 `0.0.0.0` 与 `::`）在打开套接字前被拒绝。纯 HTTP 默认仅回环；具体的非回环绑定只面向受信任的反向代理/网络部署。TLS 终止尚未接入此 Rust 启动器。

## 当前后端边界

启动器安装真实的浏览器准入/cookie 流程、静态 dist 回退、一元 `/api` 信封传输与 `/api/remote.mux` 流载体。它以规范的压缩 JSONL 会话持久化组合出持久的工作区与会话后端。已实现的产品方法包括工作区初始化/创建/重命名/会话置顶/归档操作与工作区 follow，以及会话 list/create/rename/cancel/follow。

Composer 执行有了初始的真实实现：`session/prompt` 通过 `SessionPersistenceRuntime` 恢复持久会话，激活 `LiveAgentHost`，并把用户消息接纳入生产 AgentLoop。浏览器 Host 的组合完全是原生的：它不启动 Node JavaScript 兼容 worker，也不激活旧版 TypeScript 工具。当前组合有意保持狭窄：纯文本内容、配置的浏览器默认模型路由（默认 NVIDIA NIM/Nemotron），以及冒烟工具注册表而非完整的生产工具/预设/提供方目录。完整投影、子代理/助手流式、jobs、设置、上传、工作区文件操作与多进程实时会话协调仍是迁移缺口。

## 提示词建议

在顶层轮次以 `completed` 结束后，Host 向会话自己的模型询问用户接下来最可能发送的消息。该请求原样复用轮次最后的 `request/header`（路由、适配器默认值与工具定义）与投影的模型消息，然后追加一条用户指令，因此轮次的最后请求是精确前缀，任何带提示词缓存的提供方都会从缓存应答。子代理会话没有建议。

Host 把每条建议发布为 `prompt-suggestion/ready` 事件（`{ sessionId, turn, text }`），并以当前建议或 `null` 应答 `promptSuggestion/latest(sessionId)`。建议在下一个 `user/message` 或 `turn/start` 时被丢弃，进行中的请求随即取消。建议不写入会话日志；只有当用户把它作为普通消息发送时，它才对模型可见。`BrowserBackendOptions::prompt_suggestions`（`PromptSuggestionConfig::resolve`）设置建议是否运行、输出 token 上限（默认 1024）与超时（默认 30 秒）。

GPUI composer 在草稿为空且没有轮次运行时，把建议显示为占位文本；Tab 把它接纳入草稿。

## 机密

Host 让机密值不出现在浏览器发出的任何读取中，如同 TypeScript Host 用 `redactSecrets` 所做的。

| 存储 | 位置 | 内容 | 保护 |
| --- | --- | --- | --- |
| Settings | `<state>/settings.json` | 按命名空间的插件设置 | 以 `0600` 模式原子写入；机密字段从读取中移除 |
| Credentials | `$DSH_HOME/.credentials.yaml`（profile）或 `<state>/.credentials.yaml` | 按引用的 API 密钥 | 模式 `0600`，打开时检查属主，监视外部编辑；`credentials/describe` 只返回引用是否已设置 |
| Account | `<state>/account-credentials.json` | DeepSeek 登录 token | 以 `0600` 模式原子写入 |

机密设置字段（`src/backend.rs` 中的 `SECRET_SETTINGS`）是 Web 搜索的 `apiKey`、账户的 `requestHeaders` 与 `accountRequestHeaders` 条目，以及 Stagehand 的 `apiKey`。读取会移除该值，并把字段列在 `secrets` 下，带 `set: true` 或 `set: false`；头部映射保留其空映射，并列出每个被移除的条目。

Host 不提供 `authorization/*` 端点，这与 TypeScript Web Host 一致。因此 Models 页面在浏览器中不显示按提供方的 OAuth 卡片。
