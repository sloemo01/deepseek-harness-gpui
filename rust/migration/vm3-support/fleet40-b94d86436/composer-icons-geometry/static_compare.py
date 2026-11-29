#!/usr/bin/env python3
"""Mechanical source comparison for fleet lane composer-icons-geometry.

Reads only git objects; writes no repository files. The checks encode exact
oracle fragments from InputBar TSX/CSS and their Rust/GPUI counterparts.
"""
import json
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path(__file__).resolve().parent
CENTRAL = "b94d86436aaa20a324f00ddacd43788c1bc2ffb0"
RUST_REPO = "/Users/devin/repos/deepseek-harness-gpui"
ORACLE_REPO = "/Users/devin/repos/deepseek-harness"


def git_show(repo, rev, path):
    return subprocess.check_output(["git", "-C", repo, "show", f"{rev}:{path}"], text=True)


def line_no(text, needle):
    for index, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return index
    return None


def contains(text, needle):
    return needle in text


oracle_tsx = git_show(ORACLE_REPO, "HEAD", "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx")
oracle_css = git_show(ORACLE_REPO, "HEAD", "packages/client/ui-conversation/src/client/skeleton/InputBar.module.css")
oracle_root_css = git_show(ORACLE_REPO, "HEAD", "packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css")
rust_bar = git_show(RUST_REPO, CENTRAL, "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs")
rust_metrics = git_show(RUST_REPO, CENTRAL, "rust/crates/client/ui-core/src/layout/metrics.rs")
rust_palette = git_show(RUST_REPO, CENTRAL, "rust/crates/client/ui-core/src/theme/palette.rs")
rust_icons = git_show(RUST_REPO, CENTRAL, "rust/crates/ui-prelude/src/generated/icons.rs")
rust_composer_view = git_show(RUST_REPO, CENTRAL, "rust/crates/ui-prelude/src/composer_view.rs")
oracle_icons = git_show(ORACLE_REPO, "HEAD", "packages/client/ui-primitives/src/icons/artwork.ts")

oracle_commit = subprocess.check_output(["git", "-C", ORACLE_REPO, "rev-parse", "HEAD"], text=True).strip()
rust_head = subprocess.check_output(["git", "-C", RUST_REPO, "rev-parse", "HEAD"], text=True).strip()

checks = []

def check(check_id, status, oracle_ref, rust_ref, oracle_expected, rust_observed, impact, reproduction):
    checks.append({
        "id": check_id,
        "status": status,
        "oracle_ref": oracle_ref,
        "rust_ref": rust_ref,
        "oracle_expected": oracle_expected,
        "rust_observed": rust_observed,
        "impact": impact,
        "reproduction": reproduction,
    })

# Passes: exact or effectively exact geometry/artwork facts.
check(
    "pass-round-button-diameter", "pass",
    "packages/client/ui-conversation/src/client/skeleton/InputBar.module.css:332-340,392-400",
    "rust/crates/client/ui-core/src/layout/metrics.rs:137; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:635-640",
    "attach/send controls width:32px;height:32px;border-radius:999px;display:grid;place-items:center",
    "ROUND_BUTTON=32.0; circular_button uses w/h ROUND_BUTTON, rounded half, centered flex",
    "Default circular control outer geometry matches in the simple state.",
    "Static token comparison only.",
)
check(
    "pass-plus-artwork", "pass",
    "packages/client/ui-primitives/src/icons/artwork.ts:36; InputBar.tsx:519",
    "rust/crates/ui-prelude/src/generated/icons.rs:120-124; input_bar.rs:869-872",
    "IconPlusOutlineMedium size=14 with M8 2V14 / M2 8H14, Medium stroke 1.3",
    "plus-outline medium has identical path data and input bar renders size 14",
    "Command-button glyph geometry matches.",
    "Canonical SVG path comparison.",
)
check(
    "pass-send-and-spinner-artwork", "pass",
    "InputBar.tsx:581-590",
    "rust/crates/ui-prelude/src/generated/icons.rs:526-537; input_bar.rs:925-948",
    "send arrow path and sending circle/arc use the same path data at 16px",
    "composer-send-exact and composer-sending-exact embed the same path data at 16px",
    "Static artwork parity for normal send and sending spinner.",
    "Canonical SVG path comparison.",
)
check(
    "pass-stop-shape", "pass",
    "InputBar.tsx:558-560,577-579",
    "rust/crates/ui-prelude/src/generated/icons.rs:358-362; input_bar.rs:911-927",
    "rounded square x/y=3,width/height=10,rx=3",
    "stop-fill path covers x/y 3..13 with radius 3",
    "Stop glyph geometry is equivalent.",
    "SVG rectangle/path geometry comparison.",
)

# Defects.
check(
    "defect-primary-fill-token", "fail",
    "InputBar.module.css:392-408,415-419; packages/client/ui-theme/src/styles/design-platform.css:212,364",
    "input_bar.rs:640-645,656-661; palette.rs:70-73,311-315",
    "primary composer button uses --dsw-alias-button-info-fill and info hover (blue DeepSeek token)",
    "circular_button uses alias_button_primary_fill and alias_button_primary_hover (brand ink/light neutral), not button_info",
    "Send/stop circular buttons render the wrong fill color in both themes.",
    "Inspect a nonempty draft or running state; compare the circular trailing button color against oracle.",
)
check(
    "defect-disabled-and-sending-opacity", "fail",
    "InputBar.module.css:353-356,421-431",
    "input_bar.rs:654 and absence of a sending opacity/cursor special case",
    "add disabled opacity .5; primary disabled opacity .4; sending disabled primary opacity 1 and cursor progress",
    "all disabled circular buttons use opacity .55; no sending exception or progress cursor exists",
    "Disabled and sending button brightness/state diverge; sending can look inactive instead of full-strength busy.",
    "Disable the composer or enter InputPhase::Sending and inspect button opacity/cursor.",
)
check(
    "defect-continue-icon-scale", "fail",
    "InputBar.tsx:585-587; InputBar.module.css:410-413",
    "input_bar.rs:944-946",
    "triangle-right fill at size 16 carries .continueIcon transform:scale(1.5), a 24px visual footprint",
    "triangle-right-fill is rendered at size 16 with no scale transform",
    "Continue-generation primary icon is visibly too small.",
    "Create a retryable continuation state and compare the primary glyph footprint.",
)
check(
    "defect-spinner-motion", "fail",
    "InputBar.module.css:433-445",
    "input_bar.rs:934-942",
    "sending spinner duration 800ms; reduced-motion duration 2400ms",
    "hardcoded animation duration 900ms and no reduced-motion branch",
    "Busy send animation speed and accessibility behavior diverge.",
    "Enter InputPhase::Sending, measure rotation cadence with normal and reduced-motion settings.",
)
check(
    "defect-toolbar-layout-algorithm", "fail",
    "InputBar.module.css:273-286,312-321,458-463; InputBar.tsx:538-544",
    "input_bar.rs:878-900,963-972",
    "row has flex-wrap, justify-content:space-between; tools/modes/trailing are intrinsic-width flex groups; right+model live in standardControls",
    "row has no flex-wrap or space-between; tools is flex_1; right/model/activity are appended directly to trailing",
    "Narrow or crowded composers overflow/align differently instead of wrapping and re-anchoring like the oracle.",
    "Resize the card narrow enough that permission/plan/model controls crowd the row; compare wrapping and right alignment.",
)
check(
    "defect-compact-row-gap", "fail",
    "InputBar.module.css:323-330",
    "input_bar.rs:883,900,967",
    "within a row container at max-width 560px, tools/modes/trailing gaps compact from 12px to 8px",
    "all row/group gaps are fixed at 12px; no container-width compact rule exists",
    "Narrow cards lose 4px per inter-control gap and overflow earlier.",
    "Use a composer row container <=560px with multiple controls visible and measure gaps.",
)
check(
    "defect-input-scrollport-cap", "fail",
    "InputBar.module.css:142-151,182-202",
    "input_bar.rs:774-800; metrics.rs:130-134",
    ".scroll itself is the only scrolling box capped at 336px; the padded 36/52px input lives inside that scrollport",
    "outer input_surface owns pt/pr/pl and min-height, then nests a separate 336px scrollbox; top padding is outside the cap",
    "Long drafts can make the total text surface 340px high rather than the oracle's 336px cap, changing card geometry and scroll extent.",
    "Paste a draft exceeding 14 lines and measure total text-surface/card height.",
)
check(
    "defect-accessory-row-missing", "fail",
    "InputBar.tsx:470; InputBar.module.css:127-132",
    "input_bar.rs:498-503,764-767",
    "owner accessory renders in a flex row with gap 8 and padding 10px 12px 0",
    "InputBarProps has no accessory input and render hard-codes accessory to None",
    "Hero/workspace accessory content cannot appear, deleting its row spacing and shifting the editor/button row upward.",
    "Mount a hero InputBar owner that supplies the oracle accessory workspace row.",
)
check(
    "defect-activity-expanded-layout", "fail",
    "InputBar.tsx:506-547; InputBar.module.css:458-463",
    "input_bar.rs:878-910,994-1014",
    "expanded activity hides tools and standardControls and makes trailing flex:1;margin-left:0",
    "activity_expanded only suppresses ContextMeter; tools/right/model remain in place and trailing never reflows",
    "Expanded activity controls are compressed/misaligned rather than owning the composer row.",
    "Activate an activity occupant that reports expansion and compare row visibility/widths.",
)
check(
    "defect-notice-width-alignment", "fail",
    "InputBar.module.css:2-11,42-52",
    "input_bar.rs:703-742",
    "root is align-items:center; notice width:100% but max-width composer card, margin-bottom 6, padding 4px 8px",
    "root never centers children; notice has no width/max-width/mx-auto and uses horizontal padding 10px",
    "Info notices extend to the full padded composer width rather than aligning to the card width and oracle inset.",
    "Emit an info notice in a wide conversation and compare left/right edges with the composer card.",
)
check(
    "defect-empty-hero-dock-height", "fail",
    "InputBar.module.css:13-33; InputBar.tsx:598-603",
    "input_bar.rs:976-1015",
    "hero dock is display:none when empty; non-hero reserves min-height 22px plus font delta",
    "dock_row always has min-height 22px in every variant, including an empty hero dock; no font-delta term",
    "Empty hero composers retain an extra 22px+ strip below the card and vertical centering shifts.",
    "Open the empty hero composer with no dock/context-meter occupant and measure space below the card.",
)
check(
    "defect-placeholder-clamp-and-color", "fail",
    "InputBar.module.css:231-244,255-269",
    "rust/crates/ui-prelude/src/composer_view.rs:475-536,562-579",
    "placeholder is absolutely overlaid, caption-colored, ellipsized on one docked line or clamped to two hero lines; it does not participate in draft layout",
    "ComposerInput lays placeholder out as the draft text itself, uses primary text color at 50% alpha, wraps it to available width with no ellipsis or line clamp",
    "Long placeholders can grow/wrap the input surface and use the wrong muted color rather than staying within oracle geometry.",
    "Use a long owner/default placeholder in docked and hero variants; measure input height and text truncation.",
)
check(
    "defect-claim-hint-placement", "fail",
    "InputBar.tsx:409-426; InputBar.module.css:210-220",
    "input_bar.rs:801-805",
    "claim hint is CSS generated content after the last draft paragraph, inline in the text surface and hidden while composing",
    "hint is a separate sibling div appended to input_surface after the scrollable editor, outside the text run and scrollport",
    "Command ghost hints align as a separate block/line rather than inline after the command token, changing draft height and caret alignment.",
    "Type a bare claiming command such as /goal and compare the ghost hint position with the oracle.",
)

# Sanity assertions so stale source or extraction drift is visible in the evidence.
sanity = {
    "oracle_uses_info_fill": contains(oracle_css, "background: var(--dsw-alias-button-info-fill);"),
    "rust_uses_primary_fill": contains(rust_bar, "palette.alias_button_primary_fill"),
    "oracle_has_compact_rule": "@container (max-width: 560px)" in oracle_css,
    "rust_has_no_container_rule": "@container" not in rust_bar and "560" not in rust_bar,
    "oracle_continue_scale": "transform: scale(1.5);" in oracle_css,
    "rust_continue_scale_absent": "scale(1.5" not in rust_bar,
    "oracle_spinner_800": "input-sending 800ms" in oracle_css,
    "rust_spinner_900": "Duration::from_millis(900)" in rust_bar,
    "rust_accessory_none": "let accessory: Option<AnyElement> = None;" in rust_bar,
    "rust_activity_only_meter": rust_bar.count("activity_expanded") == 2,
    "oracle_placeholder_absolute": "position: absolute;" in oracle_css and "text-overflow: ellipsis;" in oracle_css,
    "rust_placeholder_is_draft_text": "input.placeholder.clone()" in rust_composer_view and "muted.a *= 0.5" in rust_composer_view,
    "oracle_hint_generated_inline": ".input p:last-child::after" in oracle_css,
    "rust_hint_is_sibling": "input_surface.child(div().text_color" in rust_bar,
    "plus_path_exact": "M8 2V14" in oracle_icons and "M8 2V14" in rust_icons,
    "send_path_exact": "M8.3125 0.980183" in oracle_tsx and "M8.3125 0.980183" in rust_icons,
}

matrix = {
    "lane": "composer-icons-geometry",
    "generated_at": datetime.now(timezone.utc).isoformat().replace("+00:00", "Z"),
    "central_commit": CENTRAL,
    "rust_checkout_head_note": rust_head + " (parent checkout intentionally not switched; Rust source read from exact central git object)",
    "oracle_commit": oracle_commit,
    "comparison_mode": "static mechanical git-object comparison",
    "checks": checks,
    "defect_count": sum(1 for row in checks if row["status"] == "fail"),
    "pass_count": sum(1 for row in checks if row["status"] == "pass"),
    "sanity": sanity,
}
(ART / "static-matrix.json").write_text(json.dumps(matrix, indent=2) + "\n")
print(json.dumps({"defect_count": matrix["defect_count"], "pass_count": matrix["pass_count"], "sanity_failed": [k for k, v in sanity.items() if not v]}, indent=2))
