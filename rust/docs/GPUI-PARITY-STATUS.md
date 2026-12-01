# GPUI parity status

Goal: `rust/apps/dsh-gpui-web` (GPUI web client) and `rust/apps/web` (dsh-web host) are an identical clone of the TS DSH Web UI and host.

Integration branch: `gpui-rust-rewrite`.

## Done
- Sidebar (phase 1). Chat header menus and the Trajectory tab (phase 2).
- Host serves `/api/session.export` and `/api/session.markdown`.
- Archive undo toast, and Unarchive on archived rows.
- Voice input:
  - The setup dialog covers the full viewport.
  - The mic shows on the hero composer.
  - Toggling the voice bundle applies live. Any other plugin change reports restart-required (`host-module`).
  - “Go to setup” opens the installed Voice input bundle's details in both the TypeScript and GPUI browser clients. Both destinations were checked in Chrome without a real API key.
  - The installed Voice input detail page resolves the localized Markdown preview from the bundled package. The English “Speak your thoughts” artwork was compared in Chrome against TypeScript. GPUI fetched 96,075 SVG bytes and retained a 768,000-byte raster; the browser reported 23,986,176 bytes of WASM linear memory and zero GPU path-target bytes.
- Pairing toast has the success icon.
- Settings nav uses the active fill; the picker chevron is 12px.
- The custom plugin index is enabled by default in the Rust web profile, and its test passes.
- The shipped TypeScript Web profile leaves custom plugin indexes off: its built-process smoke checks that the Host roster omits the market service and the delivered client graph omits Discover. The bundle's profile-context guard applies only once the bundle is enabled. This default differs from Rust.
- The host parses embedded plugin bundle YAML once per process. The three Plugins page calls take about 100 ms together.
- Chat fences were compared side by side in Chrome in light and dark themes using the same JavaScript and Python samples. GPUI skips tokenizing lines of 1,000 or more UTF-16 units, as TypeScript does, and retains at most 48 fences of up to 65,536 source bytes each. The sample used 43,450,368 bytes of WASM linear memory and zero GPU path-target bytes. Syntect and Shiki use different grammars, so the comparison does not cover every language.
- `rust/vendor/GPUI-WASM-PLAN.md` lists the local GPUI changes.

## Partially done
- **Phase 3, chat cards:** The Web Host forwards mirrored question-tool requests through the same event bridge as Desktop. A keyless Chrome smoke opened the question card, sent Skip and completed the turn. The GPUI question row now displays the localized “Ask question · waiting” text seen in TypeScript; the updated capture measured 19,595,264 bytes of WASM linear memory and zero GPU path-target bytes with the card open. Native `todo_write` now writes the durable event consumed by the existing to-do projection. The same three-item fixture displays a To-dos bar with matching counts in both clients; GPUI used 19,791,872 bytes of WASM linear memory and zero GPU path-target bytes. The single-file edit card uses the TypeScript header and tile fills, monospace line counts, and “Preview in sidebar” hover label. The matching Chrome write fixture used 19,726,336 bytes of WASM linear memory in light mode and 19,529,728 bytes in dark mode, with zero GPU path-target bytes in both. Its delayed inline diff preview remains unverified in GPUI. The approval card no longer panics on a duplicate Reject hover style. The matching browser fixture displayed the approval in both clients and GPUI accepted Reject by pointer and Escape, using 19,791,872 bytes of WASM linear memory and zero GPU path-target bytes. Sidebar approval status remains different. In a new session, GPUI sent `/plan` and `/goal` as model prompts; TypeScript entered plan mode and displayed the goal bar. A local catalog lookup routed those submissions to the Rust Host instead; the browser then observed `/plan` fail with `session.append is not a function` in the legacy command bridge. The lookup was not shipped. A separate keyless browser probe called both commands on an existing Rust session. The host returned the same append error for `/plan` and a command-level error for `/goal`; each log contained command lifecycle events but no plan or goal state change. The TypeScript browser reached an actual `exit_plan_mode` review with its Markdown pane open, as well as the active goal bar. Neither card has been matched end to end against the Rust host.
- **Phase 4:** The Usage pill uses the same turn total as its detail panel, including earlier model responses in the turn. For the same two-response keyless turn, the footer now shows 16 tokens in both clients (previously 11 in GPUI). That GPUI capture used 19,595,264 bytes of WASM linear memory and zero GPU path-target bytes. The pill uses tabular figures and scales with the conversation font size; in the single-response 11-token case it measured 109 px in GPUI and 110 px in TypeScript (104 px in GPUI before the change). Remaining activity rows and footer states are not all compared.
- **Phase 5, settings:**
  - In dark mode the settings navigation uses the same active fill as TypeScript: RGB 67, 69, 74, measured in Chrome on both clients. The open GPUI settings dialog used 24,510,464 bytes of WASM linear memory and zero GPU path-target bytes.
  - Pairing codes use the TypeScript 2 px spacing. In keyless Chrome, GPUI picked up a request without reopening Settings, Deny removed it from the owner's list, and the applicant's next status poll returned `denied`, as in TypeScript. GPUI used 24,379,392 bytes of WASM linear memory and zero GPU path-target bytes with the pending row visible. The GPUI desktop and TypeScript mobile captures do not establish full layout parity.
- **Phase 6, Plugins page first paint:** the historical ~15 s delay did not reproduce in keyless Chrome. A fresh Rust profile showed the panel in 73 ms, populated rows in 513 ms, and a populated screenshot by 815 ms. After parallelizing the two package-list requests, the same measurements were 51 ms, 487 ms, and 766 ms; this removes a measured serial request, not a verified cause of the original delay. The fresh-profile inventory, bundle-list, and plugin-list responses totaled 1,247,182 bytes. The updated page used 22,085,632 bytes of WASM linear memory and zero GPU path-target bytes.
- **Phase 7:** GPUI dispatches the effective web bindings for the shortcuts reference, Settings, new/search/rename/fork/archive session, mark read/unread, add workspace, and both sidebar toggles. The focused docked pane supports fullscreen and page close; its files and text previews support refresh. Chrome exercised all three there, including a configured refresh on macOS, and an overridden Settings binding. The docked preview used 23,789,568 bytes of WASM linear memory and zero GPU path-target bytes. Menus, dialogs, the left sidebar and the hero fish honor reduced motion; toasts retain the final fade. The configured close-page chord dismisses Keyboard Shortcuts before Settings when both are open. The shortcuts chord can also open the reference over Settings or toggle the reference. Chrome verified the stacked dialogs and close order. The focused floating file preview supports close and refresh. The keyless composer smoke used the rendered file-card bounds, waited for the floating-menu row bounds, and verified the refresh request and preview close. The post-close GPUI sample used 20,905,984 bytes of WASM linear memory and zero GPU path-target bytes. Pane split has no GPUI layout. Other modal targets, optional panel commands, and the full animation comparison are still open.
- **Title-plane diffs:** the Rust host logs a bare UUID for the title request's user message and selects the model's first supported reasoning effort, matching the TypeScript request. The full title-plane comparison remains open.
- **SenseVoice speech-to-text via sherpa-onnx:** the Rust host uses the GitHub `asr-models` release by default. Set `modelArchiveUrl` under the SenseVoice entry's `config` in the web backend profile's `cordis.patch.yml` to use a mirror of the pinned archive; this takes precedence over `DSH_SENSEVOICE_MODEL_ARCHIVE_URL`. The runtime selects the macOS universal2 or Linux x86-64 release. On Apple Silicon, preparation reported all 1,047,870,769 model archive bytes and transcribed the release's 7.15-second English fixture. Linux inference remains unverified.

## Not done
- **Voice input:** real microphone recording remains unverified.
- **Phase 8:** full side-by-side parity pass and comparison video.

## Build and checks (run from `rust/`, with `CARGO_INCREMENTAL=0`)
- `cargo check -p dsh-app-web`
- `cargo check -p dsh-gpui-web --target wasm32-unknown-unknown`
- `cargo check -p dsh-gpui`
- `cargo test -p dsh-boot-app-boot`
- E2E smokes: composer-e2e (all flags), failure-e2e, ptc-e2e, child-parity.
