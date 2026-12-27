// Writes glyph coverage into an atlas texture, one quad per glyph.

struct Placed {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) origin: vec2<u32>,
    // First byte and bytes per row.
    @location(1) @interpolate(flat) source: vec2<u32>,
}

@group(0) @binding(0) var<storage, read> coverage: array<u32>;

@vertex
fn vs_glyph(
    @builtin(vertex_index) vertex_id: u32,
    @location(0) bounds: vec4<u32>,
    @location(1) source_and_target: vec4<u32>,
) -> Placed {
    let unit = vec2<u32>(vertex_id & 1u, vertex_id >> 1u);
    let place = vec2<f32>(bounds.xy + unit * bounds.zw) / vec2<f32>(source_and_target.zw);
    var out: Placed;
    out.position = vec4<f32>(place * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.origin = bounds.xy;
    out.source = source_and_target.xy;
    return out;
}

@fragment
fn fs_glyph(input: Placed) -> @location(0) vec4<f32> {
    let texel = vec2<u32>(input.position.xy) - input.origin;
    let byte = input.source.x + texel.y * input.source.y + texel.x;
    let value = (coverage[byte / 4u] >> (byte % 4u * 8u)) & 255u;
    return vec4<f32>(f32(value) / 255.0);
}
