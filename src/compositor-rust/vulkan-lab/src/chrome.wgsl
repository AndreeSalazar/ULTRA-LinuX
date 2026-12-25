struct Varying {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};
@vertex fn vs_main(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>) -> Varying {
    var v: Varying;
    v.pos = vec4<f32>(pos.x, -pos.y, 0.0, 1.0);
    v.color=color;
    return v;
}
@fragment fn fs_main(v: Varying) -> @location(0) vec4<f32> { return v.color; }
