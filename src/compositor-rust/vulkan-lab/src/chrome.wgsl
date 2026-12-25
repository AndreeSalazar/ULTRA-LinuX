struct Motion { sheen: f32, };
var<push_constant> motion: Motion;
struct Varying {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
};
@vertex fn vs_main(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>, @location(2) uv: vec2<f32>) -> Varying {
    var v: Varying;
    v.pos = vec4<f32>(pos.x, -pos.y, 0.0, 1.0);
    v.color=color;
    v.uv=uv;
    return v;
}
@fragment fn fs_main(v: Varying) -> @location(0) vec4<f32> {
    // Matte sentinel: UI text and non-glass geometry remain unchanged.
    if all(v.uv >= vec2<f32>(0.99999)) {return v.color;}
    let uv=clamp(v.uv,vec2<f32>(0.0),vec2<f32>(1.0));
    // Analytic, stylized reflection. No framebuffer texture, blur pass, or
    // readback. Light response is bounded to keep the text contrast useful.
    let top=1.0-smoothstep(0.0,0.33,uv.y);
    let diagonal=1.0-smoothstep(0.0,0.37,abs(uv.x+0.70*uv.y-0.25-motion.sheen));
    let rim=1.0-smoothstep(0.0,0.025,min(min(uv.x,1.0-uv.x),min(uv.y,1.0-uv.y)));
    let bottom=smoothstep(0.77,1.0,uv.y);
    let ambient=vec3<f32>(0.11,0.20,0.26)*top*0.20+vec3<f32>(0.30,0.22,0.44)*bottom*0.045;
    let shine=vec3<f32>(0.76,0.91,1.0)*(diagonal*top*0.070+rim*0.038);
    return vec4<f32>(clamp(v.color.rgb+ambient+shine,vec3<f32>(0.0),vec3<f32>(1.0)),v.color.a);
}
