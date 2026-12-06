// WGSL port of the WebGL2 renderer's GLSL (`platform/web/shaders.rs`), kept
// line-for-line with it so both renderers draw the same pixels. Primitives
// arrive as per-instance vertex attributes with the WebGL2 layout, so the
// module also runs on `wgpu`'s WebGL2 backend. Fragment positions are device
// pixels with a top-left origin, as in the GLSL varyings; textures are
// top-left too, so the GLSL's bottom-left flips are gone.

struct Globals {
    viewport_size: vec2<f32>,
    premultiplied_alpha: u32,
    pad: u32,
    // Window position of the target's top-left corner: zero for the frame,
    // the path region for the path coverage target.
    origin: vec2<f32>,
    // Window rect the path coverage texture covers, for the path composite.
    coverage_origin: vec2<f32>,
    coverage_size: vec2<f32>,
    pad2: vec2<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var t_sprite: texture_2d<f32>;
@group(1) @binding(1) var s_sprite: sampler;

const M_PI_F: f32 = 3.1415926;
const GRAYSCALE_FACTORS: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const SMOOTH_CORNER_EXPONENT: f32 = 2.82842712474619;

fn glyph_edge_alpha(x: f32, fade: vec4<f32>) -> f32 {
    let start = select(1.0, saturate((x - fade.x) / fade.z), fade.z > 0.0);
    let end = select(1.0, saturate((fade.y - x) / fade.w), fade.w > 0.0);
    return min(start, end);
}

// Modulus with the sign of `a`, as the GLSL's `fmod`.
fn fmod(a: f32, b: f32) -> f32 {
    return a - b * trunc(a / b);
}

fn to_device_position(position: vec2<f32>) -> vec4<f32> {
    let device_position = (position - globals.origin) / globals.viewport_size * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    return vec4<f32>(device_position, 0.0, 1.0);
}

fn unit_vertex(vertex_id: u32) -> vec2<f32> {
    return vec2<f32>(f32(vertex_id & 1u), 0.5 * f32(vertex_id & 2u));
}

fn distance_from_clip_rect(position: vec2<f32>, clip_bounds: vec4<f32>) -> vec4<f32> {
    let tl = position - clip_bounds.xy;
    let br = clip_bounds.xy + clip_bounds.zw - position;
    return vec4<f32>(tl.x, br.x, tl.y, br.y);
}

fn clipped(clip_distances: vec4<f32>) -> bool {
    return any(clip_distances < vec4<f32>(0.0));
}

fn srgb_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    let cutoff = srgb < vec3<f32>(0.04045);
    let higher = pow((srgb + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    let lower = srgb / vec3<f32>(12.92);
    return select(higher, lower, cutoff);
}

fn linear_to_srgb(linear: vec3<f32>) -> vec3<f32> {
    let cutoff = linear < vec3<f32>(0.0031308);
    let higher = vec3<f32>(1.055) * pow(linear, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    let lower = linear * vec3<f32>(12.92);
    return select(higher, lower, cutoff);
}

fn linear_to_srgba(color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(linear_to_srgb(color.rgb), color.a);
}

fn srgba_to_linear(color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(srgb_to_linear(color.rgb), color.a);
}

fn hsla_to_rgba(hsla: vec4<f32>) -> vec4<f32> {
    let h = hsla.x * 6.0;
    let s = hsla.y;
    let l = hsla.z;
    let a = hsla.w;
    let c = (1.0 - abs(2.0 * l - 1.0)) * s;
    let x = c * (1.0 - abs(fmod(h, 2.0) - 1.0));
    let m = l - c / 2.0;
    var color = vec3<f32>(m);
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
    return vec4<f32>(color, a);
}

fn linear_srgb_to_oklab(color: vec4<f32>) -> vec4<f32> {
    let l = 0.4122214708 * color.r + 0.5363325363 * color.g + 0.0514459929 * color.b;
    let m = 0.2119034982 * color.r + 0.6806995451 * color.g + 0.1073969566 * color.b;
    let s = 0.0883024619 * color.r + 0.2817188376 * color.g + 0.6299787005 * color.b;
    let l_ = pow(l, 1.0 / 3.0);
    let m_ = pow(m, 1.0 / 3.0);
    let s_ = pow(s, 1.0 / 3.0);
    return vec4<f32>(
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
        color.a);
}

fn oklab_to_linear_srgb(color: vec4<f32>) -> vec4<f32> {
    let l_ = color.r + 0.3963377774 * color.g + 0.2158037573 * color.b;
    let m_ = color.r - 0.1055613458 * color.g - 0.0638541728 * color.b;
    let s_ = color.r - 0.0894841775 * color.g - 1.2914855480 * color.b;
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    return vec4<f32>(
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        color.a);
}

fn over(below: vec4<f32>, above: vec4<f32>) -> vec4<f32> {
    let alpha = above.a + below.a * (1.0 - above.a);
    let color = (above.rgb * above.a + below.rgb * below.a * (1.0 - above.a)) / alpha;
    return vec4<f32>(color, alpha);
}

fn gaussian(x: f32, sigma: f32) -> f32 {
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (sqrt(2.0 * M_PI_F) * sigma);
}

fn erf(v: vec2<f32>) -> vec2<f32> {
    let s = sign(v);
    let a = abs(v);
    let r1 = 1.0 + (0.278393 + (0.230389 + (0.000972 + 0.078108 * a) * a) * a) * a;
    let r2 = r1 * r1;
    return s - s / (r2 * r2);
}

fn blur_along_x(x: f32, y: f32, sigma: f32, corner: f32, half_size: vec2<f32>, is_smooth: bool) -> f32 {
    let delta = min(half_size.y - corner - abs(y), 0.0);
    var curved = half_size.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    if (is_smooth && corner > 0.0) {
        let remaining = max(0.0, 1.0 - pow(-delta / corner, SMOOTH_CORNER_EXPONENT));
        curved = half_size.x - corner + corner * pow(remaining, 1.0 / SMOOTH_CORNER_EXPONENT);
    }
    let integral = 0.5 + 0.5 * erf((x + vec2<f32>(-curved, curved)) * (sqrt(0.5) / sigma));
    return integral.y - integral.x;
}

// radii: (top_left, top_right, bottom_right, bottom_left)
fn pick_corner_radius(center_to_point: vec2<f32>, radii: vec4<f32>) -> f32 {
    if (center_to_point.x < 0.0) {
        return select(radii.w, radii.x, center_to_point.y < 0.0);
    } else {
        return select(radii.z, radii.y, center_to_point.y < 0.0);
    }
}

fn quad_sdf_impl(corner_center_to_point: vec2<f32>, corner_radius: f32) -> f32 {
    if (corner_radius == 0.0) {
        return max(corner_center_to_point.x, corner_center_to_point.y);
    } else {
        let signed_distance_to_inset_quad =
            length(max(vec2<f32>(0.0), corner_center_to_point)) +
            min(0.0, max(corner_center_to_point.x, corner_center_to_point.y));
        return signed_distance_to_inset_quad - corner_radius;
    }
}

fn shaped_quad_sdf(point: vec2<f32>, radius: f32, is_smooth: bool) -> f32 {
    if (!is_smooth || point.x <= 0.0 || point.y <= 0.0 || radius <= 0.0) {
        return quad_sdf_impl(point, radius);
    }
    let normalized = point / radius;
    let powers = pow(normalized, vec2<f32>(SMOOTH_CORNER_EXPONENT));
    return radius * (pow(powers.x + powers.y, 1.0 / SMOOTH_CORNER_EXPONENT) - 1.0);
}

fn quad_sdf(point: vec2<f32>, bounds: vec4<f32>, corner_radii: vec4<f32>) -> f32 {
    let half_size = bounds.zw / 2.0;
    let center = bounds.xy + half_size;
    let center_to_point = point - center;
    let corner_radius = pick_corner_radius(center_to_point, corner_radii);
    let corner_to_point = abs(center_to_point) - half_size;
    let corner_center_to_point = corner_to_point + corner_radius;
    return quad_sdf_impl(corner_center_to_point, corner_radius);
}

fn blend_color(color: vec4<f32>, alpha_factor: f32) -> vec4<f32> {
    let alpha = color.a * alpha_factor;
    let multiplier = select(1.0, alpha, globals.premultiplied_alpha != 0u);
    return vec4<f32>(color.rgb * multiplier, alpha);
}

struct GradientColors {
    solid: vec4<f32>,
    color0: vec4<f32>,
    color1: vec4<f32>,
}

fn prepare_gradient_color(tag: u32, color_space: u32, solid: vec4<f32>, c0: vec4<f32>, c1: vec4<f32>) -> GradientColors {
    var out: GradientColors;
    out.solid = vec4<f32>(0.0);
    out.color0 = vec4<f32>(0.0);
    out.color1 = vec4<f32>(0.0);
    if (tag == 0u || tag == 2u) {
        out.solid = hsla_to_rgba(solid);
    } else if (tag == 1u) {
        out.color0 = hsla_to_rgba(c0);
        out.color1 = hsla_to_rgba(c1);
        if (color_space == 0u) {
            out.color0 = linear_to_srgba(out.color0);
            out.color1 = linear_to_srgba(out.color1);
        } else if (color_space == 1u) {
            out.color0 = linear_srgb_to_oklab(out.color0);
            out.color1 = linear_srgb_to_oklab(out.color1);
        }
    }
    return out;
}

fn gradient_color(tag: u32, color_space: u32, angle_or_height: f32, stop0: f32, stop1: f32,
                  position: vec2<f32>, bounds: vec4<f32>, solid_color: vec4<f32>,
                  color0: vec4<f32>, color1: vec4<f32>) -> vec4<f32> {
    var background_color = vec4<f32>(0.0);
    if (tag == 1u) {
        let angle_radians = (fmod(angle_or_height, 360.0) - 90.0) * M_PI_F / 180.0;
        var direction = vec2<f32>(cos(angle_radians), sin(angle_radians));
        if (bounds.z > bounds.w) {
            direction.y *= bounds.w / bounds.z;
        } else {
            direction.x *= bounds.z / bounds.w;
        }
        let half_size = bounds.zw / 2.0;
        let center = bounds.xy + half_size;
        let center_to_point = position - center;
        var t = dot(center_to_point, direction) / length(direction);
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
        let pattern_width = (angle_or_height / 65535.0) / 255.0;
        let pattern_interval = fmod(angle_or_height, 65535.0) / 255.0;
        let pattern_height = pattern_width + pattern_interval;
        let stripe_angle = M_PI_F / 4.0;
        let pattern_period = pattern_height * sin(stripe_angle);
        let rotation = mat2x2<f32>(cos(stripe_angle), -sin(stripe_angle),
                                   sin(stripe_angle), cos(stripe_angle));
        let relative_position = position - bounds.xy;
        let rotated_point = rotation * relative_position;
        let pattern = fmod(rotated_point.x, pattern_period);
        let dist = min(pattern, pattern_period - pattern)
            - pattern_period * (pattern_width / pattern_height) / 2.0;
        background_color = solid_color;
        background_color.a *= saturate(0.5 - dist);
    } else {
        return solid_color;
    }
    return background_color;
}

// --- Quads ---

struct QuadInput {
    @builtin(vertex_index) vertex_id: u32,
    @location(0) border_style: u32,
    @location(1) bounds: vec4<f32>,
    @location(2) content_mask: vec4<f32>,
    @location(3) bg_tag_color_space: vec2<u32>,
    @location(4) bg_solid: vec4<f32>,
    @location(5) bg_angle: f32,
    @location(6) bg_color0: vec4<f32>,
    @location(7) bg_stop0: f32,
    @location(8) bg_color1: vec4<f32>,
    @location(9) bg_stop1: f32,
    @location(10) border_color: vec4<f32>,
    @location(11) corner_radii: vec4<f32>,
    @location(12) border_widths: vec4<f32>,
    @location(13) smooth_corners: u32,
}

struct QuadVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) position: vec2<f32>,
    @location(1) clip_distances: vec4<f32>,
    @location(2) @interpolate(flat) border_color: vec4<f32>,
    @location(3) @interpolate(flat) background_solid: vec4<f32>,
    @location(4) @interpolate(flat) background_color0: vec4<f32>,
    @location(5) @interpolate(flat) background_color1: vec4<f32>,
    @location(6) @interpolate(flat) bounds: vec4<f32>,
    @location(7) @interpolate(flat) corner_radii: vec4<f32>,
    @location(8) @interpolate(flat) border_widths: vec4<f32>,
    @location(9) @interpolate(flat) style_tag_color_space: vec3<u32>,
    @location(10) @interpolate(flat) angle_stops: vec3<f32>,
    @location(11) @interpolate(flat) smooth_corners: u32,
}

@vertex
fn vs_quad(input: QuadInput) -> QuadVarying {
    let unit = unit_vertex(input.vertex_id);
    let position = unit * input.bounds.zw + input.bounds.xy;
    var out: QuadVarying;
    out.clip_position = to_device_position(position);
    out.position = position;
    let gradient = prepare_gradient_color(input.bg_tag_color_space.x, input.bg_tag_color_space.y,
        input.bg_solid, input.bg_color0, input.bg_color1);
    out.background_solid = gradient.solid;
    out.background_color0 = gradient.color0;
    out.background_color1 = gradient.color1;
    out.border_color = hsla_to_rgba(input.border_color);
    out.clip_distances = distance_from_clip_rect(position, input.content_mask);
    out.bounds = input.bounds;
    out.corner_radii = input.corner_radii;
    out.border_widths = input.border_widths;
    out.style_tag_color_space = vec3<u32>(input.border_style, input.bg_tag_color_space);
    out.angle_stops = vec3<f32>(input.bg_angle, input.bg_stop0, input.bg_stop1);
    out.smooth_corners = input.smooth_corners;
    return out;
}

fn corner_dash_velocity(dv1: f32, dv2: f32) -> f32 {
    if (dv1 == 0.0) {
        return dv2;
    } else if (dv2 == 0.0) {
        return dv1;
    } else {
        return min(dv1, dv2);
    }
}

fn dash_alpha(t: f32, period: f32, dash_len: f32, dash_velocity: f32, antialias_threshold: f32) -> f32 {
    let half_period = period / 2.0;
    let half_length = dash_len / 2.0;
    let centered = fmod(t + half_period - half_length, period) - half_period;
    let signed_distance = abs(centered) - half_length;
    return saturate(antialias_threshold - signed_distance / dash_velocity);
}

fn quarter_ellipse_sdf(point: vec2<f32>, radii: vec2<f32>) -> f32 {
    let circle_vec = point / radii;
    let unit_circle_sdf = length(circle_vec) - 1.0;
    return unit_circle_sdf * (radii.x + radii.y) * -0.5;
}

@fragment
fn fs_quad(input: QuadVarying) -> @location(0) vec4<f32> {
    if (clipped(input.clip_distances)) {
        return vec4<f32>(0.0);
    }

    // Edges: (top, right, bottom, left); corners: (tl, tr, br, bl).
    let widths = input.border_widths;
    let radii = input.corner_radii;
    let border_style = input.style_tag_color_space.x;

    let background_color = gradient_color(input.style_tag_color_space.y, input.style_tag_color_space.z,
        input.angle_stops.x, input.angle_stops.y, input.angle_stops.z, input.position, input.bounds,
        input.background_solid, input.background_color0, input.background_color1);

    let unrounded = radii.x == 0.0 && radii.w == 0.0 && radii.y == 0.0 && radii.z == 0.0;

    if (widths.x == 0.0 && widths.w == 0.0 && widths.y == 0.0 && widths.z == 0.0 && unrounded) {
        return blend_color(background_color, 1.0);
    }

    let size = input.bounds.zw;
    let half_size = size / 2.0;
    let point = input.position - input.bounds.xy;
    let center_to_point = point - half_size;

    let antialias_threshold = 0.5;
    let corner_radius = pick_corner_radius(center_to_point, radii);

    let border = vec2<f32>(
        select(widths.y, widths.w, center_to_point.x < 0.0),
        select(widths.z, widths.x, center_to_point.y < 0.0));

    let reduced_border = vec2<f32>(
        select(border.x, -antialias_threshold, border.x == 0.0),
        select(border.y, -antialias_threshold, border.y == 0.0));

    let corner_to_point = abs(center_to_point) - half_size;
    let corner_center_to_point = corner_to_point + corner_radius;

    let is_near_rounded_corner =
        corner_center_to_point.x >= 0.0 && corner_center_to_point.y >= 0.0;

    let straight_border_inner_corner_to_point = corner_to_point + reduced_border;

    let is_beyond_inner_straight_border =
        straight_border_inner_corner_to_point.x > 0.0 ||
        straight_border_inner_corner_to_point.y > 0.0;

    let is_within_inner_straight_border =
        straight_border_inner_corner_to_point.x < -antialias_threshold &&
        straight_border_inner_corner_to_point.y < -antialias_threshold;

    if (is_within_inner_straight_border && !is_near_rounded_corner) {
        return blend_color(background_color, 1.0);
    }

    let outer_sdf = shaped_quad_sdf(corner_center_to_point, corner_radius, input.smooth_corners != 0u);

    var inner_sdf = 0.0;
    if (corner_center_to_point.x <= 0.0 || corner_center_to_point.y <= 0.0) {
        inner_sdf = -max(straight_border_inner_corner_to_point.x,
                         straight_border_inner_corner_to_point.y);
    } else if (is_beyond_inner_straight_border) {
        inner_sdf = -1.0;
    } else if (reduced_border.x == reduced_border.y) {
        inner_sdf = -(outer_sdf + reduced_border.x);
    } else {
        let ellipse_radii = max(vec2<f32>(0.0), corner_radius - reduced_border);
        inner_sdf = quarter_ellipse_sdf(corner_center_to_point, ellipse_radii);
    }

    let border_sdf = max(inner_sdf, outer_sdf);

    var color = background_color;
    if (border_sdf < antialias_threshold) {
        var border_color = input.border_color;

        if (border_style == 1u) {
            var t = 0.0;
            var max_t = 0.0;
            // Chrome draws a 1px dashed CSS border as 3px dashes and 2px gaps.
            let dash_length_per_width = 3.0;
            let dash_gap_per_width = 2.0;
            let dash_period_per_width = dash_length_per_width + dash_gap_per_width;
            var dash_velocity = 0.0;
            let dv_numerator = 1.0 / dash_period_per_width;

            if (unrounded) {
                let is_horizontal = corner_center_to_point.x < corner_center_to_point.y;
                let dashed_border = vec2<f32>(max(widths.z, widths.x), max(widths.y, widths.w));
                let border_width = select(dashed_border.y, dashed_border.x, is_horizontal);
                dash_velocity = dv_numerator / border_width;
                t = select(point.y, point.x, is_horizontal) * dash_velocity;
                max_t = select(size.y, size.x, is_horizontal) * dash_velocity;
            } else {
                let r_tr = radii.y;
                let r_br = radii.z;
                let r_bl = radii.w;
                let r_tl = radii.x;

                let w_t = widths.x;
                let w_r = widths.y;
                let w_b = widths.z;
                let w_l = widths.w;

                let dv_t = select(dv_numerator / w_t, 0.0, w_t <= 0.0);
                let dv_r = select(dv_numerator / w_r, 0.0, w_r <= 0.0);
                let dv_b = select(dv_numerator / w_b, 0.0, w_b <= 0.0);
                let dv_l = select(dv_numerator / w_l, 0.0, w_l <= 0.0);

                let s_t = (size.x - r_tl - r_tr) * dv_t;
                let s_r = (size.y - r_tr - r_br) * dv_r;
                let s_b = (size.x - r_br - r_bl) * dv_b;
                let s_l = (size.y - r_bl - r_tl) * dv_l;

                let corner_dash_velocity_tr = corner_dash_velocity(dv_t, dv_r);
                let corner_dash_velocity_br = corner_dash_velocity(dv_b, dv_r);
                let corner_dash_velocity_bl = corner_dash_velocity(dv_b, dv_l);
                let corner_dash_velocity_tl = corner_dash_velocity(dv_t, dv_l);

                let c_tr = r_tr * (M_PI_F / 2.0) * corner_dash_velocity_tr;
                let c_br = r_br * (M_PI_F / 2.0) * corner_dash_velocity_br;
                let c_bl = r_bl * (M_PI_F / 2.0) * corner_dash_velocity_bl;
                let c_tl = r_tl * (M_PI_F / 2.0) * corner_dash_velocity_tl;

                let upto_tr = s_t;
                let upto_r = upto_tr + c_tr;
                let upto_br = upto_r + s_r;
                let upto_b = upto_br + c_br;
                let upto_bl = upto_b + s_b;
                let upto_l = upto_bl + c_bl;
                let upto_tl = upto_l + s_l;
                max_t = upto_tl + c_tl;

                if (is_near_rounded_corner) {
                    let corner_angle = atan2(corner_center_to_point.y, corner_center_to_point.x);
                    let corner_t = corner_angle * corner_radius;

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
                    let is_horizontal = corner_center_to_point.x < corner_center_to_point.y;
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

            let dash_length = dash_length_per_width / dash_period_per_width;
            let desired_dash_gap = dash_gap_per_width / dash_period_per_width;

            max_t -= select(0.0, dash_length, unrounded);
            if (max_t >= 1.0) {
                let dash_count = floor(max_t);
                let dash_period = max_t / dash_count;
                border_color.a *= dash_alpha(t, dash_period, dash_length, dash_velocity,
                    antialias_threshold);
            } else if (unrounded) {
                let dash_gap = max_t - dash_length;
                if (dash_gap > 0.0) {
                    let dash_period = dash_length + dash_gap;
                    border_color.a *= dash_alpha(t, dash_period, dash_length, dash_velocity,
                        antialias_threshold);
                }
            }
        }

        let blended_border = over(background_color, border_color);
        color = mix(background_color, blended_border, saturate(antialias_threshold - inner_sdf));
    }

    return blend_color(color, saturate(antialias_threshold - outer_sdf));
}

// --- Shadows ---

struct ShadowInput {
    @builtin(vertex_index) vertex_id: u32,
    @location(0) blur_radius: f32,
    @location(1) bounds: vec4<f32>,
    @location(2) corner_radii: vec4<f32>,
    @location(3) content_mask: vec4<f32>,
    @location(4) color: vec4<f32>,
    @location(5) smooth_corners: u32,
    @location(6) interior: vec4<f32>,
    @location(7) inset_hole: vec4<f32>,
    @location(8) inset: u32,
}

struct ShadowVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) position: vec2<f32>,
    @location(1) clip_distances: vec4<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) bounds: vec4<f32>,
    @location(4) @interpolate(flat) corner_radii: vec4<f32>,
    @location(5) @interpolate(flat) blur_radius: f32,
    @location(6) @interpolate(flat) smooth_corners: u32,
    @location(7) @interpolate(flat) interior: vec4<f32>,
    @location(8) @interpolate(flat) inset_hole: vec4<f32>,
    @location(9) @interpolate(flat) inset: u32,
}

@vertex
fn vs_shadow(input: ShadowInput) -> ShadowVarying {
    let unit = unit_vertex(input.vertex_id);
    let margin = select(max(0.5, 3.0 * input.blur_radius), 0.5, input.inset != 0u);
    let bounds = vec4<f32>(input.bounds.xy - vec2<f32>(margin), input.bounds.zw + 2.0 * vec2<f32>(margin));
    let position = unit * bounds.zw + bounds.xy;
    var out: ShadowVarying;
    out.clip_position = to_device_position(position);
    out.position = position;
    out.color = hsla_to_rgba(input.color);
    out.clip_distances = distance_from_clip_rect(position, input.content_mask);
    out.bounds = input.bounds;
    out.corner_radii = input.corner_radii;
    out.blur_radius = input.blur_radius;
    out.smooth_corners = input.smooth_corners;
    out.interior = input.interior;
    out.inset_hole = input.inset_hole;
    out.inset = input.inset;
    return out;
}

fn shadow_alpha(position: vec2<f32>, bounds: vec4<f32>, radii: vec4<f32>, blur_radius: f32, is_smooth: bool) -> f32 {
    if (any(bounds.zw <= vec2<f32>(0.0))) {
        return 0.0;
    }
    let half_size = bounds.zw / 2.0;
    let center_to_point = position - bounds.xy - half_size;
    let corner_radius = pick_corner_radius(center_to_point, radii);
    if (blur_radius == 0.0) {
        let corner_point = abs(center_to_point) - half_size + corner_radius;
        let distance = shaped_quad_sdf(corner_point, corner_radius, is_smooth);
        return saturate(0.5 - distance);
    }

    let low = center_to_point.y - half_size.y;
    let high = center_to_point.y + half_size.y;
    let start = clamp(-3.0 * blur_radius, low, high);
    let end = clamp(3.0 * blur_radius, low, high);

    let step_size = (end - start) / 4.0;
    var y = start + step_size * 0.5;
    var alpha = 0.0;
    for (var i = 0; i < 4; i += 1) {
        let blur = blur_along_x(center_to_point.x, center_to_point.y - y,
            blur_radius, corner_radius, half_size, is_smooth);
        alpha += blur * gaussian(y, blur_radius) * step_size;
        y += step_size;
    }

    return alpha;
}

@fragment
fn fs_shadow(input: ShadowVarying) -> @location(0) vec4<f32> {
    if (clipped(input.clip_distances)) {
        return vec4<f32>(0.0);
    }
    let is_smooth = input.smooth_corners != 0u;
    if (input.inset != 0u) {
        let interior = shadow_alpha(input.position, input.bounds, input.corner_radii, 0.0, is_smooth);
        let spread = (input.bounds.z - input.inset_hole.z) * 0.5;
        let hole_radii = clamp(input.corner_radii - spread, vec4<f32>(0.0),
            vec4<f32>(max(0.0, min(input.inset_hole.z, input.inset_hole.w) * 0.5)));
        let hole = shadow_alpha(input.position, input.inset_hole, hole_radii, input.blur_radius, is_smooth);
        let alpha = select(interior * (1.0 - saturate(hole)), max(interior - hole, 0.0),
            input.blur_radius == 0.0);
        return blend_color(input.color, alpha);
    }
    let exterior = select(1.0,
        1.0 - shadow_alpha(input.position, input.interior, input.corner_radii, 0.0, is_smooth),
        input.interior.z > 0.0);
    return blend_color(input.color,
        exterior * shadow_alpha(input.position, input.bounds, input.corner_radii, input.blur_radius, is_smooth));
}

// --- Underlines ---

struct UnderlineInput {
    @builtin(vertex_index) vertex_id: u32,
    @location(0) bounds: vec4<f32>,
    @location(1) content_mask: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) thickness: f32,
    @location(4) wavy: u32,
}

struct UnderlineVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) position: vec2<f32>,
    @location(1) clip_distances: vec4<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) bounds: vec4<f32>,
    @location(4) @interpolate(flat) thickness: f32,
    @location(5) @interpolate(flat) wavy: u32,
}

@vertex
fn vs_underline(input: UnderlineInput) -> UnderlineVarying {
    let unit = unit_vertex(input.vertex_id);
    let position = unit * input.bounds.zw + input.bounds.xy;
    var out: UnderlineVarying;
    out.clip_position = to_device_position(position);
    out.position = position;
    out.color = hsla_to_rgba(input.color);
    out.clip_distances = distance_from_clip_rect(position, input.content_mask);
    out.bounds = input.bounds;
    out.thickness = input.thickness;
    out.wavy = input.wavy;
    return out;
}

@fragment
fn fs_underline(input: UnderlineVarying) -> @location(0) vec4<f32> {
    let WAVE_FREQUENCY = 2.0;
    let WAVE_HEIGHT_RATIO = 0.8;

    if (clipped(input.clip_distances)) {
        return vec4<f32>(0.0);
    }
    if ((input.wavy & 0xFFu) == 0u) {
        return blend_color(input.color, input.color.a);
    }

    let half_thickness = input.thickness * 0.5;
    let st = (input.position - input.bounds.xy) / input.bounds.w - vec2<f32>(0.0, 0.5);
    let frequency = M_PI_F * WAVE_FREQUENCY * input.thickness / input.bounds.w;
    let amplitude = (input.thickness * WAVE_HEIGHT_RATIO) / input.bounds.w;

    let sine = sin(st.x * frequency) * amplitude;
    let d_sine = cos(st.x * frequency) * amplitude * frequency;
    let dist = (st.y - sine) / sqrt(1.0 + d_sine * d_sine);
    let distance_in_pixels = dist * input.bounds.w;
    let distance_from_top_border = distance_in_pixels - half_thickness;
    let distance_from_bottom_border = distance_in_pixels + half_thickness;
    let alpha = saturate(0.5 - max(-distance_from_bottom_border, distance_from_top_border));
    return blend_color(input.color, alpha * input.color.a);
}

// --- Monochrome sprites ---

struct MonoSpriteInput {
    @builtin(vertex_index) vertex_id: u32,
    @location(0) bounds: vec4<f32>,
    @location(1) content_mask: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) tile_bounds: vec4<i32>,
    @location(4) rotation_scale: vec4<f32>,
    @location(5) translation: vec2<f32>,
    @location(6) highlight_bounds: vec4<f32>,
    @location(7) highlight_color: vec4<f32>,
    @location(8) highlight_offset: f32,
    @location(9) edge_fade: vec4<f32>,
}

struct MonoSpriteVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) tile_position: vec2<f32>,
    @location(1) clip_distances: vec4<f32>,
    @location(2) position: vec2<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) highlight_bounds: vec4<f32>,
    @location(5) @interpolate(flat) highlight_color: vec4<f32>,
    @location(6) @interpolate(flat) highlight_offset: f32,
    @location(7) @interpolate(flat) edge_fade: vec4<f32>,
}

@vertex
fn vs_mono_sprite(input: MonoSpriteInput) -> MonoSpriteVarying {
    let unit = unit_vertex(input.vertex_id);
    let local = unit * input.bounds.zw + input.bounds.xy;
    // Row-major 2x2 rotation/scale followed by translation.
    let m = input.rotation_scale;
    let position = vec2<f32>(m.x * local.x + m.y * local.y, m.z * local.x + m.w * local.y)
        + input.translation;
    var out: MonoSpriteVarying;
    out.position = position;
    out.highlight_bounds = input.highlight_bounds;
    out.highlight_color = hsla_to_rgba(input.highlight_color);
    out.highlight_offset = input.highlight_offset;
    out.edge_fade = input.edge_fade;
    out.clip_position = to_device_position(position);
    let atlas_size = vec2<f32>(textureDimensions(t_sprite, 0));
    out.tile_position = (vec2<f32>(input.tile_bounds.xy) + unit * vec2<f32>(input.tile_bounds.zw)) / atlas_size;
    out.color = hsla_to_rgba(input.color);
    out.clip_distances = distance_from_clip_rect(position, input.content_mask);
    return out;
}

@fragment
fn fs_mono_sprite(input: MonoSpriteVarying) -> @location(0) vec4<f32> {
    let sample_value = textureSample(t_sprite, s_sprite, input.tile_position).r;
    if (clipped(input.clip_distances)) {
        return vec4<f32>(0.0);
    }
    var color = blend_color(input.color, sample_value);
    if (input.highlight_color.a > 0.0) {
        let local = input.position - input.highlight_bounds.xy;
        let size = input.highlight_bounds.zw;
        let sweep = local - vec2<f32>(input.highlight_offset * size.x, 0.0);
        if (all(local >= vec2<f32>(0.0)) && all(local < size)
                && sweep.x >= 0.0 && sweep.x < size.x) {
            let direction = vec2<f32>(0.965925826, 0.258819045);
            let t = dot(sweep, direction) / dot(size, direction);
            let mask = clamp(min(t, 1.0 - t) / 0.4, 0.0, 1.0);
            let tint_alpha = sample_value * input.highlight_color.a * mask;
            let base_alpha = color.a * (1.0 - tint_alpha);
            let alpha = tint_alpha + base_alpha;
            if (alpha > 0.0) {
                let rgb = (input.highlight_color.rgb * tint_alpha + input.color.rgb * base_alpha) / alpha;
                color = blend_color(vec4<f32>(rgb, alpha), 1.0);
            }
        }
    }
    let edge_alpha = glyph_edge_alpha(input.position.x, input.edge_fade);
    color.a *= edge_alpha;
    if (globals.premultiplied_alpha != 0u) {
        color = vec4<f32>(color.rgb * edge_alpha, color.a);
    }
    return color;
}

// --- Simple monochrome sprites ---

struct SimpleMonoSpriteInput {
    @builtin(vertex_index) vertex_id: u32,
    @location(0) bounds: vec4<f32>,
    @location(1) content_mask: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) tile_bounds: vec4<i32>,
}

struct SimpleMonoSpriteVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) tile_position: vec2<f32>,
    @location(1) clip_distances: vec4<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn vs_mono_sprite_simple(input: SimpleMonoSpriteInput) -> SimpleMonoSpriteVarying {
    let unit = unit_vertex(input.vertex_id);
    let position = unit * input.bounds.zw + input.bounds.xy;
    var out: SimpleMonoSpriteVarying;
    out.clip_position = to_device_position(position);
    let atlas_size = vec2<f32>(textureDimensions(t_sprite, 0));
    out.tile_position = (vec2<f32>(input.tile_bounds.xy) + unit * vec2<f32>(input.tile_bounds.zw)) / atlas_size;
    out.color = hsla_to_rgba(input.color);
    out.clip_distances = distance_from_clip_rect(position, input.content_mask);
    return out;
}

@fragment
fn fs_mono_sprite_simple(input: SimpleMonoSpriteVarying) -> @location(0) vec4<f32> {
    let sample_value = textureSample(t_sprite, s_sprite, input.tile_position).r;
    if (clipped(input.clip_distances)) {
        return vec4<f32>(0.0);
    }
    return blend_color(input.color, sample_value);
}

// --- Polychrome sprites ---

struct PolySpriteInput {
    @builtin(vertex_index) vertex_id: u32,
    @location(0) grayscale: u32,
    @location(1) opacity: f32,
    @location(2) bounds: vec4<f32>,
    @location(3) content_mask: vec4<f32>,
    @location(4) corner_radii: vec4<f32>,
    @location(5) tile_bounds: vec4<i32>,
    @location(6) edge_fade: vec4<f32>,
}

struct PolySpriteVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) position: vec2<f32>,
    @location(1) tile_position: vec2<f32>,
    @location(2) clip_distances: vec4<f32>,
    @location(3) @interpolate(flat) bounds: vec4<f32>,
    @location(4) @interpolate(flat) corner_radii: vec4<f32>,
    @location(5) @interpolate(flat) opacity: f32,
    @location(6) @interpolate(flat) grayscale: u32,
    @location(7) @interpolate(flat) edge_fade: vec4<f32>,
}

@vertex
fn vs_poly_sprite(input: PolySpriteInput) -> PolySpriteVarying {
    let unit = unit_vertex(input.vertex_id);
    let position = unit * input.bounds.zw + input.bounds.xy;
    var out: PolySpriteVarying;
    out.clip_position = to_device_position(position);
    let atlas_size = vec2<f32>(textureDimensions(t_sprite, 0));
    out.position = position;
    out.tile_position = (vec2<f32>(input.tile_bounds.xy) + unit * vec2<f32>(input.tile_bounds.zw)) / atlas_size;
    out.clip_distances = distance_from_clip_rect(position, input.content_mask);
    out.bounds = input.bounds;
    out.corner_radii = input.corner_radii;
    out.opacity = input.opacity;
    out.grayscale = input.grayscale;
    out.edge_fade = input.edge_fade;
    return out;
}

@fragment
fn fs_poly_sprite(input: PolySpriteVarying) -> @location(0) vec4<f32> {
    // Polychrome tiles hold BGRA bytes uploaded as RGBA.
    let sample_value = textureSample(t_sprite, s_sprite, input.tile_position).bgra;
    if (clipped(input.clip_distances)) {
        return vec4<f32>(0.0);
    }
    let dist = quad_sdf(input.position, input.bounds, input.corner_radii);
    var color = sample_value;
    if ((input.grayscale & 0xFFu) != 0u) {
        let grayscale = dot(color.rgb, GRAYSCALE_FACTORS);
        color = vec4<f32>(vec3<f32>(grayscale), sample_value.a);
    }
    return blend_color(color, input.opacity * saturate(0.5 - dist)
        * glyph_edge_alpha(input.position.x, input.edge_fade));
}

// --- Paths ---

struct PathRasterInput {
    @location(0) xy_position: vec2<f32>,
    @location(1) st_position: vec2<f32>,
    @location(2) bg_tag_color_space: vec2<u32>,
    @location(3) bg_solid: vec4<f32>,
    @location(4) bg_angle: f32,
    @location(5) bg_color0: vec4<f32>,
    @location(6) bg_stop0: f32,
    @location(7) bg_color1: vec4<f32>,
    @location(8) bg_stop1: f32,
    @location(9) bounds: vec4<f32>,
}

struct PathRasterVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) position: vec2<f32>,
    @location(1) st_position: vec2<f32>,
    @location(2) clip_distances: vec4<f32>,
    @location(3) @interpolate(flat) background_solid: vec4<f32>,
    @location(4) @interpolate(flat) background_color0: vec4<f32>,
    @location(5) @interpolate(flat) background_color1: vec4<f32>,
    @location(6) @interpolate(flat) bounds: vec4<f32>,
    @location(7) @interpolate(flat) tag_color_space: vec2<u32>,
    @location(8) @interpolate(flat) angle_stops: vec3<f32>,
}

@vertex
fn vs_path_raster(input: PathRasterInput) -> PathRasterVarying {
    var out: PathRasterVarying;
    out.clip_position = to_device_position(input.xy_position);
    out.position = input.xy_position;
    out.st_position = input.st_position;
    out.clip_distances = distance_from_clip_rect(input.xy_position, input.bounds);
    let gradient = prepare_gradient_color(input.bg_tag_color_space.x, input.bg_tag_color_space.y,
        input.bg_solid, input.bg_color0, input.bg_color1);
    out.background_solid = gradient.solid;
    out.background_color0 = gradient.color0;
    out.background_color1 = gradient.color1;
    out.bounds = input.bounds;
    out.tag_color_space = input.bg_tag_color_space;
    out.angle_stops = vec3<f32>(input.bg_angle, input.bg_stop0, input.bg_stop1);
    return out;
}

@fragment
fn fs_path_raster(input: PathRasterVarying) -> @location(0) vec4<f32> {
    let dx = dpdx(input.st_position);
    let dy = dpdy(input.st_position);
    if (clipped(input.clip_distances)) {
        return vec4<f32>(0.0);
    }
    var alpha: f32;
    if (length(vec2<f32>(dx.x, dy.x)) < 0.001) {
        alpha = 1.0;
    } else {
        let gradient = 2.0 * input.st_position.xx * vec2<f32>(dx.x, dy.x) - vec2<f32>(dx.y, dy.y);
        let f = input.st_position.x * input.st_position.x - input.st_position.y;
        let dist = f / length(gradient);
        alpha = saturate(0.5 - dist);
    }
    let color = gradient_color(input.tag_color_space.x, input.tag_color_space.y,
        input.angle_stops.x, input.angle_stops.y, input.angle_stops.z, input.position, input.bounds,
        input.background_solid, input.background_color0, input.background_color1);
    return vec4<f32>(color.rgb * color.a * alpha, color.a * alpha);
}

struct PathVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) texture_coords: vec2<f32>,
}

@vertex
fn vs_path(@builtin(vertex_index) vertex_id: u32, @location(0) bounds: vec4<f32>) -> PathVarying {
    let unit = unit_vertex(vertex_id);
    let screen_position = bounds.xy + unit * bounds.zw;
    var out: PathVarying;
    out.clip_position = to_device_position(screen_position);
    out.texture_coords = (screen_position - globals.coverage_origin) / globals.coverage_size;
    return out;
}

@fragment
fn fs_path(input: PathVarying) -> @location(0) vec4<f32> {
    return textureSample(t_sprite, s_sprite, input.texture_coords);
}

// --- Backdrop filter ---

struct Backdrop {
    // Clip-space rect drawn: (x0, y0, x1, y1).
    rect: vec4<f32>,
    // Device-pixel rect captured: (left, top, width, height).
    sample_rect: vec4<f32>,
    bounds: vec4<f32>,
    clip: vec4<f32>,
    corners: vec4<f32>,
    // Blur step in uv along this pass.
    step: vec2<f32>,
    // (saturation, opacity)
    material: vec2<f32>,
    sigma: f32,
    level: f32,
    smooth_corners: u32,
    pad: u32,
}

@group(2) @binding(0) var<uniform> backdrop: Backdrop;

struct BackdropVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_backdrop(@builtin(vertex_index) vertex_id: u32) -> BackdropVarying {
    let unit = unit_vertex(vertex_id);
    var out: BackdropVarying;
    // Texture rows run top to bottom, clip space bottom to top.
    out.uv = unit;
    out.clip_position = vec4<f32>(mix(backdrop.rect.xw, backdrop.rect.zy, unit), 0.0, 1.0);
    return out;
}

@fragment
fn fs_backdrop_blur(input: BackdropVarying) -> @location(0) vec4<f32> {
    // One sample per texel: skipping any would let text strokes through.
    let reach = min(i32(ceil(3.0 * backdrop.sigma)), 32);
    var sum = vec4<f32>(0.0);
    var weight_sum = 0.0;
    for (var i = -reach; i <= reach; i += 1) {
        let x = f32(i) / backdrop.sigma;
        let weight = exp(-0.5 * x * x);
        sum += textureSampleLevel(t_sprite, s_sprite, input.uv + f32(i) * backdrop.step, backdrop.level) * weight;
        weight_sum += weight;
    }
    return sum / weight_sum;
}

@fragment
fn fs_backdrop_downsample_blur(input: BackdropVarying) -> @location(0) vec4<f32> {
    // Integrate the source box represented by every output texel, then apply
    // this pass's horizontal Gaussian without intermediate mip passes.
    let scale = i32(round(backdrop.level));
    let scale_f = f32(scale);
    let texel = 1.0 / vec2<f32>(textureDimensions(t_sprite, 0));
    let origin = input.uv - 0.5 * (scale_f - 1.0) * texel;
    let reach = min(i32(ceil(3.0 * backdrop.sigma)), 32);
    var sum = vec4<f32>(0.0);
    var weight_sum = 0.0;
    for (var i = -reach; i <= reach; i += 1) {
        let x = f32(i) / backdrop.sigma;
        let weight = exp(-0.5 * x * x);
        var box = vec4<f32>(0.0);
        for (var bx = 0; bx < scale; bx += 1) {
            for (var by = 0; by < scale; by += 1) {
                let uv = origin + vec2<f32>(f32(bx), f32(by)) * texel + f32(i) * backdrop.step;
                box += textureSampleLevel(t_sprite, s_sprite, uv, 0.0);
            }
        }
        sum += box * weight;
        weight_sum += weight;
    }
    return sum / (weight_sum * scale_f * scale_f);
}

@fragment
fn fs_backdrop_copy(input: BackdropVarying) -> @location(0) vec4<f32> {
    // Here `sample_rect` is the source region in uv units.
    let uv = backdrop.sample_rect.xy + input.uv * backdrop.sample_rect.zw;
    return textureSampleLevel(t_sprite, s_sprite, uv, backdrop.level);
}

@fragment
fn fs_backdrop_composite(input: BackdropVarying) -> @location(0) vec4<f32> {
    let position = input.clip_position.xy;
    if (clipped(distance_from_clip_rect(position, backdrop.clip))) {
        discard;
    }
    let half_size = backdrop.bounds.zw / 2.0;
    let local = position - backdrop.bounds.xy - half_size;
    let radius = pick_corner_radius(local, backdrop.corners);
    let distance = shaped_quad_sdf(abs(local) - half_size + radius, radius, backdrop.smooth_corners != 0u);
    let coverage = saturate(0.5 - distance);
    let uv = (position - backdrop.sample_rect.xy) / backdrop.sample_rect.zw;
    var color = textureSampleLevel(t_sprite, s_sprite, uv, 0.0).rgb;
    if (backdrop.sigma > 0.0) {
        let reach = min(i32(ceil(3.0 * backdrop.sigma)), 32);
        var sum = vec4<f32>(0.0);
        var weight_sum = 0.0;
        for (var i = -reach; i <= reach; i += 1) {
            let x = f32(i) / backdrop.sigma;
            let weight = exp(-0.5 * x * x);
            sum += textureSampleLevel(t_sprite, s_sprite, uv + f32(i) * backdrop.step, 0.0) * weight;
            weight_sum += weight;
        }
        color = (sum / weight_sum).rgb;
    }
    let gray = dot(color, vec3<f32>(0.213, 0.715, 0.072));
    return vec4<f32>(mix(vec3<f32>(gray), color, backdrop.material.x), coverage * backdrop.material.y);
}

// --- Present ---

@vertex
fn vs_present(@builtin(vertex_index) vertex_id: u32) -> BackdropVarying {
    // One triangle covering the target.
    let corner = vec2<f32>(f32((vertex_id << 1u) & 2u), f32(vertex_id & 2u));
    var out: BackdropVarying;
    out.uv = corner;
    out.clip_position = vec4<f32>(corner * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    return out;
}

@fragment
fn fs_present(input: BackdropVarying) -> @location(0) vec4<f32> {
    return textureSampleLevel(t_sprite, s_sprite, input.uv, 0.0);
}
