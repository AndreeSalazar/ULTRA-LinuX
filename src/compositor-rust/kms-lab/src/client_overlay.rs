// SPDX-License-Identifier: GPL-2.0-only
//! Sample actual wl_shm client pixels in Vulkan, with premultiplied alpha.
//! No display readback, no external compositor and no per-frame allocation.
use crate::Res;
use ash::vk;
use ultra_compositor_core::{Rect,shm_blit::upload_rect};
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct UploadStats {pub full:u64,pub partial:u64,pub bytes:u64}
#[cfg(test)]
use grafito_wayland_lab::native::{HEIGHT, WIDTH};

pub struct Overlay {
    dev: ash::Device,
    image: vk::Image,
    image_memory: vk::DeviceMemory,
    view: vk::ImageView,
    sampler: vk::Sampler,
    staging: vk::Buffer,
    staging_memory: vk::DeviceMemory,
    descriptor_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    generation: Option<u64>,
    width:u32,height:u32,
    atlas_w:u32,atlas_h:u32,bytes:u64,
    stats:UploadStats,
}
impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = self.dev.device_wait_idle();
            self.dev.destroy_pipeline(self.pipeline, None);
            self.dev.destroy_pipeline_layout(self.layout, None);
            self.dev.destroy_descriptor_pool(self.pool, None);
            self.dev
                .destroy_descriptor_set_layout(self.descriptor_layout, None);
            self.dev.destroy_sampler(self.sampler, None);
            self.dev.destroy_image_view(self.view, None);
            self.dev.destroy_image(self.image, None);
            self.dev.free_memory(self.image_memory, None);
            self.dev.destroy_buffer(self.staging, None);
            self.dev.free_memory(self.staging_memory, None);
        }
    }
}
fn module(dev: &ash::Device, b: &[u8]) -> Res<vk::ShaderModule> {
    let words = ash::util::read_spv(&mut std::io::Cursor::new(b))?;
    Ok(unsafe {
        dev.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)
    }?)
}
impl Overlay {
    #[cfg(test)]
    pub unsafe fn new(
        dev: &ash::Device,
        memory: &vk::PhysicalDeviceMemoryProperties,
        pass: vk::RenderPass,
        w: u32,
        h: u32,
    ) -> Res<Self> { Self::new_with_atlas(dev,memory,pass,w,h,WIDTH as u32,HEIGHT as u32) }
    pub unsafe fn new_with_atlas(dev:&ash::Device,memory:&vk::PhysicalDeviceMemoryProperties,pass:vk::RenderPass,w:u32,h:u32,atlas_w:u32,atlas_h:u32)->Res<Self>{
        if atlas_w==0||atlas_h==0||atlas_w>3840||atlas_h>2160{return Err("atlas dimensions".into());}
        let bytes=u64::from(atlas_w)*u64::from(atlas_h)*4;
        let mut s = Self {
            dev: dev.clone(),
            image: vk::Image::null(),
            image_memory: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
            sampler: vk::Sampler::null(),
            staging: vk::Buffer::null(),
            staging_memory: vk::DeviceMemory::null(),
            descriptor_layout: vk::DescriptorSetLayout::null(),
            pool: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            generation: None,
            width:w,height:h,atlas_w,atlas_h,bytes,stats:UploadStats::default(),
        };
        let memory_type = |bits: u32, flags: vk::MemoryPropertyFlags| -> Res<u32> {
            (0..memory.memory_type_count)
                .find(|&i| {
                    bits & (1 << i) != 0
                        && memory.memory_types[i as usize]
                            .property_flags
                            .contains(flags)
                })
                .ok_or("overlay memory type".into())
        };
        let format = vk::Format::R8G8B8A8_UNORM;
        s.image = dev.create_image(
            &vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(vk::Extent3D {
                    width: atlas_w,
                    height: atlas_h,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let r = dev.get_image_memory_requirements(s.image);
        s.image_memory = dev.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(r.size)
                .memory_type_index(memory_type(
                    r.memory_type_bits,
                    vk::MemoryPropertyFlags::DEVICE_LOCAL,
                )?),
            None,
        )?;
        dev.bind_image_memory(s.image, s.image_memory, 0)?;
        s.view = dev.create_image_view(
            &vk::ImageViewCreateInfo::default()
                .image(s.image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(Self::range()),
            None,
        )?;
        s.sampler = dev.create_sampler(
            &vk::SamplerCreateInfo::default()
                .mag_filter(vk::Filter::LINEAR)
                .min_filter(vk::Filter::LINEAR)
                .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .max_lod(0.),
            None,
        )?;
        s.staging = dev.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(bytes)
                .usage(vk::BufferUsageFlags::TRANSFER_SRC)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let r = dev.get_buffer_memory_requirements(s.staging);
        s.staging_memory = dev.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(r.size)
                .memory_type_index(memory_type(
                    r.memory_type_bits,
                    vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                )?),
            None,
        )?;
        dev.bind_buffer_memory(s.staging, s.staging_memory, 0)?;
        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        s.descriptor_layout = dev.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )?;
        let sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: 1,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: 1,
            },
        ];
        s.pool = dev.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(1)
                .pool_sizes(&sizes),
            None,
        )?;
        let layouts = [s.descriptor_layout];
        s.set = dev.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(s.pool)
                .set_layouts(&layouts),
        )?[0];
        let image = [vk::DescriptorImageInfo::default()
            .image_view(s.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let sampler = [vk::DescriptorImageInfo::default().sampler(s.sampler)];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(s.set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&image),
            vk::WriteDescriptorSet::default()
                .dst_set(s.set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&sampler),
        ];
        dev.update_descriptor_sets(&writes, &[]);
        s.layout = dev.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
            None,
        )?;
        let v = module(
            dev,
            include_bytes!(concat!(env!("OUT_DIR"), "/vs_client.spv")),
        )?;
        let f = match module(
            dev,
            include_bytes!(concat!(env!("OUT_DIR"), "/fs_client.spv")),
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
                    .name(c"vs_client"),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(f)
                    .name(c"fs_client"),
            ];
            let vi = vk::PipelineVertexInputStateCreateInfo::default();
            let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
                .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let view = [vk::Viewport {
                x: 0.,
                y: 0.,
                width: w as f32,
                height: h as f32,
                min_depth: 0.,
                max_depth: 1.,
            }];
            let sc = [vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: vk::Extent2D {
                    width: w,
                    height: h,
                },
            }];
            let vp = vk::PipelineViewportStateCreateInfo::default()
                .viewports(&view)
                .scissors(&sc);
            let rs = vk::PipelineRasterizationStateCreateInfo::default()
                .polygon_mode(vk::PolygonMode::FILL)
                .cull_mode(vk::CullModeFlags::NONE)
                .line_width(1.);
            let ms = vk::PipelineMultisampleStateCreateInfo::default()
                .rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let blend = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::ONE)
                .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .alpha_blend_op(vk::BlendOp::ADD)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
            let dynamic=[vk::DynamicState::VIEWPORT,vk::DynamicState::SCISSOR];
            let dynamic=vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic);
            let info = vk::GraphicsPipelineCreateInfo::default().dynamic_state(&dynamic)
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&vp)
                .rasterization_state(&rs)
                .multisample_state(&ms)
                .color_blend_state(&cb)
                .layout(s.layout)
                .render_pass(pass);
            match dev.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) {
                Ok(p) => Ok(p[0]),
                Err((p, e)) => {
                    for p in p {
                        dev.destroy_pipeline(p, None)
                    }
                    Err(e.into())
                }
            }
        })();
        dev.destroy_shader_module(v, None);
        dev.destroy_shader_module(f, None);
        s.pipeline = result?;
        Ok(s)
    }
    fn range() -> vk::ImageSubresourceRange {
        vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1)
    }
    pub fn upload_stats(&self)->UploadStats{self.stats}
    pub unsafe fn upload(&mut self,cmd:vk::CommandBuffer,pixels:&[u8],generation:u64)->Res<()>{
        self.upload_damage(cmd,pixels,generation,None)
    }
    pub unsafe fn upload_damage(&mut self,cmd:vk::CommandBuffer,pixels:&[u8],generation:u64,damage:Option<(u64,Rect)>)->Res<()> {
        if self.generation == Some(generation) {
            return Ok(());
        }
        if self.staging==vk::Buffer::null(){return Err("static texture upload already completed".into());}
        if pixels.len() as u64 != self.bytes {
            return Err("client atlas length".into());
        }
        let full=Rect::new(0,0,self.atlas_w,self.atlas_h).map_err(|_|"bad atlas extent")?;
        let rect=upload_rect(full,self.generation,generation,damage);
        let n=u64::from(rect.width())*u64::from(rect.height())*4;
        let ptr=self.dev.map_memory(self.staging_memory,0,n,vk::MemoryMapFlags::empty())?.cast::<u8>();
        if rect==full{
            std::ptr::copy_nonoverlapping(pixels.as_ptr(),ptr,pixels.len());
        }else{
            let row=rect.width() as usize*4;
            let stride=self.atlas_w as usize*4;
            let start=rect.y() as usize*stride+rect.x() as usize*4;
            for y in 0..rect.height() as usize{
                std::ptr::copy_nonoverlapping(pixels.as_ptr().add(start+y*stride),ptr.add(y*row),row);
            }
        }
        self.dev.unmap_memory(self.staging_memory);
        let initialized = self.generation.is_some();
        let old = if initialized {
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
        } else {
            vk::ImageLayout::UNDEFINED
        };
        let b = [vk::ImageMemoryBarrier::default()
            .image(self.image)
            .subresource_range(Self::range())
            .old_layout(old)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .src_access_mask(if initialized {
                vk::AccessFlags::SHADER_READ
            } else {
                vk::AccessFlags::empty()
            })
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        self.dev.cmd_pipeline_barrier(
            cmd,
            if initialized {
                vk::PipelineStageFlags::FRAGMENT_SHADER
            } else {
                vk::PipelineStageFlags::TOP_OF_PIPE
            },
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &b,
        );
        let copy_regions = [vk::BufferImageCopy::default()
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1),
            )
            .image_offset(vk::Offset3D{x:rect.x() as i32,y:rect.y() as i32,z:0})
            .image_extent(vk::Extent3D {
                width: rect.width(),
                height: rect.height(),
                depth: 1,
            })];
        self.dev.cmd_copy_buffer_to_image(
            cmd,
            self.staging,
            self.image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &copy_regions,
        );
        let b = [vk::ImageMemoryBarrier::default()
            .image(self.image)
            .subresource_range(Self::range())
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)];
        self.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &b,
        );
        self.generation = Some(generation);
        if rect==full{self.stats.full=self.stats.full.saturating_add(1);}else{self.stats.partial=self.stats.partial.saturating_add(1);}
        self.stats.bytes=self.stats.bytes.saturating_add(n);
        Ok(())
    }
    #[cfg(test)]
    pub fn fixture_set(&self)->vk::DescriptorSet{self.set}
    pub fn descriptor_layout(&self)->vk::DescriptorSetLayout{self.descriptor_layout}
    pub fn sampler(&self)->vk::Sampler{self.sampler}
    pub unsafe fn record_clients(&self,cmd:vk::CommandBuffer,clients:&[crate::dma_client::DrawClient]){
        self.dev.cmd_bind_pipeline(cmd,vk::PipelineBindPoint::GRAPHICS,self.pipeline);
        for d in clients{
            if let Some((v,s))=d.bounds(self.width,self.height,self.atlas_w,self.atlas_h){
                self.dev.cmd_set_viewport(cmd,0,&[v]);self.dev.cmd_set_scissor(cmd,0,&[s]);
                self.dev.cmd_bind_descriptor_sets(cmd,vk::PipelineBindPoint::GRAPHICS,self.layout,0,&[d.set],&[]);
                self.dev.cmd_draw(cmd,3,1,0,0);
            }
        }
    }
    // Called only after the upload submission fence has signalled.
    pub unsafe fn release_static_staging(&mut self){
        if self.staging!=vk::Buffer::null(){
            self.dev.destroy_buffer(self.staging,None);
            self.dev.free_memory(self.staging_memory,None);
            self.staging=vk::Buffer::null();
            self.staging_memory=vk::DeviceMemory::null();
        }
    }
    pub unsafe fn record(&self, cmd: vk::CommandBuffer) {
        self.record_rect(cmd,0,0,self.width,self.height);
    }
    pub unsafe fn record_rect(&self,cmd:vk::CommandBuffer,x:u32,y:u32,w:u32,h:u32){
        if self.generation.is_none() || w==0 || h==0{return;}
        self.dev.cmd_set_viewport(cmd,0,&[vk::Viewport{x:x as f32,y:y as f32,width:w as f32,height:h as f32,min_depth:0.,max_depth:1.}]);
        self.dev.cmd_set_scissor(cmd,0,&[vk::Rect2D{offset:vk::Offset2D{x:x as i32,y:y as i32},extent:vk::Extent2D{width:w,height:h}}]);
        self.dev
            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
        self.dev.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::GRAPHICS,
            self.layout,
            0,
            &[self.set],
            &[],
        );
        self.dev.cmd_draw(cmd, 3, 1, 0, 0);
    }
}
