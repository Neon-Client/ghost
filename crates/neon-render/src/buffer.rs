use std::{
    cell::Cell,
    fmt,
    ops::{Deref, DerefMut},
    ptr::NonNull,
};

use bitflags::bitflags;

use crate::{
    backend::Backend,
    error::{Error, Label, ResourceError, check_range},
};

bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct BufferUsage: u32 {
        const MAP_READ = 1 << 0;
        const MAP_WRITE = 1 << 1;
        const COPY_SRC = 1 << 2;
        const COPY_DST = 1 << 3;
        const VERTEX = 1 << 4;
        const INDEX = 1 << 5;
        const UNIFORM = 1 << 6;
        const STORAGE = 1 << 7;
        const INDIRECT = 1 << 8;
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum MapMode {
    Read,
    Write,
    ReadWrite,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferDescriptor<'a> {
    pub label: Option<&'a str>,
    pub size: u64,
    pub usage: BufferUsage,
}

#[derive(Debug)]
pub struct Buffer<B: Backend> {
    raw: B::Buffer,
    label: Label,
    size: u64,
    usage: BufferUsage,
    mapped: Cell<bool>,
}

pub struct BufferSlice<'a, B: Backend> {
    buffer: &'a Buffer<B>,
    offset: u64,
    size: u64,
}

pub struct MappedRange<'a, B: Backend> {
    buffer: &'a Buffer<B>,
    ptr: NonNull<u8>,
    len: usize,
    mode: MapMode,
}

impl MapMode {
    pub const fn required_usage(self) -> BufferUsage {
        match self {
            Self::Read => BufferUsage::MAP_READ,
            Self::Write => BufferUsage::MAP_WRITE,
            Self::ReadWrite => BufferUsage::MAP_READ.union(BufferUsage::MAP_WRITE),
        }
    }
}

impl<B: Backend> Buffer<B> {
    pub(crate) fn new(raw: B::Buffer, descriptor: &BufferDescriptor<'_>) -> Self {
        Self {
            raw,
            label: descriptor.label.map(str::to_owned),
            size: descriptor.size,
            usage: descriptor.usage,
            mapped: Cell::new(false),
        }
    }

    pub fn raw(&self) -> &B::Buffer {
        &self.raw
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn usage(&self) -> BufferUsage {
        self.usage
    }

    pub fn is_mapped(&self) -> bool {
        self.mapped.get()
    }

    pub(crate) fn require_usage(&self, required: BufferUsage) -> Result<(), Error<B>> {
        if self.usage.contains(required) {
            return Ok(());
        }

        Err(ResourceError::MissingUsage {
            required,
            label: self.label.clone(),
        }
        .into())
    }

    pub(crate) fn require_unmapped(&self) -> Result<(), Error<B>> {
        if !self.is_mapped() {
            return Ok(());
        }

        Err(ResourceError::BufferMapped {
            label: self.label.clone(),
        }
        .into())
    }

    pub(crate) fn require_gpu_use(&self, required: BufferUsage) -> Result<(), Error<B>> {
        self.require_unmapped()?;

        self.require_usage(required)
    }

    pub fn map(&self, mode: MapMode) -> Result<MappedRange<'_, B>, Error<B>> {
        self.map_range(0, self.size, mode)
    }

    pub fn map_range(
        &self,
        offset: u64,
        size: u64,
        mode: MapMode,
    ) -> Result<MappedRange<'_, B>, Error<B>> {
        self.require_unmapped()?;

        if size == 0 {
            return Err(ResourceError::ZeroSize {
                label: self.label.clone(),
            }
            .into());
        }

        check_range(offset, size, self.size)?;
        self.require_usage(mode.required_usage())?;

        let len = usize::try_from(size).map_err(|_| ResourceError::OutOfBounds {
            offset,
            len: size,
            size: self.size,
        })?;

        let ptr = B::map_buffer(&self.raw, offset, size, mode).map_err(Error::Backend)?;

        self.mapped.set(true);

        Ok(MappedRange {
            buffer: self,
            ptr,
            len,
            mode,
        })
    }

    pub fn whole(&self) -> BufferSlice<'_, B> {
        BufferSlice {
            buffer: self,
            offset: 0,
            size: self.size,
        }
    }

    pub fn slice(&self, offset: u64, size: u64) -> Result<BufferSlice<'_, B>, Error<B>> {
        if size == 0 {
            return Err(ResourceError::ZeroSize {
                label: self.label.clone(),
            }
            .into());
        }

        check_range(offset, size, self.size)?;

        Ok(BufferSlice {
            buffer: self,
            offset,
            size,
        })
    }
}

impl<B: Backend> Clone for BufferSlice<'_, B> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<B: Backend> Copy for BufferSlice<'_, B> {}

impl<B: Backend> fmt::Debug for BufferSlice<'_, B> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BufferSlice")
            .field("buffer", &self.buffer.label)
            .field("offset", &self.offset)
            .field("size", &self.size)
            .finish()
    }
}

impl<'a, B: Backend> BufferSlice<'a, B> {
    pub fn buffer(&self) -> &'a Buffer<B> {
        self.buffer
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn size(&self) -> u64 {
        self.size
    }
}

impl<B: Backend> MappedRange<'_, B> {
    pub fn mode(&self) -> MapMode {
        self.mode
    }

    pub fn unmap(self) {}
}

impl<B: Backend> fmt::Debug for MappedRange<'_, B> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MappedRange")
            .field("buffer", &self.buffer.label)
            .field("len", &self.len)
            .field("mode", &self.mode)
            .finish()
    }
}

impl<B: Backend> Deref for MappedRange<'_, B> {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
}

impl<B: Backend> DerefMut for MappedRange<'_, B> {
    fn deref_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }
}

impl<B: Backend> Drop for MappedRange<'_, B> {
    fn drop(&mut self) {
        B::unmap_buffer(&self.buffer.raw);
        self.buffer.mapped.set(false);
    }
}
