use std::{
    cell::{Cell, RefCell},
    ffi::CString,
    ptr::NonNull,
    rc::Rc,
};

use ash::vk::{self, Handle};
use gpu_allocator::{MemoryLocation, vulkan::Allocation};
use neon_render::{
    buffer::{BufferDescriptor, BufferUsage, MapMode},
    external::{
        ExternalRenderTarget, ExternalRenderTargetDescriptor, ExternalTexture,
        ExternalTextureDescriptor,
    },
    pipeline::{
        BindingLayout, BlendState, ComputePipelineDescriptor, RenderPipelineDescriptor,
        VertexBufferLayout,
    },
    query::{TimestampPeriod, TimestampQueryPoolDescriptor},
    sampler::SamplerDescriptor,
    shader::{ResourceAccess, ResourceKind, ShaderModuleDescriptor},
    texture::{Extent3d, ResolvedTextureView, TextureDescriptor, TextureDimension},
};

use crate::{
    VulkanDevice, convert,
    error::{Check, VulkanError},
    shared::{
        AsTrackedBuffer, AsTrackedImage, Garbage, RenderPassKey, Shared, TrackedBuffer,
        TrackedImage,
    },
    sync::TrackState,
};

pub(crate) struct BufferInner {
    pub shared: Rc<Shared>,
    pub tracked: TrackedBuffer,
    allocation: RefCell<Option<Allocation>>,
    coherent: bool,
    mapped: Option<NonNull<u8>>,
    mapped_range: Cell<(u64, u64)>,
}

pub struct VulkanBuffer {
    pub(crate) inner: Rc<BufferInner>,
}

pub(crate) struct ImageInner {
    pub shared: Rc<Shared>,
    pub tracked: TrackedImage,
    pub dimension: TextureDimension,
    pub size: Extent3d,
    allocation: RefCell<Option<Allocation>>,
}

pub struct VulkanTexture {
    pub(crate) inner: Rc<ImageInner>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ExternalTarget {
    pub render_layout: vk::ImageLayout,
    pub final_layout: vk::ImageLayout,
}

pub struct VulkanTextureView {
    pub(crate) view: vk::ImageView,
    pub(crate) image: Rc<ImageInner>,
    pub(crate) format: vk::Format,
    pub(crate) extent: vk::Extent2D,
    pub(crate) external: Option<ExternalTarget>,
    owned: bool,
}

pub struct VulkanSampler {
    pub(crate) sampler: vk::Sampler,
    shared: Rc<Shared>,
}

pub struct VulkanShaderModule {
    pub(crate) module: vk::ShaderModule,
    pub(crate) entry_point: CString,
    shared: Rc<Shared>,
}

#[derive(Clone, Debug)]
pub(crate) struct PipelineSlot {
    pub binding: u32,
    pub kind: ResourceKind,
    pub access: ResourceAccess,
    pub stages: vk::PipelineStageFlags,
}

pub(crate) struct PipelineInner {
    pub shared: Rc<Shared>,
    pub pipeline: vk::Pipeline,
    pub layout: vk::PipelineLayout,
    pub set_layout: vk::DescriptorSetLayout,
    pub bind_point: vk::PipelineBindPoint,
    pub slots: Vec<PipelineSlot>,
}

pub struct VulkanPipeline {
    pub(crate) inner: Rc<PipelineInner>,
}

pub struct VulkanTimestamps {
    pub(crate) pool: vk::QueryPool,
    pub(crate) event: vk::Event,
    pub(crate) count: u32,
    shared: Rc<Shared>,
}

impl AsTrackedBuffer for BufferInner {
    fn tracked(&self) -> &TrackedBuffer {
        &self.tracked
    }
}

impl Drop for BufferInner {
    fn drop(&mut self) {
        if let Some(allocation) = self.allocation.borrow_mut().take() {
            self.shared
                .retire(Garbage::Buffer(self.tracked.buffer, allocation));
        }
    }
}

impl VulkanBuffer {
    pub fn handle(&self) -> vk::Buffer {
        self.inner.tracked.buffer
    }

    fn memory_range(&self, offset: u64, size: u64) -> Option<vk::MappedMemoryRange<'static>> {
        let allocation = self.inner.allocation.borrow();
        let allocation = allocation.as_ref()?;
        let atom = self.inner.shared.non_coherent_atom;

        let start = (allocation.offset() + offset) / atom * atom;
        let end = (allocation.offset() + offset + size).next_multiple_of(atom);
        let limit = allocation.offset() + allocation.size();
        let memory = unsafe { allocation.memory() };

        Some(
            vk::MappedMemoryRange::default()
                .memory(memory)
                .offset(start)
                .size(if end > limit {
                    vk::WHOLE_SIZE
                } else {
                    end - start
                }),
        )
    }

    pub(crate) fn map(
        &self,
        offset: u64,
        size: u64,
        mode: MapMode,
    ) -> Result<NonNull<u8>, VulkanError> {
        let base = self.inner.mapped.ok_or(VulkanError::NotHostVisible)?;
        let offset_bytes = usize::try_from(offset).map_err(|_| VulkanError::NotHostVisible)?;

        let invalidate = !self.inner.coherent && mode != MapMode::Write;

        if let Some(range) = self.memory_range(offset, size).filter(|_| invalidate) {
            unsafe {
                self.inner
                    .shared
                    .device
                    .invalidate_mapped_memory_ranges(&[range])
            }
            .check("vkInvalidateMappedMemoryRanges")?;
        }

        self.inner.mapped_range.set((offset, size));

        Ok(unsafe { base.add(offset_bytes) })
    }

    pub(crate) fn unmap(&self) {
        let (offset, size) = self.inner.mapped_range.get();

        if self.inner.coherent {
            return;
        }

        if let Some(range) = self.memory_range(offset, size) {
            unsafe {
                self.inner
                    .shared
                    .device
                    .flush_mapped_memory_ranges(&[range])
            }
            .unwrap_or_default();
        }
    }
}

impl std::fmt::Debug for VulkanBuffer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("VulkanBuffer")
            .field(&self.inner.tracked.buffer)
            .finish()
    }
}

impl VulkanDevice {
    pub(crate) fn create_buffer(
        &self,
        descriptor: &BufferDescriptor<'_>,
    ) -> Result<VulkanBuffer, VulkanError> {
        let info = vk::BufferCreateInfo::default()
            .size(descriptor.size)
            .usage(convert::buffer_usage(descriptor.usage))
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let buffer =
            unsafe { self.shared.device.create_buffer(&info, None) }.check("vkCreateBuffer")?;
        let requirements = unsafe { self.shared.device.get_buffer_memory_requirements(buffer) };

        let label = descriptor.label.unwrap_or("neon buffer");

        let allocation =
            match self
                .shared
                .allocate(label, requirements, memory_location(descriptor.usage), true)
            {
                Ok(allocation) => allocation,

                Err(error) => {
                    unsafe { self.shared.device.destroy_buffer(buffer, None) };
                    return Err(error);
                }
            };

        let bound = unsafe {
            self.shared
                .device
                .bind_buffer_memory(buffer, allocation.memory(), allocation.offset())
        }
        .check("vkBindBufferMemory");

        let coherent = allocation
            .memory_properties()
            .contains(vk::MemoryPropertyFlags::HOST_COHERENT);
        let mapped = allocation.mapped_ptr().map(NonNull::cast);

        let inner = Rc::new(BufferInner {
            shared: Rc::clone(&self.shared),
            tracked: TrackedBuffer {
                buffer,
                state: Cell::new(TrackState::new(vk::ImageLayout::UNDEFINED)),
            },
            allocation: RefCell::new(Some(allocation)),
            coherent,
            mapped,
            mapped_range: Cell::new((0, 0)),
        });

        bound?;
        self.shared.name_object(buffer, descriptor.label);

        Ok(VulkanBuffer { inner })
    }

    pub(crate) fn create_texture(
        &self,
        descriptor: &TextureDescriptor<'_>,
    ) -> Result<VulkanTexture, VulkanError> {
        let format = convert::texture_format(descriptor.format, self.shared.depth24);
        let (image_extent, layers) = extent(descriptor.size, descriptor.dimension);

        let info = vk::ImageCreateInfo::default()
            .image_type(convert::image_type(descriptor.dimension))
            .format(format)
            .extent(image_extent)
            .mip_levels(descriptor.mip_levels)
            .array_layers(layers)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(convert::image_usage(
                descriptor.usage,
                descriptor.format.is_depth(),
            ))
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        let image =
            unsafe { self.shared.device.create_image(&info, None) }.check("vkCreateImage")?;
        let requirements = unsafe { self.shared.device.get_image_memory_requirements(image) };

        let label = descriptor.label.unwrap_or("neon texture");

        let allocation =
            match self
                .shared
                .allocate(label, requirements, MemoryLocation::GpuOnly, false)
            {
                Ok(allocation) => allocation,

                Err(error) => {
                    unsafe { self.shared.device.destroy_image(image, None) };
                    return Err(error);
                }
            };

        let bound = unsafe {
            self.shared
                .device
                .bind_image_memory(image, allocation.memory(), allocation.offset())
        }
        .check("vkBindImageMemory");

        let inner = Rc::new(ImageInner {
            shared: Rc::clone(&self.shared),
            tracked: TrackedImage {
                image,
                aspect: convert::format_aspect(descriptor.format),
                state: Cell::new(TrackState::new(vk::ImageLayout::UNDEFINED)),
            },
            dimension: descriptor.dimension,
            size: descriptor.size,
            allocation: RefCell::new(Some(allocation)),
        });

        bound?;

        self.shared.name_object(image, descriptor.label);

        Ok(VulkanTexture { inner })
    }

    pub(crate) fn wrap_texture(
        &self,
        descriptor: &ExternalTextureDescriptor<'_>,
    ) -> Result<VulkanTexture, VulkanError> {
        let ExternalTexture::Vulkan { image, .. } = descriptor.handle;

        Ok(VulkanTexture {
            inner: Rc::new(ImageInner {
                shared: Rc::clone(&self.shared),
                tracked: TrackedImage {
                    image: vk::Image::from_raw(image.0.get()),
                    aspect: convert::format_aspect(descriptor.format),
                    state: Cell::new(TrackState::new(convert::external_layout(descriptor.layout))),
                },
                dimension: descriptor.dimension,
                size: descriptor.size,
                allocation: RefCell::new(None),
            }),
        })
    }

    pub(crate) fn wrap_render_target(
        &self,
        descriptor: &ExternalRenderTargetDescriptor<'_>,
    ) -> Result<VulkanTextureView, VulkanError> {
        let ExternalRenderTarget::Vulkan { image, view } = descriptor.handle else {
            return Err(VulkanError::ForeignHandle);
        };

        let image = Rc::new(ImageInner {
            shared: Rc::clone(&self.shared),
            tracked: TrackedImage {
                image: vk::Image::from_raw(image.0.get()),
                aspect: vk::ImageAspectFlags::COLOR,
                state: Cell::new(TrackState::host(convert::external_layout(
                    descriptor.initial_layout,
                ))),
            },
            dimension: TextureDimension::D2,
            size: Extent3d::d2(descriptor.width, descriptor.height),
            allocation: RefCell::new(None),
        });

        Ok(VulkanTextureView {
            view: vk::ImageView::from_raw(view.0.get()),
            image,
            format: convert::texture_format(descriptor.format, self.shared.depth24),
            extent: vk::Extent2D {
                width: descriptor.width,
                height: descriptor.height,
            },
            external: Some(ExternalTarget {
                render_layout: convert::external_layout(descriptor.render_layout),
                final_layout: convert::external_layout(descriptor.final_layout),
            }),
            owned: false,
        })
    }

    pub(crate) fn create_sampler(
        &self,
        descriptor: &SamplerDescriptor<'_>,
    ) -> Result<VulkanSampler, VulkanError> {
        let anisotropic = descriptor.max_anisotropy > 1;
        let info = vk::SamplerCreateInfo::default()
            .mag_filter(convert::filter(descriptor.mag_filter))
            .min_filter(convert::filter(descriptor.min_filter))
            .mipmap_mode(convert::mipmap_mode(descriptor.mipmap_filter))
            .address_mode_u(convert::address_mode(descriptor.address_mode_u))
            .address_mode_v(convert::address_mode(descriptor.address_mode_v))
            .address_mode_w(convert::address_mode(descriptor.address_mode_w))
            .anisotropy_enable(anisotropic)
            .max_anisotropy(f32::from(descriptor.max_anisotropy))
            .compare_enable(descriptor.compare.is_some())
            .compare_op(
                descriptor
                    .compare
                    .map_or(vk::CompareOp::NEVER, convert::compare_op),
            )
            .min_lod(descriptor.lod_min_clamp)
            .max_lod(descriptor.lod_max_clamp)
            .border_color(convert::border_color(descriptor.border_color));

        let sampler =
            unsafe { self.shared.device.create_sampler(&info, None) }.check("vkCreateSampler")?;

        self.shared.name_object(sampler, descriptor.label);

        Ok(VulkanSampler {
            sampler,
            shared: Rc::clone(&self.shared),
        })
    }

    pub(crate) fn create_shader_module(
        &self,
        descriptor: &ShaderModuleDescriptor<'_>,
    ) -> Result<VulkanShaderModule, VulkanError> {
        let entry_point =
            CString::new(descriptor.entry_point).map_err(|_| VulkanError::EntryPointName {
                name: descriptor.entry_point.to_owned(),
            })?;

        let info = vk::ShaderModuleCreateInfo::default().code(descriptor.spirv);
        let module = unsafe { self.shared.device.create_shader_module(&info, None) }
            .check("vkCreateShaderModule")?;

        self.shared.name_object(module, descriptor.label);

        Ok(VulkanShaderModule {
            module,
            entry_point,
            shared: Rc::clone(&self.shared),
        })
    }

    pub(crate) fn create_render_pipeline(
        &self,
        descriptor: &RenderPipelineDescriptor<'_, crate::VulkanBackend>,
        layout: &BindingLayout,
        vertex_buffers: &[VertexBufferLayout],
    ) -> Result<VulkanPipeline, VulkanError> {
        let parts = create_layout(&self.shared, layout)?;
        let vertex = descriptor.vertex.raw();

        let mut stages = vec![
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(vertex.module)
                .name(&vertex.entry_point),
        ];

        if let Some(fragment) = descriptor.fragment {
            let fragment = fragment.raw();

            stages.push(
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(fragment.module)
                    .name(&fragment.entry_point),
            );
        }

        let bindings: Vec<vk::VertexInputBindingDescription> = vertex_buffers
            .iter()
            .enumerate()
            .map(|(index, buffer)| vk::VertexInputBindingDescription {
                binding: index as u32,
                stride: buffer.array_stride as u32,
                input_rate: convert::step_mode(buffer.step_mode),
            })
            .collect();

        let attributes: Vec<vk::VertexInputAttributeDescription> = vertex_buffers
            .iter()
            .enumerate()
            .flat_map(|(index, buffer)| {
                buffer
                    .attributes
                    .iter()
                    .map(move |attribute| vk::VertexInputAttributeDescription {
                        location: attribute.shader_location,
                        binding: index as u32,
                        format: convert::vertex_format(attribute.format),
                        offset: attribute.offset as u32,
                    })
            })
            .collect();

        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attributes);

        let primitive = descriptor.primitive;
        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(convert::topology(primitive.topology));

        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);

        let bias = descriptor.depth.map(|depth| depth.bias).unwrap_or_default();
        let bias_enabled = bias.constant_factor != 0.0 || bias.slope_factor != 0.0;

        let rasterization = vk::PipelineRasterizationStateCreateInfo::default()
            .depth_clamp_enable(primitive.unclipped_depth)
            .polygon_mode(convert::polygon_mode(primitive.polygon_mode))
            .cull_mode(convert::cull_mode(primitive.cull_mode))
            .front_face(convert::front_face(primitive.front_face))
            .depth_bias_enable(bias_enabled)
            .depth_bias_constant_factor(bias.constant_factor)
            .depth_bias_slope_factor(bias.slope_factor)
            .depth_bias_clamp(bias.clamp)
            .line_width(1.0);

        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth_stencil = match descriptor.depth {
            Some(depth) => vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(true)
                .depth_write_enable(depth.write_enabled)
                .depth_compare_op(convert::compare_op(depth.compare)),
            None => vk::PipelineDepthStencilStateCreateInfo::default(),
        };

        let attachments: Vec<vk::PipelineColorBlendAttachmentState> = descriptor
            .color_targets
            .iter()
            .map(|target| blend_attachment(target.blend, convert::color_writes(target.writes)))
            .collect();
        let color_blend =
            vk::PipelineColorBlendStateCreateInfo::default().attachments(&attachments);
        let dynamic = vk::PipelineDynamicStateCreateInfo::default()
            .dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);

        let color_formats: Vec<vk::Format> = descriptor
            .color_targets
            .iter()
            .map(|target| convert::texture_format(target.format, self.shared.depth24))
            .collect();
        let depth_format = descriptor
            .depth_format
            .map_or(vk::Format::UNDEFINED, |format| {
                convert::texture_format(format, self.shared.depth24)
            });

        let mut rendering = vk::PipelineRenderingCreateInfo::default()
            .color_attachment_formats(&color_formats)
            .depth_attachment_format(depth_format);

        let mut info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport)
            .rasterization_state(&rasterization)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth_stencil)
            .color_blend_state(&color_blend)
            .dynamic_state(&dynamic)
            .layout(parts.1);

        if self.shared.dynamic_rendering {
            info = info.push_next(&mut rendering);
        } else {
            let key = RenderPassKey::compatible(&color_formats, depth_format);
            let render_pass = self.shared.render_pass(key)?;

            info = info.render_pass(render_pass).subpass(0);
        }

        let result = unsafe {
            self.shared
                .device
                .create_graphics_pipelines(vk::PipelineCache::null(), &[info], None)
        };

        finish_pipeline(
            &self.shared,
            result,
            "vkCreateGraphicsPipelines",
            parts,
            vk::PipelineBindPoint::GRAPHICS,
            descriptor.label,
        )
    }

    pub(crate) fn create_compute_pipeline(
        &self,
        descriptor: &ComputePipelineDescriptor<'_, crate::VulkanBackend>,
        layout: &BindingLayout,
    ) -> Result<VulkanPipeline, VulkanError> {
        let parts = create_layout(&self.shared, layout)?;

        let module = descriptor.module.raw();
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(module.module)
            .name(&module.entry_point);
        let info = vk::ComputePipelineCreateInfo::default()
            .stage(stage)
            .layout(parts.1);

        let result = unsafe {
            self.shared
                .device
                .create_compute_pipelines(vk::PipelineCache::null(), &[info], None)
        };

        finish_pipeline(
            &self.shared,
            result,
            "vkCreateComputePipelines",
            parts,
            vk::PipelineBindPoint::COMPUTE,
            descriptor.label,
        )
    }

    pub(crate) fn create_timestamps(
        &self,
        descriptor: &TimestampQueryPoolDescriptor<'_>,
    ) -> Result<VulkanTimestamps, VulkanError> {
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(descriptor.count);
        let pool = unsafe { self.shared.device.create_query_pool(&info, None) }
            .check("vkCreateQueryPool")?;
        let event = match unsafe {
            self.shared
                .device
                .create_event(&vk::EventCreateInfo::default(), None)
        } {
            Ok(event) => event,

            Err(result) => {
                unsafe { self.shared.device.destroy_query_pool(pool, None) };
                return Err(VulkanError::Call {
                    call: "vkCreateEvent",
                    result,
                });
            }
        };

        self.shared.name_object(pool, descriptor.label);

        Ok(VulkanTimestamps {
            pool,
            event,
            count: descriptor.count,
            shared: Rc::clone(&self.shared),
        })
    }
}

impl AsTrackedImage for ImageInner {
    fn tracked(&self) -> &TrackedImage {
        &self.tracked
    }
}

impl Drop for ImageInner {
    fn drop(&mut self) {
        if let Some(allocation) = self.allocation.borrow_mut().take() {
            self.shared
                .retire(Garbage::Image(self.tracked.image, allocation));
        }
    }
}

impl VulkanTexture {
    pub fn handle(&self) -> vk::Image {
        self.inner.tracked.image
    }

    pub(crate) fn create_view(
        &self,
        descriptor: &ResolvedTextureView<'_>,
    ) -> Result<VulkanTextureView, VulkanError> {
        let layers = descriptor.array_layers.len() as u32;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(convert::aspect(descriptor.aspect))
            .base_mip_level(descriptor.mip_levels.start)
            .level_count(descriptor.mip_levels.len() as u32)
            .base_array_layer(descriptor.array_layers.start)
            .layer_count(layers);

        let format = convert::texture_format(descriptor.format, self.inner.shared.depth24);
        let info = vk::ImageViewCreateInfo::default()
            .image(self.inner.tracked.image)
            .view_type(convert::view_type(descriptor.dimension, layers))
            .format(format)
            .subresource_range(range);
        let view = unsafe { self.inner.shared.device.create_image_view(&info, None) }
            .check("vkCreateImageView")?;

        self.inner.shared.name_object(view, descriptor.label);

        let mip = &self
            .inner
            .size
            .mip_level(descriptor.mip_levels.start, self.inner.dimension);

        Ok(VulkanTextureView {
            view,
            image: Rc::clone(&self.inner),
            format,
            extent: vk::Extent2D {
                width: mip.width,
                height: mip.height,
            },
            external: None,
            owned: true,
        })
    }
}

impl std::fmt::Debug for VulkanTexture {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("VulkanTexture")
            .field(&self.inner.tracked.image)
            .finish()
    }
}

impl VulkanTextureView {
    pub fn handle(&self) -> vk::ImageView {
        self.view
    }
}

impl std::fmt::Debug for VulkanTextureView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("VulkanTextureView")
            .field(&self.view)
            .finish()
    }
}

impl Drop for VulkanTextureView {
    fn drop(&mut self) {
        if self.owned {
            self.image.shared.retire(Garbage::ImageView(self.view));
        }
    }
}

impl std::fmt::Debug for VulkanSampler {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("VulkanSampler")
            .field(&self.sampler)
            .finish()
    }
}

impl Drop for VulkanSampler {
    fn drop(&mut self) {
        self.shared.retire(Garbage::Sampler(self.sampler));
    }
}

impl std::fmt::Debug for VulkanShaderModule {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("VulkanShaderModule")
            .field(&self.module)
            .finish()
    }
}

impl Drop for VulkanShaderModule {
    fn drop(&mut self) {
        self.shared.retire(Garbage::ShaderModule(self.module));
    }
}

impl Drop for PipelineInner {
    fn drop(&mut self) {
        self.shared.retire(Garbage::Pipeline {
            pipeline: self.pipeline,
            layout: self.layout,
            set_layout: self.set_layout,
        });
    }
}

impl std::fmt::Debug for VulkanPipeline {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("VulkanPipeline")
            .field(&self.inner.pipeline)
            .finish()
    }
}

impl VulkanTimestamps {
    pub(crate) fn try_read(
        &self,
        first: u32,
        ticks: &mut [u64],
    ) -> Result<Option<TimestampPeriod>, VulkanError> {
        let set =
            unsafe { self.shared.device.get_event_status(self.event) }.check("vkGetEventStatus")?;

        if !set {
            return Ok(None);
        }

        match unsafe {
            self.shared.device.get_query_pool_results(
                self.pool,
                first,
                ticks,
                vk::QueryResultFlags::TYPE_64,
            )
        } {
            Ok(()) => Ok(Some(TimestampPeriod {
                valid_bits: self.shared.timestamp_valid_bits,
                nanoseconds_per_tick: f64::from(self.shared.timestamp_period),
            })),
            Err(vk::Result::NOT_READY) => Ok(None),
            Err(result) => Err(VulkanError::Call {
                call: "vkGetQueryPoolResults",
                result,
            }),
        }
    }
}

impl std::fmt::Debug for VulkanTimestamps {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("VulkanTimestamps")
            .field(&self.pool)
            .finish()
    }
}

impl Drop for VulkanTimestamps {
    fn drop(&mut self) {
        self.shared
            .retire(Garbage::Timestamps(self.pool, self.event));
    }
}

fn memory_location(usage: BufferUsage) -> MemoryLocation {
    if usage.contains(BufferUsage::MAP_READ) {
        MemoryLocation::GpuToCpu
    } else if usage.contains(BufferUsage::MAP_WRITE) {
        MemoryLocation::CpuToGpu
    } else {
        MemoryLocation::GpuOnly
    }
}

fn extent(size: Extent3d, dimension: TextureDimension) -> (vk::Extent3D, u32) {
    match dimension {
        TextureDimension::D3 => (
            vk::Extent3D {
                width: size.width,
                height: size.height,
                depth: size.depth_or_array_layers,
            },
            1,
        ),
        TextureDimension::D1 | TextureDimension::D2 => (
            vk::Extent3D {
                width: size.width,
                height: size.height,
                depth: 1,
            },
            size.depth_or_array_layers,
        ),
    }
}

fn create_layout(
    shared: &Shared,
    layout: &BindingLayout,
) -> Result<
    (
        vk::DescriptorSetLayout,
        vk::PipelineLayout,
        Vec<PipelineSlot>,
    ),
    VulkanError,
> {
    let bindings: Vec<vk::DescriptorSetLayoutBinding<'_>> = layout
        .bindings
        .iter()
        .map(|binding| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding.binding)
                .descriptor_type(convert::descriptor_type(binding.kind))
                .descriptor_count(binding.count)
                .stage_flags(convert::shader_stages(binding.stages))
        })
        .collect();

    let set_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
    let set_layout = unsafe { shared.device.create_descriptor_set_layout(&set_info, None) }
        .check("vkCreateDescriptorSetLayout")?;

    let ranges: Vec<vk::PushConstantRange> = layout
        .push_constant_ranges
        .iter()
        .map(|range| vk::PushConstantRange {
            stage_flags: convert::shader_stages(range.stages),
            offset: range.offset,
            size: range.size,
        })
        .collect();
    let layout_info = vk::PipelineLayoutCreateInfo::default()
        .set_layouts(std::slice::from_ref(&set_layout))
        .push_constant_ranges(&ranges);

    let pipeline_layout = match unsafe { shared.device.create_pipeline_layout(&layout_info, None) }
    {
        Ok(pipeline_layout) => pipeline_layout,

        Err(result) => {
            unsafe {
                shared
                    .device
                    .destroy_descriptor_set_layout(set_layout, None)
            };

            return Err(VulkanError::Call {
                call: "vkCreatePipelineLayout",
                result,
            });
        }
    };

    let slots = layout
        .bindings
        .iter()
        .map(|binding| PipelineSlot {
            binding: binding.binding,
            kind: binding.kind,
            access: binding.access,
            stages: convert::pipeline_stages(binding.stages),
        })
        .collect();

    Ok((set_layout, pipeline_layout, slots))
}

fn finish_pipeline(
    shared: &Rc<Shared>,
    result: Result<Vec<vk::Pipeline>, (Vec<vk::Pipeline>, vk::Result)>,
    call: &'static str,
    (set_layout, layout, slots): (
        vk::DescriptorSetLayout,
        vk::PipelineLayout,
        Vec<PipelineSlot>,
    ),
    bind_point: vk::PipelineBindPoint,
    label: Option<&str>,
) -> Result<VulkanPipeline, VulkanError> {
    let pipeline = match result {
        Ok(pipelines) => pipelines[0],

        Err((_, result)) => {
            unsafe {
                shared.device.destroy_pipeline_layout(layout, None);
                shared
                    .device
                    .destroy_descriptor_set_layout(set_layout, None);
            }

            return Err(VulkanError::Call { call, result });
        }
    };

    shared.name_object(pipeline, label);

    Ok(VulkanPipeline {
        inner: Rc::new(PipelineInner {
            shared: Rc::clone(shared),
            pipeline,
            layout,
            set_layout,
            bind_point,
            slots,
        }),
    })
}

fn blend_attachment(
    blend: BlendState,
    writes: vk::ColorComponentFlags,
) -> vk::PipelineColorBlendAttachmentState {
    vk::PipelineColorBlendAttachmentState {
        blend_enable: vk::Bool32::from(blend != BlendState::REPLACE),
        src_color_blend_factor: convert::blend_factor(blend.color.src_factor),
        dst_color_blend_factor: convert::blend_factor(blend.color.dst_factor),
        color_blend_op: convert::blend_op(blend.color.operation),
        src_alpha_blend_factor: convert::blend_factor(blend.alpha.src_factor),
        dst_alpha_blend_factor: convert::blend_factor(blend.alpha.dst_factor),
        alpha_blend_op: convert::blend_op(blend.alpha.operation),
        color_write_mask: writes,
    }
}
