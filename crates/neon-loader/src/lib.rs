#[cfg(target_os = "linux")]
mod inject;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod inject;

mod process;
mod release;

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use neon_mapping::{UnloadReport, UnloadStatus};
pub use process::GameVersion;
pub use release::{ReleaseError, download_library};

#[cfg(target_os = "linux")]
const WORKER_THREAD_NAME: &str = "neon";
#[cfg(target_os = "linux")]
const LIBRARY_NAME: &str = "libneon.so";
#[cfg(target_os = "windows")]
const LIBRARY_NAME: &str = "neon.dll";

#[derive(Clone, Debug)]
pub struct MinecraftProcess {
    pub pid: i32,
    pub label: String,
    pub version: Option<GameVersion>,
    pub loaded: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum LoaderError {
    #[error("could not resolve the path of the loader executable")]
    CurrentExe(#[source] std::io::Error),

    #[error("{argument:?} is not a process id")]
    InvalidPid { argument: std::ffi::OsString },

    #[error("failed to initialize system information")]
    SystemInit(#[source] sysinfo::Error),

    #[error("could not write the unload request {path}")]
    RequestUnload {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("neon in pid {pid} did not unload within {seconds} seconds")]
    UnloadTimeout { pid: i32, seconds: u64 },

    #[error("could not read unload status for pid {pid}")]
    ReadUnloadStatus {
        pid: i32,
        #[source]
        source: std::io::Error,
    },

    #[error("unloading pid {pid} stopped at {status} (native code {native_code})")]
    UnloadFailed {
        pid: i32,
        status: UnloadStatus,
        native_code: i32,
    },

    #[error("pid {pid} loaded a different library instance during unloading")]
    UnloadSessionChanged { pid: i32, expected: u64, found: u64 },

    #[cfg(target_os = "linux")]
    #[error("could not read the memory mappings of pid {pid}")]
    ReadMappings {
        pid: i32,
        #[source]
        source: std::io::Error,
    },

    #[cfg(target_os = "linux")]
    #[error("could not read the threads of pid {pid}")]
    ListThreads {
        pid: i32,
        #[source]
        source: std::io::Error,
    },

    #[cfg(target_os = "linux")]
    #[error("could not launch pkexec to set kernel.yama.ptrace_scope=0")]
    PkexecSpawn(#[source] std::io::Error),

    #[cfg(target_os = "linux")]
    #[error("could not set kernel.yama.ptrace_scope=0 (authentication cancelled or failed)")]
    PtraceScopeDenied,

    #[error("no running Minecraft client was found")]
    MinecraftNotFound,

    #[error("pid {pid} is not a running Minecraft client")]
    NotMinecraft { pid: i32 },

    #[error("{label} is not a supported version")]
    UnsupportedVersion { pid: i32, label: String },

    #[error(transparent)]
    Release(#[from] ReleaseError),

    #[error(transparent)]
    Inject(#[from] inject::InjectError),
}

pub fn local_library() -> Result<Option<PathBuf>, LoaderError> {
    let path = std::env::current_exe()
        .map_err(LoaderError::CurrentExe)?
        .with_file_name(LIBRARY_NAME);

    Ok(path.is_file().then_some(path))
}

pub fn list_minecraft() -> Result<Vec<MinecraftProcess>, LoaderError> {
    let infos = process::list_minecraft().map_err(LoaderError::SystemInit)?;

    Ok(infos
        .into_iter()
        .map(|info| {
            let loaded = is_running(info.pid).unwrap_or(false);

            MinecraftProcess {
                pid: info.pid,
                label: info.label,
                version: info.version,
                loaded,
            }
        })
        .collect())
}

pub fn find_minecraft() -> Result<Option<i32>, LoaderError> {
    Ok(process::find_minecraft()
        .map_err(LoaderError::SystemInit)?
        .map(|pid| pid.as_u32() as i32))
}

pub fn load_into(pid: i32, library: &Path) -> Result<usize, LoaderError> {
    let info = process::minecraft_info(pid)
        .map_err(LoaderError::SystemInit)?
        .ok_or(LoaderError::NotMinecraft { pid })?;

    if info.version.is_none() {
        return Err(LoaderError::UnsupportedVersion {
            pid,
            label: info.label,
        });
    }

    #[cfg(target_os = "linux")]
    ensure_ptrace_allowed()?;

    if is_running(pid)? {
        log::info!("Neon is already running in PID {pid}, unloading it first");
        unload_from(pid)?;
    }

    log::info!("Loading {} into PID {pid}", library.display());

    #[cfg(target_os = "linux")]
    let injected = inject::inject(nix::unistd::Pid::from_raw(pid), library);

    #[cfg(target_os = "windows")]
    let injected = inject::inject(pid as u32, library);

    Ok(injected? as usize)
}

#[cfg(target_os = "linux")]
fn ensure_ptrace_allowed() -> Result<(), LoaderError> {
    if unsafe { libc::geteuid() } == 0 {
        return Ok(());
    }

    let Ok(scope) = std::fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope") else {
        return Ok(());
    };

    if scope.trim() == "0" {
        return Ok(());
    }

    log::info!("Requesting Polkit authorization to set kernel.yama.ptrace_scope=0");

    let status = std::process::Command::new("pkexec")
        .args(["sysctl", "-w", "kernel.yama.ptrace_scope=0"])
        .status()
        .map_err(LoaderError::PkexecSpawn)?;

    if !status.success() {
        return Err(LoaderError::PtraceScopeDenied);
    }

    Ok(())
}

#[cfg(target_os = "linux")]
pub fn is_running(pid: i32) -> Result<bool, LoaderError> {
    if let Some(report) = read_unload_report(pid)? {
        let mappings = std::fs::read_to_string(format!("/proc/{pid}/maps"))
            .map_err(|source| LoaderError::ReadMappings { pid, source })?;

        if mappings
            .lines()
            .filter_map(neon_mapping::FileMapping::parse)
            .any(|mapping| mapping.belongs_to(&report))
        {
            return Ok(true);
        }
    }

    let threads = std::fs::read_dir(format!("/proc/{pid}/task"))
        .map_err(|source| LoaderError::ListThreads { pid, source })?;

    Ok(threads.flatten().any(|thread| {
        std::fs::read_to_string(thread.path().join("comm"))
            .is_ok_and(|name| name.trim_end() == WORKER_THREAD_NAME)
    }))
}

#[cfg(target_os = "windows")]
pub fn is_running(pid: i32) -> Result<bool, LoaderError> {
    if let Some(report) = read_unload_report(pid)?
        && inject::is_range_mapped(pid as u32, report.image_base as usize)?
    {
        return Ok(true);
    }

    Ok(inject::is_mapped(pid as u32)?
        || inject::modules(pid as u32)?.iter().any(|module| {
            let name = module.name.to_ascii_lowercase();
            name == "neon.dll" || (name.starts_with("neon-") && name.ends_with(".dll"))
        }))
}

pub fn unload_from(pid: i32) -> Result<(), LoaderError> {
    const TIMEOUT: Duration = Duration::from_secs(10);
    const POLL: Duration = Duration::from_millis(50);

    let request = std::env::temp_dir().join(format!("neon-unload-{pid}"));
    let initial = read_unload_report(pid)?;

    std::fs::write(&request, []).map_err(|source| LoaderError::RequestUnload {
        path: request.clone(),
        source,
    })?;

    let deadline = Instant::now() + TIMEOUT;

    loop {
        let report = read_unload_report(pid)?;

        if let (Some(initial), Some(current)) = (initial, report)
            && initial.nonce != current.nonce
        {
            let _ = std::fs::remove_file(&request);

            return Err(LoaderError::UnloadSessionChanged {
                pid,
                expected: initial.nonce,
                found: current.nonce,
            });
        }

        let expired = Instant::now() >= deadline;

        if let Some(report) = report
            && report.status.failed()
            && (expired
                || initial.is_none_or(|initial| {
                    initial.status != report.status || initial.native_code != report.native_code
                }))
        {
            let _ = std::fs::remove_file(&request);

            return Err(LoaderError::UnloadFailed {
                pid,
                status: report.status,
                native_code: report.native_code,
            });
        }

        if !is_running(pid)? && report.is_none_or(|report| report.status == UnloadStatus::Complete)
        {
            let _ = std::fs::remove_file(&request);
            let _ = std::fs::remove_file(unload_status_path(pid));

            return Ok(());
        }

        if expired {
            let _ = std::fs::remove_file(&request);

            return Err(LoaderError::UnloadTimeout {
                pid,
                seconds: TIMEOUT.as_secs(),
            });
        }

        std::thread::sleep(POLL);
    }
}

fn unload_status_path(pid: i32) -> PathBuf {
    std::env::temp_dir().join(format!("neon-unload-{pid}.status"))
}

fn read_unload_report(pid: i32) -> Result<Option<UnloadReport>, LoaderError> {
    match std::fs::read(unload_status_path(pid)) {
        Ok(bytes) => Ok(UnloadReport::decode(&bytes).filter(|report| {
            report.image_base != 0
                && report.image_size != 0
                && report.image_base.checked_add(report.image_size).is_some()
        })),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(LoaderError::ReadUnloadStatus { pid, source }),
    }
}
