     7	The goal is an indistinguishable full DeepSeek Harness clone rebuilt around Rust:
     8	
     9	- **Native Rust backend** for sessions, agents, tools, workflows, subagents, skills, persistence, terminals, workspace files, models, providers, settings, accounts, permissions, and plugin orchestration.
    10	- **Native GPUI desktop application** targeting pixel-for-pixel and behavior-for-behavior parity with the original desktop UI, including icons, fonts, themes, locales, keyboard/mouse behavior, Settings, More, General, model/provider settings, agent presets, built-in plugins, branching, transcript usage popovers, and workspace surfaces.
    11	- **Rust browser web UI** written in Rust, compiled to WebAssembly, and served by a Rust Axum backend. The planned browser client uses Leptos/WASM and the same backend/session/protocol as the desktop app.
    12	- **No Electron, React, Vite, WebView shell, or TypeScript runtime in the shipped product.** The original TypeScript tree is present only temporarily as the migration oracle.
    13	
