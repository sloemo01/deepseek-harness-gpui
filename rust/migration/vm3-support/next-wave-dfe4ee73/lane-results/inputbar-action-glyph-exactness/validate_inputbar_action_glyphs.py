#!/usr/bin/env python3
"""Static oracle/Rust parity validation for the input-bar action glyph lane."""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ORACLE_ROOT = Path("/Users/devin/repos/deepseek-harness")
WORKTREE = Path("/Users/devin/dsh13-lane-inputbar-action-glyph-exactness")
ORACLE_TSX = ORACLE_ROOT / "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx"
ORACLE_CSS = ORACLE_ROOT / "packages/client/ui-conversation/src/client/skeleton/InputBar.module.css"
RUST = WORKTREE / "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs"


def must(pattern: str, text: str, label: str) -> str:
    match = re.search(pattern, text)
    if not match:
        raise AssertionError(f"missing {label}")
    return match.group(1) if match.groups() else match.group(0)


def main() -> int:
    oracle = ORACLE_TSX.read_text()
    css = ORACLE_CSS.read_text()
    rust = RUST.read_text()

    stop = must(
        r'<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor" />',
        oracle,
        "oracle stop rect",
    )
    circle = must(
        r'<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" strokeOpacity="0\.35" strokeWidth="2" />',
        oracle,
        "oracle sending circle",
    )
    arc = must(
        r'<path d="M8 2a6 6 0 0 1 6 6" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />',
        oracle,
        "oracle sending arc",
    )
    arrow = must(
        r'<path d="(M8\.3125 0\.980183[^"]+)" fill="currentColor" />',
        oracle,
        "oracle send arrow path",
    )
    rust_arrow = must(
        r'SEND_ARROW_ORACLE_PATH: &str = "([^"]+)";',
        rust,
        "Rust send arrow constant",
    )

    glyph_match = re.search(
        r"fn primary_glyph\([^\n]+\) -> InputActionGlyph \{(?P<body>.*?)\n\}",
        rust,
        re.S,
    )
    if not glyph_match:
        raise AssertionError("missing primary glyph precedence function")
    glyph_fn = glyph_match.group("body")
    stop_pos = glyph_fn.find("decision.primary_stops")
    sending_pos = glyph_fn.find("decision.sending")
    retry_pos = glyph_fn.find("decision.primary_retries")

    checks = {
        "oracle_stop_markup_verbatim_in_rust": stop in rust,
        "oracle_sending_circle_markup_verbatim_in_rust": circle in rust,
        "oracle_sending_arc_markup_verbatim_in_rust": arc in rust,
        "oracle_send_arrow_path_verbatim_in_rust": arrow in rust,
        "rust_arrow_constant_equals_oracle": rust_arrow == arrow,
        "oracle_spin_duration_800ms_in_css": "animation: input-sending 800ms linear infinite" in css,
        "rust_spin_duration_800ms": "const SENDING_SPIN_DURATION_MS: u64 = 800;" in rust,
        "no_loading_outline_substitution": "loading-outline" not in rust,
        "no_send_outline_substitution": "send-outline" not in rust,
        "no_icon_asset_path_for_action_glyph": "icon_asset_path" not in rust,
        "no_asset_svg_element_for_action_glyph": "svg()" not in rust,
        "vector_stop_painter_present": "fn paint_oracle_stop" in rust,
        "vector_sending_painter_present": "fn paint_oracle_sending" in rust,
        "vector_send_painter_present": "fn paint_oracle_send" in rust,
        "stop_round_rect_origin_and_radius_geometry": all(
            token in rust
            for token in [
                "builder.move_to(at(6.0, 3.0));",
                "builder.line_to(at(13.0, 3.0));",
                "builder.arc_to(corner, px(0.0), false, true, at(16.0, 6.0));",
                "builder.arc_to(corner, px(0.0), false, true, at(6.0, 3.0));",
                "oracle_radii(&bounds, 3.0, 3.0)",
            ]
        ),
        "spinner_track_geometry": all(
            token in rust
            for token in [
                "PathBuilder::stroke(px(2.0 * scale))",
                "oracle_radii(&bounds, 6.0, 6.0)",
                "track.move_to(at(14.0, 8.0));",
                "track.arc_to(radius, px(0.0), true, true, at(2.0, 8.0));",
                "track.arc_to(radius, px(0.0), true, true, at(14.0, 8.0));",
                "a: color.a * 0.35",
            ]
        ),
        "spinner_round_cap_annulus_geometry": all(
            token in rust
            for token in [
                "oracle_radii(&bounds, 7.0, 7.0)",
                "oracle_radii(&bounds, 5.0, 5.0)",
                "spinning_at(8.0, 1.0)",
                "spinning_at(15.0, 8.0)",
                "spinning_at(13.0, 8.0)",
                "spinning_at(8.0, 3.0)",
            ]
        )
        and rust.count("oracle_radii(&bounds, 1.0, 1.0)") == 2,
        "primary_precedence_stop_then_sending_then_retry": 0 <= stop_pos < sending_pos < retry_pos,
        "independent_and_primary_stop_share_exact_glyph": rust.count("Self::stop_glyph(") >= 2,
        "unit_geometry_tests_present": all(
            token in rust
            for token in [
                "oracle_action_markup_is_pinned_verbatim",
                "send_arrow_oracle_path_expands_exact_absolute_commands",
                "spinner_rotation_is_clockwise_about_the_viewbox_center",
                "primary_glyph_selection_matches_oracle_precedence",
            ]
        ),
    }

    result = {
        "oracle_files": {
            "tsx": str(ORACLE_TSX),
            "css": str(ORACLE_CSS),
        },
        "rust_file": str(RUST),
        "oracle_geometry": {
            "stop_rect": stop,
            "sending_circle": circle,
            "sending_arc": arc,
            "send_arrow_path": arrow,
            "spin_duration_ms": 800,
        },
        "checks": checks,
        "all_passed": all(checks.values()),
    }
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result["all_passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
