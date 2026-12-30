use std::{
    ffi::{CStr, c_void},
    io::{self, Read},
    mem::{self, size_of},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    ptr,
};

use neon_mapping::{ACTIVE, ADAPTER_CAPACITY, EXTRA_CAPACITY, MAGIC, PENDING, VERSION};
use windows_sys::Win32::{
    Foundation::{
        ERROR_BAD_LENGTH, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    System::{
        Diagnostics::{
            Debug::{FlushInstructionCache, ReadProcessMemory, WriteProcessMemory},
            ToolHelp::{
                CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW,
                TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
            },
        },
        LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW, GetProcAddress,
        },
        Memory::{
            MEM_COMMIT, MEM_PRIVATE, MEM_RELEASE, MEM_RESERVE, MEMORY_BASIC_INFORMATION,
            PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_NOACCESS,
            PAGE_READONLY, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx, VirtualProtectEx,
            VirtualQueryEx,
        },
        Threading::{
            CreateRemoteThread, GetCurrentProcess, GetExitCodeThread, IsWow64Process, OpenProcess,
            PROCESS_CREATE_THREAD, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION,
            PROCESS_VM_READ, PROCESS_VM_WRITE, WaitForSingleObject,
        },
    },
};

#[path = "windows/code.rs"]
mod code;

#[path = "windows/image.rs"]
mod image;

#[derive(Debug, thiserror::Error)]
pub enum InjectError {
    #[error("Could not read the library (W001)")]
    ReadLibrary {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("Library is too large (W002)")]
    LibrarySize { path: PathBuf },

    #[error("Library is not supported (W003)")]
    ImportCapacity { count: usize, maximum: usize },

    #[error("Could not access the game (W004)")]
    OpenProcess {
        pid: u32,
        #[source]
        source: io::Error,
    },

    #[error("Could not check compatibility (W005)")]
    QueryArchitecture(#[source] io::Error),

    #[error("Game version is not supported (W006)")]
    ArchitectureMismatch { pid: u32 },

    #[error("Could not check the game (W007)")]
    Snapshot {
        pid: u32,
        #[source]
        source: io::Error,
    },

    #[error("Could not check the game (W008)")]
    Enumerate {
        pid: u32,
        #[source]
        source: io::Error,
    },

    #[error("Required system component is unavailable (W009)")]
    Kernel32(#[source] io::Error),

    #[error("Required system function is unavailable (W010)")]
    SystemAddress {
        symbol: &'static CStr,
        #[source]
        source: io::Error,
    },

    #[error("Required system component is unavailable (W011)")]
    SystemModule {
        symbol: &'static CStr,
        #[source]
        source: io::Error,
    },

    #[error("Could not check a system component (W012)")]
    ModuleName(#[source] io::Error),

    #[error("Required game component is unavailable (W013)")]
    RemoteModule { pid: u32, name: String },

    #[error("Not enough memory (W014)")]
    Allocate {
        pid: u32,
        bytes: usize,
        #[source]
        source: io::Error,
    },

    #[error("Could not load the library (W015)")]
    WriteMemory {
        pid: u32,
        address: usize,
        bytes: usize,
        #[source]
        source: io::Error,
    },

    #[error("Could not finish loading the library (W016)")]
    PartialWrite {
        pid: u32,
        written: usize,
        expected: usize,
    },

    #[error("Could not prepare the game (W017)")]
    Protect {
        pid: u32,
        address: usize,
        bytes: usize,
        #[source]
        source: io::Error,
    },

    #[error("Could not prepare the game (W018)")]
    Flush {
        pid: u32,
        #[source]
        source: io::Error,
    },

    #[error("Could not start loading (W019)")]
    CreateThread {
        pid: u32,
        #[source]
        source: io::Error,
    },

    #[error("Could not finish loading (W020)")]
    WaitThread {
        pid: u32,
        status: u32,
        #[source]
        source: io::Error,
    },

    #[error("Loading timed out (W021)")]
    ThreadTimeout { pid: u32 },

    #[error("Could not check the result (W022)")]
    ThreadResult {
        pid: u32,
        #[source]
        source: io::Error,
    },

    #[error("Could not load required components (W023)")]
    Imports { pid: u32, code: u32 },

    #[error("Could not start the library (W024)")]
    Initialize { pid: u32, code: u32 },

    #[error("Library is not supported (W025)")]
    Image(#[from] image::ImageError),
}

pub struct Module {
    pub name: String,
    base: usize,
}

pub fn modules(pid: u32) -> Result<Vec<Module>, InjectError> {
    let snapshot = loop {
        let handle =
            unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) };

        if handle != INVALID_HANDLE_VALUE {
            break unsafe { OwnedHandle::from_raw_handle(handle) };
        }

        let source = io::Error::last_os_error();

        if source.raw_os_error() != Some(ERROR_BAD_LENGTH as i32) {
            return Err(InjectError::Snapshot { pid, source });
        }
    };

    let mut entry: MODULEENTRY32W = unsafe { mem::zeroed() };

    entry.dwSize = size_of::<MODULEENTRY32W>() as u32;

    let mut result = Vec::new();
    let mut found = unsafe { Module32FirstW(snapshot.as_raw_handle(), &mut entry) };

    loop {
        if found == 0 {
            let source = io::Error::last_os_error();

            if source.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                return Ok(result);
            }

            return Err(InjectError::Enumerate { pid, source });
        }

        let name_end = entry
            .szModule
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(entry.szModule.len());

        result.push(Module {
            name: String::from_utf16_lossy(&entry.szModule[..name_end]),
            base: entry.modBaseAddr as usize,
        });

        found = unsafe { Module32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
}

fn resolve_system_api(pid: u32, symbol: &'static CStr) -> Result<usize, InjectError> {
    let kernel32 = unsafe { GetModuleHandleW(windows_sys::core::w!("kernel32.dll")) };

    if kernel32.is_null() {
        return Err(InjectError::Kernel32(io::Error::last_os_error()));
    }

    let address = unsafe { GetProcAddress(kernel32, symbol.as_ptr().cast()) }.ok_or_else(|| {
        InjectError::SystemAddress {
            symbol,
            source: io::Error::last_os_error(),
        }
    })? as *const ();

    let mut module = ptr::null_mut();

    if unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            address.cast(),
            &mut module,
        )
    } == 0
    {
        return Err(InjectError::SystemModule {
            symbol,
            source: io::Error::last_os_error(),
        });
    }

    let mut path = vec![0u16; 32768];

    let length =
        unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;

    if length == 0 {
        return Err(InjectError::ModuleName(io::Error::last_os_error()));
    }

    let path = String::from_utf16_lossy(&path[..length]);
    let name = path.rsplit('\\').next().unwrap_or(&path);
    let remote = modules(pid)?
        .into_iter()
        .find(|module| module.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| InjectError::RemoteModule {
            pid,
            name: name.to_owned(),
        })?;

    Ok(remote.base + (address as usize - module as usize))
}

struct RemoteAllocation<'a> {
    process: &'a OwnedHandle,
    pid: u32,
    address: usize,
    retained: bool,
    import_cleanup: Option<Vec<u8>>,
}

impl<'a> RemoteAllocation<'a> {
    fn new(process: &'a OwnedHandle, pid: u32, bytes: usize) -> Result<Self, InjectError> {
        let address = unsafe {
            VirtualAllocEx(
                process.as_raw_handle(),
                ptr::null(),
                bytes,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        };

        if address.is_null() {
            return Err(InjectError::Allocate {
                pid,
                bytes,
                source: io::Error::last_os_error(),
            });
        }

        Ok(Self {
            process,
            pid,
            address: address as usize,
            retained: false,
            import_cleanup: None,
        })
    }

    fn write(&self, offset: usize, data: &[u8]) -> Result<(), InjectError> {
        if data.is_empty() {
            return Ok(());
        }

        let mut written = 0;
        let address = self.address + offset;

        let success = unsafe {
            WriteProcessMemory(
                self.process.as_raw_handle(),
                address as *mut c_void,
                data.as_ptr().cast(),
                data.len(),
                &mut written,
            )
        };

        if success == 0 {
            return Err(InjectError::WriteMemory {
                pid: self.pid,
                address,
                bytes: data.len(),
                source: io::Error::last_os_error(),
            });
        }

        if written != data.len() {
            return Err(InjectError::PartialWrite {
                pid: self.pid,
                written,
                expected: data.len(),
            });
        }

        Ok(())
    }

    fn protect(&self, offset: usize, bytes: usize, protection: u32) -> Result<(), InjectError> {
        if bytes == 0 {
            return Ok(());
        }

        let mut old = 0;
        let address = self.address + offset;

        let success = unsafe {
            VirtualProtectEx(
                self.process.as_raw_handle(),
                address as *const c_void,
                bytes,
                protection,
                &mut old,
            )
        };

        if success == 0 {
            return Err(InjectError::Protect {
                pid: self.pid,
                address,
                bytes,
                source: io::Error::last_os_error(),
            });
        }

        Ok(())
    }

    fn flush(&self, bytes: usize) -> Result<(), InjectError> {
        if unsafe {
            FlushInstructionCache(
                self.process.as_raw_handle(),
                self.address as *const c_void,
                bytes,
            )
        } == 0
        {
            return Err(InjectError::Flush {
                pid: self.pid,
                source: io::Error::last_os_error(),
            });
        }

        Ok(())
    }

    fn execute(&mut self, bytes: &[u8], entering: bool) -> Result<u32, InjectError> {
        let mut code = Self::new(self.process, self.pid, bytes.len())?;

        code.write(0, bytes)?;
        code.protect(0, bytes.len(), PAGE_EXECUTE_READ)?;
        code.flush(bytes.len())?;

        let start = unsafe {
            mem::transmute::<usize, unsafe extern "system" fn(*mut c_void) -> u32>(code.address)
        };
        let thread = unsafe {
            CreateRemoteThread(
                self.process.as_raw_handle(),
                ptr::null(),
                0,
                Some(start),
                ptr::null(),
                0,
                ptr::null_mut(),
            )
        };

        if thread.is_null() {
            return Err(InjectError::CreateThread {
                pid: self.pid,
                source: io::Error::last_os_error(),
            });
        }

        let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
        let status = unsafe { WaitForSingleObject(thread.as_raw_handle(), 30_000) };

        self.retained |= entering;

        if status != WAIT_OBJECT_0 {
            code.retained = true;
            self.retained = true;

            if status == WAIT_TIMEOUT {
                return Err(InjectError::ThreadTimeout { pid: self.pid });
            }

            return Err(InjectError::WaitThread {
                pid: self.pid,
                status,
                source: io::Error::last_os_error(),
            });
        }

        let mut result = 0;

        if unsafe { GetExitCodeThread(thread.as_raw_handle(), &mut result) } == 0 {
            return Err(InjectError::ThreadResult {
                pid: self.pid,
                source: io::Error::last_os_error(),
            });
        }

        Ok(result)
    }
}

impl Drop for RemoteAllocation<'_> {
    fn drop(&mut self) {
        if !self.retained
            && let Some(cleanup) = self.import_cleanup.take()
        {
            if let Err(error) = self.execute(&cleanup, false) {
                log::error!("Cleanup failed (W026): {error}");
            }
        }

        if !self.retained {
            unsafe {
                VirtualFreeEx(
                    self.process.as_raw_handle(),
                    self.address as *mut c_void,
                    0,
                    MEM_RELEASE,
                )
            };
        }
    }
}

fn open_process(pid: u32, access: u32) -> Result<OwnedHandle, InjectError> {
    let handle = unsafe { OpenProcess(access, 0, pid) };

    if handle.is_null() {
        return Err(InjectError::OpenProcess {
            pid,
            source: io::Error::last_os_error(),
        });
    }

    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

pub fn inject(pid: u32, library: &Path) -> Result<u64, InjectError> {
    let process = open_process(
        pid,
        PROCESS_CREATE_THREAD
            | PROCESS_QUERY_INFORMATION
            | PROCESS_VM_OPERATION
            | PROCESS_VM_READ
            | PROCESS_VM_WRITE,
    )?;
    let mut local_wow64 = 0;
    let mut remote_wow64 = 0;

    if unsafe { IsWow64Process(GetCurrentProcess(), &mut local_wow64) } == 0
        || unsafe { IsWow64Process(process.as_raw_handle(), &mut remote_wow64) } == 0
    {
        return Err(InjectError::QueryArchitecture(io::Error::last_os_error()));
    }

    if local_wow64 != 0 || remote_wow64 != 0 {
        return Err(InjectError::ArchitectureMismatch { pid });
    }

    let read_error = |source| InjectError::ReadLibrary {
        path: library.to_owned(),
        source,
    };
    let file = std::fs::File::open(library).map_err(read_error)?;
    let mut raw = Vec::new();

    file.take(512 * 1024 * 1024 + 1)
        .read_to_end(&mut raw)
        .map_err(read_error)?;

    if raw.len() > 512 * 1024 * 1024 {
        return Err(InjectError::LibrarySize {
            path: library.to_owned(),
        });
    }

    let mut image = image::Image::parse(&raw)?;

    let imports = image.imports()?;

    if imports.len() > neon_mapping::IMPORT_HANDLE_CAPACITY {
        return Err(InjectError::ImportCapacity {
            count: imports.len(),
            maximum: neon_mapping::IMPORT_HANDLE_CAPACITY,
        });
    }

    image.exception_count()?;

    let load = resolve_system_api(pid, c"LoadLibraryA")? as u64;
    let free = resolve_system_api(pid, c"FreeLibrary")? as u64;
    let get = resolve_system_api(pid, c"GetProcAddress")? as u64;
    let add_table = resolve_system_api(pid, c"RtlAddFunctionTable")? as u64;
    let raise_exception = resolve_system_api(pid, c"RaiseException")? as u64;
    let mut allocation = RemoteAllocation::new(&process, pid, image.bytes.len() + EXTRA_CAPACITY)?;

    let base = allocation.address as u64;

    image.relocate(base)?;

    let mut tls = code::prepare_tls(&mut image, base)?;

    tls.config.import_count = imports.len() as u64;
    tls.config.fls_alloc = resolve_system_api(pid, c"FlsAlloc")? as u64;
    tls.config.fls_free = resolve_system_api(pid, c"FlsFree")? as u64;
    tls.config.fls_get_value = resolve_system_api(pid, c"FlsGetValue")? as u64;
    tls.config.fls_set_value = resolve_system_api(pid, c"FlsSetValue")? as u64;
    tls.config.get_process_heap = resolve_system_api(pid, c"GetProcessHeap")? as u64;
    tls.config.heap_alloc = resolve_system_api(pid, c"HeapAlloc")? as u64;
    tls.config.heap_free = resolve_system_api(pid, c"HeapFree")? as u64;
    tls.config.get_last_error = resolve_system_api(pid, c"GetLastError")? as u64;
    tls.config.set_last_error = resolve_system_api(pid, c"SetLastError")? as u64;
    code::prepare_exceptions(&image, &imports, base, raise_exception, &mut tls)?;
    tls.config.adapter_table = if tls.function_count == 0 {
        0
    } else {
        base + image.bytes.len() as u64 + tls.function_table as u64
    };

    let entry = code::entry_code(&image, base, add_table, &tls)?;
    let import_code = code::imports_code(
        &image,
        &imports,
        base,
        load,
        get,
        tls.throw_exception,
        tls.config.import_handles,
        free,
    )?;

    allocation.import_cleanup = Some(code::release_imports_code(
        tls.config.import_handles,
        imports.len(),
        free,
    )?);

    allocation.write(
        image.headers.headers_size,
        &image.bytes[image.headers.headers_size..],
    )?;
    allocation.write(image.bytes.len(), &tls.adapters)?;
    allocation.write(image.bytes.len() + ADAPTER_CAPACITY, &tls.config.encode())?;
    allocation.protect(image.bytes.len(), ADAPTER_CAPACITY, PAGE_EXECUTE_READ)?;

    let result = allocation.execute(&import_code, false)?;

    if result != 1 {
        return Err(InjectError::Imports { pid, code: result });
    }

    for section in &image.headers.sections {
        // IMAGE_SCN_MEM_EXECUTE, IMAGE_SCN_MEM_READ and IMAGE_SCN_MEM_WRITE
        let execute = section.characteristics & 0x20000000 != 0;
        let read = section.characteristics & 0x40000000 != 0;
        let write = section.characteristics & 0x80000000 != 0;

        let protection = match (execute, read, write) {
            (true, _, true) => PAGE_EXECUTE_READWRITE,
            (true, true, false) => PAGE_EXECUTE_READ,
            (true, false, false) => PAGE_EXECUTE,
            (false, _, true) => PAGE_READWRITE,
            (false, true, false) => PAGE_READONLY,
            (false, false, false) => PAGE_NOACCESS,
        };

        allocation.protect(section.rva, section.size, protection)?;
    }

    allocation.flush(image.bytes.len() + tls.adapters.len())?;

    let result = allocation.execute(&entry, true)?;

    if result != 1 {
        return Err(InjectError::Initialize { pid, code: result });
    }

    Ok(base)
}

fn read_memory(process: &OwnedHandle, address: usize, output: &mut [u8]) -> bool {
    let mut received = 0;

    unsafe {
        ReadProcessMemory(
            process.as_raw_handle(),
            address as *const c_void,
            output.as_mut_ptr().cast(),
            output.len(),
            &mut received,
        ) != 0
            && received == output.len()
    }
}

pub fn is_mapped(pid: u32) -> Result<bool, InjectError> {
    let process = open_process(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    let mut address = 0usize;
    let mut region: MEMORY_BASIC_INFORMATION = unsafe { mem::zeroed() };

    while unsafe {
        VirtualQueryEx(
            process.as_raw_handle(),
            address as *const c_void,
            &mut region,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    } != 0
    {
        let base = region.BaseAddress as usize;
        let Some(next) = base
            .checked_add(region.RegionSize)
            .filter(|&next| next > address)
        else {
            break;
        };

        address = next;

        if region.Type != MEM_PRIVATE
            || region.State != MEM_COMMIT
            || region.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0
        {
            continue;
        }

        let allocation_base = region.AllocationBase as usize;
        let image_size = base
            .checked_sub(allocation_base)
            .and_then(|offset| offset.checked_sub(ADAPTER_CAPACITY));
        let mut config = [0u8; size_of::<neon_mapping::TlsConfig>()];

        if !image_size.is_some_and(|size| size != 0 && size <= 512 * 1024 * 1024)
            || !read_memory(&process, base, &mut config)
        {
            continue;
        }

        let status = image::u32_at(&config, 12)?;

        if config[..8] == MAGIC
            && matches!(image::u32_at(&config, 8)?, 1 | 2 | VERSION)
            && image::u64_at(&config, 16)? == allocation_base as u64
            && matches!(status, PENDING | ACTIVE)
        {
            return Ok(true);
        }
    }

    Ok(false)
}

pub fn is_range_mapped(pid: u32, base: usize) -> Result<bool, InjectError> {
    let process = open_process(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    let mut region: MEMORY_BASIC_INFORMATION = unsafe { mem::zeroed() };

    Ok(unsafe {
        VirtualQueryEx(
            process.as_raw_handle(),
            base as *const c_void,
            &mut region,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    } != 0
        && region.State == MEM_COMMIT
        && region.AllocationBase as usize == base)
}
