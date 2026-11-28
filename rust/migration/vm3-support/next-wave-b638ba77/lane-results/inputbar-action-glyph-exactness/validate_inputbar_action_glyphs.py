#!/usr/bin/env python3
"""Static oracle/Rust parity validation for input-bar action glyph exactness.

This validator deliberately recomputes the vector geometry from the oracle
markup instead of pinning implementation-shaped tokens. The prior wave's
validator accepted a rounded-rectangle outline expanded to the 16px viewBox
edge even though the oracle rect is only 10x10 ending at coordinate 13.
"""

from __future__ import annotations

import json
import math
import re
import sys
from pathlib import Path

ORACLE_ROOT = Path("/Users/devin/repos/deepseek-harness")
WORKTREE = Path("/Users/devin/dsh15-lane-inputbar-action-glyph-exactness")
ORACLE_TSX = ORACLE_ROOT / "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx"
ORACLE_CSS = ORACLE_ROOT / "packages/client/ui-conversation/src/client/skeleton/InputBar.module.css"
RUST = WORKTREE / "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs"


def must_match(pattern: str, text: str, label: str) -> re.Match[str]:
    match = re.search(pattern, text, re.S)
    if not match:
        raise AssertionError(f"missing {label}")
    return match


def number(match: re.Match[str], name: str) -> float:
    return float(match.group(name))


def rust_f32(rust: str, name: str) -> float:
    return float(must_match(rf"const {name}: f32 = ([0-9.]+);", rust, name).group(1))


def rust_u64(rust: str, name: str) -> int:
    return int(must_match(rf"const {name}: u64 = ([0-9]+);", rust, name).group(1))


def close(a: float, b: float) -> bool:
    return math.isclose(a, b, rel_tol=0.0, abs_tol=1e-6)


def block(text: str, start: str, end: str) -> str:
    try:
        return text[text.index(start) : text.index(end, text.index(start))]
    except ValueError as error:
        raise AssertionError(f"missing block {start!r}..{end!r}") from error


def main() -> int:
    oracle = ORACLE_TSX.read_text()
    css = ORACLE_CSS.read_text()
    rust = RUST.read_text()

    stop_match = must_match(
        r'<rect x="(?P<x>[0-9.]+)" y="(?P<y>[0-9.]+)" width="(?P<width>[0-9.]+)" height="(?P<height>[0-9.]+)" rx="(?P<rx>[0-9.]+)" fill="currentColor" />',
        oracle,
        "oracle stop rect",
    )
    circle_match = must_match(
        r'<circle cx="(?P<cx>[0-9.]+)" cy="(?P<cy>[0-9.]+)" r="(?P<r>[0-9.]+)" fill="none" stroke="currentColor" strokeOpacity="(?P<opacity>[0-9.]+)" strokeWidth="(?P<stroke>[0-9.]+)" />',
        oracle,
        "oracle sending circle",
    )
    arc_match = must_match(
        r'<path d="(?P<d>M8 2a6 6 0 0 1 6 6)" fill="none" stroke="currentColor" strokeWidth="(?P<stroke>[0-9.]+)" strokeLinecap="round" />',
        oracle,
        "oracle sending arc",
    )
    arrow_match = must_match(
        r'<path d="(?P<d>M8\.3125 0\.980183[^"]+)" fill="currentColor" />',
        oracle,
        "oracle send arrow path",
    )
    oracle_arrow = arrow_match.group("d")
    rust_arrow = must_match(
        r'SEND_ARROW_ORACLE_PATH: &str = "([^"]+)";',
        rust,
        "Rust send arrow constant",
    ).group(1)

    oracle_stop = {name: number(stop_match, name) for name in ("x", "y", "width", "height", "rx")}
    oracle_circle = {name: number(circle_match, name) for name in ("cx", "cy", "r", "opacity", "stroke")}
    oracle_arc_stroke = number(arc_match, "stroke")

    rust_stop = {
        "x": rust_f32(rust, "STOP_RECT_X"),
        "y": rust_f32(rust, "STOP_RECT_Y"),
        "width": rust_f32(rust, "STOP_RECT_WIDTH"),
        "height": rust_f32(rust, "STOP_RECT_HEIGHT"),
        "rx": rust_f32(rust, "STOP_RECT_RADIUS"),
    }
    rust_circle = {
        "center": rust_f32(rust, "SENDING_CENTER"),
        "radius": rust_f32(rust, "SENDING_RADIUS"),
        "stroke": rust_f32(rust, "SENDING_STROKE_WIDTH"),
        "opacity": rust_f32(rust, "SENDING_TRACK_OPACITY"),
    }

    left = oracle_stop["x"]
    top = oracle_stop["y"]
    right = left + oracle_stop["width"]
    bottom = top + oracle_stop["height"]
    radius = oracle_stop["rx"]
    expected_stop_outline = [
        (left + radius, top),
        (right - radius, top),
        (right, top + radius),
        (right, bottom - radius),
        (right - radius, bottom),
        (left + radius, bottom),
        (left, bottom - radius),
        (left, top + radius),
    ]

    center = oracle_circle["cx"]
    stroke = oracle_circle["stroke"]
    half_stroke = stroke / 2.0
    track_radius = oracle_circle["r"]
    outer_radius = track_radius + half_stroke
    inner_radius = track_radius - half_stroke
    expected_sending = {
        "track_right": (center + track_radius, center),
        "track_left": (center - track_radius, center),
        "outer_top": (center, center - outer_radius),
        "outer_right": (center + outer_radius, center),
        "inner_right": (center + inner_radius, center),
        "inner_top": (center, center - inner_radius),
    }

    stop_fn = block(rust, "fn oracle_stop_outline()", "/// Vector geometry derived")
    sending_fn = block(rust, "fn oracle_sending_geometry()", "fn paint_oracle_stop")
    stop_paint = block(rust, "fn paint_oracle_stop", "fn paint_oracle_sending")
    sending_paint = block(rust, "fn paint_oracle_sending", "fn paint_oracle_send(")
    tests = rust[rust.index("#[cfg(test)]") :]

    glyph_match = must_match(
        r"fn primary_glyph\([^\n]+\) -> InputActionGlyph \{(?P<body>.*?)\n\}",
        rust,
        "primary glyph precedence function",
    )
    glyph_fn = glyph_match.group("body")
    stop_pos = glyph_fn.find("decision.primary_stops")
    sending_pos = glyph_fn.find("decision.sending")
    retry_pos = glyph_fn.find("decision.primary_retries")
    annulus_flags = re.findall(
        r"arc\.arc_to\(\s*oracle_radii\([\s\S]*?px\(0\.0\),\s*(false|true),\s*(false|true),",
        sending_paint,
    )
    track_flags = re.findall(
        r"track\.arc_to\([\s\S]*?px\(0\.0\),\s*(false|true),\s*(false|true),",
        sending_paint,
    )

    checks = {
        "oracle_stop_has_two_identical_rect_instances": oracle.count(stop_match.group(0)) == 2,
        "oracle_sending_markup_exact": arc_match.group("d") == "M8 2a6 6 0 0 1 6 6",
        "oracle_spin_duration_800ms_in_css": "animation: input-sending 800ms linear infinite" in css,
        "rust_arrow_constant_equals_oracle_verbatim": rust_arrow == oracle_arrow,
        "rust_spin_duration_800ms": rust_u64(rust, "SENDING_SPIN_DURATION_MS") == 800,
        "oracle_reduced_motion_spin_duration_2400ms_in_css": "@media (prefers-reduced-motion: reduce)" in css
        and "animation-duration: 2400ms" in css,
        "rust_reduced_motion_spin_duration_2400ms": rust_u64(rust, "SENDING_SPIN_REDUCED_DURATION_MS") == 2400
        and re.search(r"sending_spin_duration_ms\(\s*facts\.reduced_motion,?\s*\)", rust) is not None
        and "assert_eq!(sending_spin_duration_ms(true), 2400);" in tests,
        "rust_stop_constants_equal_oracle_attributes": all(close(rust_stop[k], oracle_stop[k]) for k in oracle_stop),
        "rust_sending_constants_equal_oracle_attributes": close(rust_circle["center"], oracle_circle["cx"])
        and close(rust_circle["center"], oracle_circle["cy"])
        and close(rust_circle["radius"], oracle_circle["r"])
        and close(rust_circle["stroke"], oracle_circle["stroke"])
        and close(rust_circle["stroke"], oracle_arc_stroke)
        and close(rust_circle["opacity"], oracle_circle["opacity"]),
        "recomputed_stop_outline_ends_at_rect_extent_13": close(right, 13.0) and close(bottom, 13.0),
        "stop_outline_is_derived_from_extents_not_viewbox_edge": all(
            token in stop_fn
            for token in [
                "let right = left + STOP_RECT_WIDTH;",
                "let bottom = top + STOP_RECT_HEIGHT;",
                "(right - radius, top)",
                "(right, bottom - radius)",
                "(left, top + radius)",
            ]
        ),
        "wrong_viewbox_edge_stop_coordinates_absent": all(
            token not in stop_paint
            for token in ["at(16.0, 6.0)", "at(16.0, 13.0)", "at(13.0, 16.0)", "at(6.0, 16.0)"]
        ),
        "stop_painter_uses_exact_outline_and_radius": "oracle_stop_outline()" in stop_paint
        and "oracle_radii(&bounds, STOP_RECT_RADIUS, STOP_RECT_RADIUS)" in stop_paint
        and stop_paint.count("builder.arc_to(corner") == 4,
        "stop_unit_test_contains_recomputed_oracle_outline": all(
            f"({x:.1f}, {y:.1f})" in tests for x, y in expected_stop_outline
        ),
        "sending_geometry_derivation_matches_circle_stroke_math": all(
            token in sending_fn
            for token in [
                "let cap_radius = SENDING_STROKE_WIDTH / 2.0;",
                "let outer_radius = radius + cap_radius;",
                "let inner_radius = radius - cap_radius;",
                "track_right: (center + radius, center)",
                "track_left: (center - radius, center)",
                "outer_top: (center, center - outer_radius)",
                "outer_right: (center + outer_radius, center)",
                "inner_right: (center + inner_radius, center)",
                "inner_top: (center, center - inner_radius)",
            ]
        ),
        "recomputed_spinner_endpoints_match_oracle_math": expected_sending
        == {
            "track_right": (14.0, 8.0),
            "track_left": (2.0, 8.0),
            "outer_top": (8.0, 1.0),
            "outer_right": (15.0, 8.0),
            "inner_right": (13.0, 8.0),
            "inner_top": (8.0, 3.0),
        },
        "spinner_track_uses_derived_radius_width_opacity": all(
            token in sending_paint
            for token in [
                "PathBuilder::stroke(px(geometry.stroke_width * scale))",
                "oracle_radii(&bounds, geometry.radius, geometry.radius)",
                "a: color.a * geometry.track_opacity",
                "at(geometry.track_right.0, geometry.track_right.1)",
                "at(geometry.track_left.0, geometry.track_left.1)",
            ]
        ),
        "spinner_annulus_and_round_caps_use_derived_geometry": all(
            token in sending_paint
            for token in [
                "spinning_at(geometry.outer_top)",
                "spinning_at(geometry.outer_right)",
                "spinning_at(geometry.inner_right)",
                "spinning_at(geometry.inner_top)",
                "oracle_radii(&bounds, geometry.outer_radius, geometry.outer_radius)",
                "oracle_radii(&bounds, geometry.inner_radius, geometry.inner_radius)",
                "oracle_radii(&bounds, geometry.cap_radius, geometry.cap_radius)",
            ]
        ),
        "spinner_svg_sweep_directions_exact": annulus_flags
        == [("false", "true"), ("false", "true"), ("false", "false"), ("false", "true")]
        and track_flags == [("true", "true"), ("true", "true")],
        "primary_precedence_stop_then_sending_then_retry": 0 <= stop_pos < sending_pos < retry_pos,
        "independent_and_primary_stop_share_exact_glyph": rust.count("Self::stop_glyph(") >= 2,
        "no_loading_outline_substitution": "loading-outline" not in rust,
        "no_send_outline_substitution": "send-outline" not in rust,
        "vector_action_glyph_painters_present": all(
            token in rust
            for token in ["fn paint_oracle_stop", "fn paint_oracle_sending", "fn paint_oracle_send"]
        ),
        "unit_geometry_tests_present": all(
            token in tests
            for token in [
                "stop_outline_uses_rect_extents_not_viewbox_edge",
                "sending_geometry_is_derived_from_exact_circle_and_stroke_values",
                "send_arrow_oracle_path_expands_exact_absolute_commands",
                "spinner_rotation_is_clockwise_about_the_viewbox_center",
                "primary_glyph_selection_matches_oracle_precedence",
                "stop_visibility_state_derivation_matches_oracle_branches",
            ]
        ),
    }

    result = {
        "oracle_files": {"tsx": str(ORACLE_TSX), "css": str(ORACLE_CSS)},
        "rust_file": str(RUST),
        "oracle_geometry": {
            "stop_rect": dict(oracle_stop),
            "sending_circle": dict(oracle_circle),
            "sending_arc_d": arc_match.group("d"),
            "send_arrow_path": oracle_arrow,
            "spin_duration_ms": 800,
        },
        "recomputed_geometry": {
            "stop_outline": expected_stop_outline,
            "sending": {key: list(value) for key, value in expected_sending.items()},
            "outer_radius": outer_radius,
            "inner_radius": inner_radius,
            "cap_radius": half_stroke,
        },
        "checks": checks,
        "all_passed": all(checks.values()),
    }
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result["all_passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
