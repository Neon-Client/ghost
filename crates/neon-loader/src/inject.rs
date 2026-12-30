use std::{
    fs::{File, OpenOptions},
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::FileExt,
    },
    path::{Path, PathBuf},
};

use nix::{
    sys::{
        ptrace,
        signal::Signal,
        wait::{WaitPidFlag, WaitStatus, waitpid},
    },
    unistd::Pid,
};

#[derive(Debug, thiserror::Error)]
pub enum InjectError {
    #[error("Could not open the library (L001)")]
    OpenLibrary {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("Could not prepare the library (L002)")]
    CreateMemfd(#[source] io::Error),

    #[error("Could not prepare the library (L003)")]
    PopulateMemfd {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("Required system function is unavailable (L004)")]
    DlopenNotFound,

    #[error("Required system component is unavailable (L005)")]
    LibcNotFound { pid: i32 },

    #[error("Could not check the game (L006)")]
    ReadMaps {
        pid: i32,
        #[source]
        source: io::Error,
    },

    #[error("Could not check the game (L007)")]
    ListThreads {
        pid: i32,
        #[source]
        source: io::Error,
    },

    #[error("Could not access the game (L008)")]
    Seize {
        tid: i32,
        #[source]
        source: nix::Error,
    },

    #[error("Could not pause the game (L009)")]
    Interrupt {
        tid: i32,
        #[source]
        source: nix::Error,
    },

    #[error("Could not pause the game (L010)")]
    WaitThread {
        tid: i32,
        #[source]
        source: nix::Error,
    },

    #[error("Game stopped unexpectedly (L011)")]
    ThreadNotStopped { tid: i32, status: WaitStatus },

    #[error("Could not release the game (L012)")]
    Detach {
        tid: i32,
        #[source]
        source: nix::Error,
    },

    #[error("Could not wait for the game (L013)")]
    Wait {
        pid: i32,
        #[source]
        source: nix::Error,
    },

    #[error("Game stopped unexpectedly (L014)")]
    UnexpectedStop { pid: i32, status: WaitStatus },

    #[error("Could not read the game state (L015)")]
    GetRegs {
        pid: i32,
        #[source]
        source: nix::Error,
    },

    #[error("Could not update the game state (L016)")]
    SetRegs {
        pid: i32,
        #[source]
        source: nix::Error,
    },

    #[error("Could not resume the game (L017)")]
    Cont {
        pid: i32,
        #[source]
        source: nix::Error,
    },

    #[error("Could not access the game (L018)")]
    OpenMem {
        path: String,
        #[source]
        source: io::Error,
    },

    #[error("Could not read game memory (L019)")]
    ReadMem {
        addr: u64,
        len: usize,
        #[source]
        source: io::Error,
    },

    #[error("Could not update game memory (L020)")]
    WriteMem {
        addr: u64,
        len: usize,
        #[source]
        source: io::Error,
    },

    #[error("Could not load the library (L021)")]
    DlopenFailed { pid: i32 },
}

pub fn inject(pid: Pid, lib: &Path) -> Result<u64, InjectError> {
    let raw = pid.as_raw();

    let library = memory_library(lib)?;
    let lib_path = memory_library_path(&library);
    let mut lib_bytes = lib_path.into_os_string().into_encoded_bytes();

    lib_bytes.push(0);

    let target_dlopen = resolve_dlopen(raw)?;

    let threads = list_threads(raw)?;

    let mut seized = Vec::with_capacity(threads.len());

    unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 1, 0, 0, 0) };

    let result =
        freeze(&threads, &mut seized).and_then(|()| run(pid, raw, target_dlopen, &lib_bytes));

    let detach = seized
        .iter()
        .map(|&tid| {
            ptrace::detach(tid, None).map_err(|source| InjectError::Detach {
                tid: tid.as_raw(),
                source,
            })
        })
        .fold(Ok(()), Result::and);

    let handle = result?;

    detach?;
    Ok(handle)
}

fn memory_library(path: &Path) -> Result<File, InjectError> {
    let mut source = File::open(path).map_err(|source| InjectError::OpenLibrary {
        path: path.to_path_buf(),
        source,
    })?;

    let fd = unsafe { libc::memfd_create(c"neon".as_ptr(), libc::MFD_CLOEXEC) };

    if fd == -1 {
        return Err(InjectError::CreateMemfd(io::Error::last_os_error()));
    }

    let mut library = unsafe { File::from_raw_fd(fd) };

    io::copy(&mut source, &mut library).map_err(|source| InjectError::PopulateMemfd {
        path: path.to_path_buf(),
        source,
    })?;

    Ok(library)
}

fn memory_library_path(library: &File) -> PathBuf {
    PathBuf::from(format!(
        "/proc/{}/fd/{}",
        std::process::id(),
        library.as_raw_fd()
    ))
}

fn freeze(threads: &[Pid], seized: &mut Vec<Pid>) -> Result<(), InjectError> {
    for &tid in threads {
        let raw = tid.as_raw();

        ptrace::seize(tid, ptrace::Options::empty())
            .map_err(|source| InjectError::Seize { tid: raw, source })?;
        seized.push(tid);

        ptrace::interrupt(tid).map_err(|source| InjectError::Interrupt { tid: raw, source })?;

        match waitpid(tid, Some(WaitPidFlag::__WALL))
            .map_err(|source| InjectError::WaitThread { tid: raw, source })?
        {
            WaitStatus::Stopped(..) | WaitStatus::PtraceEvent(..) => {}
            status => return Err(InjectError::ThreadNotStopped { tid: raw, status }),
        }
    }

    Ok(())
}

fn list_threads(pid: i32) -> Result<Vec<Pid>, InjectError> {
    let entries = std::fs::read_dir(format!("/proc/{pid}/task"))
        .map_err(|source| InjectError::ListThreads { pid, source })?;

    let mut threads = Vec::new();

    for entry in entries {
        let entry = entry.map_err(|source| InjectError::ListThreads { pid, source })?;

        if let Some(tid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse().ok())
        {
            threads.push(Pid::from_raw(tid));
        }
    }

    Ok(threads)
}

fn run(pid: Pid, raw: i32, target_dlopen: u64, lib_bytes: &[u8]) -> Result<u64, InjectError> {
    const RED_ZONE_SCRATCH: u64 = 512;
    const RETURN_SENTINEL: u64 = 0;

    let saved = ptrace::getregs(pid).map_err(|source| InjectError::GetRegs { pid: raw, source })?;

    let path = format!("/proc/{raw}/mem");
    let mem = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|source| InjectError::OpenMem { path, source })?;

    // Stay below the 128 byte red zone, which the interrupted function may be using
    let string_addr = (saved.rsp - RED_ZONE_SCRATCH) & !0xf;

    write_mem(&mem, string_addr, lib_bytes)?;

    // The ABI expects rsp to be 8 off a 16 byte boundary on function entry
    let return_rsp = ((string_addr - 16) & !0xf) - 8;

    write_mem(&mem, return_rsp, &RETURN_SENTINEL.to_le_bytes())?;

    let mut regs = saved;

    regs.orig_rax = u64::MAX; // stops the kernel from restarting an interrupted syscall
    regs.rsp = return_rsp;
    // Call dlopen(path, RTLD_NOW)
    regs.rip = target_dlopen;
    regs.rdi = string_addr;
    regs.rsi = libc::RTLD_NOW as u64;
    ptrace::setregs(pid, regs).map_err(|source| InjectError::SetRegs { pid: raw, source })?;

    let finished = run_until_return(pid, raw, RETURN_SENTINEL, return_rsp + 8)?;
    let handle = finished.rax;

    ptrace::setregs(pid, saved).map_err(|source| InjectError::SetRegs { pid: raw, source })?;

    if handle == 0 {
        return Err(InjectError::DlopenFailed { pid: raw });
    }

    Ok(handle)
}

fn resolve_dlopen(target: i32) -> Result<u64, InjectError> {
    let local_dlopen = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"dlopen".as_ptr()) };

    if local_dlopen.is_null() {
        return Err(InjectError::DlopenNotFound);
    }

    let local_dlopen = local_dlopen as u64;

    let local_maps = read_maps(std::process::id() as i32)?;
    let libc_path = mapping_path_containing(&local_maps, local_dlopen)
        .ok_or(InjectError::LibcNotFound { pid: target })?;

    let local_base =
        module_base(&local_maps, &libc_path).ok_or(InjectError::LibcNotFound { pid: target })?;
    let dlopen_offset = local_dlopen - local_base;

    let target_maps = read_maps(target)?;
    let target_base =
        module_base(&target_maps, &libc_path).ok_or(InjectError::LibcNotFound { pid: target })?;

    Ok(target_base + dlopen_offset)
}

fn read_maps(pid: i32) -> Result<String, InjectError> {
    std::fs::read_to_string(format!("/proc/{pid}/maps"))
        .map_err(|source| InjectError::ReadMaps { pid, source })
}

fn mapping_path_containing(maps: &str, addr: u64) -> Option<String> {
    for line in maps.lines() {
        let mut fields = line.split_whitespace();

        let (start, end) = fields.next()?.split_once('-')?;
        let start = u64::from_str_radix(start, 16).ok()?;
        let end = u64::from_str_radix(end, 16).ok()?;

        if addr >= start && addr < end {
            let path = fields.last()?;

            if path.starts_with('/') {
                return Some(path.to_string());
            }
        }
    }
    None
}

fn module_base(maps: &str, path: &str) -> Option<u64> {
    maps.lines()
        .filter(|line| line.ends_with(path))
        .filter_map(|line| line.split('-').next())
        .filter_map(|start| u64::from_str_radix(start, 16).ok())
        .min()
}

fn write_mem(mem: &File, addr: u64, data: &[u8]) -> Result<(), InjectError> {
    mem.write_all_at(data, addr)
        .map_err(|source| InjectError::WriteMem {
            addr,
            len: data.len(),
            source,
        })
}

fn run_until_return(
    pid: Pid,
    raw: i32,
    expected_rip: u64,
    expected_rsp: u64,
) -> Result<libc::user_regs_struct, InjectError> {
    let mut forward: Option<Signal> = None;

    loop {
        ptrace::cont(pid, forward).map_err(|source| InjectError::Cont { pid: raw, source })?;
        forward = None;

        match waitpid(pid, None).map_err(|source| InjectError::Wait { pid: raw, source })? {
            WaitStatus::Stopped(_, Signal::SIGSEGV) => {
                let regs = ptrace::getregs(pid)
                    .map_err(|source| InjectError::GetRegs { pid: raw, source })?;

                // dlopen returned to the fake address 0, which faults and hands control back to us
                if regs.rip == expected_rip && regs.rsp == expected_rsp {
                    return Ok(regs);
                }

                forward = Some(Signal::SIGSEGV);
            }

            WaitStatus::Stopped(_, Signal::SIGSTOP) | WaitStatus::PtraceEvent(..) => {}
            WaitStatus::Stopped(_, signal) => forward = Some(signal),
            status => return Err(InjectError::UnexpectedStop { pid: raw, status }),
        }
    }
}
