struct Varying {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var atlas_sampler: sampler;
@vertex fn vs_client(@builtin(vertex_index) i:u32) -> Varying {
    var p=vec2<f32>(-1.0,-1.0);
    if i==1u {p=vec2<f32>(3.0,-1.0);}
    if i==2u {p=vec2<f32>(-1.0,3.0);}
    var v:Varying;v.pos=vec4<f32>(p.x,-p.y,0.0,1.0);v.uv=(p+vec2<f32>(1.0))*0.5;return v;
}
@fragment fn fs_client(v:Varying)->@location(0) vec4<f32>{
    return textureSample(atlas,atlas_sampler,v.uv);
}
