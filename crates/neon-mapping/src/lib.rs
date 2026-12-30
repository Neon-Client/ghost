use std::{ffi::c_void, sync::atomic::AtomicU32};

mod unload;
pub use unload::{FileMapping, UnloadReport, UnloadStatus};

#[cfg(all(feature = "runtime", target_os = "windows"))]
pub mod runtime;

pub const MAGIC: [u8; 8] = [0xc3, 0x0f, 0xf6, 0xd2, 0x27, 0xa9, 0xf2, 0x26];
pub const EXPORTS_MAGIC: [u8; 8] = [0x9a, 0x74, 0x1e, 0xbf, 0x05, 0xd8, 0x63, 0x4c];
pub const VERSION: u32 = 3;
pub const PENDING: u32 = 0;
pub const ACTIVE: u32 = 1;
pub const INACTIVE: u32 = 2;
pub const ADAPTER_CAPACITY: usize = 0xf000;
pub const EXTRA_CAPACITY: usize = 0x10000;
pub const IMPORT_HANDLES_OFFSET: usize = ADAPTER_CAPACITY + 1024;
pub const IMPORT_HANDLE_CAPACITY: usize =
    (EXTRA_CAPACITY - IMPORT_HANDLES_OFFSET) / size_of::<u64>();

#[repr(C)]
pub struct TlsConfig {
    pub magic: [u8; 8],
    pub version: u32,
    pub status: AtomicU32,
    pub image_base: u64,
    pub template_address: u64,
    pub template_size: u64,
    pub zero_fill: u64,
    pub alignment: u64,
    pub callbacks: u64,
    pub entry_point: u64,
    pub image_size: u64,
    pub function_table: u64,
    pub adapter_table: u64,
    pub import_handles: u64,
    pub import_count: u64,
    pub fls_alloc: u64,
    pub fls_free: u64,
    pub fls_get_value: u64,
    pub fls_set_value: u64,
    pub get_process_heap: u64,
    pub heap_alloc: u64,
    pub heap_free: u64,
    pub get_last_error: u64,
    pub set_last_error: u64,
}

#[repr(C)]
pub struct RuntimeExports {
    pub magic: [u8; 8],
    pub tls_initialize: unsafe extern "system" fn(*mut TlsConfig) -> u32,
    pub tls_array: unsafe extern "system" fn() -> *mut c_void,
}

pub const THROW_FUNCTION_OFFSET: usize = ADAPTER_CAPACITY + size_of::<TlsConfig>();

impl TlsConfig {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = self.magic.to_vec();

        bytes.extend(self.version.to_le_bytes());
        bytes.extend(
            self.status
                .load(std::sync::atomic::Ordering::Relaxed)
                .to_le_bytes(),
        );

        for value in [
            self.image_base,
            self.template_address,
            self.template_size,
            self.zero_fill,
            self.alignment,
            self.callbacks,
            self.entry_point,
            self.image_size,
            self.function_table,
            self.adapter_table,
            self.import_handles,
            self.import_count,
            self.fls_alloc,
            self.fls_free,
            self.fls_get_value,
            self.fls_set_value,
            self.get_process_heap,
            self.heap_alloc,
            self.heap_free,
            self.get_last_error,
            self.set_last_error,
        ] {
            bytes.extend(value.to_le_bytes());
        }

        bytes
    }
}
