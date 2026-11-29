# composer-icons-geometry validation evidence

- Lane: `composer-icons-geometry`
- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`
- TypeScript oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`origin/master`, clean checkout)
- Rust parent checkout HEAD during validation: `57a22bc1c9747bb065bf72aa8a7435697f503641`; it was **not** switched. Every Rust comparison read the exact central commit object `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`.
- Evidence generated: `2026-11-29T03:47:32.891781Z`
- Validation mode: static mechanical source comparison plus oracle visual reference. No product source was edited; no commits/pushes/PRs; no cargo build or broad test suite was run.

## Runtime freshness / screenshot status

The fleet runtime manifest was absent at every poll completed before this report, so no fresh `dsh-gpui` binary was launched and no Rust screenshot is claimed as evidence for the central commit. The UI lock was never acquired because this lane did not drive the GUI.

```text
2026-11-29T03:41:28Z MISSING
2026-11-29T03:42:28Z MISSING
2026-11-29T03:43:28Z MISSING
2026-11-29T03:44:28Z MISSING
2026-11-29T03:45:28Z MISSING
2026-11-29T03:47:23Z MISSING
```

No `/Users/devin/dsh-fleet40-runtime/build-manifest.json` existed at the final poll. Consequently `binary_built_at`, launch timestamps, and Rust screenshot timestamps are empty rather than stale.

An oracle screenshot is included as `oracle-hero-composer-4b399c39.png` (1440×900). Its visible title/version badge reads `0.2.3-alpha.2+4b399c9`, matching oracle commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; it was copied from the sibling hero geometry lane's capture at 2026-11-28 19:42:17 local time and its SHA-256 is recorded beside it. It corroborates the blue/info send-button treatment and default hero geometry, but the pass/fail verdicts below are grounded in the mechanical source comparison.

## Pass/fail matrix

| status | check | oracle reference | Rust reference | finding |
|---|---|---|---|---|
| PASS | `pass-round-button-diameter` | `packages/client/ui-conversation/src/client/skeleton/InputBar.module.css:332-340,392-400` | `rust/crates/client/ui-core/src/layout/metrics.rs:137; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:635-640` | Default circular control outer geometry matches in the simple state. |
| PASS | `pass-plus-artwork` | `packages/client/ui-primitives/src/icons/artwork.ts:36; InputBar.tsx:519` | `rust/crates/ui-prelude/src/generated/icons.rs:120-124; input_bar.rs:869-872` | Command-button glyph geometry matches. |
| PASS | `pass-send-and-spinner-artwork` | `InputBar.tsx:581-590` | `rust/crates/ui-prelude/src/generated/icons.rs:526-537; input_bar.rs:925-948` | Static artwork parity for normal send and sending spinner. |
| PASS | `pass-stop-shape` | `InputBar.tsx:558-560,577-579` | `rust/crates/ui-prelude/src/generated/icons.rs:358-362; input_bar.rs:911-927` | Stop glyph geometry is equivalent. |
| FAIL | `defect-primary-fill-token` | `InputBar.module.css:392-408,415-419; packages/client/ui-theme/src/styles/design-platform.css:212,364` | `input_bar.rs:640-645,656-661; palette.rs:70-73,311-315` | circular_button uses alias_button_primary_fill and alias_button_primary_hover (brand ink/light neutral), not button_info |
| FAIL | `defect-disabled-and-sending-opacity` | `InputBar.module.css:353-356,421-431` | `input_bar.rs:654 and absence of a sending opacity/cursor special case` | all disabled circular buttons use opacity .55; no sending exception or progress cursor exists |
| FAIL | `defect-continue-icon-scale` | `InputBar.tsx:585-587; InputBar.module.css:410-413` | `input_bar.rs:944-946` | triangle-right-fill is rendered at size 16 with no scale transform |
| FAIL | `defect-spinner-motion` | `InputBar.module.css:433-445` | `input_bar.rs:934-942` | hardcoded animation duration 900ms and no reduced-motion branch |
| FAIL | `defect-toolbar-layout-algorithm` | `InputBar.module.css:273-286,312-321,458-463; InputBar.tsx:538-544` | `input_bar.rs:878-900,963-972` | row has no flex-wrap or space-between; tools is flex_1; right/model/activity are appended directly to trailing |
| FAIL | `defect-compact-row-gap` | `InputBar.module.css:323-330` | `input_bar.rs:883,900,967` | all row/group gaps are fixed at 12px; no container-width compact rule exists |
| FAIL | `defect-input-scrollport-cap` | `InputBar.module.css:142-151,182-202` | `input_bar.rs:774-800; metrics.rs:130-134` | outer input_surface owns pt/pr/pl and min-height, then nests a separate 336px scrollbox; top padding is outside the cap |
| FAIL | `defect-accessory-row-missing` | `InputBar.tsx:470; InputBar.module.css:127-132` | `input_bar.rs:498-503,764-767` | InputBarProps has no accessory input and render hard-codes accessory to None |
| FAIL | `defect-activity-expanded-layout` | `InputBar.tsx:506-547; InputBar.module.css:458-463` | `input_bar.rs:878-910,994-1014` | activity_expanded only suppresses ContextMeter; tools/right/model remain in place and trailing never reflows |
| FAIL | `defect-notice-width-alignment` | `InputBar.module.css:2-11,42-52` | `input_bar.rs:703-742` | root never centers children; notice has no width/max-width/mx-auto and uses horizontal padding 10px |
| FAIL | `defect-empty-hero-dock-height` | `InputBar.module.css:13-33; InputBar.tsx:598-603` | `input_bar.rs:976-1015` | dock_row always has min-height 22px in every variant, including an empty hero dock; no font-delta term |
| FAIL | `defect-placeholder-clamp-and-color` | `InputBar.module.css:231-244,255-269` | `rust/crates/ui-prelude/src/composer_view.rs:475-536,562-579` | ComposerInput lays placeholder out as the draft text itself, uses primary text color at 50% alpha, wraps it to available width with no ellipsis or line clamp |
| FAIL | `defect-claim-hint-placement` | `InputBar.tsx:409-426; InputBar.module.css:210-220` | `input_bar.rs:801-805` | hint is a separate sibling div appended to input_surface after the scrollable editor, outside the text run and scrollport |

Totals: 4 pass, 13 fail/defect.

## Defect reproduction notes

### D1: defect-primary-fill-token

- Oracle expectation: primary composer button uses --dsw-alias-button-info-fill and info hover (blue DeepSeek token)
- Rust observation: circular_button uses alias_button_primary_fill and alias_button_primary_hover (brand ink/light neutral), not button_info
- User-visible impact: Send/stop circular buttons render the wrong fill color in both themes.
- Reproduction: Inspect a nonempty draft or running state; compare the circular trailing button color against oracle.
- Oracle reference: `InputBar.module.css:392-408,415-419; packages/client/ui-theme/src/styles/design-platform.css:212,364`
- Rust reference: `input_bar.rs:640-645,656-661; palette.rs:70-73,311-315`

### D2: defect-disabled-and-sending-opacity

- Oracle expectation: add disabled opacity .5; primary disabled opacity .4; sending disabled primary opacity 1 and cursor progress
- Rust observation: all disabled circular buttons use opacity .55; no sending exception or progress cursor exists
- User-visible impact: Disabled and sending button brightness/state diverge; sending can look inactive instead of full-strength busy.
- Reproduction: Disable the composer or enter InputPhase::Sending and inspect button opacity/cursor.
- Oracle reference: `InputBar.module.css:353-356,421-431`
- Rust reference: `input_bar.rs:654 and absence of a sending opacity/cursor special case`

### D3: defect-continue-icon-scale

- Oracle expectation: triangle-right fill at size 16 carries .continueIcon transform:scale(1.5), a 24px visual footprint
- Rust observation: triangle-right-fill is rendered at size 16 with no scale transform
- User-visible impact: Continue-generation primary icon is visibly too small.
- Reproduction: Create a retryable continuation state and compare the primary glyph footprint.
- Oracle reference: `InputBar.tsx:585-587; InputBar.module.css:410-413`
- Rust reference: `input_bar.rs:944-946`

### D4: defect-spinner-motion

- Oracle expectation: sending spinner duration 800ms; reduced-motion duration 2400ms
- Rust observation: hardcoded animation duration 900ms and no reduced-motion branch
- User-visible impact: Busy send animation speed and accessibility behavior diverge.
- Reproduction: Enter InputPhase::Sending, measure rotation cadence with normal and reduced-motion settings.
- Oracle reference: `InputBar.module.css:433-445`
- Rust reference: `input_bar.rs:934-942`

### D5: defect-toolbar-layout-algorithm

- Oracle expectation: row has flex-wrap, justify-content:space-between; tools/modes/trailing are intrinsic-width flex groups; right+model live in standardControls
- Rust observation: row has no flex-wrap or space-between; tools is flex_1; right/model/activity are appended directly to trailing
- User-visible impact: Narrow or crowded composers overflow/align differently instead of wrapping and re-anchoring like the oracle.
- Reproduction: Resize the card narrow enough that permission/plan/model controls crowd the row; compare wrapping and right alignment.
- Oracle reference: `InputBar.module.css:273-286,312-321,458-463; InputBar.tsx:538-544`
- Rust reference: `input_bar.rs:878-900,963-972`

### D6: defect-compact-row-gap

- Oracle expectation: within a row container at max-width 560px, tools/modes/trailing gaps compact from 12px to 8px
- Rust observation: all row/group gaps are fixed at 12px; no container-width compact rule exists
- User-visible impact: Narrow cards lose 4px per inter-control gap and overflow earlier.
- Reproduction: Use a composer row container <=560px with multiple controls visible and measure gaps.
- Oracle reference: `InputBar.module.css:323-330`
- Rust reference: `input_bar.rs:883,900,967`

### D7: defect-input-scrollport-cap

- Oracle expectation: .scroll itself is the only scrolling box capped at 336px; the padded 36/52px input lives inside that scrollport
- Rust observation: outer input_surface owns pt/pr/pl and min-height, then nests a separate 336px scrollbox; top padding is outside the cap
- User-visible impact: Long drafts can make the total text surface 340px high rather than the oracle's 336px cap, changing card geometry and scroll extent.
- Reproduction: Paste a draft exceeding 14 lines and measure total text-surface/card height.
- Oracle reference: `InputBar.module.css:142-151,182-202`
- Rust reference: `input_bar.rs:774-800; metrics.rs:130-134`

### D8: defect-accessory-row-missing

- Oracle expectation: owner accessory renders in a flex row with gap 8 and padding 10px 12px 0
- Rust observation: InputBarProps has no accessory input and render hard-codes accessory to None
- User-visible impact: Hero/workspace accessory content cannot appear, deleting its row spacing and shifting the editor/button row upward.
- Reproduction: Mount a hero InputBar owner that supplies the oracle accessory workspace row.
- Oracle reference: `InputBar.tsx:470; InputBar.module.css:127-132`
- Rust reference: `input_bar.rs:498-503,764-767`

### D9: defect-activity-expanded-layout

- Oracle expectation: expanded activity hides tools and standardControls and makes trailing flex:1;margin-left:0
- Rust observation: activity_expanded only suppresses ContextMeter; tools/right/model remain in place and trailing never reflows
- User-visible impact: Expanded activity controls are compressed/misaligned rather than owning the composer row.
- Reproduction: Activate an activity occupant that reports expansion and compare row visibility/widths.
- Oracle reference: `InputBar.tsx:506-547; InputBar.module.css:458-463`
- Rust reference: `input_bar.rs:878-910,994-1014`

### D10: defect-notice-width-alignment

- Oracle expectation: root is align-items:center; notice width:100% but max-width composer card, margin-bottom 6, padding 4px 8px
- Rust observation: root never centers children; notice has no width/max-width/mx-auto and uses horizontal padding 10px
- User-visible impact: Info notices extend to the full padded composer width rather than aligning to the card width and oracle inset.
- Reproduction: Emit an info notice in a wide conversation and compare left/right edges with the composer card.
- Oracle reference: `InputBar.module.css:2-11,42-52`
- Rust reference: `input_bar.rs:703-742`

### D11: defect-empty-hero-dock-height

- Oracle expectation: hero dock is display:none when empty; non-hero reserves min-height 22px plus font delta
- Rust observation: dock_row always has min-height 22px in every variant, including an empty hero dock; no font-delta term
- User-visible impact: Empty hero composers retain an extra 22px+ strip below the card and vertical centering shifts.
- Reproduction: Open the empty hero composer with no dock/context-meter occupant and measure space below the card.
- Oracle reference: `InputBar.module.css:13-33; InputBar.tsx:598-603`
- Rust reference: `input_bar.rs:976-1015`

### D12: defect-placeholder-clamp-and-color

- Oracle expectation: placeholder is absolutely overlaid, caption-colored, ellipsized on one docked line or clamped to two hero lines; it does not participate in draft layout
- Rust observation: ComposerInput lays placeholder out as the draft text itself, uses primary text color at 50% alpha, wraps it to available width with no ellipsis or line clamp
- User-visible impact: Long placeholders can grow/wrap the input surface and use the wrong muted color rather than staying within oracle geometry.
- Reproduction: Use a long owner/default placeholder in docked and hero variants; measure input height and text truncation.
- Oracle reference: `InputBar.module.css:231-244,255-269`
- Rust reference: `rust/crates/ui-prelude/src/composer_view.rs:475-536,562-579`

### D13: defect-claim-hint-placement

- Oracle expectation: claim hint is CSS generated content after the last draft paragraph, inline in the text surface and hidden while composing
- Rust observation: hint is a separate sibling div appended to input_surface after the scrollable editor, outside the text run and scrollport
- User-visible impact: Command ghost hints align as a separate block/line rather than inline after the command token, changing draft height and caret alignment.
- Reproduction: Type a bare claiming command such as /goal and compare the ghost hint position with the oracle.
- Oracle reference: `InputBar.tsx:409-426; InputBar.module.css:210-220`
- Rust reference: `input_bar.rs:801-805`

## Additional residuals not counted

- Tooltip parity was not counted in the defect total: oracle plus/send/stop controls use delayed portal tooltips (`InputBar.tsx:508-520,548-594`), while the Rust circular button hides its label in a hidden child (`input_bar.rs:664`) and no tooltip behavior was found in this static pass.
- The Rust card uses an explicit 0.5px border (`input_bar.rs:816-819`) whereas the oracle uses layout-free elevation stroke/border 0 (`InputBar.module.css:64-72`). This was not counted because GPUI border-box behavior needs runtime measurement.
- Runtime screenshots and pixel measurements remain required once the builder lane publishes a manifest for the exact central commit.

## Exact source extraction and comparison commands

```sh
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse origin/gpui-rust-rewrite
git -C /Users/devin/repos/deepseek-harness show HEAD:packages/client/ui-conversation/src/client/skeleton/InputBar.tsx | nl -ba
git -C /Users/devin/repos/deepseek-harness show HEAD:packages/client/ui-conversation/src/client/skeleton/InputBar.module.css | nl -ba
git -C /Users/devin/repos/deepseek-harness show HEAD:packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css | nl -ba
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs | nl -ba
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/crates/client/ui-core/src/layout/metrics.rs | nl -ba
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/crates/client/ui-core/src/theme/palette.rs | nl -ba
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/crates/ui-prelude/src/composer_view.rs | nl -ba
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/composer-icons-geometry/static_compare.py
```

Full numbered source extracts are the `oracle-*.txt` and `rust-*.txt` files in this artifact directory. The mechanical matrix is `static-matrix.json`; its sanity extraction flags all passed (see `static_compare.log`). `commands.txt` records the principal commands exactly, including the manifest polling loop/final freshness check and screenshot copy/hash commands.
