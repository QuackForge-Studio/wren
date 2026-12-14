struct Scene3DUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    camera_pos: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> u_scene: Scene3DUniform;

struct VertexInput {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) model_c0: vec4<f32>,
    @location(3) model_c1: vec4<f32>,
    @location(4) model_c2: vec4<f32>,
    @location(5) model_c3: vec4<f32>,
    @location(6) color: vec4<f32>,
    @location(7) pbr: vec4<f32>, // x = metallic, y = roughness
}

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) pbr: vec4<f32>,
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let model = mat4x4<f32>(in.model_c0, in.model_c1, in.model_c2, in.model_c3);
    let world = model * vec4<f32>(in.pos, 1.0);
    let rot3 = mat3x3<f32>(in.model_c0.xyz, in.model_c1.xyz, in.model_c2.xyz);

    var out: VertexOutput;
    out.clip_pos = u_scene.view_proj * world;
    out.world_pos = world.xyz;
    out.world_normal = normalize(rot3 * in.normal);
    out.color = in.color;
    out.pbr = in.pbr;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let l = normalize(-u_scene.light_dir.xyz);
    let v = normalize(u_scene.camera_pos.xyz - in.world_pos);
    let h = normalize(l + v);

    let ndotl = max(dot(n, l), 0.0);
    let hemi = 0.24 + 0.14 * clamp(n.y * 0.5 + 0.5, 0.0, 1.0);

    let shininess = mix(96.0, 8.0, clamp(in.pbr.y, 0.0, 1.0));
    let spec_strength = mix(0.25, 0.85, clamp(in.pbr.x, 0.0, 1.0));
    let spec = pow(max(dot(n, h), 0.0), shininess) * spec_strength * select(0.0, 1.0, ndotl > 0.0);

    let lit = in.color.rgb * (hemi + ndotl * 0.82) + vec3<f32>(spec);
    return vec4<f32>(clamp(lit, vec3<f32>(0.0), vec3<f32>(1.0)), in.color.a);
}
