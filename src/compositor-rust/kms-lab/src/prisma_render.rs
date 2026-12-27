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
    base_count:u32,
    decorations:Vec<grafito_wayland_lab::native::Decoration>,
    decor_ranges:Vec<((u32,u32),Vec<ultra_compositor_core::Rect>)>,
    decor_changed:bool,
    cursor_count: u32,
    cursor_theme:crate::cursor::Theme,
    cursor_frame:grafito_wayland_lab::native::CursorFrame,
    cursor_pixels:Option<(i32,i32)>,
    // Per scanout buffer: mesh contents belong to this Draw, not a global
    // last cursor, because the alternate framebuffer may be a frame behind.
    uploaded_cursor:Option<(Option<(i32,i32)>,grafito_wayland_lab::native::CursorFrame)>,
    output:(u32,u32),
    edges:(bool,bool),
    key:Option<(Shell,String)>,
    rebuilds:u64,cursor_updates:u64,upload_bytes:u64,hidden_mesh_rounds:u64,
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
        let mut s = scene();
        s.set_raster_scale((w as f32/1280.).min(h as f32/720.));
        desktop_scene::render_shell_into(&mut s,&shell(),None,None,&clock());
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
            count: n as u32,base_count:n as u32,decorations:Vec::new(),decor_ranges:Vec::new(),decor_changed:false,
            cursor_count: 0,
            cursor_theme:crate::cursor::Theme::new(),
            cursor_frame:Default::default(),cursor_pixels:None,uploaded_cursor:None,output:(w,h),
            edges:(false,false),
            key:None,rebuilds:0,cursor_updates:0,upload_bytes:0,hidden_mesh_rounds:0,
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
            let dynamic=[vk::DynamicState::SCISSOR];
            let dynamic_state=vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic);
            let info = vk::GraphicsPipelineCreateInfo::default()
                .dynamic_state(&dynamic_state)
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
    pub fn stats(&self)->(u64,u64,u64){(self.rebuilds,self.cursor_updates,self.upload_bytes)}
    #[cfg(test)]
    pub(crate) fn cursor_vertex_count(&self)->u32{self.cursor_count}
    pub fn set_cursor(&mut self,frame:grafito_wayland_lab::native::CursorFrame,pixels:(i32,i32)){
        self.cursor_frame=frame;self.cursor_pixels=Some(pixels);
    }
    pub fn set_decorations(&mut self,decorations:&[grafito_wayland_lab::native::Decoration]){
        if self.decorations!=decorations{self.decorations=decorations.to_vec();self.decor_changed=true;}
    }
    pub fn hidden_mesh_rounds(&self)->u64 {self.hidden_mesh_rounds}
    #[cfg(test)]
    pub unsafe fn update(&mut self,shell:&Shell)->Res<()>{self.update_for_frame(shell,false)}
    pub unsafe fn update_for_frame(&mut self, shell:&Shell, opaque_cover:bool)->Res<()> {
        // A game covering every pixel still needs its software cursor. Do not
        // rebuild the invisible desktop or allocate its key/time string. Keep
        // the last uploaded base on this buffer; its key stays stale so the
        // first exposed desktop frame rebuilds before use.
        let hidden=opaque_cover && self.decorations.is_empty() && self.edges==(false,false);
        let (key_time,rebuild)=if hidden {
            self.hidden_mesh_rounds=self.hidden_mesh_rounds.saturating_add(1);
            (None,false)
        }else{
            let key=mesh_key(shell);let wall_clock=clock();
            let rebuild=self.decor_changed||self.key.as_ref().is_none_or(|(old,t)|*old!=key||*t!=wall_clock);
            (Some((key,wall_clock)),rebuild)
        };
        let cursor_pos=shell.pointer.map(|(x,y)|self.cursor_pixels.unwrap_or(((u64::from(x)*u64::from(self.output.0)/1280) as i32,(u64::from(y)*u64::from(self.output.1)/720) as i32)));
        if !rebuild && self.uploaded_cursor.as_ref().is_some_and(|(pos,frame)|*pos==cursor_pos&&frame==&self.cursor_frame){
            // Existing base and cursor vertices are immutable and this GPU
            // buffer's previous submit already completed before update().
            return Ok(());
        }
        if rebuild {
            let (key,wall_clock)=key_time.expect("visible mesh key");
            desktop_scene::render_shell_into(&mut self.scene,shell,None,None,&wall_clock);
            self.base_count=self.scene.vertices.len() as u32;
            self.decor_ranges.clear();
            for d in &self.decorations{
                let before=self.scene.vertices.len();
                let range=self.scene.append_window_frame(d.frame,d.focused,d.maximized,&d.title,self.output.0,self.output.1);
                if self.scene.vertices.len()>MAX_VERTICES{self.scene.vertices.truncate(before);break;}
                self.decor_ranges.push((range,d.visible.clone()));
            }
            self.decor_changed=false;
            self.key=Some((key,wall_clock));self.rebuilds+=1;
        }else{
            self.scene.vertices.truncate((self.count-self.cursor_count) as usize);
            self.cursor_updates+=1;
        }
        let base=self.scene.vertices.len();
        if let Some(pos)=cursor_pos {
            self.cursor_theme.append(&mut self.scene.vertices,&self.cursor_frame,pos,self.output);
            // A client-controlled image must never exhaust the compositor mesh.
            if self.scene.vertices.len()>MAX_VERTICES{self.scene.vertices.truncate(base);}
        }
        self.cursor_count=(self.scene.vertices.len()-base) as u32;
        let n = self.scene.vertices.len();
        if n == 0 || n > MAX_VERTICES {
            return Err("live vertex limit".into());
        }
        let bytes = n as u64 * 28;
        let ptr = self
            .dev
            .map_memory(self.mem, 0, bytes, vk::MemoryMapFlags::empty())?;
        let start=if rebuild{0}else{base*28};
        let copied=bytes as usize-start;
        if copied!=0{std::ptr::copy_nonoverlapping(self.scene.vertices.as_ptr().cast::<u8>().add(start),ptr.cast::<u8>().add(start),copied);}
        self.dev.unmap_memory(self.mem);
        self.upload_bytes=self.upload_bytes.saturating_add(copied as u64);
        self.count=n as u32;
        self.uploaded_cursor=Some((cursor_pos,self.cursor_frame.clone()));
        Ok(())
    }
    unsafe fn bind(&self, cmd: vk::CommandBuffer) {
        self.dev
            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
        self.dev
            .cmd_bind_vertex_buffers(cmd, 0, &[self.vertices], &[0]);
        self.dev.cmd_set_scissor(cmd,0,&[vk::Rect2D{offset:vk::Offset2D{x:0,y:0},extent:vk::Extent2D{width:self.output.0,height:self.output.1}}]);
        self.dev.cmd_push_constants(
            cmd,
            self.layout,
            vk::ShaderStageFlags::FRAGMENT,
            0,
            &0.0f32.to_le_bytes(),
        );
    }
    pub unsafe fn record_base(&self, cmd: vk::CommandBuffer, external_wallpaper:bool) {
        self.bind(cmd);
        let start=if external_wallpaper{self.scene.background_end}else{0};
        let (skip,count)=self.scene.empty_range;
        if external_wallpaper && count>0 && skip>=start && skip+count<=self.base_count {
            if skip>start{self.dev.cmd_draw(cmd,skip-start,1,start,0);}
            let after=skip+count;
            if self.base_count>after{self.dev.cmd_draw(cmd,self.base_count-after,1,after,0);}
        } else if self.base_count>start {
            self.dev.cmd_draw(cmd,self.base_count-start,1,start,0);
        }
    }
    pub unsafe fn record_decorations(&self,cmd:vk::CommandBuffer){
        if self.decorations.is_empty()||self.decor_ranges.is_empty(){return;}
        self.bind(cmd);
        for ((start,count),visible) in &self.decor_ranges{
            if *count==0{continue;}
            for r in visible{
                self.dev.cmd_set_scissor(cmd,0,&[vk::Rect2D{offset:vk::Offset2D{x:r.x() as i32,y:r.y() as i32},extent:vk::Extent2D{width:r.width(),height:r.height()}}]);
                self.dev.cmd_draw(cmd,*count,1,*start,0);
            }
        }
    }
    pub fn set_edges(&mut self,edges:(bool,bool)){self.edges=edges;}
    pub unsafe fn record_edges(&self,cmd:vk::CommandBuffer){
        self.bind(cmd);
        for (visible,(start,count)) in [(self.edges.0,self.scene.top_range),(self.edges.1,self.scene.dock_range)]{
            if visible&&count!=0{self.dev.cmd_draw(cmd,count,1,start,0);}
        }
    }
    pub unsafe fn record_cursor(&self, cmd: vk::CommandBuffer) {
        if self.cursor_count != 0 {
            self.bind(cmd);
            self.dev
                .cmd_draw(cmd, self.cursor_count, 1, self.count - self.cursor_count, 0);
        }
    }
}
fn mesh_key(shell:&Shell)->Shell{
    let mut key=shell.clone();
    key.changes=0;
    use crate::shell_state::{dock_rect,workspace_at,workspace_rect,WINDOWS_MENU,PANEL_BUTTON};
    // Cache one position per actionable target, never per cursor pixel.
    key.pointer=shell.pointer.and_then(|(x,y)|{
        let r=shell.hovered().map(dock_rect)
            .or_else(||workspace_at(x,y).map(workspace_rect))
            .or_else(||[PANEL_BUTTON,WINDOWS_MENU].into_iter().find(|r|r.contains(x,y)))?;
        Some((r.x+r.w/2,r.y+r.h/2))
    });
    key
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_font_raster_and_edge_ranges_fit_budget(){
        let mut scene=scene();
        scene.set_raster_scale(1.5);
        let mut shell=shell();shell.panel=true;
        desktop_scene::render_shell_into(&mut scene,&shell,None,None,"23:09");
        let n=scene.vertices.len() as u32;
        assert!(n<MAX_VERTICES as u32);
        for (start,count) in [scene.top_range,scene.dock_range]{assert!(count>0&&start+count<=n);}
        println!("GRAFITO_NATIVE_CHROME_PASS vertices={n} scale=1.5");
    }
    #[test]
    fn cursor_motion_does_not_rebuild_base(){
        let mut a=shell();a.pointer=Some((100,100));let mut b=a.clone();b.pointer=Some((300,200));b.changes=99;
        assert_eq!(mesh_key(&a),mesh_key(&b));b.pointer=Some((440,660));assert_ne!(mesh_key(&a),mesh_key(&b));
        a.pointer=Some((440,12));b.pointer=Some((450,20));assert_eq!(mesh_key(&a),mesh_key(&b));
        b.pointer=Some((480,20));assert_ne!(mesh_key(&a),mesh_key(&b));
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
