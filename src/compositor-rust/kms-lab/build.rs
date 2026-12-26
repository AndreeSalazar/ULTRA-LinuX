fn main() {
    compile(
        include_str!("../vulkan-lab/src/chrome.wgsl"),
        "vs_main",
        "fs_main",
    );
    compile(
        include_str!("src/client_overlay.wgsl"),
        "vs_client",
        "fs_client",
    );
    println!("cargo:rerun-if-changed=src/client_overlay.wgsl");
}
fn compile(source: &str, vs: &str, fs: &str) {
    let module = naga::front::wgsl::parse_str(source).unwrap();
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::PUSH_CONSTANT,
    )
    .validate(&module)
    .unwrap();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for (stage, name) in [
        (naga::ShaderStage::Vertex, vs),
        (naga::ShaderStage::Fragment, fs),
    ] {
        let words = naga::back::spv::write_vec(
            &module,
            &info,
            &naga::back::spv::Options::default(),
            Some(&naga::back::spv::PipelineOptions {
                shader_stage: stage,
                entry_point: name.to_owned(),
            }),
        )
        .unwrap();
        let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        std::fs::write(out.join(format!("{name}.spv")), bytes).unwrap();
    }
    println!("cargo:rerun-if-changed=../vulkan-lab/src/chrome.wgsl");
}
