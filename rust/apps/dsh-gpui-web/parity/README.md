# Parity tools

English | [中文](README.zh.md)

Scripts that drive the WebAssembly client and the original web client with the same pointer and key input, so their screenshots can be compared. They need Node, Playwright and Chrome.

| File | Use |
| --- | --- |
| `wc.cjs` | `node wc.cjs lab\|ref <tag> <ops…>` opens a client at 1280×820 and runs the operations. `SCHEME=dark` and `DPR=2` are supported. |
| `grid.cjs` | `node grid.cjs <out> <columns> <cellWidth> full\|x,y,w,h <names…>` puts screenshots side by side. |
| `mock.cjs` | An OpenAI-compatible model on port 3099 with scripted replies, for runs without an API key. |
| `KEYFRAMES.md` | Every CSS `@keyframes` rule of the original client, with the ones still to check. |

`PARITY_DIR` (default `<tmp>/dsh-parity`) holds the server logs and the screenshots (`cmp/`). `PLAYWRIGHT` names the Playwright module when it cannot be resolved from here.

Start `dsh-web` with its output in `$PARITY_DIR/lab.log` and the original with its output in `$PARITY_DIR/ref.log`; the scripts read the sign-in address from the line `dsh web: http://…`. The original starts with `node --import tsx/esm apps/cli/src/bin.ts web --no-open --port 3091` after `pnpm install` and `pnpm run build:artifacts`. Give each server its own `DSH_HOME`.

Operations of `wc.cjs`: `c:x,y` click, `r:x,y` right click, `m:x,y` move, `n:x,y,count` repeated click, `d:x1,y1,x2,y2` press and drag, `u:0` release, `w:dy` wheel, `t:ms` wait, `k:Key` press, `y:text` type, `e:js` evaluate, `s:name` screenshot. `f:` and `D:` attach files from `../att` beside the script.

Mock prompts: `think long`, `write slow`, `bash slow`, `tools demo`, `ask demo`, `approve demo`, `team demo`, `heads demo`, `fail once` and `fail hard`. Any other text runs a demonstration that writes files in the session's folder.
