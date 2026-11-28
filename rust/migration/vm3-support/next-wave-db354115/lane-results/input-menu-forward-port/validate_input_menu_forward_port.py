#!/usr/bin/env python3
"""Static TS-oracle parity validation for the input/menu forward-port lane."""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

CENTRAL = "db354115d3efc0d2b3d24f993323c0195cd8a73a"
MERGE_BASE = "1c43d94ade737421441d8fc778d9b95c216d285a"
INPUT_SOURCE = "origin/vm3rem15/inputbar-action-glyph-exactness"
MENU_SOURCE = "origin/vm3rem15/menu-surface-motion-host-parity"
WORKTREE = Path("/Users/devin/dsh16-lane-input-menu-forward-port")
ORACLE_ROOT = Path("/Users/devin/repos/deepseek-harness")

INPUT_RUST = Path("rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs")
TOOLTIP_RUST = Path("rust/crates/client/ui-primitives/src/units/u129b/tooltip.rs")
RENDER_RUST = Path("rust/crates/client/ui-primitives/src/units/u131a/render.rs")
MENU_RUST = Path("rust/crates/client/ui-primitives/src/units/u133a/menu.rs")
OWNED = [INPUT_RUST, TOOLTIP_RUST, RENDER_RUST, MENU_RUST]

INPUT_TSX = ORACLE_ROOT / "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx"
INPUT_CSS = ORACLE_ROOT / "packages/client/ui-conversation/src/client/skeleton/InputBar.module.css"
TOOLTIP_CSS = ORACLE_ROOT / "packages/client/ui-primitives/src/Tooltip.module.css"
MENU_SURFACE_TSX = ORACLE_ROOT / "packages/client/ui-primitives/src/MenuSurface.tsx"
MENU_SURFACE_CSS = ORACLE_ROOT / "packages/client/ui-primitives/src/MenuSurface.module.css"
MODAL_CSS = ORACLE_ROOT / "packages/client/ui-primitives/src/Modal.module.css"
MENU_TSX = ORACLE_ROOT / "packages/client/ui-primitives/src/Menu.tsx"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def git_text(rev_path: str) -> str:
    return subprocess.check_output(
        ["git", "-C", str(WORKTREE), "show", rev_path], text=True, encoding="utf-8"
    )


def must(pattern: str, text: str, label: str, flags: int = 0) -> str:
    match = re.search(pattern, text, flags)
    if not match:
        raise AssertionError(f"missing {label}")
    return match.group(1) if match.groups() else match.group(0)


def main() -> int:
    input_tsx = read(INPUT_TSX)
    input_css = read(INPUT_CSS)
    tooltip_css = read(TOOLTIP_CSS)
    menu_surface_tsx = read(MENU_SURFACE_TSX)
    menu_surface_css = read(MENU_SURFACE_CSS)
    modal_css = read(MODAL_CSS)
    menu_tsx = read(MENU_TSX)
    input_rs = read(WORKTREE / INPUT_RUST)
    tooltip_rs = read(WORKTREE / TOOLTIP_RUST)
    render_rs = read(WORKTREE / RENDER_RUST)
    menu_rs = read(WORKTREE / MENU_RUST)

    stop = must(
        r'<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor" />',
        input_tsx,
        "oracle stop rect",
    )
    circle = must(
        r'<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" strokeOpacity="0\.35" strokeWidth="2" />',
        input_tsx,
        "oracle sending circle",
    )
    arc = must(
        r'<path d="M8 2a6 6 0 0 1 6 6" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />',
        input_tsx,
        "oracle sending arc",
    )
    arrow = must(
        r'<path d="(M8\.3125 0\.980183[^"]+)" fill="currentColor" />',
        input_tsx,
        "oracle send arrow path",
    )
    rust_arrow = must(
        r'SEND_ARROW_ORACLE_PATH: &str = "([^"]+)";',
        input_rs,
        "Rust send arrow constant",
    )
    menu_transition_oracle = must(
        r"MENU_TRANSITION_MS = Object\.freeze\(\{ enter: (\d+), dismiss: (\d+), replace: (\d+), prepare: (\d+) \}\)",
        menu_surface_tsx,
        "oracle menu transitions",
    )
    # re.search with groups returns first group through must; use a direct match for all values.
    transition_match = re.search(
        r"MENU_TRANSITION_MS = Object\.freeze\(\{ enter: (\d+), dismiss: (\d+), replace: (\d+), prepare: (\d+) \}\)",
        menu_surface_tsx,
    )
    assert transition_match is not None
    oracle_transitions = tuple(int(value) for value in transition_match.groups())

    copied_exactly = {
        str(INPUT_RUST): input_rs == git_text(f"{INPUT_SOURCE}:{INPUT_RUST}"),
        str(TOOLTIP_RUST): tooltip_rs == git_text(f"{MENU_SOURCE}:{TOOLTIP_RUST}"),
        str(RENDER_RUST): render_rs == git_text(f"{MENU_SOURCE}:{RENDER_RUST}"),
        str(MENU_RUST): menu_rs == git_text(f"{MENU_SOURCE}:{MENU_RUST}"),
    }
    central_untouched_since_merge_base = {
        str(path): git_text(f"{CENTRAL}:{path}") == git_text(f"{MERGE_BASE}:{path}")
        for path in OWNED
    }

    checks = {
        "copied_cumulative_validated_file_bytes_exactly": all(copied_exactly.values()),
        "central_did_not_touch_owned_files_since_merge_base": all(central_untouched_since_merge_base.values()),
        "oracle_stop_markup_verbatim_in_rust": stop in input_rs,
        "stop_square_exact_numeric_geometry": all(
            token in input_rs
            for token in [
                "const STOP_RECT_X: f32 = 3.0;",
                "const STOP_RECT_Y: f32 = 3.0;",
                "const STOP_RECT_WIDTH: f32 = 10.0;",
                "const STOP_RECT_HEIGHT: f32 = 10.0;",
                "const STOP_RECT_RADIUS: f32 = 3.0;",
                "(13.0, 10.0)",
                "(3.0, 6.0)",
            ]
        ),
        "oracle_sending_circle_and_arc_markup_verbatim": circle in input_rs and arc in input_rs,
        "spinner_exact_geometry_constants": all(
            token in input_rs
            for token in [
                "const SENDING_CENTER: f32 = 8.0;",
                "const SENDING_RADIUS: f32 = 6.0;",
                "const SENDING_STROKE_WIDTH: f32 = 2.0;",
                "const SENDING_TRACK_OPACITY: f32 = 0.35;",
                "assert_eq!(geometry.outer_radius, 7.0);",
                "assert_eq!(geometry.inner_radius, 5.0);",
                "assert_eq!(geometry.cap_radius, 1.0);",
            ]
        ),
        "oracle_send_arrow_constant_is_verbatim": rust_arrow == arrow,
        "send_arrow_vector_parser_uses_absolute_oracle_path": all(
            token in input_rs
            for token in [
                "parse_absolute_oracle_path(SEND_ARROW_ORACLE_PATH)",
                "OraclePathOp::CubicTo",
                "builder.cubic_bezier_to",
                "OracleGlyphKind::Send => paint_oracle_send",
            ]
        ),
        "spinner_oracle_duration_and_clockwise_rotation": all(
            token in input_rs
            for token in [
                "const SENDING_SPIN_DURATION_MS: u64 = 800;",
                "const SENDING_SPIN_REDUCED_DURATION_MS: u64 = 2400;",
                "Animation::new(Duration::from_millis(sending_spin_duration_ms",
                ".repeat()",
                "progress * std::f32::consts::TAU",
            ]
        )
        and "animation: input-sending 800ms linear infinite" in input_css
        and "animation-duration: 2400ms" in input_css,
        "menu_transition_milliseconds_match_oracle": oracle_transitions == (40, 80, 10, 20)
        and all(
            token in render_rs
            for token in [
                "enter: 40,",
                "dismiss: 80,",
                "replace: 10,",
                "prepare: 20,",
            ]
        ),
        "menu_opacity_only_oracle_keyframes": all(
            token in menu_surface_css
            for token in [
                "@keyframes dsh-context-menu-in { from { opacity: 0; } to { opacity: 1; } }",
                "@keyframes dsh-context-menu-out { from { opacity: 1; } to { opacity: 0; } }",
            ]
        )
        and all(
            token in render_rs
            for token in [
                "MenuPhase::Enter => (0.0, 1.0)",
                "MenuPhase::Dismiss | MenuPhase::Replace => (1.0, 0.0)",
                "translate_x: 0.0",
                "translate_y: 0.0",
            ]
        ),
        "menu_easing_and_reduced_motion_match_oracle": "ease-out" in menu_surface_css
        and "ease-in" in menu_surface_css
        and "animation-duration: 0ms" in menu_surface_css
        and all(
            token in render_rs
            for token in [
                "(0.0, 0.0, 0.58, 1.0)",
                "(0.42, 0.0, 1.0, 1.0)",
                "duration_ms: if reduced_motion",
                "animated: !reduced_motion && phase != MenuPhase::Open",
                ".opacity(surface_motion.to_opacity)",
            ]
        ),
        "menu_contextual_phase_and_animation_identity": "phase={contextual ? exiting ?? 'enter' : undefined}" in menu_tsx
        and all(
            token in menu_rs
            for token in [
                "pub fn surface_id(mut self, id: impl Into<ElementId>) -> Self",
                "let effective_phase = if self.contextual",
                "MenuPhase::Open => MenuPhase::Enter",
                "ElementId::Name(\"menu-card\".into())",
                "menu_surface_motion_element(",
            ]
        )
        and all(
            token in render_rs
            for token in [
                "let animation_id: ElementId = (base_id, phase.as_str()).into();",
                "menu_surface_instance",
                "stable across one logical surface's renders",
            ]
        ),
        "tooltip_motion_exact_and_reduced_motion_disabled": "animation: tooltip-in 150ms var(--ds-ease-in-out)" in tooltip_css
        and "animation: none" in tooltip_css
        and all(
            token in tooltip_rs
            for token in [
                "Animation::new(Duration::from_millis(150))",
                ".with_easing(motion::ease_in_out)",
                "if self.host.reduced_motion",
                "bubble.into_any_element()",
            ]
        ),
        "tooltip_interaction_identity_host_facts": all(
            token in tooltip_rs
            for token in [
                "pub fn host_facts(mut self, host: PrimitiveHostFacts) -> Self",
                "pub fn reduced_motion(mut self, reduced_motion: bool) -> Self",
                "this.model.pointer_enter(false, any_hover)",
                "self.focus(self.host.pointer_input_modality, cx)",
                "if matches!(key, \"escape\" | \"tab\")",
                "if self.model.pinned",
            ]
        ),
        "modal_motion_and_reduced_motion_oracle": "var(--ds-transition-duration) var(--ds-ease-in-out)" in modal_css
        and "animation: none" in modal_css
        and all(
            token in render_rs
            for token in [
                "Animation::new(motion::STANDARD).with_easing(motion::ease_in_out)",
                "if host.reduced_motion",
                "\"modal-mask-enter\"",
                "\"modal-dialog-enter\"",
            ]
        ),
        "no_hand_approximated_action_glyph_assets": all(
            token not in input_rs
            for token in ["loading-outline", "send-outline", "icon_asset_path", "svg()"]
        ),
    }

    central_platform = git_text(
        f"{CENTRAL}:rust/crates/client/ui-primitives/src/units/u131b/platform.rs"
    )
    integration = {
        "primitive_host_facts_present_in_central_u131b": "pub struct PrimitiveHostFacts" in central_platform,
        "required_by_owned_files": "use crate::units::u131b::PrimitiveHostFacts;" in tooltip_rs
        or "use crate::units::u131b::PrimitiveHostFacts;" in render_rs
        or "use crate::units::u131b::PrimitiveHostFacts;" in menu_rs,
    }

    result = {
        "ok": all(checks.values()),
        "checks": checks,
        "copied_exactly": copied_exactly,
        "central_untouched_since_merge_base": central_untouched_since_merge_base,
        "integration": integration,
        "oracle": {
            "input_stop_rect": stop,
            "input_sending_circle": circle,
            "input_sending_arc": arc,
            "input_send_arrow_path": arrow,
            "input_spin_ms": {"normal": 800, "reduced": 2400},
            "menu_transition_ms": {
                "enter": oracle_transitions[0],
                "dismiss": oracle_transitions[1],
                "replace": oracle_transitions[2],
                "prepare": oracle_transitions[3],
            },
        },
        "owned_files": [str(path) for path in OWNED],
    }
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
