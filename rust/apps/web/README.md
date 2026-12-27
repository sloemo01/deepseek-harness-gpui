# Rust browser web UI

English | [中文](README.zh.md)

The browser product slice is a Rust/Leptos client compiled to WebAssembly and a
Rust/Axum host. There is no handwritten JavaScript, TypeScript, React, Electron,
or WebView runtime. The only JavaScript artifact in the served dist is glue
produced by `wasm-bindgen`, with its hash-addressed module bootstrap appended by
the Rust build tool.

## Build the browser client

From `rust/`:

```sh
cargo run -p dsh-app-web --bin dsh-web-build
```

This runs `cargo build -p dsh-client-web --target wasm32-unknown-unknown
--release`, invokes the `wasm-bindgen` CLI, hashes the generated glue/WASM/CSS
assets, and writes a complete static dist to `apps/web/dist` by default. Use
`--dist <directory>` or `DSH_WEB_DIST` to choose another output. `--profile dev`
(or `DSH_WEB_BUILD_PROFILE=dev`) selects a debug WASM build.

The machine must have the `wasm32-unknown-unknown` Rust target and a
`wasm-bindgen` CLI matching the Cargo lockfile's `wasm-bindgen` crate version.
If needed, install it with `cargo install wasm-bindgen-cli --locked`; the binary
is local build tooling and is never committed or served as a runtime.

## Launch the host

From `rust/`:

```sh
cargo run -p dsh-app-web --bin dsh-web -- --port 0
```

The launcher prints the exact token-bearing URL, for example
`dsh web: http://127.0.0.1:49152/?token=...`. Open that URL exactly as printed;
the token bootstraps the browser cookie. Press Ctrl+C for graceful shutdown.

Configuration is available through CLI flags or environment variables:

| CLI | Environment | Default |
| --- | --- | --- |
| `--host <ipv4-or-ipv6>` | `DSH_WEB_HOST` | `127.0.0.1` |
| `--port <port>` | `DSH_WEB_PORT` | `3080` |
| `--dist <directory>` | `DSH_WEB_DIST` | `apps/web/dist` |
| `--trusted-host <authority>` | none | none |

Wildcard bind addresses such as `0.0.0.0` and `::` are rejected before a socket
is opened. Plain HTTP is loopback by default; concrete non-loopback binds are
intended only for a trusted reverse-proxy/network deployment. TLS termination is
not yet wired into this Rust launcher.

## Current backend boundary

The launcher installs the real browser admission/cookie flow, static dist
fallback, unary `/api` envelope transport, and `/api/remote.mux` stream carrier.
It composes durable workspace and session backends with canonical compressed
JSONL session persistence. Implemented product methods include workspace
initialization/create/rename/session pin/archive operations and workspace
follow, plus session list/create/rename/cancel/follow.

Composer execution has an initial real implementation: `session/prompt` resumes
the durable session through `SessionPersistenceRuntime`, activates a
`LiveAgentHost`, and admits the user message into the production AgentLoop. The
browser host composition is fully native: it does not start the Node JavaScript
compatibility worker or activate legacy TypeScript tooling. The current
composition is deliberately narrow: text-only content, the configured browser
default model route (NVIDIA NIM/Nemotron by default), and the smoke tool
registry rather than the complete production tool/preset/provider catalog. Full
projections, subagent/assistant streaming, jobs, settings,
uploads, workspace file actions, and multi-process live-session coordination
remain migration gaps.

## Prompt suggestions

After a top-level turn ends with `completed`, the host asks the session's own model for the message the user is most likely to send next. The request reuses the turn's last `request/header` (route, adapter defaults and tool definitions) and the projected model messages unchanged, then appends one user instruction, so the turn's last request is an exact prefix and any provider with prompt caching serves it from cache. Subagent sessions get no suggestions.

The host publishes each suggestion as the `prompt-suggestion/ready` event (`{ sessionId, turn, text }`) and answers `promptSuggestion/latest(sessionId)` with the current one or `null`. A suggestion is dropped at the next `user/message` or `turn/start`, and an in-flight request is cancelled then. Suggestions are not written to the session log; one becomes model-visible only when the user sends it as an ordinary message. `BrowserBackendOptions::prompt_suggestions` (`PromptSuggestionConfig::resolve`) sets whether suggestions run, the output-token cap (default 1024) and the timeout (default 30 s).

The GPUI composer shows the suggestion as its placeholder while the draft is empty and no turn is running; Tab accepts it into the draft.

## Secrets

The Host keeps secret values out of every read the browser makes, as the TypeScript Host does with `redactSecrets`.

| Store | Location | What it holds | Protection |
| --- | --- | --- | --- |
| Settings | `<state>/settings.json` | Plugin settings by namespace | Written atomically with mode `0600`; secret fields are removed from reads |
| Credentials | `$DSH_HOME/.credentials.yaml` (profile) or `<state>/.credentials.yaml` | API keys by reference | Mode `0600`, owner check on open, watched for outside edits; `credentials/describe` returns only whether a reference is set |
| Account | `<state>/account-credentials.json` | DeepSeek sign-in tokens | Written atomically with mode `0600` |

Secret settings fields (`SECRET_SETTINGS` in `src/backend.rs`) are the Web search `apiKey`, the account `requestHeaders` and `accountRequestHeaders` entries, and the Stagehand `apiKey`. A read removes the value and lists the field under `secrets` with `set: true` or `set: false`; a header map keeps its empty map and lists each removed entry.

The Host serves no `authorization/*` endpoints, which matches the TypeScript web Host. The Models page therefore shows no per-provider OAuth card in the browser.
