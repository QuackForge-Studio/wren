struct CameraUniform {
    view_proj: mat4x4<f32>,
}

@group(0) @binding(0)
var<uniform> u_camera: CameraUniform;
@group(0) @binding(1)
var t_atlas: texture_2d<f32>;
@group(0) @binding(2)
var s_atlas: sampler;

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) shape_code: f32,
    @location(3) tex_uv: vec2<f32>,
    @location(4) tex_flag: f32,
}

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    @location(0) pos_size: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) rot_shape_pad: vec4<f32>,
    @location(3) uv_rect: vec4<f32>,
) -> VertexOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5, -0.5),
        vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5,  0.5),
    );
    let local = corners[vid];
    let scaled = local * pos_size.zw;

    let c = cos(rot_shape_pad.x);
    let s = sin(rot_shape_pad.x);
    let rotated = vec2<f32>(
        scaled.x * c - scaled.y * s,
        scaled.x * s + scaled.y * c,
    );
    let world_pos = pos_size.xy + rotated;

    // Map quad corner [-0.5, 0.5] (+Y up) to texture UV (+V down)
    let unit_u = local.x + 0.5;
    let unit_v = 0.5 - local.y;
    let tex_u = mix(uv_rect.x, uv_rect.z, unit_u);
    let tex_v = mix(uv_rect.y, uv_rect.w, unit_v);

    var out: VertexOutput;
    out.clip_pos = u_camera.view_proj * vec4<f32>(world_pos, 0.0, 1.0);
    out.local_uv = local * 2.0; // [-1, 1]
    out.color = color;
    out.shape_code = rot_shape_pad.y;
    out.tex_uv = vec2<f32>(tex_u, tex_v);
    out.tex_flag = rot_shape_pad.z;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.local_uv;
    let texel = textureSample(t_atlas, s_atlas, in.tex_uv);
    var rgb = in.color.rgb;
    var alpha = in.color.a;
    if (in.tex_flag > 0.5) {
        rgb *= texel.rgb;
        alpha *= texel.a;
    }

    if (in.shape_code > 0.5 && in.shape_code < 1.5) {
        // Circle SDF
        let d = length(p);
        alpha *= 1.0 - smoothstep(0.92, 1.0, d);
    } else if (in.shape_code >= 1.5 && in.shape_code < 2.5) {
        // Diamond SDF
        let d = abs(p.x) + abs(p.y);
        alpha *= 1.0 - smoothstep(0.92, 1.0, d);
    } else if (in.shape_code >= 2.5) {
        // Hollow Ring SDF
        let d = length(p);
        let outer = 1.0 - smoothstep(0.92, 1.0, d);
        let inner = smoothstep(0.55, 0.65, d);
        alpha *= outer * inner;
    }

    if (alpha <= 0.005) {
        discard;
    }
    return vec4<f32>(rgb, alpha);
}
