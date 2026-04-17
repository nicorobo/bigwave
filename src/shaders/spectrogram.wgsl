struct Uniforms {
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
    colormap_id: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var data_tex: texture_2d<f32>;
@group(0) @binding(2) var data_sampler: sampler;

// 16-entry LUT per colormap (interpolated at sample time)

fn lut_viridis(i: u32) -> vec3<f32> {
    var lut = array<vec3<f32>, 16>(
        vec3(0.267, 0.004, 0.329), vec3(0.282, 0.078, 0.404),
        vec3(0.263, 0.173, 0.478), vec3(0.220, 0.259, 0.529),
        vec3(0.176, 0.345, 0.557), vec3(0.141, 0.431, 0.557),
        vec3(0.110, 0.510, 0.553), vec3(0.082, 0.588, 0.537),
        vec3(0.078, 0.667, 0.498), vec3(0.161, 0.741, 0.427),
        vec3(0.290, 0.808, 0.341), vec3(0.459, 0.863, 0.235),
        vec3(0.639, 0.906, 0.129), vec3(0.820, 0.933, 0.090),
        vec3(0.973, 0.953, 0.176), vec3(0.992, 0.906, 0.145)
    );
    return lut[i];
}

fn lut_magma(i: u32) -> vec3<f32> {
    var lut = array<vec3<f32>, 16>(
        vec3(0.000, 0.000, 0.016), vec3(0.039, 0.031, 0.122),
        vec3(0.110, 0.063, 0.267), vec3(0.220, 0.059, 0.416),
        vec3(0.353, 0.055, 0.490), vec3(0.478, 0.082, 0.506),
        vec3(0.608, 0.137, 0.498), vec3(0.729, 0.216, 0.459),
        vec3(0.827, 0.314, 0.400), vec3(0.906, 0.427, 0.329),
        vec3(0.965, 0.545, 0.263), vec3(0.996, 0.671, 0.224),
        vec3(0.996, 0.796, 0.247), vec3(0.984, 0.922, 0.380),
        vec3(0.992, 0.988, 0.749), vec3(0.988, 0.992, 0.749)
    );
    return lut[i];
}

fn lut_inferno(i: u32) -> vec3<f32> {
    var lut = array<vec3<f32>, 16>(
        vec3(0.000, 0.000, 0.016), vec3(0.047, 0.027, 0.137),
        vec3(0.137, 0.039, 0.302), vec3(0.255, 0.039, 0.420),
        vec3(0.380, 0.063, 0.463), vec3(0.502, 0.110, 0.475),
        vec3(0.620, 0.180, 0.439), vec3(0.729, 0.267, 0.380),
        vec3(0.820, 0.357, 0.298), vec3(0.886, 0.463, 0.224),
        vec3(0.933, 0.580, 0.165), vec3(0.953, 0.702, 0.141),
        vec3(0.957, 0.820, 0.196), vec3(0.945, 0.937, 0.314),
        vec3(0.973, 0.980, 0.529), vec3(0.988, 1.000, 0.643)
    );
    return lut[i];
}

fn lut_plasma(i: u32) -> vec3<f32> {
    var lut = array<vec3<f32>, 16>(
        vec3(0.051, 0.031, 0.529), vec3(0.231, 0.020, 0.635),
        vec3(0.384, 0.000, 0.659), vec3(0.510, 0.043, 0.635),
        vec3(0.620, 0.125, 0.584), vec3(0.714, 0.216, 0.514),
        vec3(0.796, 0.306, 0.439), vec3(0.863, 0.400, 0.361),
        vec3(0.918, 0.494, 0.286), vec3(0.957, 0.592, 0.216),
        vec3(0.980, 0.694, 0.161), vec3(0.988, 0.800, 0.145),
        vec3(0.980, 0.902, 0.196), vec3(0.961, 0.992, 0.314),
        vec3(0.941, 0.976, 0.129), vec3(0.941, 0.976, 0.129)
    );
    return lut[i];
}

fn lut_entry(id: u32, i: u32) -> vec3<f32> {
    if id == 0u { return lut_viridis(i); }
    if id == 1u { return lut_magma(i); }
    if id == 2u { return lut_inferno(i); }
    if id == 3u { return lut_plasma(i); }
    // Grayscale (id == 4)
    let v = f32(i) / 15.0;
    return vec3(v, v, v);
}

fn apply_colormap(id: u32, t: f32) -> vec3<f32> {
    let t_c = clamp(t, 0.0, 1.0);
    let pos = t_c * 15.0;
    let lo = u32(pos);
    let hi = min(lo + 1u, 15u);
    let frac = pos - f32(lo);
    return mix(lut_entry(id, lo), lut_entry(id, hi), frac);
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOut {
    var pos = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0,  1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0,  1.0)
    );
    return VertexOut(vec4<f32>(pos[vi], 0.0, 1.0));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let px = in.position.x;
    let py = in.position.y;

    if px < u.x_min || px >= u.x_max || py < u.y_min || py >= u.y_max {
        discard;
    }

    // UV within the spectrogram region
    let region_u = (px - u.x_min) / (u.x_max - u.x_min);
    let region_v = (py - u.y_min) / (u.y_max - u.y_min);

    // Texture: x=time, y=band; row 0 = band 0 = lowest freq.
    // Image convention: top = high freq, bottom = low freq → flip v.
    let tex_coord = vec2<f32>(region_u, 1.0 - region_v);
    let value = textureSample(data_tex, data_sampler, tex_coord).r;

    let color = apply_colormap(u.colormap_id, value);
    return vec4<f32>(color, 1.0);
}
