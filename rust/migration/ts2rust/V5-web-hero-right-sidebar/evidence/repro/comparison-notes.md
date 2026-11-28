# V5-web-hero-right-sidebar reproduction evidence

## Oracle source geometry inspected read-only

TypeScript/React oracle files under `/Users/devin/repos/deepseek-harness/packages` establish the target geometry:

- `client/ui-conversation/src/client/skeleton/HeroShell.module.css`: workspace/preset chip `display:inline-flex`, `align-items:center`, `gap:4px`, `min-height:28px`, horizontal padding `8px`, font `13px/20px` weight 500. Workspace maximum width is `min(100%,360px)`; preset seat maximum width is `min(100%,240px)` and its menu anchor minimum width is 54px (`8+16+4+4+14+8`).
- Oracle SVG product icons (`client/ui-primitives/src/icons/index.tsx:17-24`) are direct flex items. They carry intrinsic `width`/`height` and no baseline inline-box descent; the icon component is not wrapped in a text inline box. Chevron glyphs are 12px in the workspace chip and 14px in the agent preset chip. Folder and preset glyphs are 16px.
- `ConversationRoot.module.css`: hero row `display:flex; align-items:center; gap:2px; margin-top:4px; padding:0 16px 0 20px`.
- `ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css`: Start page body is a scrolling centered flex column, gap 14, padding `14px 24px`, with a 56px compass, 16px extra gap before entries, cards `width:380px; max-width:100%; min-height:56px; padding:14px 20px; gap:14px`, 26px centered icon boxes, 14/1.4 title, 11/1.4 description, descriptions only when at most four cards are visible.
- `ui-dockkit/src/components/dockkit.module.css`: pane strip content band is 28px high with 10px top inset, horizontal padding `10px 6px 0 10px`; tabs are 28px high, 80..170px wide, padding `0 10px`; active tab fill `--dsw-alias-markdown-tag`; tab title row has 5px icon-text gap and line-height 1.4; panel chrome buttons are 28px squares around 15px glyphs.
- `ui-sidebar-files/src/client/FilesBody.module.css`: files page header is 38px high with `0 6px 0 16px` padding; content rows are 5px vertical padding with 6px icon-text gap and 10px horizontal row padding.
- `ui-sidebar-browser/src/client/view/Browser.module.css`: browser toolbar is 38px high with 5px vertical and 6px horizontal padding; address field is 28px high.
- `ui-sidebar-terminal/src/client/terminal.module.css`: terminal body root is full-height; screen rectangle is flex 1 with 8px padding; status strips use 5px vertical and 12px horizontal padding; terminal empty state is centered with 16px gaps and 24px padding.

## Rust mismatch reproduced before repair

At the pre-repair tree, `rust/crates/client/web/src/browser_app.rs` rendered hero icons inside `.hs-folder`, `.hs-chevron`, `.ap-seatIcon`, and `.ap-chevron` inline spans. Those wrappers inherit the chip's 20px line box while their SVG children sit on the inline baseline, so the effective icon boxes are taller and visually low compared with the oracle's direct SVG flex items. The workspace chip and preset chip therefore have vertically misaligned glyphs around the workspace/devin label and `Standard mode` even though the outer chip dimensions were already close.

`rust/crates/client/web/src/browser_app.rs` rendered `<div class="af-rightbarCol"></div>` with no session subtree, panel, strip, tab, Start card, Workspace files card, terminal card, browser card, More tools card, panel chrome, or state body. Thus the right-sidebar surface was absent entirely rather than merely visually approximate.

The copied reference screenshots in this directory are the same central-baseline first-run pair used by VP-001 wave 2 (`oracle-first-run-reference.png`, `rust-before-first-run.png`). They establish the surrounding shell parity baseline; source inspection above is the precise reproduction evidence for the newly owned hero-chip and right-sidebar defects because neither screenshot has the right sidebar expanded.
