# V6 native right panels advanced comparison notes

## Oracle contract mechanically applied

TypeScript/React oracle sources inspected before editing:

- `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx`
  - `dropZones="horizontal"` and `minPaneFraction={0.2}` at lines 362-363.
  - the sidebar embeds fullscreen/collapse chrome only in the top-right dock pane (`PanelChrome`, lines 276-311).
- `packages/client/ui-dockkit/src/components/dockkit.module.css`
  - strip row: 28px content band in a 38px box, top inset 10px, start inset 10px, end inset 6px, 4px gaps; controls remain fixed while chips shrink/scroll (lines 239-257).
  - tab chip: 28px high, 80px minimum, 170px maximum, 10px horizontal padding, 6px radius (lines 357-386).
  - inter-chip slot/caret geometry: zero-layout hairline in a 10px slot; active caret is 2x20px accent (lines 323-355).
  - scroll masks fade hidden chip edges over 24px (lines 259-287).
  - drop scrim uses the base ground at 72% with a 6px backdrop blur; horizontal hints use 50% halves with 8px outer and 4px seam padding; dashed cards use 1.5px borders and large radius (lines 604-730).
  - floating panes default to 380x300, minimum 220x140, and have a bottom-right resize handle (lines 748-850).
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx` and `GuideBody.module.css`
  - guide cards are 380px wide/max-width 100%, minimum 56px high, 14px gaps, 20px horizontal and 14px vertical padding, 26px icon cell, 14px title, 11px description.
  - the More tools card is portal/menu anchored, end-aligned, at least card width and at most 480px/viewport minus 24px.
- `packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx`
  - the built-in rightbar More menu contributes plugin browse/create rows; per-entry rows are filtered out for `Region::Rightbar` (line 38 and following), while owner callbacks still expose open/pin lifecycle to registrations.

## Native implementation mapping

- `rust/crates/client/ui-sidebar-right/src/units/u161a/model.rs`
  - line 16: `FLOAT_DEFAULT_WIDTH = 380.0`; line 22: `MIN_SPLIT_RATIO = 0.12`; floating height defaults to 300 and resize minimum is 220x140.
  - line 125: persisted layout carries `split_ratio`, defaulting to exactly 0.5/0.5.
  - lines 421-424: ratio mutation clamps to the public dockkit minimum.
  - lines 445-520: `place_tab` implements committed occurrence reorder within a pane and movement across primary/secondary while preserving occurrence identity.
  - lines 522-574: floating panes mutate x/y, clamp width/height, and raise z/focus order.
- `rust/crates/client/ui-sidebar-right/src/units/u161a/controller.rs`
  - lines 181-194 expose place/split-resize/floating move/resize/raise operations through the bounded controller used by the shell.
- `rust/apps/dsh-gpui/src/main.rs`
  - line 10075: zero-layout split divider visual hairline plus an 8px hit target and resize cursor.
  - lines 10164-10255: floating panes render simultaneous tab chrome/body at clamped positions, with grip move, dock, close, and bottom-right resize hit controls.
  - line 10382: chips now live in a dedicated horizontal overflow-scroll strip child; add/split/fullscreen/collapse controls remain outside that scrolling child, matching the oracle's fixed-control contract.
  - lines 10441 and 14191+: tab drags are tracked from mouse down through global mouse movement and committed on mouse up. Strip drops call `place`; body drops across panes call `place`; a right-body drop with no secondary invokes `split`.
  - lines 11500-11570: while dragging, dock pane bodies receive the base-ground scrim and two horizontal dashed drop cards with exact oracle copy keys `dock.drop.left`/`dock.drop.right`.
  - lines 11298-11408: the More tools card uses the exact 380x56 guide-card geometry and designer SVG, and its deferred menu reuses the native `ui-entry-customization` rightbar rows rather than a replacement menu.
  - lines 14110 and 14324-14387: fullscreen now draws the right dock as a viewport-plus-one overlay while preserving the normal width in column accounting, matching the oracle's fullscreen track semantics.

## Deliberate parity limits still visible

- GPUI has no direct CSS mask/backdrop-filter primitive in this shell. The implementation provides real horizontal scrolling and drag scrims/dashed zones, but not the oracle's dynamic 24px edge masks or 6px backdrop blur.
- Strip insertion positions are estimated from pointer x because GPUI hit-testing does not expose per-chip measurement to this shell. Cross-pane placement and reordering commit through the same model operation, but visual carets are not yet rendered.
- The simplified u161a layout remains primary/secondary horizontal rather than the arbitrary u128a dock tree; oracle use in the right sidebar caps docking at two horizontal panes, so visible dockkit behavior is matched for the supported surface.
- Floating panes support move/resize/raise/dock/close, but tab drag out of or into floating panes is not yet implemented.
