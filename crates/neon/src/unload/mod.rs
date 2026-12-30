use std::{
    env,
    fs::{File, OpenOptions},
    io::{self, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use neon_mapping::{UnloadReport, UnloadStatus};
use parking_lot::Mutex;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::spawn_worker;
#[cfg(target_os = "windows")]
pub use windows::spawn_worker;

static REQUESTED: AtomicBool = AtomicBool::new(false);
static REPORT: Mutex<Option<(File, UnloadReport)>> = Mutex::new(None);

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("could not locate the loaded image")]
    LocateImage,

    #[error("could not open the unload status file")]
    Open(#[source] io::Error),

    #[error("could not seek in the unload status file")]
    Seek(#[source] io::Error),

    #[error("could not write the unload status file")]
    Write(#[source] io::Error),

    #[cfg(target_os = "linux")]
    #[error("could not read this process's memory mappings")]
    ReadMappings(#[source] io::Error),
}

pub fn initialize_report() -> Result<(), ReportError> {
    #[cfg(target_os = "linux")]
    let range = linux::image_range();

    #[cfg(target_os = "windows")]
    let range = windows::image_range();

    let (base, size) = range.ok_or(ReportError::LocateImage)?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(status_file())
        .map_err(ReportError::Open)?;

    let report = UnloadReport::new(base, size);

    #[cfg(target_os = "linux")]
    let report = {
        let mappings =
            std::fs::read_to_string("/proc/self/maps").map_err(ReportError::ReadMappings)?;
        let mapping = mappings
            .lines()
            .filter_map(neon_mapping::FileMapping::parse)
            .find(|mapping| mapping.start <= base && mapping.end > base && mapping.inode != 0)
            .ok_or(ReportError::LocateImage)?;

        let mut report = report;

        report.image_device = mapping.device;
        report.image_inode = mapping.inode;
        report
    };

    file.write_all(&report.encode())
        .map_err(ReportError::Write)?;
    *REPORT.lock() = Some((file, report));
    Ok(())
}

pub fn status(status: UnloadStatus, native_code: i32) {
    let result = update_status(status, native_code);

    if let Err(error) = result {
        log::error!("Cannot update unload status: {error}");
    }
}

fn update_status(status: UnloadStatus, native_code: i32) -> Result<(), ReportError> {
    let mut stored = REPORT.lock();

    if let Some((file, report)) = stored.as_mut() {
        report.status = status;
        report.native_code = native_code;
        file.seek(SeekFrom::Start(0)).map_err(ReportError::Seek)?;
        file.write_all(&report.encode())
            .map_err(ReportError::Write)?;
    }

    Ok(())
}

pub(super) fn take_report() -> Result<Option<(File, UnloadReport)>, ReportError> {
    let mut stored = REPORT.lock();

    if let Some((file, _)) = stored.as_mut() {
        file.seek(SeekFrom::Start(0)).map_err(ReportError::Seek)?;
    }

    Ok(stored.take())
}

pub(super) fn restore_report(file: File, report: UnloadReport) {
    *REPORT.lock() = Some((file, report));
}

fn status_file() -> PathBuf {
    env::temp_dir().join(format!("neon-unload-{}.status", std::process::id()))
}

pub fn request() {
    REQUESTED.store(true, Ordering::SeqCst);
    status(UnloadStatus::Requested, 0);
}

pub fn requested() -> bool {
    REQUESTED.load(Ordering::SeqCst)
}

pub fn request_file() -> PathBuf {
    env::temp_dir().join(format!("neon-unload-{}", std::process::id()))
}
