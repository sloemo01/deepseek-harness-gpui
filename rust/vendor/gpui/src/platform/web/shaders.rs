//! GLSL ES 3.00 ports of `platform/blade/shaders.wgsl`.
//!
//! The coverage, border, dash, shadow, gradient, and gamma math is kept
//! line-for-line with the WGSL source so the browser renders the same pixels
//! as the native renderers. Differences are mechanical: WebGL2 has no storage
//! buffers, so primitives arrive as per-instance vertex attributes and the
//! fragment stage receives them as flat varyings; WGSL's truncating `%` is
//! `fmod`; fragment positions come from a varying in device pixels with a
//! top-left origin, matching the native framebuffer coordinates.

pub(crate) const COMMON: &str = r#"#version 300 es
precision highp float;
precision highp int;

uniform vec2 u_viewport_size;
uniform int u_premultiplied_alpha;

const float M_PI_F = 3.1415926;
const vec3 GRAYSCALE_FACTORS = vec3(0.2126, 0.7152, 0.0722);

float saturate(float v) { return clamp(v, 0.0, 1.0); }
float glyph_edge_alpha(float x, vec4 fade) {
    float start = fade.z > 0.0 ? saturate((x - fade.x) / fade.z) : 1.0;
    float end = fade.w > 0.0 ? saturate((fade.y - x) / fade.w) : 1.0;
    return min(start, end);
}

// Modulus that has the same sign as `a` (WGSL `%`).
float fmod(float a, float b) { return a - b * trunc(a / b); }

vec4 to_device_position_impl(vec2 position) {
    vec2 device_position = position / u_viewport_size * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    return vec4(device_position, 0.0, 1.0);
}

// A macro rather than a function: COMMON is also prepended to fragment
// shaders, where gl_VertexID does not exist.
#define unit_vertex() vec2(float(gl_VertexID & 1), 0.5 * float(gl_VertexID & 2))

vec4 distance_from_clip_rect_impl(vec2 position, vec4 clip_bounds) {
    vec2 tl = position - clip_bounds.xy;
    vec2 br = clip_bounds.xy + clip_bounds.zw - position;
    return vec4(tl.x, br.x, tl.y, br.y);
}

vec3 srgb_to_linear(vec3 srgb) {
    bvec3 cutoff = lessThan(srgb, vec3(0.04045));
    vec3 higher = pow((srgb + vec3(0.055)) / vec3(1.055), vec3(2.4));
    vec3 lower = srgb / vec3(12.92);
    return mix(higher, lower, vec3(cutoff));
}

vec3 linear_to_srgb(vec3 linear) {
    bvec3 cutoff = lessThan(linear, vec3(0.0031308));
    vec3 higher = vec3(1.055) * pow(linear, vec3(1.0 / 2.4)) - vec3(0.055);
    vec3 lower = linear * vec3(12.92);
    return mix(higher, lower, vec3(cutoff));
}

vec4 linear_to_srgba(vec4 color) { return vec4(linear_to_srgb(color.rgb), color.a); }
vec4 srgba_to_linear(vec4 color) { return vec4(srgb_to_linear(color.rgb), color.a); }

vec4 hsla_to_rgba(vec4 hsla) {
    float h = hsla.x * 6.0;
    float s = hsla.y;
    float l = hsla.z;
    float a = hsla.w;
    float c = (1.0 - abs(2.0 * l - 1.0)) * s;
    float x = c * (1.0 - abs(fmod(h, 2.0) - 1.0));
    float m = l - c / 2.0;
    vec3 color = vec3(m);
    if (h >= 0.0 && h < 1.0) {
        color.r += c; color.g += x;
    } else if (h >= 1.0 && h < 2.0) {
        color.r += x; color.g += c;
    } else if (h >= 2.0 && h < 3.0) {
        color.g += c; color.b += x;
    } else if (h >= 3.0 && h < 4.0) {
        color.g += x; color.b += c;
    } else if (h >= 4.0 && h < 5.0) {
        color.r += x; color.b += c;
    } else {
        color.r += c; color.b += x;
    }
    return vec4(color, a);
}

vec4 linear_srgb_to_oklab(vec4 color) {
    float l = 0.4122214708 * color.r + 0.5363325363 * color.g + 0.0514459929 * color.b;
    float m = 0.2119034982 * color.r + 0.6806995451 * color.g + 0.1073969566 * color.b;
    float s = 0.0883024619 * color.r + 0.2817188376 * color.g + 0.6299787005 * color.b;
    float l_ = pow(l, 1.0 / 3.0);
    float m_ = pow(m, 1.0 / 3.0);
    float s_ = pow(s, 1.0 / 3.0);
    return vec4(
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
        color.a);
}

vec4 oklab_to_linear_srgb(vec4 color) {
    float l_ = color.r + 0.3963377774 * color.g + 0.2158037573 * color.b;
    float m_ = color.r - 0.1055613458 * color.g - 0.0638541728 * color.b;
    float s_ = color.r - 0.0894841775 * color.g - 1.2914855480 * color.b;
    float l = l_ * l_ * l_;
    float m = m_ * m_ * m_;
    float s = s_ * s_ * s_;
    return vec4(
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        color.a);
}

vec4 over(vec4 below, vec4 above) {
    float alpha = above.a + below.a * (1.0 - above.a);
    vec3 color = (above.rgb * above.a + below.rgb * below.a * (1.0 - above.a)) / alpha;
    return vec4(color, alpha);
}

float gaussian(float x, float sigma) {
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (sqrt(2.0 * M_PI_F) * sigma);
}

vec2 erf(vec2 v) {
    vec2 s = sign(v);
    vec2 a = abs(v);
    vec2 r1 = 1.0 + (0.278393 + (0.230389 + (0.000972 + 0.078108 * a) * a) * a) * a;
    vec2 r2 = r1 * r1;
    return s - s / (r2 * r2);
}

const float SMOOTH_CORNER_EXPONENT = 2.82842712474619;

float blur_along_x(float x, float y, float sigma, float corner, vec2 half_size, bool is_smooth) {
    float delta = min(half_size.y - corner - abs(y), 0.0);
    float curved = half_size.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    if (is_smooth && corner > 0.0) {
        float remaining = max(0.0, 1.0 - pow(-delta / corner, SMOOTH_CORNER_EXPONENT));
        curved = half_size.x - corner + corner * pow(remaining, 1.0 / SMOOTH_CORNER_EXPONENT);
    }
    vec2 integral = 0.5 + 0.5 * erf((x + vec2(-curved, curved)) * (sqrt(0.5) / sigma));
    return integral.y - integral.x;
}

// radii: (top_left, top_right, bottom_right, bottom_left)
float pick_corner_radius(vec2 center_to_point, vec4 radii) {
    if (center_to_point.x < 0.0) {
        return center_to_point.y < 0.0 ? radii.x : radii.w;
    } else {
        return center_to_point.y < 0.0 ? radii.y : radii.z;
    }
}

float quad_sdf_impl(vec2 corner_center_to_point, float corner_radius) {
    if (corner_radius == 0.0) {
        return max(corner_center_to_point.x, corner_center_to_point.y);
    } else {
        float signed_distance_to_inset_quad =
            length(max(vec2(0.0), corner_center_to_point)) +
            min(0.0, max(corner_center_to_point.x, corner_center_to_point.y));
        return signed_distance_to_inset_quad - corner_radius;
    }
}

float shaped_quad_sdf(vec2 point, float radius, bool is_smooth) {
    if (!is_smooth || point.x <= 0.0 || point.y <= 0.0 || radius <= 0.0) {
        return quad_sdf_impl(point, radius);
    }
    vec2 normalized = point / radius;
    vec2 powers = pow(normalized, vec2(SMOOTH_CORNER_EXPONENT));
    return radius * (pow(powers.x + powers.y, 1.0 / SMOOTH_CORNER_EXPONENT) - 1.0);
}

float quad_sdf(vec2 point, vec4 bounds, vec4 corner_radii) {
    vec2 half_size = bounds.zw / 2.0;
    vec2 center = bounds.xy + half_size;
    vec2 center_to_point = point - center;
    float corner_radius = pick_corner_radius(center_to_point, corner_radii);
    vec2 corner_to_point = abs(center_to_point) - half_size;
    vec2 corner_center_to_point = corner_to_point + corner_radius;
    return quad_sdf_impl(corner_center_to_point, corner_radius);
}

vec4 blend_color(vec4 color, float alpha_factor) {
    float alpha = color.a * alpha_factor;
    float multiplier = u_premultiplied_alpha != 0 ? alpha : 1.0;
    return vec4(color.rgb * multiplier, alpha);
}

// Prepared gradient colors: solid, color0, color1.
void prepare_gradient_color(uint tag, uint color_space, vec4 solid, vec4 c0, vec4 c1,
                            out vec4 out_solid, out vec4 out_c0, out vec4 out_c1) {
    out_solid = vec4(0.0);
    out_c0 = vec4(0.0);
    out_c1 = vec4(0.0);
    if (tag == 0u || tag == 2u) {
        out_solid = hsla_to_rgba(solid);
    } else if (tag == 1u) {
        out_c0 = hsla_to_rgba(c0);
        out_c1 = hsla_to_rgba(c1);
        if (color_space == 0u) {
            out_c0 = linear_to_srgba(out_c0);
            out_c1 = linear_to_srgba(out_c1);
        } else if (color_space == 1u) {
            out_c0 = linear_srgb_to_oklab(out_c0);
            out_c1 = linear_srgb_to_oklab(out_c1);
        }
    }
}

vec4 gradient_color(uint tag, uint color_space, float angle_or_height, float stop0, float stop1,
                    vec2 position, vec4 bounds, vec4 solid_color, vec4 color0, vec4 color1) {
    vec4 background_color = vec4(0.0);
    if (tag == 1u) {
        float angle_radians = (fmod(angle_or_height, 360.0) - 90.0) * M_PI_F / 180.0;
        vec2 direction = vec2(cos(angle_radians), sin(angle_radians));
        if (bounds.z > bounds.w) {
            direction.y *= bounds.w / bounds.z;
        } else {
            direction.x *= bounds.z / bounds.w;
        }
        vec2 half_size = bounds.zw / 2.0;
        vec2 center = bounds.xy + half_size;
        vec2 center_to_point = position - center;
        float t = dot(center_to_point, direction) / length(direction);
        if (abs(direction.x) > abs(direction.y)) {
            t = (t + half_size.x) / bounds.z;
        } else {
            t = (t + half_size.y) / bounds.w;
        }
        t = (t - stop0) / (stop1 - stop0);
        t = clamp(t, 0.0, 1.0);
        if (color_space == 1u) {
            background_color = oklab_to_linear_srgb(mix(color0, color1, t));
        } else {
            background_color = srgba_to_linear(mix(color0, color1, t));
        }
    } else if (tag == 2u) {
        float pattern_width = (angle_or_height / 65535.0) / 255.0;
        float pattern_interval = fmod(angle_or_height, 65535.0) / 255.0;
        float pattern_height = pattern_width + pattern_interval;
        float stripe_angle = M_PI_F / 4.0;
        float pattern_period = pattern_height * sin(stripe_angle);
        mat2 rotation = mat2(cos(stripe_angle), -sin(stripe_angle),
                             sin(stripe_angle), cos(stripe_angle));
        vec2 relative_position = position - bounds.xy;
        vec2 rotated_point = rotation * relative_position;
        float pattern = fmod(rotated_point.x, pattern_period);
        float dist = min(pattern, pattern_period - pattern)
            - pattern_period * (pattern_width / pattern_height) / 2.0;
        background_color = solid_color;
        background_color.a *= saturate(0.5 - dist);
    } else {
        return solid_color;
    }
    return background_color;
}
"#;

pub(crate) const QUAD_VERTEX: &str = r#"
layout(location = 0) in uint a_border_style;
layout(location = 1) in vec4 a_bounds;
layout(location = 2) in vec4 a_content_mask;
layout(location = 3) in uvec2 a_bg_tag_color_space;
layout(location = 4) in vec4 a_bg_solid;
layout(location = 5) in float a_bg_angle;
layout(location = 6) in vec4 a_bg_color0;
layout(location = 7) in float a_bg_stop0;
layout(location = 8) in vec4 a_bg_color1;
layout(location = 9) in float a_bg_stop1;
layout(location = 10) in vec4 a_border_color;
layout(location = 11) in vec4 a_corner_radii;
layout(location = 12) in vec4 a_border_widths;
layout(location = 13) in uint a_smooth_corners;

out vec2 v_position;
out vec4 v_clip_distances;
flat out vec4 v_border_color;
flat out vec4 v_background_solid;
flat out vec4 v_background_color0;
flat out vec4 v_background_color1;
flat out vec4 v_bounds;
flat out vec4 v_corner_radii;
flat out vec4 v_border_widths;
flat out uvec3 v_style_tag_color_space;
flat out vec3 v_angle_stops;
flat out uint v_smooth_corners;

void main() {
    vec2 unit = unit_vertex();
    vec2 position = unit * a_bounds.zw + a_bounds.xy;
    gl_Position = to_device_position_impl(position);
    v_position = position;
    prepare_gradient_color(a_bg_tag_color_space.x, a_bg_tag_color_space.y,
        a_bg_solid, a_bg_color0, a_bg_color1,
        v_background_solid, v_background_color0, v_background_color1);
    v_border_color = hsla_to_rgba(a_border_color);
    v_clip_distances = distance_from_clip_rect_impl(position, a_content_mask);
    v_bounds = a_bounds;
    v_corner_radii = a_corner_radii;
    v_border_widths = a_border_widths;
    v_style_tag_color_space = uvec3(a_border_style, a_bg_tag_color_space);
    v_angle_stops = vec3(a_bg_angle, a_bg_stop0, a_bg_stop1);
    v_smooth_corners = a_smooth_corners;
}
"#;

pub(crate) const QUAD_FRAGMENT: &str = r#"
in vec2 v_position;
in vec4 v_clip_distances;
flat in vec4 v_border_color;
flat in vec4 v_background_solid;
flat in vec4 v_background_color0;
flat in vec4 v_background_color1;
flat in vec4 v_bounds;
flat in vec4 v_corner_radii;
flat in vec4 v_border_widths;
flat in uvec3 v_style_tag_color_space;
flat in vec3 v_angle_stops;
flat in uint v_smooth_corners;

out vec4 frag_color;

float corner_dash_velocity(float dv1, float dv2) {
    if (dv1 == 0.0) {
        return dv2;
    } else if (dv2 == 0.0) {
        return dv1;
    } else {
        return min(dv1, dv2);
    }
}

float dash_alpha(float t, float period, float dash_len, float dash_velocity, float antialias_threshold) {
    float half_period = period / 2.0;
    float half_length = dash_len / 2.0;
    float centered = fmod(t + half_period - half_length, period) - half_period;
    float signed_distance = abs(centered) - half_length;
    return saturate(antialias_threshold - signed_distance / dash_velocity);
}

float quarter_ellipse_sdf(vec2 point, vec2 radii) {
    vec2 circle_vec = point / radii;
    float unit_circle_sdf = length(circle_vec) - 1.0;
    return unit_circle_sdf * (radii.x + radii.y) * -0.5;
}

void main() {
    if (any(lessThan(v_clip_distances, vec4(0.0)))) {
        frag_color = vec4(0.0);
        return;
    }

    // Edges: (top, right, bottom, left); corners: (tl, tr, br, bl).
    vec4 widths = v_border_widths;
    vec4 radii = v_corner_radii;
    uint border_style = v_style_tag_color_space.x;

    vec4 background_color = gradient_color(v_style_tag_color_space.y, v_style_tag_color_space.z,
        v_angle_stops.x, v_angle_stops.y, v_angle_stops.z, v_position, v_bounds,
        v_background_solid, v_background_color0, v_background_color1);

    bool unrounded = radii.x == 0.0 && radii.w == 0.0 && radii.y == 0.0 && radii.z == 0.0;

    if (widths.x == 0.0 && widths.w == 0.0 && widths.y == 0.0 && widths.z == 0.0 && unrounded) {
        frag_color = blend_color(background_color, 1.0);
        return;
    }

    vec2 size = v_bounds.zw;
    vec2 half_size = size / 2.0;
    vec2 point = v_position - v_bounds.xy;
    vec2 center_to_point = point - half_size;

    float antialias_threshold = 0.5;
    float corner_radius = pick_corner_radius(center_to_point, radii);

    vec2 border = vec2(
        center_to_point.x < 0.0 ? widths.w : widths.y,
        center_to_point.y < 0.0 ? widths.x : widths.z);

    vec2 reduced_border = vec2(
        border.x == 0.0 ? -antialias_threshold : border.x,
        border.y == 0.0 ? -antialias_threshold : border.y);

    vec2 corner_to_point = abs(center_to_point) - half_size;
    vec2 corner_center_to_point = corner_to_point + corner_radius;

    bool is_near_rounded_corner =
        corner_center_to_point.x >= 0.0 && corner_center_to_point.y >= 0.0;

    vec2 straight_border_inner_corner_to_point = corner_to_point + reduced_border;

    bool is_beyond_inner_straight_border =
        straight_border_inner_corner_to_point.x > 0.0 ||
        straight_border_inner_corner_to_point.y > 0.0;

    bool is_within_inner_straight_border =
        straight_border_inner_corner_to_point.x < -antialias_threshold &&
        straight_border_inner_corner_to_point.y < -antialias_threshold;

    if (is_within_inner_straight_border && !is_near_rounded_corner) {
        frag_color = blend_color(background_color, 1.0);
        return;
    }

    float outer_sdf = shaped_quad_sdf(corner_center_to_point, corner_radius, v_smooth_corners != 0u);

    float inner_sdf = 0.0;
    if (corner_center_to_point.x <= 0.0 || corner_center_to_point.y <= 0.0) {
        inner_sdf = -max(straight_border_inner_corner_to_point.x,
                         straight_border_inner_corner_to_point.y);
    } else if (is_beyond_inner_straight_border) {
        inner_sdf = -1.0;
    } else if (reduced_border.x == reduced_border.y) {
        inner_sdf = -(outer_sdf + reduced_border.x);
    } else {
        vec2 ellipse_radii = max(vec2(0.0), corner_radius - reduced_border);
        inner_sdf = quarter_ellipse_sdf(corner_center_to_point, ellipse_radii);
    }

    float border_sdf = max(inner_sdf, outer_sdf);

    vec4 color = background_color;
    if (border_sdf < antialias_threshold) {
        vec4 border_color = v_border_color;

        if (border_style == 1u) {
            float t = 0.0;
            float max_t = 0.0;
            float dash_length_per_width = 2.0;
            float dash_gap_per_width = 1.0;
            float dash_period_per_width = dash_length_per_width + dash_gap_per_width;
            float dash_velocity = 0.0;
            float dv_numerator = 1.0 / dash_period_per_width;

            if (unrounded) {
                bool is_horizontal = corner_center_to_point.x < corner_center_to_point.y;
                vec2 dashed_border = vec2(max(widths.z, widths.x), max(widths.y, widths.w));
                float border_width = is_horizontal ? dashed_border.x : dashed_border.y;
                dash_velocity = dv_numerator / border_width;
                t = (is_horizontal ? point.x : point.y) * dash_velocity;
                max_t = (is_horizontal ? size.x : size.y) * dash_velocity;
            } else {
                float r_tr = radii.y;
                float r_br = radii.z;
                float r_bl = radii.w;
                float r_tl = radii.x;

                float w_t = widths.x;
                float w_r = widths.y;
                float w_b = widths.z;
                float w_l = widths.w;

                float dv_t = w_t <= 0.0 ? 0.0 : dv_numerator / w_t;
                float dv_r = w_r <= 0.0 ? 0.0 : dv_numerator / w_r;
                float dv_b = w_b <= 0.0 ? 0.0 : dv_numerator / w_b;
                float dv_l = w_l <= 0.0 ? 0.0 : dv_numerator / w_l;

                float s_t = (size.x - r_tl - r_tr) * dv_t;
                float s_r = (size.y - r_tr - r_br) * dv_r;
                float s_b = (size.x - r_br - r_bl) * dv_b;
                float s_l = (size.y - r_bl - r_tl) * dv_l;

                float corner_dash_velocity_tr = corner_dash_velocity(dv_t, dv_r);
                float corner_dash_velocity_br = corner_dash_velocity(dv_b, dv_r);
                float corner_dash_velocity_bl = corner_dash_velocity(dv_b, dv_l);
                float corner_dash_velocity_tl = corner_dash_velocity(dv_t, dv_l);

                float c_tr = r_tr * (M_PI_F / 2.0) * corner_dash_velocity_tr;
                float c_br = r_br * (M_PI_F / 2.0) * corner_dash_velocity_br;
                float c_bl = r_bl * (M_PI_F / 2.0) * corner_dash_velocity_bl;
                float c_tl = r_tl * (M_PI_F / 2.0) * corner_dash_velocity_tl;

                float upto_tr = s_t;
                float upto_r = upto_tr + c_tr;
                float upto_br = upto_r + s_r;
                float upto_b = upto_br + c_br;
                float upto_bl = upto_b + s_b;
                float upto_l = upto_bl + c_bl;
                float upto_tl = upto_l + s_l;
                max_t = upto_tl + c_tl;

                if (is_near_rounded_corner) {
                    float corner_angle = atan(corner_center_to_point.y, corner_center_to_point.x);
                    float corner_t = corner_angle * corner_radius;

                    if (center_to_point.x >= 0.0) {
                        if (center_to_point.y < 0.0) {
                            dash_velocity = corner_dash_velocity_tr;
                            t = upto_r - corner_t * dash_velocity;
                        } else {
                            dash_velocity = corner_dash_velocity_br;
                            t = upto_br + corner_t * dash_velocity;
                        }
                    } else {
                        if (center_to_point.y >= 0.0) {
                            dash_velocity = corner_dash_velocity_bl;
                            t = upto_l - corner_t * dash_velocity;
                        } else {
                            dash_velocity = corner_dash_velocity_tl;
                            t = upto_tl + corner_t * dash_velocity;
                        }
                    }
                } else {
                    bool is_horizontal = corner_center_to_point.x < corner_center_to_point.y;
                    if (is_horizontal) {
                        if (center_to_point.y < 0.0) {
                            dash_velocity = dv_t;
                            t = (point.x - r_tl) * dash_velocity;
                        } else {
                            dash_velocity = dv_b;
                            t = upto_bl - (point.x - r_bl) * dash_velocity;
                        }
                    } else {
                        if (center_to_point.x < 0.0) {
                            dash_velocity = dv_l;
                            t = upto_tl - (point.y - r_tl) * dash_velocity;
                        } else {
                            dash_velocity = dv_r;
                            t = upto_r + (point.y - r_tr) * dash_velocity;
                        }
                    }
                }
            }

            float dash_length = dash_length_per_width / dash_period_per_width;
            float desired_dash_gap = dash_gap_per_width / dash_period_per_width;

            max_t -= unrounded ? dash_length : 0.0;
            if (max_t >= 1.0) {
                float dash_count = floor(max_t);
                float dash_period = max_t / dash_count;
                border_color.a *= dash_alpha(t, dash_period, dash_length, dash_velocity,
                    antialias_threshold);
            } else if (unrounded) {
                float dash_gap = max_t - dash_length;
                if (dash_gap > 0.0) {
                    float dash_period = dash_length + dash_gap;
                    border_color.a *= dash_alpha(t, dash_period, dash_length, dash_velocity,
                        antialias_threshold);
                }
            }
        }

        vec4 blended_border = over(background_color, border_color);
        color = mix(background_color, blended_border, saturate(antialias_threshold - inner_sdf));
    }

    frag_color = blend_color(color, saturate(antialias_threshold - outer_sdf));
}
"#;

pub(crate) const SHADOW_VERTEX: &str = r#"
layout(location = 0) in float a_blur_radius;
layout(location = 1) in vec4 a_bounds;
layout(location = 2) in vec4 a_corner_radii;
layout(location = 3) in vec4 a_content_mask;
layout(location = 4) in vec4 a_color;
layout(location = 5) in uint a_smooth_corners;
layout(location = 6) in vec4 a_interior;
layout(location = 7) in vec4 a_inset_hole;
layout(location = 8) in uint a_inset;

out vec2 v_position;
out vec4 v_clip_distances;
flat out vec4 v_color;
flat out vec4 v_bounds;
flat out vec4 v_corner_radii;
flat out float v_blur_radius;
flat out uint v_smooth_corners;
flat out vec4 v_interior;
flat out vec4 v_inset_hole;
flat out uint v_inset;

void main() {
    vec2 unit = unit_vertex();
    float margin = a_inset != 0u ? 0.5 : max(0.5, 3.0 * a_blur_radius);
    vec4 bounds = vec4(a_bounds.xy - vec2(margin), a_bounds.zw + 2.0 * vec2(margin));
    vec2 position = unit * bounds.zw + bounds.xy;
    gl_Position = to_device_position_impl(position);
    v_position = position;
    v_color = hsla_to_rgba(a_color);
    v_clip_distances = distance_from_clip_rect_impl(position, a_content_mask);
    v_bounds = a_bounds;
    v_corner_radii = a_corner_radii;
    v_blur_radius = a_blur_radius;
    v_smooth_corners = a_smooth_corners;
    v_interior = a_interior;
    v_inset_hole = a_inset_hole;
    v_inset = a_inset;
}
"#;

pub(crate) const SHADOW_FRAGMENT: &str = r#"
in vec2 v_position;
in vec4 v_clip_distances;
flat in vec4 v_color;
flat in vec4 v_bounds;
flat in vec4 v_corner_radii;
flat in float v_blur_radius;
flat in uint v_smooth_corners;
flat in vec4 v_interior;
flat in vec4 v_inset_hole;
flat in uint v_inset;

out vec4 frag_color;

float shadow_alpha(vec4 bounds, vec4 radii, float blur_radius, bool is_smooth) {
    if (any(lessThanEqual(bounds.zw, vec2(0.0)))) {
        return 0.0;
    }
    vec2 half_size = bounds.zw / 2.0;
    vec2 center_to_point = v_position - bounds.xy - half_size;
    float corner_radius = pick_corner_radius(center_to_point, radii);
    if (blur_radius == 0.0) {
        vec2 corner_point = abs(center_to_point) - half_size + corner_radius;
        float distance = shaped_quad_sdf(corner_point, corner_radius, is_smooth);
        return saturate(0.5 - distance);
    }

    float low = center_to_point.y - half_size.y;
    float high = center_to_point.y + half_size.y;
    float start = clamp(-3.0 * blur_radius, low, high);
    float end = clamp(3.0 * blur_radius, low, high);

    float step_size = (end - start) / 4.0;
    float y = start + step_size * 0.5;
    float alpha = 0.0;
    for (int i = 0; i < 4; i += 1) {
        float blur = blur_along_x(center_to_point.x, center_to_point.y - y,
            blur_radius, corner_radius, half_size, is_smooth);
        alpha += blur * gaussian(y, blur_radius) * step_size;
        y += step_size;
    }

    return alpha;
}

void main() {
    if (any(lessThan(v_clip_distances, vec4(0.0)))) {
        frag_color = vec4(0.0);
        return;
    }
    bool is_smooth = v_smooth_corners != 0u;
    if (v_inset != 0u) {
        float interior = shadow_alpha(v_bounds, v_corner_radii, 0.0, is_smooth);
        float spread = (v_bounds.z - v_inset_hole.z) * 0.5;
        vec4 hole_radii = clamp(v_corner_radii - spread, 0.0,
            max(0.0, min(v_inset_hole.z, v_inset_hole.w) * 0.5));
        float hole = shadow_alpha(v_inset_hole, hole_radii, v_blur_radius, is_smooth);
        float alpha = v_blur_radius == 0.0 ? max(interior - hole, 0.0)
            : interior * (1.0 - saturate(hole));
        frag_color = blend_color(v_color, alpha);
        return;
    }
    float exterior = v_interior.z > 0.0
        ? 1.0 - shadow_alpha(v_interior, v_corner_radii, 0.0, is_smooth) : 1.0;
    frag_color = blend_color(v_color,
        exterior * shadow_alpha(v_bounds, v_corner_radii, v_blur_radius, is_smooth));
}
"#;

pub(crate) const BACKDROP_VERTEX: &str = r#"
uniform vec4 u_rect;
out vec2 v_uv;
void main() {
    v_uv = unit_vertex();
    gl_Position = vec4(mix(u_rect.xy, u_rect.zw, v_uv), 0.0, 1.0);
}
"#;

pub(crate) const BACKDROP_FRAGMENT: &str = r#"
uniform sampler2D u_image;
uniform float u_sigma;
uniform vec2 u_step;
uniform float u_level;
uniform vec4 u_sample;
uniform vec4 u_bounds;
uniform vec4 u_clip;
uniform vec4 u_corners;
uniform vec2 u_material;
uniform int u_smooth;
in vec2 v_uv;
out vec4 frag_color;

void main() {
    if (u_sigma > 0.0) {
        // One sample per texel: skipping any would let text strokes through.
        int reach = min(int(ceil(3.0 * u_sigma)), 32);
        vec4 sum = vec4(0.0);
        float weight_sum = 0.0;
        for (int i = -reach; i <= reach; ++i) {
            float x = float(i) / u_sigma;
            float weight = exp(-0.5 * x * x);
            sum += textureLod(u_image, v_uv + float(i) * u_step, u_level) * weight;
            weight_sum += weight;
        }
        frag_color = sum / weight_sum;
    } else {
        vec2 position = vec2(gl_FragCoord.x, u_viewport_size.y - gl_FragCoord.y);
        if (any(lessThan(distance_from_clip_rect_impl(position, u_clip), vec4(0.0)))) discard;
        vec2 half_size = u_bounds.zw / 2.0;
        vec2 local = position - u_bounds.xy - half_size;
        float radius = pick_corner_radius(local, u_corners);
        float distance = shaped_quad_sdf(abs(local) - half_size + radius, radius, u_smooth != 0);
        float coverage = saturate(0.5 - distance);
        vec3 backdrop = textureLod(u_image, (gl_FragCoord.xy - u_sample.xy) / u_sample.zw, u_level).rgb;
        float gray = dot(backdrop, vec3(0.213, 0.715, 0.072));
        frag_color = vec4(mix(vec3(gray), backdrop, u_material.x), coverage * u_material.y);
    }
}
"#;

pub(crate) const UNDERLINE_VERTEX: &str = r#"
layout(location = 0) in vec4 a_bounds;
layout(location = 1) in vec4 a_content_mask;
layout(location = 2) in vec4 a_color;
layout(location = 3) in float a_thickness;
layout(location = 4) in uint a_wavy;

out vec2 v_position;
out vec4 v_clip_distances;
flat out vec4 v_color;
flat out vec4 v_bounds;
flat out float v_thickness;
flat out uint v_wavy;

void main() {
    vec2 unit = unit_vertex();
    vec2 position = unit * a_bounds.zw + a_bounds.xy;
    gl_Position = to_device_position_impl(position);
    v_position = position;
    v_color = hsla_to_rgba(a_color);
    v_clip_distances = distance_from_clip_rect_impl(position, a_content_mask);
    v_bounds = a_bounds;
    v_thickness = a_thickness;
    v_wavy = a_wavy;
}
"#;

pub(crate) const UNDERLINE_FRAGMENT: &str = r#"
in vec2 v_position;
in vec4 v_clip_distances;
flat in vec4 v_color;
flat in vec4 v_bounds;
flat in float v_thickness;
flat in uint v_wavy;

out vec4 frag_color;

void main() {
    const float WAVE_FREQUENCY = 2.0;
    const float WAVE_HEIGHT_RATIO = 0.8;

    if (any(lessThan(v_clip_distances, vec4(0.0)))) {
        frag_color = vec4(0.0);
        return;
    }
    if ((v_wavy & 0xFFu) == 0u) {
        frag_color = blend_color(v_color, v_color.a);
        return;
    }

    float half_thickness = v_thickness * 0.5;
    vec2 st = (v_position - v_bounds.xy) / v_bounds.w - vec2(0.0, 0.5);
    float frequency = M_PI_F * WAVE_FREQUENCY * v_thickness / v_bounds.w;
    float amplitude = (v_thickness * WAVE_HEIGHT_RATIO) / v_bounds.w;

    float sine = sin(st.x * frequency) * amplitude;
    float dSine = cos(st.x * frequency) * amplitude * frequency;
    float dist = (st.y - sine) / sqrt(1.0 + dSine * dSine);
    float distance_in_pixels = dist * v_bounds.w;
    float distance_from_top_border = distance_in_pixels - half_thickness;
    float distance_from_bottom_border = distance_in_pixels + half_thickness;
    float alpha = saturate(0.5 - max(-distance_from_bottom_border, distance_from_top_border));
    frag_color = blend_color(v_color, alpha * v_color.a);
}
"#;

pub(crate) const MONO_SPRITE_VERTEX: &str = r#"
uniform sampler2D u_sprite;

layout(location = 0) in vec4 a_bounds;
layout(location = 1) in vec4 a_content_mask;
layout(location = 2) in vec4 a_color;
layout(location = 3) in ivec4 a_tile_bounds;
layout(location = 4) in vec4 a_rotation_scale;
layout(location = 5) in vec2 a_translation;
layout(location = 6) in vec4 a_highlight_bounds;
layout(location = 7) in vec4 a_highlight_color;
layout(location = 8) in float a_highlight_offset;
layout(location = 9) in vec4 a_edge_fade;

out vec2 v_tile_position;
out vec4 v_clip_distances;
out vec2 v_position;
flat out vec4 v_color;
flat out vec4 v_highlight_bounds;
flat out vec4 v_highlight_color;
flat out float v_highlight_offset;
flat out vec4 v_edge_fade;

vec2 transform_point(vec2 p) {
    // Row-major 2x2 rotation/scale followed by translation.
    return vec2(a_rotation_scale.x * p.x + a_rotation_scale.y * p.y,
                a_rotation_scale.z * p.x + a_rotation_scale.w * p.y) + a_translation;
}

void main() {
    vec2 unit = unit_vertex();
    vec2 position = transform_point(unit * a_bounds.zw + a_bounds.xy);
    v_position = position;
    v_highlight_bounds = a_highlight_bounds;
    v_highlight_color = hsla_to_rgba(a_highlight_color);
    v_highlight_offset = a_highlight_offset;
    v_edge_fade = a_edge_fade;
    gl_Position = to_device_position_impl(position);
    vec2 atlas_size = vec2(textureSize(u_sprite, 0));
    v_tile_position = (vec2(a_tile_bounds.xy) + unit * vec2(a_tile_bounds.zw)) / atlas_size;
    v_color = hsla_to_rgba(a_color);
    v_clip_distances = distance_from_clip_rect_impl(position, a_content_mask);
}
"#;

pub(crate) const MONO_SPRITE_FRAGMENT: &str = r#"
uniform sampler2D u_sprite;
uniform vec4 u_gamma_ratios;
uniform float u_grayscale_enhanced_contrast;

in vec2 v_tile_position;
in vec4 v_clip_distances;
in vec2 v_position;
flat in vec4 v_color;
flat in vec4 v_highlight_bounds;
flat in vec4 v_highlight_color;
flat in float v_highlight_offset;
flat in vec4 v_edge_fade;

out vec4 frag_color;

float color_brightness(vec3 color) {
    return dot(color, vec3(0.30, 0.59, 0.11));
}

float light_on_dark_contrast(float enhanced_contrast, vec3 color) {
    float brightness = color_brightness(color);
    float multiplier = saturate(4.0 * (0.75 - brightness));
    return enhanced_contrast * multiplier;
}

float enhance_contrast(float alpha, float k) {
    return alpha * (k + 1.0) / (alpha * k + 1.0);
}

float apply_alpha_correction(float a, float b, vec4 g) {
    float brightness_adjustment = g.x * b + g.y;
    float correction = brightness_adjustment * a + (g.z * b + g.w);
    return a + a * (1.0 - a) * correction;
}

float apply_contrast_and_gamma_correction(float sample_value, vec3 color,
        float enhanced_contrast_factor, vec4 gamma_ratios) {
    float enhanced_contrast = light_on_dark_contrast(enhanced_contrast_factor, color);
    float brightness = color_brightness(color);
    float contrasted = enhance_contrast(sample_value, enhanced_contrast);
    return apply_alpha_correction(contrasted, brightness, gamma_ratios);
}

void main() {
    float sample_value = texture(u_sprite, v_tile_position).r;
    float alpha_corrected = apply_contrast_and_gamma_correction(sample_value, v_color.rgb,
        u_grayscale_enhanced_contrast, u_gamma_ratios);
    if (any(lessThan(v_clip_distances, vec4(0.0)))) {
        frag_color = vec4(0.0);
        return;
    }
    frag_color = blend_color(v_color, alpha_corrected);
    if (v_highlight_color.a > 0.0) {
        vec2 local = v_position - v_highlight_bounds.xy;
        vec2 size = v_highlight_bounds.zw;
        vec2 sweep = local - vec2(v_highlight_offset * size.x, 0.0);
        if (all(greaterThanEqual(local, vec2(0.0))) && all(lessThan(local, size))
                && sweep.x >= 0.0 && sweep.x < size.x) {
            const vec2 direction = vec2(0.965925826, 0.258819045);
            float t = dot(sweep, direction) / dot(size, direction);
            float mask = clamp(min(t, 1.0 - t) / 0.4, 0.0, 1.0);
            float tint_alpha = apply_contrast_and_gamma_correction(sample_value,
                v_highlight_color.rgb, u_grayscale_enhanced_contrast, u_gamma_ratios)
                * v_highlight_color.a * mask;
            float base_alpha = frag_color.a * (1.0 - tint_alpha);
            float alpha = tint_alpha + base_alpha;
            if (alpha > 0.0) {
                vec3 rgb = (v_highlight_color.rgb * tint_alpha + v_color.rgb * base_alpha) / alpha;
                frag_color = blend_color(vec4(rgb, alpha), 1.0);
            }
        }
    }
    float edge_alpha = glyph_edge_alpha(v_position.x, v_edge_fade);
    frag_color.a *= edge_alpha;
    if (u_premultiplied_alpha != 0) {
        frag_color.rgb *= edge_alpha;
    }
}
"#;

pub(crate) const POLY_SPRITE_VERTEX: &str = r#"
uniform sampler2D u_sprite;

layout(location = 0) in uint a_grayscale;
layout(location = 1) in float a_opacity;
layout(location = 2) in vec4 a_bounds;
layout(location = 3) in vec4 a_content_mask;
layout(location = 4) in vec4 a_corner_radii;
layout(location = 5) in ivec4 a_tile_bounds;
layout(location = 6) in vec4 a_edge_fade;

out vec2 v_position;
out vec2 v_tile_position;
out vec4 v_clip_distances;
flat out vec4 v_bounds;
flat out vec4 v_corner_radii;
flat out float v_opacity;
flat out uint v_grayscale;
flat out vec4 v_edge_fade;

void main() {
    vec2 unit = unit_vertex();
    vec2 position = unit * a_bounds.zw + a_bounds.xy;
    gl_Position = to_device_position_impl(position);
    vec2 atlas_size = vec2(textureSize(u_sprite, 0));
    v_position = position;
    v_tile_position = (vec2(a_tile_bounds.xy) + unit * vec2(a_tile_bounds.zw)) / atlas_size;
    v_clip_distances = distance_from_clip_rect_impl(position, a_content_mask);
    v_bounds = a_bounds;
    v_corner_radii = a_corner_radii;
    v_opacity = a_opacity;
    v_grayscale = a_grayscale;
    v_edge_fade = a_edge_fade;
}
"#;

pub(crate) const POLY_SPRITE_FRAGMENT: &str = r#"
uniform sampler2D u_sprite;

in vec2 v_position;
in vec2 v_tile_position;
in vec4 v_clip_distances;
flat in vec4 v_bounds;
flat in vec4 v_corner_radii;
flat in float v_opacity;
flat in uint v_grayscale;
flat in vec4 v_edge_fade;

out vec4 frag_color;

void main() {
    // Polychrome tiles hold BGRA bytes uploaded as RGBA.
    vec4 sample_value = texture(u_sprite, v_tile_position).bgra;
    if (any(lessThan(v_clip_distances, vec4(0.0)))) {
        frag_color = vec4(0.0);
        return;
    }
    float dist = quad_sdf(v_position, v_bounds, v_corner_radii);
    vec4 color = sample_value;
    if ((v_grayscale & 0xFFu) != 0u) {
        float grayscale = dot(color.rgb, GRAYSCALE_FACTORS);
        color = vec4(vec3(grayscale), sample_value.a);
    }
    frag_color = blend_color(color, v_opacity * saturate(0.5 - dist)
        * glyph_edge_alpha(v_position.x, v_edge_fade));
}
"#;

pub(crate) const PATH_RASTER_VERTEX: &str = r#"
layout(location = 0) in vec2 a_xy_position;
layout(location = 1) in vec2 a_st_position;
layout(location = 2) in uvec2 a_bg_tag_color_space;
layout(location = 3) in vec4 a_bg_solid;
layout(location = 4) in float a_bg_angle;
layout(location = 5) in vec4 a_bg_color0;
layout(location = 6) in float a_bg_stop0;
layout(location = 7) in vec4 a_bg_color1;
layout(location = 8) in float a_bg_stop1;
layout(location = 9) in vec4 a_bounds;

out vec2 v_position;
out vec2 v_st_position;
out vec4 v_clip_distances;
flat out vec4 v_background_solid;
flat out vec4 v_background_color0;
flat out vec4 v_background_color1;
flat out vec4 v_bounds;
flat out uvec2 v_tag_color_space;
flat out vec3 v_angle_stops;

void main() {
    gl_Position = to_device_position_impl(a_xy_position);
    v_position = a_xy_position;
    v_st_position = a_st_position;
    v_clip_distances = distance_from_clip_rect_impl(a_xy_position, a_bounds);
    prepare_gradient_color(a_bg_tag_color_space.x, a_bg_tag_color_space.y,
        a_bg_solid, a_bg_color0, a_bg_color1,
        v_background_solid, v_background_color0, v_background_color1);
    v_bounds = a_bounds;
    v_tag_color_space = a_bg_tag_color_space;
    v_angle_stops = vec3(a_bg_angle, a_bg_stop0, a_bg_stop1);
}
"#;

pub(crate) const PATH_RASTER_FRAGMENT: &str = r#"
in vec2 v_position;
in vec2 v_st_position;
in vec4 v_clip_distances;
flat in vec4 v_background_solid;
flat in vec4 v_background_color0;
flat in vec4 v_background_color1;
flat in vec4 v_bounds;
flat in uvec2 v_tag_color_space;
flat in vec3 v_angle_stops;

out vec4 frag_color;

void main() {
    vec2 dx = dFdx(v_st_position);
    vec2 dy = dFdy(v_st_position);
    if (any(lessThan(v_clip_distances, vec4(0.0)))) {
        frag_color = vec4(0.0);
        return;
    }
    float alpha;
    if (length(vec2(dx.x, dy.x)) < 0.001) {
        alpha = 1.0;
    } else {
        vec2 gradient = 2.0 * v_st_position.xx * vec2(dx.x, dy.x) - vec2(dx.y, dy.y);
        float f = v_st_position.x * v_st_position.x - v_st_position.y;
        float dist = f / length(gradient);
        alpha = saturate(0.5 - dist);
    }
    vec4 color = gradient_color(v_tag_color_space.x, v_tag_color_space.y,
        v_angle_stops.x, v_angle_stops.y, v_angle_stops.z, v_position, v_bounds,
        v_background_solid, v_background_color0, v_background_color1);
    frag_color = vec4(color.rgb * color.a * alpha, color.a * alpha);
}
"#;

pub(crate) const PATH_VERTEX: &str = r#"
layout(location = 0) in vec4 a_bounds;

out vec2 v_texture_coords;

void main() {
    vec2 unit = unit_vertex();
    vec2 screen_position = a_bounds.xy + unit * a_bounds.zw;
    gl_Position = to_device_position_impl(screen_position);
    // The intermediate texture was rendered with the same top-left device
    // mapping, so GL's bottom-left texture origin flips v.
    vec2 uv = screen_position / u_viewport_size;
    v_texture_coords = vec2(uv.x, 1.0 - uv.y);
}
"#;

pub(crate) const PATH_FRAGMENT: &str = r#"
uniform sampler2D u_sprite;

in vec2 v_texture_coords;
out vec4 frag_color;

void main() {
    frag_color = texture(u_sprite, v_texture_coords);
}
"#;
