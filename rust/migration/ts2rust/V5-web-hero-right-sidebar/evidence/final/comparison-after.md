# V5-web-hero-right-sidebar implementation comparison

## Hero oracle parity mechanism

The oracle icon components return SVG elements directly, so those SVGs are flex items in hero chips. The pre-repair Rust DOM wrapped them in inline spans; those inline boxes inherited the 20px chip line-height and contributed baseline descent. `browser_shell.css:5955` now gives `.hs-folder`, `.hs-chevron`, `.ap-seatIcon`, and `.ap-chevron` `display:contents; line-height:0`, with child SVGs `flex:none`. The wrappers generate no layout box, so SVGs become the chip flex items exactly like React. Oracle chip geometry is retained: 28px minimum height, `0 8px` padding, 4px gaps, 13/20 font, workspace max `min(100%,360px)`, preset max `min(100%,240px)`, and a 54px preset-anchor minimum.

## Right-sidebar implementation

`RightSidebar` is now mounted in the exact migrated `dsh_client_ui_leptos::shell::AppFrame`, driven by `ShellLayout` rather than bespoke approximate frame math. The occupant reports closed/body/fullscreen through `report_rightbar_layout` at `browser_app.rs:2752`; shell constants are the oracle constants (400px center minimum, 300px rightbar minimum, 0.45 default ratio, 0.7 maximum ratio). Pointer resize behavior is the existing mechanically migrated Leptos implementation.

Implemented surfaces:

- Start/guide cards: `browser_app.rs:2305`. Oracle metrics retained: 14px gaps, `14px 24px` padding, 56px compass, 380px cards, 56px minimum card height, `14px 20px` padding, 14px internal gap, and 26px icon boxes.
- Dock strip/tabs/chrome: `browser_app.rs:2695`. Metrics retained: 28px content band, 10px inset, `10px 6px 0 10px` padding, 80..170px by 28px tabs, `0 10px` tab padding, 5px icon-title gap, and 28px chrome buttons with 15px glyphs.
- Files: `browser_app.rs:2337`. This is now a recursive lazy tree (`sidebar_tree_rows` at `1707`), not a flat page: directories expand/collapse, unloaded directories fetch direct children, nested rows use 22px indentation steps, hidden entries are filtered or dimmed, per-directory loading/errors are shown, root reload preserves the oracle 38px header, the 42px search bar has settings/input/hidden/clear controls, remote `workspaceFiles/search` is debounced and cancellable by generation, truncated/incomplete/error/empty states render, ArrowUp/ArrowDown follows the oracle focus order, and the settings dialog implements gitignore plus bounded exclusion rules. Exact header/row metrics are in `browser_shell.css:6409` and the appended navigator rules.
- Terminal: `browser_app.rs:2512`, with canonical `/api/remote.mux` attach at `1994`, ordered write/ack sequencing, typed-input classification, bounded screen/input retention, and loading/creating/connecting/error/retry/ready states.
- Browser: `browser_app.rs:2611`. Address parsing at `2145` now mechanically matches the oracle: empty/invalid/protocol/credentials/application-origin failures, implicit `https://`, 16KiB maximum, HTTP(S) allowlist, and exact application-origin comparison. Chrome includes left/right chevrons, refresh, address box with focus-visible go control, external-open, sandbox shield toggle, sandbox warning strip, error strip, loading/start placeholders, and bounded history.
- CSP/bounds: all static geometry remains in external CSS and the strict scan found zero inline style attributes. Tabs/files/terminal/browser/search inputs remain explicitly bounded (see `implementation-measurements.json`).

## Validation evidence

- `cargo fmt --all -- --check`: exit 0.
- `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 cargo check -p dsh-client-web --target wasm32-unknown-unknown --no-default-features`: exit 0.
- `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2 cargo test -p dsh-client-ui-core layout:: --lib`: 13 passed, 0 failed.
- No screenshot of the expanded sidebar was captured in this continuation because no reliable worktree-owned WebUI server was available; the pre-existing probe at port 47892 was a 502 and was not owned by this task. DOM/CSS measurements are recorded in `implementation-measurements.json`.

## Session/prompt protocol evidence

`send_prompt` uses the canonical envelope (`type=client-request`, caller-minted `rpcId`, method `session/prompt`, payload `args.request`, caller-minted `requestId`, `sessionId`, delivery mode, and content parts). It preserves the draft and publishes the remote error on failure, clears only after acceptance, and refreshes session state. The exact live probe and 502 backend response remain in `prompt-live-response.txt`; central has since fixed real browser NIM execution, and no backend wiring was duplicated here.

## Remaining fidelity gaps

The terminal is still an ANSI-stripped text projection rather than a full xterm.js cell emulator. Dockkit split is bounded and does not implement complete drag/float/duplicate tab relocation. Files does not implement external context-menu slot contributions or preview-file navigator layouts. Browser uses an iframe projection rather than provider-backed electron/webview frame restore/unknown-address reporting. The guide More menu does not implement the complete discovery/pin registry. These gaps are explicit rather than hidden.
