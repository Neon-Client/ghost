use std::cell::Cell;

use ash::vk;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Usage {
    pub stages: vk::PipelineStageFlags,
    pub access: vk::AccessFlags,
    pub layout: vk::ImageLayout,
    pub write: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrackState {
    layout: vk::ImageLayout,
    write_stages: vk::PipelineStageFlags,
    write_access: vk::AccessFlags,
    synced_stages: vk::PipelineStageFlags,
    read_stages: vk::PipelineStageFlags,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dependency {
    src_stages: vk::PipelineStageFlags,
    src_access: vk::AccessFlags,
    old_layout: vk::ImageLayout,
}

#[derive(Default)]
pub(crate) struct Barriers {
    src_stages: vk::PipelineStageFlags,
    dst_stages: vk::PipelineStageFlags,
    buffers: Vec<vk::BufferMemoryBarrier<'static>>,
    images: Vec<vk::ImageMemoryBarrier<'static>>,
}

impl Usage {
    pub const fn read(stages: vk::PipelineStageFlags, access: vk::AccessFlags) -> Self {
        Self {
            stages,
            access,
            layout: vk::ImageLayout::UNDEFINED,
            write: false,
        }
    }

    pub const fn write(stages: vk::PipelineStageFlags, access: vk::AccessFlags) -> Self {
        Self {
            stages,
            access,
            layout: vk::ImageLayout::UNDEFINED,
            write: true,
        }
    }

    pub const fn in_layout(self, layout: vk::ImageLayout) -> Self {
        Self { layout, ..self }
    }

    pub const TRANSFER_READ: Self = Self::read(
        vk::PipelineStageFlags::TRANSFER,
        vk::AccessFlags::TRANSFER_READ,
    );
    pub const TRANSFER_WRITE: Self = Self::write(
        vk::PipelineStageFlags::TRANSFER,
        vk::AccessFlags::TRANSFER_WRITE,
    );
}

impl TrackState {
    pub const fn new(layout: vk::ImageLayout) -> Self {
        Self {
            layout,
            write_stages: vk::PipelineStageFlags::empty(),
            write_access: vk::AccessFlags::empty(),
            synced_stages: vk::PipelineStageFlags::empty(),
            read_stages: vk::PipelineStageFlags::empty(),
        }
    }
}

impl TrackState {
    pub const fn host(layout: vk::ImageLayout) -> Self {
        Self {
            write_stages: vk::PipelineStageFlags::ALL_COMMANDS,
            write_access: vk::AccessFlags::MEMORY_WRITE,
            ..Self::new(layout)
        }
    }
}

impl Barriers {
    pub fn buffer(&mut self, buffer: vk::Buffer, state: &Cell<TrackState>, next: Usage) {
        let Some(dependency) = advance(state, next, false) else {
            return;
        };

        self.src_stages |= dependency.src_stages;
        self.dst_stages |= next.stages;
        self.buffers.push(
            vk::BufferMemoryBarrier::default()
                .src_access_mask(dependency.src_access)
                .dst_access_mask(next.access)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .buffer(buffer)
                .offset(0)
                .size(vk::WHOLE_SIZE),
        );
    }

    pub fn image(
        &mut self,
        image: vk::Image,
        aspect: vk::ImageAspectFlags,
        state: &Cell<TrackState>,
        next: Usage,
    ) {
        let Some(dependency) = advance(state, next, true) else {
            return;
        };

        self.src_stages |= dependency.src_stages;
        self.dst_stages |= next.stages;
        self.images.push(
            vk::ImageMemoryBarrier::default()
                .src_access_mask(dependency.src_access)
                .dst_access_mask(next.access)
                .old_layout(dependency.old_layout)
                .new_layout(next.layout)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(
                    vk::ImageSubresourceRange::default()
                        .aspect_mask(aspect)
                        .base_mip_level(0)
                        .level_count(vk::REMAINING_MIP_LEVELS)
                        .base_array_layer(0)
                        .layer_count(vk::REMAINING_ARRAY_LAYERS),
                ),
        );
    }

    pub fn is_empty(&self) -> bool {
        self.buffers.is_empty() && self.images.is_empty()
    }

    pub fn record(self, device: &ash::Device, cmd: vk::CommandBuffer) {
        if self.is_empty() {
            return;
        }

        let src = if self.src_stages.is_empty() {
            vk::PipelineStageFlags::TOP_OF_PIPE
        } else {
            self.src_stages
        };

        let dst = if self.dst_stages.is_empty() {
            vk::PipelineStageFlags::BOTTOM_OF_PIPE
        } else {
            self.dst_stages
        };

        unsafe {
            device.cmd_pipeline_barrier(
                cmd,
                src,
                dst,
                vk::DependencyFlags::empty(),
                &[],
                &self.buffers,
                &self.images,
            );
        }
    }
}

fn advance(state: &Cell<TrackState>, next: Usage, track_layout: bool) -> Option<Dependency> {
    let current = state.get();
    let layout_changes = track_layout && current.layout != next.layout;

    let (dependency, updated) = if next.write || layout_changes {
        let dependency = Dependency {
            src_stages: current.write_stages | current.read_stages,
            src_access: current.write_access,
            old_layout: current.layout,
        };

        let updated = TrackState {
            layout: if track_layout {
                next.layout
            } else {
                current.layout
            },
            write_stages: next.stages,
            write_access: if next.write {
                next.access
            } else {
                vk::AccessFlags::empty()
            },
            synced_stages: if next.write {
                vk::PipelineStageFlags::empty()
            } else {
                next.stages
            },
            read_stages: if next.write {
                vk::PipelineStageFlags::empty()
            } else {
                next.stages
            },
        };

        (Some(dependency), updated)
    } else {
        let unsynced =
            !current.write_stages.is_empty() && !current.synced_stages.contains(next.stages);

        let dependency = unsynced.then_some(Dependency {
            src_stages: current.write_stages,
            src_access: current.write_access,
            old_layout: current.layout,
        });

        let updated = TrackState {
            synced_stages: current.synced_stages | next.stages,
            read_stages: current.read_stages | next.stages,
            ..current
        };

        (dependency, updated)
    };

    state.set(updated);

    dependency
}
