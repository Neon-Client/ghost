use std::{
    arch::global_asm,
    ffi::c_void,
    fs::File,
    io, mem,
    os::fd::{FromRawFd, IntoRawFd},
    ptr,
};

use neon_mapping::{UnloadReport, UnloadStatus};

use super::{UnloadError, check, delete_owned_keys};
use crate::memory::State;

#[repr(C)]
struct Context {
    state: *mut State,
    thread: libc::pthread_t,
    handle: *mut c_void,
    join: usize,
    cleanup: usize,
    close: usize,
    locate: usize,
    release: usize,
    unmap: usize,
    code: *mut c_void,
    code_size: usize,
    probe: *const c_void,
    info: libc::Dl_info,
    report_file: i64,
    report: UnloadReport,
    write_report: usize,
    close_file: usize,
}

global_asm!(
    // This runs from a private copy outside the library, so it only calls through pointers in Context
    ".pushsection .text.neon_reaper_start,\"ax\",@progbits",
    ".hidden neon_reaper_start",
    ".hidden neon_reaper_end",
    ".global neon_reaper_start",
    ".global neon_reaper_end",
    "neon_reaper_start:",
    // Save the callee saved registers
    "push rbp",
    "push rbx",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "sub rsp, 8", // align the stack to 16
    // r12 = context for the rest of the reaper
    "mov r12, rdi",
    // pthread_join(thread, null), so the worker has left our code
    "mov rdi, [r12 + {thread}]",
    "xor esi, esi",
    "call [r12 + {join}]",
    "test eax, eax",
    "jnz 8f",
    // The failure status is set before each step, so any bail out already reports the right one
    "mov dword ptr [r12 + {report_status}], {tls_failed}",
    // delete_owned_keys(), so no thread calls a destructor in the unloaded library
    "call [r12 + {cleanup}]",
    "test eax, eax",
    "jnz 8f",
    "mov dword ptr [r12 + {report_status}], {close_failed}",
    // dlclose(handle) for the reference schedule() took
    "mov rdi, [r12 + {handle}]",
    "call [r12 + {close}]",
    "test eax, eax",
    "jnz 8f",
    // dlclose(handle) again for the reference the loader took
    "mov rdi, [r12 + {handle}]",
    "call [r12 + {close}]",
    "test eax, eax",
    "jnz 8f",
    "mov dword ptr [r12 + {report_status}], {image_retained}",
    // dladdr(probe, &info), success means the library is still loaded
    "mov rdi, [r12 + {probe}]",
    "lea rsi, [r12 + {info}]",
    "call [r12 + {locate}]",
    "test eax, eax",
    "jnz 8f",
    // Walk the allocator list to wipe and free every allocation still alive
    "mov r13, [r12 + {state}]",
    "test r13, r13",
    "jz 6f",
    "mov r14, [r13]",
    "2:", // next allocation
    "test r14, r14",
    "jz 4f",
    // r15 = allocation.next, read before the wipe
    "mov r15, [r14]",
    "mov rcx, [r14 + {allocation_size}]",
    // Zero the allocation
    "mov rdi, r14",
    "xor eax, eax",
    "rep stosb",
    // free(allocation)
    "mov rdi, r14",
    "call [r12 + {release}]",
    "mov r14, r15",
    "jmp 2b",
    "4:", // list is empty
    // Zero and free the allocator state itself
    "mov rdi, r13",
    "mov ecx, {state_size}",
    "xor eax, eax",
    "rep stosb",
    "mov rdi, r13",
    "call [r12 + {release}]",
    "6:", // everything is gone
    "mov dword ptr [r12 + {report_status}], {complete}",
    "xor eax, eax",
    "8:", // store the result of the last call, 0 on success
    "mov [r12 + {native_code}], eax",
    "5:",
    // pwrite(report_file, &report, size, 0) if there is a report file
    "mov rdi, [r12 + {report_file}]",
    "cmp edi, -1",
    "je 7f",
    "lea rsi, [r12 + {report}]",
    "mov edx, {report_size}",
    "xor ecx, ecx",
    "call [r12 + {write_report}]",
    // close(report_file)
    "mov rdi, [r12 + {report_file}]",
    "call [r12 + {close_file}]",
    "7:", // remove the reaper itself
    // Keep what the last two calls need in registers, since the context is wiped next
    "mov rbx, [r12 + {code}]",
    "mov rbp, [r12 + {code_size}]",
    "mov r14, [r12 + {unmap}]",
    "mov r15, [r12 + {release}]",
    // Zero the context
    "mov rdi, r12",
    "mov ecx, {context_size}",
    "xor eax, eax",
    "rep stosb",
    // free(context)
    "mov rdi, r12",
    "call r15",
    // munmap(code, code_size)
    "mov rdi, rbx",
    "mov rsi, rbp",
    "mov rax, r14",
    "add rsp, 8",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rbx",
    "pop rbp",
    // Jump instead of call, so munmap returns to the thread start and not to the unmapped code
    "jmp rax",
    "neon_reaper_end:",
    ".popsection",
    state = const mem::offset_of!(Context, state),
    thread = const mem::offset_of!(Context, thread),
    handle = const mem::offset_of!(Context, handle),
    join = const mem::offset_of!(Context, join),
    cleanup = const mem::offset_of!(Context, cleanup),
    close = const mem::offset_of!(Context, close),
    locate = const mem::offset_of!(Context, locate),
    release = const mem::offset_of!(Context, release),
    unmap = const mem::offset_of!(Context, unmap),
    code = const mem::offset_of!(Context, code),
    code_size = const mem::offset_of!(Context, code_size),
    probe = const mem::offset_of!(Context, probe),
    info = const mem::offset_of!(Context, info),
    report_file = const mem::offset_of!(Context, report_file),
    report = const mem::offset_of!(Context, report),
    report_status = const mem::offset_of!(Context, report) + mem::offset_of!(UnloadReport, status),
    native_code = const mem::offset_of!(Context, report) + mem::offset_of!(UnloadReport, native_code),
    write_report = const mem::offset_of!(Context, write_report),
    close_file = const mem::offset_of!(Context, close_file),
    report_size = const UnloadReport::SIZE,
    tls_failed = const UnloadStatus::TlsCleanupFailed as u32,
    close_failed = const UnloadStatus::LibraryCloseFailed as u32,
    image_retained = const UnloadStatus::ImageRetained as u32,
    complete = const UnloadStatus::Complete as u32,
    state_size = const size_of::<State>(),
    allocation_size = const crate::memory::ALLOCATION_SIZE_OFFSET,
    context_size = const size_of::<Context>(),
);

unsafe extern "C" {
    #[link_name = "neon_reaper_start"]
    static REAPER_START: u8;

    #[link_name = "neon_reaper_end"]
    static REAPER_END: u8;
}

pub(super) fn schedule(handle: *mut c_void) -> Result<(), UnloadError> {
    let (code, size) = allocate_code()?;

    let result = unsafe { start(code, size, handle) };

    if result.is_err() {
        unsafe { libc::munmap(code, size) };
    }

    result
}

fn allocate_code() -> Result<(*mut c_void, usize), UnloadError> {
    let size = ptr::addr_of!(REAPER_END) as usize - ptr::addr_of!(REAPER_START) as usize;
    let code = unsafe {
        libc::mmap(
            ptr::null_mut(),
            size,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };

    if code == libc::MAP_FAILED {
        return Err(UnloadError::CodeAllocation(io::Error::last_os_error()));
    }

    unsafe { ptr::copy_nonoverlapping(ptr::addr_of!(REAPER_START), code.cast(), size) };

    if unsafe { libc::mprotect(code, size, libc::PROT_READ | libc::PROT_EXEC) } != 0 {
        let error = io::Error::last_os_error();

        unsafe { libc::munmap(code, size) };
        return Err(UnloadError::CodeProtection(error));
    }

    Ok((code, size))
}

unsafe fn start(code: *mut c_void, size: usize, handle: *mut c_void) -> Result<(), UnloadError> {
    let context = unsafe { libc::calloc(1, size_of::<Context>()).cast::<Context>() };

    if context.is_null() {
        return Err(UnloadError::ContextAllocation);
    }

    let report = match super::super::take_report() {
        Ok(report) => report,

        Err(error) => {
            unsafe { libc::free(context.cast()) };
            return Err(error.into());
        }
    };
    let (report_file, mut report) = report
        .map_or((-1, UnloadReport::new(0, 0)), |(file, report)| {
            (file.into_raw_fd() as i64, report)
        });

    report.status = UnloadStatus::WorkerWaitFailed;

    unsafe {
        context.write(Context {
            state: crate::ALLOCATOR.state(),
            thread: libc::pthread_self(),
            handle,
            join: libc::pthread_join as *const () as usize,
            cleanup: delete_owned_keys as *const () as usize,
            close: libc::dlclose as *const () as usize,
            locate: libc::dladdr as *const () as usize,
            release: libc::free as *const () as usize,
            unmap: libc::munmap as *const () as usize,
            code,
            code_size: size,
            probe: super::schedule as *const c_void,
            info: mem::zeroed(),
            report_file,
            report,
            write_report: libc::pwrite as *const () as usize,
            close_file: libc::close as *const () as usize,
        });
    }

    let result = unsafe { spawn_detached(code, context.cast()) };

    if result.is_err() {
        if report_file >= 0 {
            super::super::restore_report(unsafe { File::from_raw_fd(report_file as i32) }, report);
        }
        unsafe {
            crate::memory::erase(context.cast(), size_of::<Context>());
            libc::free(context.cast());
        }
    }

    result
}

unsafe fn spawn_detached(code: *mut c_void, context: *mut c_void) -> Result<(), UnloadError> {
    let mut attributes = mem::MaybeUninit::uninit();

    check(unsafe { libc::pthread_attr_init(attributes.as_mut_ptr()) })
        .map_err(UnloadError::ThreadAttributes)?;

    let mut attributes = unsafe { attributes.assume_init() };

    let result = check(unsafe {
        libc::pthread_attr_setdetachstate(&mut attributes, libc::PTHREAD_CREATE_DETACHED)
    })
    .map_err(UnloadError::Detach)
    .and_then(|()| {
        let mut thread = mem::MaybeUninit::uninit();
        let entry = unsafe {
            mem::transmute::<*mut c_void, extern "C" fn(*mut c_void) -> *mut c_void>(code)
        };

        check(unsafe { libc::pthread_create(thread.as_mut_ptr(), &attributes, entry, context) })
            .map_err(UnloadError::Spawn)
    });

    unsafe { libc::pthread_attr_destroy(&mut attributes) };

    result
}
