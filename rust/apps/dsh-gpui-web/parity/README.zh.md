# Parity 工具

[English](README.md) | 中文

用相同的指针与键盘输入驱动 WebAssembly 客户端与原始 Web 客户端的脚本，以便比对它们的截图。需要 Node、Playwright 与 Chrome。

| 文件 | 用途 |
| --- | --- |
| `wc.cjs` | `node wc.cjs lab\|ref <tag> <ops…>` 以 1280×820 打开一个客户端并运行操作。支持 `SCHEME=dark` 与 `DPR=2`。 |
| `grid.cjs` | `node grid.cjs <out> <columns> <cellWidth> full\|x,y,w,h <names…>` 把截图并排摆放。 |
| `mock.cjs` | 端口 3099 上的 OpenAI 兼容模型，带脚本化回复，用于无 API 密钥的运行。 |
| `KEYFRAMES.md` | 原始客户端的每条 CSS `@keyframes` 规则，以及仍待检查的条目。 |

`PARITY_DIR`（默认 `<tmp>/dsh-parity`）保存服务器日志与截图（`cmp/`）。当 Playwright 模块无法从此处解析时，用 `PLAYWRIGHT` 指定它。

启动 `dsh-web` 并把输出写入 `$PARITY_DIR/lab.log`，启动原始客户端并把输出写入 `$PARITY_DIR/ref.log`；脚本从 `dsh web: http://…` 这一行读取登录地址。原始客户端在 `pnpm install` 与 `pnpm run build:artifacts` 之后以 `node --import tsx/esm apps/cli/src/bin.ts web --no-open --port 3091` 启动。给每个服务器自己的 `DSH_HOME`。

`wc.cjs` 的操作：`c:x,y` 点击，`r:x,y` 右键点击，`m:x,y` 移动，`n:x,y,count` 重复点击，`d:x1,y1,x2,y2` 按下并拖动，`u:0` 释放，`w:dy` 滚轮，`t:ms` 等待，`k:Key` 按键，`y:text` 键入，`e:js` 求值，`s:name` 截图。`f:` 与 `D:` 从脚本旁的 `../att` 附加文件。

Mock 提示词：`think long`、`write slow`、`bash slow`、`tools demo`、`ask demo`、`approve demo`、`team demo`、`heads demo`、`fail once` 与 `fail hard`。任何其他文本会运行一个在会话文件夹中写文件的演示。
