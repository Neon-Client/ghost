use std::{
    ffi::c_void,
    mem, ptr,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering, compiler_fence},
};

use windows_sys::Win32::System::{Memory::HEAP_ZERO_MEMORY, Threading::FLS_OUT_OF_INDEXES};

use crate::{ACTIVE, EXTRA_CAPACITY, IMPORT_HANDLE_CAPACITY, MAGIC, TlsConfig, VERSION};

static CONFIG: AtomicPtr<TlsConfig> = AtomicPtr::new(ptr::null_mut());
static SLOT: AtomicU32 = AtomicU32::new(FLS_OUT_OF_INDEXES);

type Callback = unsafe extern "system" fn(*mut c_void, u32, *mut c_void);
type EntryPoint = unsafe extern "system" fn(*mut c_void, u32, *mut c_void) -> i32;

struct BootstrapApi {
    fls_alloc: unsafe extern "system" fn(Option<unsafe extern "system" fn(*const c_void)>) -> u32,
    fls_free: unsafe extern "system" fn(u32) -> i32,
    fls_get_value: unsafe extern "system" fn(u32) -> *mut c_void,
    fls_set_value: unsafe extern "system" fn(u32, *const c_void) -> i32,
    get_process_heap: unsafe extern "system" fn() -> *mut c_void,
    heap_alloc: unsafe extern "system" fn(*mut c_void, u32, usize) -> *mut c_void,
    heap_free: unsafe extern "system" fn(*mut c_void, u32, *const c_void) -> i32,
    get_last_error: unsafe extern "system" fn() -> u32,
    set_last_error: unsafe extern "system" fn(u32),
}

impl BootstrapApi {
    #[inline(always)]
    unsafe fn from_config(config: &TlsConfig) -> Self {
        unsafe {
            Self {
                fls_alloc: mem::transmute::<
                    usize,
                    unsafe extern "system" fn(
                        Option<unsafe extern "system" fn(*const c_void)>,
                    ) -> u32,
                >(config.fls_alloc as usize),
                fls_free: mem::transmute::<usize, unsafe extern "system" fn(u32) -> i32>(
                    config.fls_free as usize,
                ),
                fls_get_value: mem::transmute::<usize, unsafe extern "system" fn(u32) -> *mut c_void>(
                    config.fls_get_value as usize,
                ),
                fls_set_value: mem::transmute::<
                    usize,
                    unsafe extern "system" fn(u32, *const c_void) -> i32,
                >(config.fls_set_value as usize),
                get_process_heap: mem::transmute::<usize, unsafe extern "system" fn() -> *mut c_void>(
                    config.get_process_heap as usize,
                ),
                heap_alloc: mem::transmute::<
                    usize,
                    unsafe extern "system" fn(*mut c_void, u32, usize) -> *mut c_void,
                >(config.heap_alloc as usize),
                heap_free: mem::transmute::<
                    usize,
                    unsafe extern "system" fn(*mut c_void, u32, *const c_void) -> i32,
                >(config.heap_free as usize),
                get_last_error: mem::transmute::<usize, unsafe extern "system" fn() -> u32>(
                    config.get_last_error as usize,
                ),
                set_last_error: mem::transmute::<usize, unsafe extern "system" fn(u32)>(
                    config.set_last_error as usize,
                ),
            }
        }
    }
}

unsafe fn entry_point(config: &TlsConfig, reason: u32) {
    let function = unsafe { mem::transmute::<usize, EntryPoint>(config.entry_point as usize) };

    unsafe { function(config.image_base as *mut c_void, reason, ptr::null_mut()) };
}

unsafe fn callbacks(config: &TlsConfig, reason: u32) {
    let mut address = config.callbacks as *const usize;

    if address.is_null() {
        return;
    }

    loop {
        let function = unsafe { *address };

        if function == 0 {
            return;
        }

        let callback = unsafe { mem::transmute::<usize, Callback>(function) };

        unsafe { callback(config.image_base as *mut c_void, reason, ptr::null_mut()) };
        address = unsafe { address.add(1) };
    }
}

unsafe extern "system" fn destroy(value: *const c_void) {
    let value = value.cast_mut();
    let config = CONFIG.load(Ordering::Acquire);

    if config.is_null() {
        return;
    }

    let api = unsafe { BootstrapApi::from_config(&*config) };

    {
        unsafe { (api.fls_set_value)(SLOT.load(Ordering::Acquire), value) };
        unsafe { entry_point(&*config, 3) };
        unsafe { callbacks(&*config, 3) };
        unsafe { (api.fls_set_value)(SLOT.load(Ordering::Acquire), ptr::null_mut()) };
        unsafe { erase(value.cast(), allocation_size(&*config)) };
    }

    unsafe { (api.heap_free)((api.get_process_heap)(), 0, value) };
}

pub unsafe fn initialize(config: *mut TlsConfig) -> u32 {
    if config.is_null() || unsafe { (*config).magic != MAGIC || (*config).version != VERSION } {
        return 0;
    }

    if unsafe { (*config).import_count } > IMPORT_HANDLE_CAPACITY as u64 {
        return 0;
    }

    let bootstrap = unsafe { &*config };

    if [
        bootstrap.fls_alloc,
        bootstrap.fls_free,
        bootstrap.fls_get_value,
        bootstrap.fls_set_value,
        bootstrap.get_process_heap,
        bootstrap.heap_alloc,
        bootstrap.heap_free,
        bootstrap.get_last_error,
        bootstrap.set_last_error,
    ]
    .contains(&0)
    {
        return 0;
    }

    let api = unsafe { BootstrapApi::from_config(bootstrap) };

    let slot = unsafe { (api.fls_alloc)(Some(destroy)) };

    if slot == FLS_OUT_OF_INDEXES {
        return 0;
    }

    SLOT.store(slot, Ordering::Release);
    CONFIG.store(config, Ordering::Release);

    if unsafe { allocate(false) }.is_null() {
        CONFIG.store(ptr::null_mut(), Ordering::Release);
        SLOT.store(FLS_OUT_OF_INDEXES, Ordering::Release);
        unsafe { (api.fls_free)(slot) };
        return 0;
    }

    unsafe { callbacks(&*config, 1) };
    1
}

unsafe fn allocate(notify: bool) -> *mut c_void {
    let config = CONFIG.load(Ordering::Acquire);

    if config.is_null() {
        return ptr::null_mut();
    }

    let config = unsafe { &*config };
    let api = unsafe { BootstrapApi::from_config(config) };
    let slot = SLOT.load(Ordering::Acquire);

    let existing = unsafe { (api.fls_get_value)(slot) };

    if !existing.is_null() {
        return existing;
    }

    let alignment = config.alignment as usize;
    let allocation = unsafe {
        (api.heap_alloc)(
            (api.get_process_heap)(),
            HEAP_ZERO_MEMORY,
            allocation_size(config),
        )
    };

    if allocation.is_null() {
        return ptr::null_mut();
    }

    let template = ((allocation as usize + 16 + alignment - 1) & !(alignment - 1)) as *mut u8;

    unsafe {
        allocation.cast::<*mut u8>().write(template);

        for offset in 0..config.template_size as usize {
            template.add(offset).write_volatile(
                (config.template_address as *const u8)
                    .add(offset)
                    .read_volatile(),
            );
        }
    }

    if unsafe { (api.fls_set_value)(slot, allocation) } == 0 {
        unsafe { erase(allocation.cast(), allocation_size(config)) };
        unsafe { (api.heap_free)((api.get_process_heap)(), 0, allocation) };
        return ptr::null_mut();
    }

    if notify {
        unsafe { callbacks(config, 2) };
        unsafe { entry_point(config, 2) };
    }

    allocation
}

pub fn tls_array() -> *mut c_void {
    let config = CONFIG.load(Ordering::Acquire);

    if config.is_null() {
        std::process::abort();
    }

    let api = unsafe { BootstrapApi::from_config(&*config) };
    let error = unsafe { (api.get_last_error)() };
    let allocation = unsafe { allocate(true) };

    if allocation.is_null() {
        std::process::abort();
    }

    unsafe { (api.set_last_error)(error) };
    allocation
}

pub fn activate() -> bool {
    let config = CONFIG.load(Ordering::Acquire);

    if config.is_null() {
        return false;
    }

    unsafe { (*config).status.store(ACTIVE, Ordering::Release) };
    true
}

pub fn is_active() -> bool {
    let config = CONFIG.load(Ordering::Acquire);

    if config.is_null() {
        return false;
    }

    let config = unsafe { &*config };

    config.magic == MAGIC
        && config.version == VERSION
        && config.status.load(Ordering::Acquire) == ACTIVE
}

#[derive(Clone, Copy)]
pub struct MappedImage {
    pub base: *mut c_void,
    pub size: usize,
    pub function_table: u64,
    pub adapter_table: u64,
    pub import_handles: *const u64,
    pub import_count: usize,
}

pub fn mapped_image() -> Option<MappedImage> {
    let config = CONFIG.load(Ordering::Acquire);

    if config.is_null() {
        return None;
    }

    let config = unsafe { &*config };

    Some(MappedImage {
        base: config.image_base as *mut c_void,
        size: config.image_size as usize + EXTRA_CAPACITY,
        function_table: config.function_table,
        adapter_table: config.adapter_table,
        import_handles: config.import_handles as *const u64,
        import_count: config.import_count as usize,
    })
}

pub extern "system" fn detach() -> i32 {
    let config = CONFIG.load(Ordering::Acquire);

    if config.is_null() {
        return 0;
    }

    let api = unsafe { BootstrapApi::from_config(&*config) };

    if unsafe { (api.fls_free)(SLOT.load(Ordering::Acquire)) } == 0 {
        return 0;
    }

    unsafe {
        entry_point(&*config, 0);
        callbacks(&*config, 0);
    }

    CONFIG.store(ptr::null_mut(), Ordering::Release);
    SLOT.store(FLS_OUT_OF_INDEXES, Ordering::Release);
    1
}

fn allocation_size(config: &TlsConfig) -> usize {
    (config.template_size + config.zero_fill).max(1) as usize + config.alignment as usize + 16
}

unsafe fn erase(data: *mut u8, size: usize) {
    for offset in 0..size {
        unsafe { data.add(offset).write_volatile(0) };
    }

    compiler_fence(Ordering::SeqCst);
}
