use std::{
    arch::global_asm,
    ffi::{CStr, c_void},
    fs::File,
    io, mem,
    os::windows::io::{FromRawHandle, IntoRawHandle},
    ptr,
};

use neon_mapping::{IMPORT_HANDLE_CAPACITY, UnloadReport, UnloadStatus, runtime::MappedImage};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HMODULE},
    System::{
        Diagnostics::Debug::FlushInstructionCache,
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        Memory::{
            GetProcessHeap, HEAP_ZERO_MEMORY, HeapAlloc, HeapFree, MEM_COMMIT, MEM_RELEASE,
            MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc, VirtualFree,
            VirtualProtect,
        },
        Threading::{
            CreateThread, GetCurrentProcess, GetCurrentThreadId, OpenThread, THREAD_SYNCHRONIZE,
        },
    },
};

use super::UnloadError;
use crate::memory::State;

#[repr(C)]
struct Context {
    state: *mut State,
    thread: HANDLE,
    cleanup: usize,
    module: HMODULE,
    image_size: usize,
    function_table: u64,
    adapter_table: u64,
    wait: usize,
    close_handle: usize,
    free_library: usize,
    locate: usize,
    delete_table: usize,
    protect: usize,
    release: usize,
    heap: HANDLE,
    unmap: usize,
    code: *mut c_void,
    located: HMODULE,
    old_protection: u32,
    import_count: usize,
    imports: [usize; IMPORT_HANDLE_CAPACITY],
    report_file: HANDLE,
    report: UnloadReport,
    write_report: usize,
    last_error: usize,
    written: u32,
}

global_asm!(
    // This runs from a private copy outside the image, so it only calls through pointers in Context
    ".section .text$neon_reaper_start,\"xr\"",
    ".global neon_reaper_start",
    ".global neon_reaper_end",
    "neon_reaper_start:",
    // Save the callee saved registers
    "push rbp",
    "push rbx",
    "push rsi",
    "push rdi",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "sub rsp, 40", // 32 bytes of shadow space plus 8 for the fifth argument
    // r12 = context for the rest of the reaper
    "mov r12, rcx",
    // WaitForSingleObject(thread, INFINITE), so the worker has left our code
    "mov rcx, [r12 + {thread}]",
    "mov edx, -1",
    "call [r12 + {wait}]",
    "mov r13d, eax",
    // CloseHandle(thread)
    "mov rcx, [r12 + {thread}]",
    "call [r12 + {close_handle}]",
    "test r13d, r13d",
    "jnz 10f", // anything but WAIT_OBJECT_0 is a failure
    // A nonzero image size means our loader mapped the DLL, otherwise it came from LoadLibrary
    "cmp qword ptr [r12 + {image_size}], 0",
    "jnz 2f",
    // The failure status is set before each step, so any bail out already reports the right one
    "mov dword ptr [r12 + {report_status}], {close_failed}",
    // FreeLibrary(module)
    "mov rcx, [r12 + {module}]",
    "call [r12 + {free_library}]",
    "test eax, eax",
    "jz 10f",
    "mov dword ptr [r12 + {report_status}], {image_retained}",
    // GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, module, &located), success means it is still loaded
    "mov ecx, 6",
    "mov rdx, [r12 + {module}]",
    "lea r8, [r12 + {located}]",
    "call [r12 + {locate}]",
    "test eax, eax",
    "jnz 11f",
    "jmp 4f",
    "2:", // manually mapped image
    "mov dword ptr [r12 + {report_status}], {tls_failed}",
    // Free the thread locals and run DllMain(DLL_PROCESS_DETACH)
    "call [r12 + {cleanup}]",
    "test eax, eax",
    "jz 10f",
    "mov dword ptr [r12 + {report_status}], {table_failed}",
    // RtlDeleteFunctionTable(function_table)
    "mov rcx, [r12 + {function_table}]",
    "test rcx, rcx",
    "jz 3f",
    "call [r12 + {delete_table}]",
    "test al, al",
    "jz 10f",
    "3:",
    // RtlDeleteFunctionTable(adapter_table)
    "mov rcx, [r12 + {adapter_table}]",
    "test rcx, rcx",
    "jz 9f",
    "call [r12 + {delete_table}]",
    "test al, al",
    "jz 10f",
    "9:",
    "mov dword ptr [r12 + {report_status}], {protect_failed}",
    // VirtualProtect(module, image_size, PAGE_READWRITE, &old_protection), so it can be wiped
    "mov rcx, [r12 + {module}]",
    "mov rdx, [r12 + {image_size}]",
    "mov r8d, 4",
    "lea r9, [r12 + {old_protection}]",
    "call [r12 + {protect}]",
    "test eax, eax",
    "jz 10f",
    "4:", // wipe the heap
    // Walk the allocator list to wipe and free every allocation still alive
    "mov r13, [r12 + {state}]",
    "test r13, r13",
    "jz 7f",
    "mov r14, [r13]",
    "5:", // next allocation
    "test r14, r14",
    "jz 6f",
    // r15 = allocation.next, read before the wipe
    "mov r15, [r14]",
    "mov rcx, [r14 + {allocation_size}]",
    // Zero the allocation
    "mov rdi, r14",
    "xor eax, eax",
    "rep stosb",
    // HeapFree(heap, 0, allocation)
    "mov rcx, [r12 + {heap}]",
    "xor edx, edx",
    "mov r8, r14",
    "call [r12 + {release}]",
    "mov r14, r15",
    "jmp 5b",
    "6:", // list is empty
    // Zero and free the allocator state itself
    "mov rdi, r13",
    "mov ecx, {state_size}",
    "xor eax, eax",
    "rep stosb",
    "mov rcx, [r12 + {heap}]",
    "xor edx, edx",
    "mov r8, r13",
    "call [r12 + {release}]",
    "7:", // release the image
    "mov dword ptr [r12 + {report_status}], {image_failed}",
    // Zero the mapped image, or skip it if FreeLibrary already removed it
    "mov rcx, [r12 + {image_size}]",
    "test rcx, rcx",
    "jz 12f",
    "mov rdi, [r12 + {module}]",
    "xor eax, eax",
    "rep stosb",
    // VirtualFree(module, 0, MEM_RELEASE)
    "mov rcx, [r12 + {module}]",
    "xor edx, edx",
    "mov r8d, 0x8000",
    "call [r12 + {unmap}]",
    "test eax, eax",
    "jz 10f",
    "12:", // image is gone
    "mov dword ptr [r12 + {report_status}], {complete}",
    // Free the libraries the loader opened for our imports, last one first
    "mov r13, [r12 + {import_count}]",
    "13:", // next import
    "test r13, r13",
    "jz 8f",
    "dec r13",
    "lea r14, [r12 + {imports}]",
    "mov rcx, [r14 + r13 * 8]",
    "test rcx, rcx",
    "jz 13b",
    "call [r12 + {free_library}]",
    "test eax, eax",
    "jnz 13b",
    "mov dword ptr [r12 + {report_status}], {import_failed}",
    "call [r12 + {last_error}]",
    "mov [r12 + {native_code}], eax",
    "jmp 13b",
    "10:", // failure
    // Failure, store GetLastError() in the report
    "call [r12 + {last_error}]",
    "mov [r12 + {native_code}], eax",
    "jmp 8f",
    "11:", // image retained
    // The image is still loaded, which is not a system error
    "mov dword ptr [r12 + {native_code}], 0",
    "8:", // write the report
    // WriteFile(report_file, &report, size, &written, null) if there is a report file
    "mov rcx, [r12 + {report_file}]",
    "test rcx, rcx",
    "jz 14f",
    "lea rdx, [r12 + {report}]",
    "mov r8d, {report_size}",
    "lea r9, [r12 + {written}]",
    "mov qword ptr [rsp + 32], 0", // fifth argument, lpOverlapped
    "call [r12 + {write_report}]",
    "mov rcx, [r12 + {report_file}]",
    "call [r12 + {close_handle}]",
    "14:", // remove the reaper itself
    // Keep what the last two calls need in registers, since the context is wiped next
    "mov rbx, [r12 + {code}]",
    "mov rbp, [r12 + {heap}]",
    "mov r14, [r12 + {unmap}]",
    "mov r15, [r12 + {release}]",
    // Zero the context
    "mov rdi, r12",
    "mov ecx, {context_size}",
    "xor eax, eax",
    "rep stosb",
    // HeapFree(heap, 0, context)
    "mov rcx, rbp",
    "xor edx, edx",
    "mov r8, r12",
    "call r15",
    // VirtualFree(code, 0, MEM_RELEASE)
    "mov rcx, rbx",
    "xor edx, edx",
    "mov r8d, 0x8000",
    "mov rax, r14",
    "add rsp, 40",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rdi",
    "pop rsi",
    "pop rbx",
    "pop rbp",
    // Jump instead of call, so VirtualFree returns to the thread start and not to the freed code
    "jmp rax",
    "neon_reaper_end:",
    state = const mem::offset_of!(Context, state),
    thread = const mem::offset_of!(Context, thread),
    cleanup = const mem::offset_of!(Context, cleanup),
    module = const mem::offset_of!(Context, module),
    image_size = const mem::offset_of!(Context, image_size),
    function_table = const mem::offset_of!(Context, function_table),
    adapter_table = const mem::offset_of!(Context, adapter_table),
    wait = const mem::offset_of!(Context, wait),
    close_handle = const mem::offset_of!(Context, close_handle),
    free_library = const mem::offset_of!(Context, free_library),
    locate = const mem::offset_of!(Context, locate),
    delete_table = const mem::offset_of!(Context, delete_table),
    protect = const mem::offset_of!(Context, protect),
    release = const mem::offset_of!(Context, release),
    heap = const mem::offset_of!(Context, heap),
    unmap = const mem::offset_of!(Context, unmap),
    code = const mem::offset_of!(Context, code),
    located = const mem::offset_of!(Context, located),
    old_protection = const mem::offset_of!(Context, old_protection),
    import_count = const mem::offset_of!(Context, import_count),
    imports = const mem::offset_of!(Context, imports),
    report_file = const mem::offset_of!(Context, report_file),
    report = const mem::offset_of!(Context, report),
    report_status = const mem::offset_of!(Context, report) + mem::offset_of!(UnloadReport, status),
    native_code = const mem::offset_of!(Context, report) + mem::offset_of!(UnloadReport, native_code),
    write_report = const mem::offset_of!(Context, write_report),
    last_error = const mem::offset_of!(Context, last_error),
    written = const mem::offset_of!(Context, written),
    report_size = const UnloadReport::SIZE,
    tls_failed = const UnloadStatus::TlsCleanupFailed as u32,
    close_failed = const UnloadStatus::LibraryCloseFailed as u32,
    image_retained = const UnloadStatus::ImageRetained as u32,
    table_failed = const UnloadStatus::FunctionTableRemovalFailed as u32,
    protect_failed = const UnloadStatus::ImageProtectionFailed as u32,
    image_failed = const UnloadStatus::ImageReleaseFailed as u32,
    import_failed = const UnloadStatus::ImportReleaseFailed as u32,
    complete = const UnloadStatus::Complete as u32,
    state_size = const size_of::<State>(),
    allocation_size = const crate::memory::ALLOCATION_SIZE_OFFSET,
    context_size = const size_of::<Context>(),
);

unsafe extern "system" {
    #[link_name = "neon_reaper_start"]
    static REAPER_START: u8;
    #[link_name = "neon_reaper_end"]
    static REAPER_END: u8;
}

pub(super) fn schedule(module: HMODULE, image: Option<MappedImage>) -> Result<(), UnloadError> {
    let size = ptr::addr_of!(REAPER_END) as usize - ptr::addr_of!(REAPER_START) as usize;
    let code = unsafe { VirtualAlloc(ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };

    if code.is_null() {
        return Err(UnloadError::CodeAllocation(io::Error::last_os_error()));
    }

    let result = unsafe { start(code, size, module, image) };

    if result.is_err() {
        unsafe { VirtualFree(code, 0, MEM_RELEASE) };
    }

    result
}

unsafe fn start(
    code: *mut c_void,
    size: usize,
    module: HMODULE,
    image: Option<MappedImage>,
) -> Result<(), UnloadError> {
    unsafe { ptr::copy_nonoverlapping(ptr::addr_of!(REAPER_START), code.cast(), size) };

    let mut old_protection = 0;

    if unsafe { VirtualProtect(code, size, PAGE_EXECUTE_READ, &mut old_protection) } == 0 {
        return Err(UnloadError::CodeProtection(io::Error::last_os_error()));
    }

    if unsafe { FlushInstructionCache(GetCurrentProcess(), code, size) } == 0 {
        return Err(UnloadError::CodeFlush(io::Error::last_os_error()));
    }

    let wait = resolve(c"WaitForSingleObject")?;
    let close_handle = resolve(c"CloseHandle")?;
    let free_library = resolve(c"FreeLibrary")?;
    let locate = resolve(c"GetModuleHandleExW")?;
    let delete_table = resolve(c"RtlDeleteFunctionTable")?;
    let protect = resolve(c"VirtualProtect")?;
    let release = resolve(c"HeapFree")?;
    let unmap = resolve(c"VirtualFree")?;
    let write_report = resolve(c"WriteFile")?;
    let last_error = resolve(c"GetLastError")?;
    let mut imports = [0; IMPORT_HANDLE_CAPACITY];

    if let Some(image) = image {
        if image.import_count != 0 {
            unsafe {
                ptr::copy_nonoverlapping(
                    image.import_handles.cast::<usize>(),
                    imports.as_mut_ptr(),
                    image.import_count,
                )
            };
        }
    }

    let thread = unsafe { OpenThread(THREAD_SYNCHRONIZE, 0, GetCurrentThreadId()) };

    if thread.is_null() {
        return Err(UnloadError::OpenWorker(io::Error::last_os_error()));
    }

    let heap = unsafe { GetProcessHeap() };
    let context =
        unsafe { HeapAlloc(heap, HEAP_ZERO_MEMORY, size_of::<Context>()).cast::<Context>() };

    if context.is_null() {
        unsafe { CloseHandle(thread) };
        return Err(UnloadError::ContextAllocation);
    }

    let stored_report = match super::super::take_report() {
        Ok(report) => report,

        Err(error) => {
            unsafe {
                CloseHandle(thread);
                HeapFree(heap, 0, context.cast());
            }

            return Err(error.into());
        }
    };
    let (report_file, mut report) = stored_report.map_or(
        (ptr::null_mut(), UnloadReport::new(0, 0)),
        |(file, report)| (file.into_raw_handle(), report),
    );

    report.status = UnloadStatus::WorkerWaitFailed;

    if image.is_none() {
        neon_tls::release();
    }

    unsafe {
        context.write(Context {
            state: crate::ALLOCATOR.state(),
            thread,
            cleanup: cleanup as *const () as usize,
            module,
            image_size: image.map_or(0, |image| image.size),
            function_table: image.map_or(0, |image| image.function_table),
            adapter_table: image.map_or(0, |image| image.adapter_table),
            wait,
            close_handle,
            free_library,
            locate,
            delete_table,
            protect,
            release,
            heap,
            unmap,
            code,
            located: ptr::null_mut(),
            old_protection: 0,
            imports,
            import_count: image.map_or(0, |image| image.import_count),
            report_file,
            report,
            write_report,
            last_error,
            written: 0,
        });
    }

    let entry = unsafe {
        mem::transmute::<*mut c_void, unsafe extern "system" fn(*mut c_void) -> u32>(code)
    };
    let reaper = unsafe {
        CreateThread(
            ptr::null(),
            0,
            Some(entry),
            context.cast(),
            0,
            ptr::null_mut(),
        )
    };

    if reaper.is_null() {
        let error = io::Error::last_os_error();

        if !report_file.is_null() {
            super::super::restore_report(unsafe { File::from_raw_handle(report_file) }, report);
        }

        unsafe {
            CloseHandle(thread);
            crate::memory::erase(context.cast(), size_of::<Context>());
            HeapFree(heap, 0, context.cast());
        }

        return Err(UnloadError::Spawn(error));
    }

    unsafe { CloseHandle(reaper) };

    Ok(())
}

fn resolve(symbol: &'static CStr) -> Result<usize, UnloadError> {
    let module = unsafe { GetModuleHandleW(windows_sys::core::w!("kernel32.dll")) };

    if module.is_null() {
        return Err(UnloadError::SystemModule(io::Error::last_os_error()));
    }

    unsafe { GetProcAddress(module, symbol.as_ptr().cast()) }
        .map(|address| address as *const () as usize)
        .ok_or_else(|| UnloadError::SystemAddress {
            symbol,
            source: io::Error::last_os_error(),
        })
}

extern "system" fn cleanup() -> i32 {
    neon_tls::release();
    neon_mapping::runtime::detach()
}
