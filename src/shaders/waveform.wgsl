struct Uniforms {
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
    foreground: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var peak_tex: texture_2d<f32>;
@group(0) @binding(2) var peak_sampler: sampler;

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

    // UV into the 1-row waveform texture: one texel per column
    let col_u = (px - u.x_min) / (u.x_max - u.x_min);
    let rg = textureSample(peak_tex, peak_sampler, vec2<f32>(col_u, 0.5)).rg;

    // Stored as Rg8Unorm: R=peak_max, G=peak_min, both remapped from [-1,1] to [0,1]
    let peak_max = rg.r * 2.0 - 1.0;
    let peak_min = rg.g * 2.0 - 1.0;

    // Map row to amplitude: top of region = +1.0, bottom = -1.0
    let local_v = (py - u.y_min) / (u.y_max - u.y_min);
    let amplitude = 1.0 - 2.0 * local_v;

    if amplitude <= peak_max && amplitude >= peak_min {
        return u.foreground;
    }
    discard;
}
