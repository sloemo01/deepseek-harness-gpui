# DSH, the native application

DSH is a Rust rewrite of DeepSeek Harness, which is a TypeScript and Electron application. DSH keeps the original's sessions, tools, settings and plugin system, but its own code is different. Use this file for facts about the application and its interface; the other references describe the plugin system both applications share.

## What runs where

| Part | Code |
|---|---|
| Window and interface | Rust, drawn with GPUI. The macOS application and the browser version share this code; the browser runs it as WebAssembly on a canvas. |
| Sessions, agent loop, system prompt, storage | Rust, in the same process as the window. |
| Plugins, including bundled packages named `@deepseek-ai/dsh-*` that DSH has no Rust version of | JavaScript, in a Node child process that DSH starts with its own Node. |
| A plugin's Client half | JavaScript and React, in a web view that DSH places over its own drawing. |

A description of the original's Electron processes, Vite shell, React pages, `pnpm run dev:web` or `app.asar` does not apply to DSH. Package documentation and source stay correct for plugin APIs: services, events, tools, `cordis.patch.yml`, configuration and slots.

## Files on macOS

- Application: the bundle the runtime context names, normally `/Applications/DSH.app`. `Contents/MacOS/dsh-native` is the compiled program and `Contents/Resources/node_modules` holds the bundled JavaScript packages as ordinary files.
- Data: `$DSH_HOME`, set in every shell call, holds the profile and its plugins.
- Log: `~/Library/Logs/DeepSeek Harness GPUI/dsh-native.log`. It can contain access tokens; search it for a specific message and do not print lines that contain `token`.
- The original application, if installed, is separate: `/Applications/DeepSeek Harness.app`, with its data in `~/.dsh`. Do not read or change either to answer a question about DSH.

## Where a plugin can appear

DSH shows plugin entries in these slots:

<!-- hosted-slots -->
- `conversation.input.activity`
- `conversation.input.dock`
- `conversation.input.left`
- `conversation.input.overlay`
- `conversation.input.right`
- `conversation.session.header.utilities`
- `conversation.session.panel.section`
- `conversation.view`
- `main`
- `plugins.bundle.activation`
- `plugins.bundle.config`
- `plugins.detail.actions`
- `plugins.detail.badge`
- `plugins.detail.section`
- `plugins.item`
- `plugins.row.config`
- `settings.models.footer`
- `settings.section`
- `shell.bottom`
- `shell.overlay`
- `sidebar.brand.name`
- `sidebar.footer.action`
- `sidebar.panellist`
- `sidebar.right.pane.tab`
- `sidebar.right.pane.tab.title`
- `sidebar.right.tab.guide`
<!-- /hosted-slots -->

`Slots.listSubTree` also lists slots the original has and DSH does not show, such as `conversation.composer.dock` and `conversation.chat.node`. An entry registered there installs and activates without an error but stays invisible. When a request needs such a place, use the nearest slot above and tell the user where the result appears.

DSH's own interface has no DOM, so a plugin must not rely on finding, measuring or restyling its elements. When enabled plugins rewrite three or more parts of the original's window, such as its sidebar, header and message box, DSH shows the original web client in the whole window instead of its own interface.

## Source code

The runtime context names a source checkout when there is one on this computer. DSH's code is in its `rust` folder; read `rust/AGENTS.md` first. `packages`, `apps`, `docs` and `AGENTS.md` at the top of the checkout belong to the original and are kept for reference. Without a checkout, the Rust source is not available: the application contains only the compiled program, so answer from this file, runtime inspection and the bundled packages, and state what remains unverified.

Changing DSH's own interface or Rust code needs a checkout, a rebuild, an install and a restart. Prefer a plugin when one of the slots above fits.
