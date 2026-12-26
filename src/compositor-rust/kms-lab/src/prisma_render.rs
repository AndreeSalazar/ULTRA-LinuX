// SPDX-License-Identifier: GPL-2.0-only
//! Shared Grafito UI geometry, rendered directly into a native scanout image.
//! CPU supplies only vertex data; never reads or maps the scanout image.
use crate::{
    desktop_scene::{self, Vertex},
    shell_state::Shell,
    Res,
};
use ash::vk;
const MAX_VERTICES: usize = 300_000;
pub struct Draw {
    dev: ash::Device,
    vertices: vk::Buffer,
    mem: vk::DeviceMemory,
    pipeline: vk::Pipeline,
    layout: vk::PipelineLayout,
    count: u32,
    cursor_count: u32,
    key: Option<(Shell, String)>,
    rebuilds: u64,
    cursor_updates: u64,
    upload_bytes: u64,
    scene: desktop_scene::Scene,
}
impl Drop for Draw {
    fn drop(&mut self) {
        unsafe {
            self.dev.destroy_pipeline(self.pipeline, None);
            self.dev.destroy_pipeline_layout(self.layout, None);
            self.dev.destroy_buffer(self.vertices, None);
            self.dev.free_memory(self.mem, None);
        }
    }
}
pub(crate) fn clock() -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return String::from("--:--");
        }
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}
pub(crate) fn shell() -> Shell {
    let mut s = Shell::empty();
    // Start in a real, empty logical workspace; the control centre is a
    // visual prototype and retains the original explicit LAB labels.
    s.active = 2;
    s.prisma = true;
    s.glass = true;
    s.panel = true;
    s
}
fn scene() -> desktop_scene::Scene {
    desktop_scene::build_shell_transition(&shell(), None, None, &clock())
}
fn shader(dev: &ash::Device, bytes: &[u8]) -> Res<vk::ShaderModule> {
    let words = ash::util::read_spv(&mut std::io::Cursor::new(bytes))?;
    Ok(unsafe {
        dev.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)
    }?)
}
impl Draw {
    pub unsafe fn new(
        dev: &ash::Device,
        memory: &vk::PhysicalDeviceMemoryProperties,
        pass: vk::RenderPass,
        w: u32,
        h: u32,
    ) -> Res<Self> {
        let s = scene();
        let n = s.vertices.len();
        if n == 0 || n > MAX_VERTICES || std::mem::size_of::<Vertex>() != 28 {
            return Err("Prisma geometry out of bounds".into());
        }
        let bytes = n as u64 * 28;
        let mut me = Self {
            dev: dev.clone(),
            vertices: vk::Buffer::null(),
            mem: vk::DeviceMemory::null(),
            pipeline: vk::Pipeline::null(),
            layout: vk::PipelineLayout::null(),
            count: n as u32,
            cursor_count: 0,
            key: None,
            rebuilds: 0,
            cursor_updates: 0,
            upload_bytes: 0,
            scene: s,
        };
        me.vertices = dev.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(MAX_VERTICES as u64 * 28)
                .usage(vk::BufferUsageFlags::VERTEX_BUFFER)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let req = dev.get_buffer_memory_requirements(me.vertices);
        let flags = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let index = (0..memory.memory_type_count)
            .find(|i| {
                req.memory_type_bits & (1 << i) != 0
                    && memory.memory_types[*i as usize]
                        .property_flags
                        .contains(flags)
            })
            .ok_or("no host visible vertex memory")?;
        me.mem = dev.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(index),
            None,
        )?;
        dev.bind_buffer_memory(me.vertices, me.mem, 0)?;
        let ptr = dev.map_memory(me.mem, 0, bytes, vk::MemoryMapFlags::empty())?;
        std::ptr::copy_nonoverlapping(
            me.scene.vertices.as_ptr().cast::<u8>(),
            ptr.cast::<u8>(),
            bytes as usize,
        );
        dev.unmap_memory(me.mem);
        let v = shader(
            dev,
            include_bytes!(concat!(env!("OUT_DIR"), "/vs_main.spv")),
        )?;
        let f = match shader(
            dev,
            include_bytes!(concat!(env!("OUT_DIR"), "/fs_main.spv")),
        ) {
            Ok(f) => f,
            Err(e) => {
                dev.destroy_shader_module(v, None);
                return Err(e);
            }
        };
        let result = (|| -> Res<vk::Pipeline> {
            let stages = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(v)
                    .name(c"vs_main"),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(f)
                    .name(c"fs_main"),
            ];
            let bindings = [vk::VertexInputBindingDescription {
                binding: 0,
                stride: 28,
                input_rate: vk::VertexInputRate::VERTEX,
            }];
            let attrs = [
                vk::VertexInputAttributeDescription {
                    location: 0,
                    binding: 0,
                    format: vk::Format::R32G32_SFLOAT,
                    offset: 0,
                },
                vk::VertexInputAttributeDescription {
                    location: 1,
                    binding: 0,
                    format: vk::Format::R32G32B32A32_SFLOAT,
                    offset: 8,
                },
                vk::VertexInputAttributeDescription {
                    location: 2,
                    binding: 0,
                    format: vk::Format::R16G16_UNORM,
                    offset: 24,
                },
            ];
            let vertex = vk::PipelineVertexInputStateCreateInfo::default()
                .vertex_binding_descriptions(&bindings)
                .vertex_attribute_descriptions(&attrs);
            let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
                .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let viewports = [vk::Viewport {
                x: 0.,
                y: 0.,
                width: w as f32,
                height: h as f32,
                min_depth: 0.,
                max_depth: 1.,
            }];
            let scissors = [vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: vk::Extent2D {
                    width: w,
                    height: h,
                },
            }];
            let viewport = vk::PipelineViewportStateCreateInfo::default()
                .viewports(&viewports)
                .scissors(&scissors);
            let raster = vk::PipelineRasterizationStateCreateInfo::default()
                .polygon_mode(vk::PolygonMode::FILL)
                .line_width(1.)
                .cull_mode(vk::CullModeFlags::NONE);
            let ms = vk::PipelineMultisampleStateCreateInfo::default()
                .rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let blends = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .alpha_blend_op(vk::BlendOp::ADD)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blends);
            let push = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
                .offset(0)
                .size(4)];
            me.layout = dev.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push),
                None,
            )?;
            let info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vertex)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&ms)
                .color_blend_state(&blend)
                .layout(me.layout)
                .render_pass(pass);
            match dev.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) {
                Ok(p) => Ok(p[0]),
                Err((p, e)) => {
                    for x in p {
                        dev.destroy_pipeline(x, None);
                    }
                    Err(e.into())
                }
            }
        })();
        dev.destroy_shader_module(v, None);
        dev.destroy_shader_module(f, None);
        me.pipeline = result?;
        println!("GRAFITO_PRISMA_NATIVE vertices={n} vertex_bytes={bytes} logical=1280x720 target={w}x{h} pipelines=1 scope=LAB");
        Ok(me)
    }
    pub fn stats(&self) -> (u64, u64, u64) {
        (self.rebuilds, self.cursor_updates, self.upload_bytes)
    }
    pub unsafe fn update(&mut self, shell: &Shell) -> Res<()> {
        let wall_clock = clock();
        let key = mesh_key(shell);
        let rebuild = self
            .key
            .as_ref()
            .is_none_or(|(old, t)| *old != key || *t != wall_clock);
        if rebuild {
            desktop_scene::render_shell_into(&mut self.scene, shell, None, None, &wall_clock);
            self.key = Some((key, wall_clock));
            self.rebuilds += 1;
        } else {
            self.scene
                .vertices
                .truncate((self.count - self.cursor_count) as usize);
            self.cursor_updates += 1;
        }
        let base = self.scene.vertices.len();
        self.cursor_count = 0;
        if let Some((x, y)) = shell.pointer {
            self.cursor_count = 6;
            let (x, y) = (x as f32, y as f32);
            for (points, color) in [
                (
                    [[x, y], [x + 5., y + 22.], [x + 16., y + 14.]],
                    [0.02, 0.03, 0.05, 1.],
                ),
                (
                    [[x + 1., y + 1.], [x + 6., y + 18.], [x + 13., y + 13.]],
                    [0.95, 0.98, 1., 1.],
                ),
            ] {
                for pos in points {
                    self.scene.vertices.push(Vertex {
                        pos: [pos[0] / 640. - 1., pos[1] / 360. - 1.],
                        color,
                        uv: [u16::MAX; 2],
                    });
                }
            }
        }
        let n = self.scene.vertices.len();
        if n == 0 || n > MAX_VERTICES {
            return Err("live vertex limit".into());
        }
        let bytes = n as u64 * 28;
        let ptr = self
            .dev
            .map_memory(self.mem, 0, bytes, vk::MemoryMapFlags::empty())?;
        let start = if rebuild { 0 } else { base * 28 };
        let copied = bytes as usize - start;
        if copied != 0 {
            std::ptr::copy_nonoverlapping(
                self.scene.vertices.as_ptr().cast::<u8>().add(start),
                ptr.cast::<u8>().add(start),
                copied,
            );
        }
        self.dev.unmap_memory(self.mem);
        self.upload_bytes = self.upload_bytes.saturating_add(copied as u64);
        self.count = n as u32;
        Ok(())
    }
    unsafe fn bind(&self, cmd: vk::CommandBuffer) {
        self.dev
            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
        self.dev
            .cmd_bind_vertex_buffers(cmd, 0, &[self.vertices], &[0]);
        self.dev.cmd_push_constants(
            cmd,
            self.layout,
            vk::ShaderStageFlags::FRAGMENT,
            0,
            &0.0f32.to_le_bytes(),
        );
    }
    pub unsafe fn record_base(&self, cmd: vk::CommandBuffer) {
        self.bind(cmd);
        self.dev
            .cmd_draw(cmd, self.count - self.cursor_count, 1, 0, 0);
    }
    pub unsafe fn record_cursor(&self, cmd: vk::CommandBuffer) {
        if self.cursor_count != 0 {
            self.bind(cmd);
            self.dev
                .cmd_draw(cmd, self.cursor_count, 1, self.count - self.cursor_count, 0);
        }
    }
}
fn mesh_key(shell: &Shell) -> Shell {
    let mut key = shell.clone();
    key.changes = 0;
    key.pointer = shell.hovered().map(|i| {
        let r = crate::shell_state::dock_rect(i);
        (r.x + r.w / 2, r.y + r.h / 2)
    });
    key
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_motion_does_not_rebuild_base() {
        let mut a = shell();
        a.pointer = Some((100, 100));
        let mut b = a.clone();
        b.pointer = Some((300, 200));
        b.changes = 99;
        assert_eq!(mesh_key(&a), mesh_key(&b));
        b.pointer = Some((460, 660));
        assert_ne!(mesh_key(&a), mesh_key(&b));
    }
    #[test]
    fn shared_native_prisma_geometry() {
        let s = scene();
        assert!(!s.vertices.is_empty() && s.vertices.len() <= MAX_VERTICES);
        assert_eq!(std::mem::size_of::<Vertex>(), 28);
        assert!(s.vertices.iter().all(|v| v
            .pos
            .iter()
            .chain(v.color.iter())
            .all(|v| v.is_finite())));
        assert!(shell().visible().is_empty());
    }
}
