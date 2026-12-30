use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::{CStr, CString},
    mem::ManuallyDrop,
    ptr::NonNull,
    rc::Rc,
};

use ash::{
    ext,
    vk::{self, Handle},
};
use gpu_allocator::{
    MemoryLocation,
    vulkan::{Allocation, AllocationCreateDesc, AllocationScheme, Allocator, AllocatorCreateDesc},
};
use neon_render::{
    device::{DeviceDescriptor, DeviceInfo, GraphicsApi},
    external::{CommandBufferHandle, ExternalContext, Submission, SyncPoint, VkCommandBuffer},
};

use crate::{
    error::{Check, VulkanError},
    sync::{Barriers, TrackState, Usage},
};

pub const FRAMES_IN_FLIGHT: usize = 16;
const DESCRIPTORS_PER_POOL: u32 = 256;

pub(crate) enum Garbage {
    Buffer(vk::Buffer, Allocation),
    Image(vk::Image, Allocation),
    ImageView(vk::ImageView),
    Sampler(vk::Sampler),
    ShaderModule(vk::ShaderModule),
    Pipeline {
        pipeline: vk::Pipeline,
        layout: vk::PipelineLayout,
        set_layout: vk::DescriptorSetLayout,
    },
    Timestamps(vk::QueryPool, vk::Event),
    Framebuffer(vk::Framebuffer),
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) struct AttachmentKey {
    pub format: vk::Format,
    pub layout: vk::ImageLayout,
    pub load_op: vk::AttachmentLoadOp,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct RenderPassKey {
    pub colors: Vec<AttachmentKey>,
    pub depth: Option<AttachmentKey>,
}

impl RenderPassKey {
    pub(crate) fn compatible(color_formats: &[vk::Format], depth_format: vk::Format) -> Self {
        let colors = color_formats
            .iter()
            .map(|&format| AttachmentKey {
                format,
                layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                load_op: vk::AttachmentLoadOp::LOAD,
            })
            .collect();
        let depth = (depth_format != vk::Format::UNDEFINED).then_some(AttachmentKey {
            format: depth_format,
            layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            load_op: vk::AttachmentLoadOp::LOAD,
        });

        Self { colors, depth }
    }
}

pub(crate) struct TrackedBuffer {
    pub buffer: vk::Buffer,
    pub state: Cell<TrackState>,
}

pub(crate) struct TrackedImage {
    pub image: vk::Image,
    pub aspect: vk::ImageAspectFlags,
    pub state: Cell<TrackState>,
}

pub(crate) enum Upload {
    Buffer {
        dst: Rc<dyn AsTrackedBuffer>,
        src: vk::Buffer,
        region: vk::BufferCopy,
    },
    Texture {
        dst: Rc<dyn AsTrackedImage>,
        src: vk::Buffer,
        region: vk::BufferImageCopy,
    },
}

pub(crate) trait AsTrackedBuffer {
    fn tracked(&self) -> &TrackedBuffer;
}

pub(crate) trait AsTrackedImage {
    fn tracked(&self) -> &TrackedImage;
}

struct StagingChunk {
    buffer: vk::Buffer,
    allocation: Allocation,
    size: u64,
    used: u64,
}

struct Slot {
    pool: vk::CommandPool,
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    fence_pending: bool,
    last_serial: Option<u64>,
    staging: Vec<StagingChunk>,
    uploads: Vec<Upload>,
    descriptor_pools: Vec<vk::DescriptorPool>,
    descriptor_pool_cursor: usize,
}

struct State {
    allocator: ManuallyDrop<Allocator>,
    submission: Submission,
    slots: Vec<Slot>,
    current: usize,
    serial: u64,
    completed: u64,
    garbage: Vec<(u64, Garbage)>,
    render_passes: HashMap<RenderPassKey, vk::RenderPass>,
    encoder_open: bool,
}

pub(crate) struct Shared {
    pub instance: ash::Instance,
    pub device: ash::Device,
    pub queue: vk::Queue,
    pub dynamic_rendering: bool,
    pub debug_utils: Option<ext::debug_utils::Device>,
    pub debug: bool,
    pub info: DeviceInfo,
    pub timestamp_period: f32,
    pub timestamp_valid_bits: u32,
    pub copy_alignment: u64,
    pub non_coherent_atom: u64,
    pub depth24: vk::Format,
    state: RefCell<State>,
}

pub(crate) struct OpenEncoder {
    pub cmd: vk::CommandBuffer,
    pub borrowed: bool,
    pub uploads: Vec<Upload>,
}

impl Shared {
    pub fn new(
        context: ExternalContext,
        descriptor: &DeviceDescriptor<'_>,
    ) -> Result<Rc<Self>, VulkanError> {
        const REQUIRED_API: u32 = vk::API_VERSION_1_2;
        const HOST_BLOCK: u64 = 4 << 20;
        const DEVICE_BLOCK: u64 = 8 << 20;

        let ExternalContext::Vulkan(context) = context else {
            return Err(VulkanError::ForeignHandle);
        };

        let static_fn = ash::StaticFn {
            get_instance_proc_addr: unsafe {
                std::mem::transmute::<
                    neon_render::external::PfnGetInstanceProcAddr,
                    vk::PFN_vkGetInstanceProcAddr,
                >(context.get_instance_proc_addr)
            },
        };

        let instance_handle = vk::Instance::from_raw(context.instance.0.as_ptr() as u64);
        let device_handle = vk::Device::from_raw(context.device.0.as_ptr() as u64);

        let physical_device =
            vk::PhysicalDevice::from_raw(context.physical_device.0.as_ptr() as u64);
        let queue = vk::Queue::from_raw(context.queue.0.as_ptr() as u64);

        let instance = unsafe { ash::Instance::load(&static_fn, instance_handle) };
        let properties = unsafe { instance.get_physical_device_properties(physical_device) };

        if properties.api_version < REQUIRED_API {
            return Err(VulkanError::ApiVersion {
                found_major: vk::api_version_major(properties.api_version),
                found_minor: vk::api_version_minor(properties.api_version),
            });
        }

        let dynamic_rendering =
            has_device_command(&instance, device_handle, c"vkCmdBeginRendering")
                && has_device_command(&instance, device_handle, c"vkCmdEndRendering");

        let device = unsafe {
            ash::Device::load_with(
                |name| resolve_device_command(&instance, device_handle, name),
                device_handle,
            )
        };

        let debug_utils =
            has_device_command(&instance, device_handle, c"vkCmdBeginDebugUtilsLabelEXT")
                .then(|| ext::debug_utils::Device::new(&instance, &device));

        let families =
            unsafe { instance.get_physical_device_queue_family_properties(physical_device) };

        let family_index = usize::try_from(context.queue_family_index).unwrap_or(usize::MAX);
        let Some(family) = families.get(family_index) else {
            return Err(VulkanError::QueueFamily {
                index: context.queue_family_index,
                count: families.len(),
            });
        };

        let timestamp_valid_bits = if properties.limits.timestamp_compute_and_graphics == vk::TRUE {
            family.timestamp_valid_bits
        } else {
            0
        };

        let allocator = Allocator::new(&AllocatorCreateDesc {
            instance: instance.clone(),
            device: device.clone(),
            physical_device,
            debug_settings: Default::default(),
            buffer_device_address: false,
            allocation_sizes: gpu_allocator::AllocationSizes::new(DEVICE_BLOCK, HOST_BLOCK),
        })?;

        let mut slots = Vec::with_capacity(FRAMES_IN_FLIGHT);

        for _ in 0..FRAMES_IN_FLIGHT {
            slots.push(Slot::new(&device, context.queue_family_index)?);
        }

        let name = unsafe { CStr::from_ptr(properties.device_name.as_ptr()) };
        let info = DeviceInfo {
            api: GraphicsApi::Vulkan,
            renderer: name.to_string_lossy().into_owned(),
            vendor: vendor_name(properties.vendor_id),
            version: format!(
                "{}.{}.{}",
                vk::api_version_major(properties.api_version),
                vk::api_version_minor(properties.api_version),
                vk::api_version_patch(properties.api_version)
            ),
        };

        let depth24_properties = unsafe {
            instance.get_physical_device_format_properties(
                physical_device,
                vk::Format::X8_D24_UNORM_PACK32,
            )
        };

        let depth24 = if depth24_properties
            .optimal_tiling_features
            .contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
        {
            vk::Format::X8_D24_UNORM_PACK32
        } else {
            vk::Format::D32_SFLOAT
        };

        Ok(Rc::new(Self {
            depth24,
            instance,
            device,
            queue,
            dynamic_rendering,
            debug_utils,
            debug: descriptor.debug,
            info,
            timestamp_period: properties.limits.timestamp_period,
            timestamp_valid_bits,
            copy_alignment: properties
                .limits
                .optimal_buffer_copy_offset_alignment
                .max(16),
            non_coherent_atom: properties.limits.non_coherent_atom_size.max(1),
            state: RefCell::new(State {
                allocator: ManuallyDrop::new(allocator),
                submission: context.submission,
                slots,
                current: 0,
                serial: 1,
                completed: 0,
                garbage: Vec::new(),
                render_passes: HashMap::new(),
                encoder_open: false,
            }),
        }))
    }

    pub fn allocate(
        &self,
        name: &str,
        requirements: vk::MemoryRequirements,
        location: MemoryLocation,
        linear: bool,
    ) -> Result<Allocation, VulkanError> {
        let mut state = self.state.borrow_mut();

        Ok(state.allocator.allocate(&AllocationCreateDesc {
            name,
            requirements,
            location,
            linear,
            allocation_scheme: AllocationScheme::GpuAllocatorManaged,
        })?)
    }

    pub fn retire(&self, garbage: Garbage) {
        let mut state = self.state.borrow_mut();

        let serial = state.serial;

        state.garbage.push((serial, garbage));
    }

    pub(crate) fn render_pass(&self, key: RenderPassKey) -> Result<vk::RenderPass, VulkanError> {
        if let Some(&render_pass) = self.state.borrow().render_passes.get(&key) {
            return Ok(render_pass);
        }

        let mut attachments =
            Vec::with_capacity(key.colors.len() + usize::from(key.depth.is_some()));
        let mut color_refs = Vec::with_capacity(key.colors.len());

        for (index, color) in key.colors.iter().enumerate() {
            attachments.push(
                vk::AttachmentDescription::default()
                    .format(color.format)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(color.load_op)
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(color.layout)
                    .final_layout(color.layout),
            );
            color_refs.push(vk::AttachmentReference {
                attachment: index as u32,
                layout: color.layout,
            });
        }

        let depth_ref = key.depth.map(|depth| {
            let attachment = attachments.len() as u32;

            attachments.push(
                vk::AttachmentDescription::default()
                    .format(depth.format)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(depth.load_op)
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(depth.layout)
                    .final_layout(depth.layout),
            );

            vk::AttachmentReference {
                attachment,
                layout: depth.layout,
            }
        });

        let mut subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_refs);

        if let Some(depth_ref) = &depth_ref {
            subpass = subpass.depth_stencil_attachment(depth_ref);
        }

        let info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(std::slice::from_ref(&subpass));
        let render_pass =
            unsafe { self.device.create_render_pass(&info, None) }.check("vkCreateRenderPass")?;

        self.state
            .borrow_mut()
            .render_passes
            .insert(key, render_pass);

        Ok(render_pass)
    }

    pub fn name_object<H: Handle>(&self, handle: H, label: Option<&str>) {
        let (Some(debug_utils), Some(label), true) = (&self.debug_utils, label, self.debug) else {
            return;
        };

        let Ok(name) = CString::new(label) else {
            return;
        };

        let info = vk::DebugUtilsObjectNameInfoEXT::default()
            .object_handle(handle)
            .object_name(&name);

        unsafe { debug_utils.set_debug_utils_object_name(&info) }.unwrap_or_default();
    }

    pub fn stage(
        &self,
        data_len: u64,
        alignment: u64,
    ) -> Result<(vk::Buffer, u64, NonNull<u8>), VulkanError> {
        const MIN_STAGING_CHUNK: u64 = 1 << 20;

        let mut state = self.state.borrow_mut();

        let current = state.current;
        let alignment = alignment.max(self.copy_alignment);

        let slot = &mut state.slots[current];
        let fitting = slot.staging.iter_mut().find_map(|chunk| {
            let offset = chunk.used.next_multiple_of(alignment);
            (offset + data_len <= chunk.size).then_some((chunk, offset))
        });

        if let Some((chunk, offset)) = fitting {
            chunk.used = offset + data_len;
            return mapped(chunk, offset);
        }

        drop(state);

        let size = data_len.max(MIN_STAGING_CHUNK).next_power_of_two();

        let mut chunk = self.create_staging_chunk(size)?;

        chunk.used = data_len;

        let result = mapped(&chunk, 0);

        let mut state = self.state.borrow_mut();

        let current = state.current;

        state.slots[current].staging.push(chunk);

        result
    }

    fn create_staging_chunk(&self, size: u64) -> Result<StagingChunk, VulkanError> {
        let info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(vk::BufferUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let buffer = unsafe { self.device.create_buffer(&info, None) }.check("vkCreateBuffer")?;
        let requirements = unsafe { self.device.get_buffer_memory_requirements(buffer) };

        let allocation =
            match self.allocate("neon staging", requirements, MemoryLocation::CpuToGpu, true) {
                Ok(allocation) => allocation,

                Err(error) => {
                    unsafe { self.device.destroy_buffer(buffer, None) };
                    return Err(error);
                }
            };

        unsafe {
            self.device
                .bind_buffer_memory(buffer, allocation.memory(), allocation.offset())
        }
        .check("vkBindBufferMemory")?;

        Ok(StagingChunk {
            buffer,
            allocation,
            size,
            used: 0,
        })
    }

    pub fn queue_upload(&self, upload: Upload) {
        let mut state = self.state.borrow_mut();

        let current = state.current;

        state.slots[current].uploads.push(upload);
    }

    fn create_descriptor_pool(&self) -> Result<vk::DescriptorPool, VulkanError> {
        const DESCRIPTOR_POOL_KINDS: [vk::DescriptorType; 5] = [
            vk::DescriptorType::UNIFORM_BUFFER,
            vk::DescriptorType::STORAGE_BUFFER,
            vk::DescriptorType::SAMPLED_IMAGE,
            vk::DescriptorType::STORAGE_IMAGE,
            vk::DescriptorType::SAMPLER,
        ];

        let sizes = DESCRIPTOR_POOL_KINDS.map(|ty| vk::DescriptorPoolSize {
            ty,
            descriptor_count: DESCRIPTORS_PER_POOL,
        });

        let info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(DESCRIPTORS_PER_POOL)
            .pool_sizes(&sizes);

        unsafe { self.device.create_descriptor_pool(&info, None) }.check("vkCreateDescriptorPool")
    }

    pub(crate) fn allocate_descriptor_set(
        &self,
        set_layout: vk::DescriptorSetLayout,
    ) -> Result<vk::DescriptorSet, VulkanError> {
        let mut state = self.state.borrow_mut();

        let current = state.current;

        loop {
            let slot = &state.slots[current];

            if slot.descriptor_pool_cursor >= slot.descriptor_pools.len() {
                let pool = self.create_descriptor_pool()?;

                state.slots[current].descriptor_pools.push(pool);
            }

            let cursor = state.slots[current].descriptor_pool_cursor;
            let pool = state.slots[current].descriptor_pools[cursor];
            let info = vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(std::slice::from_ref(&set_layout));

            match unsafe { self.device.allocate_descriptor_sets(&info) } {
                Ok(sets) => return Ok(sets[0]),

                Err(vk::Result::ERROR_OUT_OF_POOL_MEMORY | vk::Result::ERROR_FRAGMENTED_POOL) => {
                    state.slots[current].descriptor_pool_cursor = cursor + 1;
                }

                Err(result) => {
                    return Err(VulkanError::Call {
                        call: "vkAllocateDescriptorSets",
                        result,
                    });
                }
            }
        }
    }

    pub fn open_encoder(&self) -> Result<OpenEncoder, VulkanError> {
        let mut state = self.state.borrow_mut();

        if state.encoder_open {
            return Err(VulkanError::EncoderAlreadyOpen);
        }

        let current = state.current;

        let borrowed_cmd = match &mut state.submission {
            Submission::Borrowed(next) => match next() {
                CommandBufferHandle::Vulkan(VkCommandBuffer(pointer)) => {
                    Some(vk::CommandBuffer::from_raw(pointer.as_ptr() as u64))
                }
            },
            Submission::Owned { .. } | Submission::HostSubmits(_) => None,
        };

        let cmd = match borrowed_cmd {
            Some(cmd) => cmd,

            None => {
                let cmd = state.slots[current].cmd;

                unsafe {
                    self.device
                        .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())
                        .check("vkResetCommandBuffer")?;
                    self.device
                        .begin_command_buffer(
                            cmd,
                            &vk::CommandBufferBeginInfo::default()
                                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                        )
                        .check("vkBeginCommandBuffer")?;
                }
                cmd
            }
        };

        state.encoder_open = true;

        let uploads = std::mem::take(&mut state.slots[current].uploads);

        Ok(OpenEncoder {
            cmd,
            borrowed: borrowed_cmd.is_some(),
            uploads,
        })
    }

    pub fn record_uploads(&self, cmd: vk::CommandBuffer, uploads: &[Upload]) {
        if uploads.is_empty() {
            return;
        }

        let mut barriers = Barriers::default();

        for upload in uploads {
            match upload {
                Upload::Buffer { dst, .. } => {
                    let tracked = dst.tracked();

                    barriers.buffer(tracked.buffer, &tracked.state, Usage::TRANSFER_WRITE);
                }

                Upload::Texture { dst, .. } => {
                    let tracked = dst.tracked();

                    barriers.image(
                        tracked.image,
                        tracked.aspect,
                        &tracked.state,
                        Usage::TRANSFER_WRITE.in_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL),
                    );
                }
            }
        }

        barriers.record(&self.device, cmd);

        for upload in uploads {
            match upload {
                Upload::Buffer { dst, src, region } => unsafe {
                    self.device.cmd_copy_buffer(
                        cmd,
                        *src,
                        dst.tracked().buffer,
                        std::slice::from_ref(region),
                    );
                },

                Upload::Texture { dst, src, region } => unsafe {
                    self.device.cmd_copy_buffer_to_image(
                        cmd,
                        *src,
                        dst.tracked().image,
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                        std::slice::from_ref(region),
                    );
                },
            }
        }
    }

    pub fn finish_encoder(
        &self,
        cmd: vk::CommandBuffer,
        borrowed: bool,
    ) -> Result<(), VulkanError> {
        if !borrowed {
            unsafe { self.device.end_command_buffer(cmd) }.check("vkEndCommandBuffer")?;
        }

        let mut state = self.state.borrow_mut();

        state.encoder_open = false;

        let current = state.current;
        let serial = state.serial;

        let submitted = match &mut state.submission {
            Submission::Owned { wait, signal } => {
                let wait = wait.as_mut().and_then(|next| next());
                let signal = signal.as_mut().and_then(|next| next());
                let wait = semaphore(wait)?;
                let signal = semaphore(signal)?;
                let fence = state.slots[current].fence;

                self.submit_owned(cmd, wait, signal, fence)?;

                true
            }

            Submission::HostSubmits(hand_over) => {
                let raw = NonNull::new(cmd.as_raw() as *mut std::ffi::c_void);

                if let Some(pointer) = raw {
                    hand_over(CommandBufferHandle::Vulkan(VkCommandBuffer(pointer)));
                }

                false
            }

            Submission::Borrowed(_) => false,
        };

        let slot = &mut state.slots[current];

        slot.fence_pending = submitted;
        slot.last_serial = Some(serial);

        state.serial += 1;
        state.current = (current + 1) % FRAMES_IN_FLIGHT;

        let next = state.current;

        self.prepare_slot(&mut state, next)
    }

    fn submit_owned(
        &self,
        cmd: vk::CommandBuffer,
        wait: Option<vk::Semaphore>,
        signal: Option<vk::Semaphore>,
        fence: vk::Fence,
    ) -> Result<(), VulkanError> {
        let wait = wait.as_slice();
        let submit = vk::SubmitInfo::default()
            .command_buffers(std::slice::from_ref(&cmd))
            .wait_semaphores(wait)
            .wait_dst_stage_mask(&[vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT][..wait.len()])
            .signal_semaphores(signal.as_slice());

        unsafe {
            self.device.reset_fences(&[fence]).check("vkResetFences")?;
            self.device
                .queue_submit(self.queue, &[submit], fence)
                .check("vkQueueSubmit")
        }
    }

    fn prepare_slot(&self, state: &mut State, index: usize) -> Result<(), VulkanError> {
        let slot = &mut state.slots[index];

        if let Some(serial) = slot.last_serial.take() {
            if slot.fence_pending {
                unsafe { self.device.wait_for_fences(&[slot.fence], true, u64::MAX) }
                    .check("vkWaitForFences")?;
                slot.fence_pending = false;
            }

            state.completed = state.completed.max(serial);
        }

        for chunk in &mut state.slots[index].staging {
            chunk.used = 0;
        }

        for &pool in &state.slots[index].descriptor_pools {
            unsafe {
                self.device
                    .reset_descriptor_pool(pool, vk::DescriptorPoolResetFlags::empty())
            }
            .check("vkResetDescriptorPool")?;
        }

        state.slots[index].descriptor_pool_cursor = 0;

        let completed = state.completed;
        let (ready, pending) = std::mem::take(&mut state.garbage)
            .into_iter()
            .partition(|(serial, _)| *serial <= completed);

        state.garbage = pending;

        for (_, garbage) in ready {
            self.destroy(state, garbage);
        }

        Ok(())
    }

    fn destroy(&self, state: &mut State, garbage: Garbage) {
        unsafe {
            match garbage {
                Garbage::Buffer(buffer, allocation) => {
                    self.device.destroy_buffer(buffer, None);
                    free(state, allocation);
                }

                Garbage::Image(image, allocation) => {
                    self.device.destroy_image(image, None);
                    free(state, allocation);
                }

                Garbage::ImageView(view) => self.device.destroy_image_view(view, None),
                Garbage::Sampler(sampler) => self.device.destroy_sampler(sampler, None),
                Garbage::ShaderModule(module) => self.device.destroy_shader_module(module, None),

                Garbage::Pipeline {
                    pipeline,
                    layout,
                    set_layout,
                } => {
                    self.device.destroy_pipeline(pipeline, None);
                    self.device.destroy_pipeline_layout(layout, None);
                    self.device.destroy_descriptor_set_layout(set_layout, None);
                }

                Garbage::Timestamps(pool, event) => {
                    self.device.destroy_query_pool(pool, None);
                    self.device.destroy_event(event, None);
                }

                Garbage::Framebuffer(framebuffer) => {
                    self.device.destroy_framebuffer(framebuffer, None);
                }
            }
        }
    }

    pub fn take_pending_uploads(&self) -> Vec<Upload> {
        let mut state = self.state.borrow_mut();

        state
            .slots
            .iter_mut()
            .flat_map(|slot| std::mem::take(&mut slot.uploads))
            .collect()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let mut state = self.state.borrow_mut();

        let state = &mut *state;
        let owned = matches!(state.submission, Submission::Owned { .. });

        unsafe {
            for slot in &state.slots {
                if slot.fence_pending {
                    self.device
                        .wait_for_fences(&[slot.fence], true, u64::MAX)
                        .unwrap_or_default();
                }
            }

            if !owned {
                self.device.queue_wait_idle(self.queue).unwrap_or_default();
            }
        }

        for (_, garbage) in std::mem::take(&mut state.garbage) {
            self.destroy(state, garbage);
        }

        for (_, render_pass) in std::mem::take(&mut state.render_passes) {
            unsafe { self.device.destroy_render_pass(render_pass, None) };
        }

        let slots = std::mem::take(&mut state.slots);

        for slot in slots {
            unsafe {
                for pool in slot.descriptor_pools {
                    self.device.destroy_descriptor_pool(pool, None);
                }

                self.device.destroy_command_pool(slot.pool, None);
                self.device.destroy_fence(slot.fence, None);
            }

            for chunk in slot.staging {
                unsafe { self.device.destroy_buffer(chunk.buffer, None) };

                free(state, chunk.allocation);
            }
        }

        unsafe { ManuallyDrop::drop(&mut state.allocator) };
    }
}

impl Slot {
    fn new(device: &ash::Device, queue_family_index: u32) -> Result<Self, VulkanError> {
        unsafe {
            let pool = device
                .create_command_pool(
                    &vk::CommandPoolCreateInfo::default()
                        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
                        .queue_family_index(queue_family_index),
                    None,
                )
                .check("vkCreateCommandPool")?;
            let cmd = device
                .allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )
                .check("vkAllocateCommandBuffers")?[0];
            let fence = device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .check("vkCreateFence")?;

            Ok(Slot {
                pool,
                cmd,
                fence,
                fence_pending: false,
                last_serial: None,
                staging: Vec::new(),
                uploads: Vec::new(),
                descriptor_pools: Vec::new(),
                descriptor_pool_cursor: 0,
            })
        }
    }
}

fn resolve_device_command(
    instance: &ash::Instance,
    device: vk::Device,
    name: &CStr,
) -> *const std::ffi::c_void {
    if let Some(function) = unsafe { instance.get_device_proc_addr(device, name.as_ptr()) } {
        return function as usize as *const std::ffi::c_void;
    }

    let mut alias = name.to_bytes().to_vec();

    alias.extend_from_slice(b"KHR\0");

    let Ok(alias) = CStr::from_bytes_with_nul(&alias) else {
        return std::ptr::null();
    };

    match unsafe { instance.get_device_proc_addr(device, alias.as_ptr()) } {
        Some(function) => function as usize as *const std::ffi::c_void,
        None => std::ptr::null(),
    }
}

fn has_device_command(instance: &ash::Instance, device: vk::Device, name: &CStr) -> bool {
    !resolve_device_command(instance, device, name).is_null()
}

fn vendor_name(vendor_id: u32) -> String {
    match vendor_id {
        0x1002 => String::from("AMD"),
        0x10de => String::from("NVIDIA"),
        0x8086 => String::from("Intel"),
        0x13b5 => String::from("ARM"),
        0x5143 => String::from("Qualcomm"),
        0x10005 => String::from("Mesa"),
        other => format!("{other:#06x}"),
    }
}

fn free(state: &mut State, allocation: Allocation) {
    state.allocator.free(allocation).unwrap_or_default();
}

fn mapped(
    chunk: &StagingChunk,
    offset: u64,
) -> Result<(vk::Buffer, u64, NonNull<u8>), VulkanError> {
    let base = chunk
        .allocation
        .mapped_ptr()
        .ok_or(VulkanError::NotHostVisible)?;

    let offset_bytes = usize::try_from(offset).map_err(|_| VulkanError::NotHostVisible)?;
    let pointer = unsafe { base.cast::<u8>().add(offset_bytes) };

    Ok((chunk.buffer, offset, pointer))
}

fn semaphore(point: Option<SyncPoint>) -> Result<Option<vk::Semaphore>, VulkanError> {
    match point {
        None => Ok(None),

        Some(SyncPoint::VkSemaphore(semaphore)) => {
            Ok(Some(vk::Semaphore::from_raw(semaphore.0.get())))
        }
    }
}
