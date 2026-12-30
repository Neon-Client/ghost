use std::fmt;

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnloadStatus {
    Running = 0,
    Requested = 1,
    Complete = 2,
    RenderTimeout = 3,
    HookRemovalFailed = 4,
    ResourceReleaseFailed = 5,
    WorkerWaitFailed = 6,
    TlsCleanupFailed = 7,
    LibraryCloseFailed = 8,
    ImageRetained = 9,
    FunctionTableRemovalFailed = 10,
    ImageProtectionFailed = 11,
    ImageReleaseFailed = 12,
    ImportReleaseFailed = 13,
    ReaperStartFailed = 14,
}

impl UnloadStatus {
    pub fn failed(self) -> bool {
        !matches!(self, Self::Running | Self::Requested | Self::Complete)
    }

    fn decode(value: u32) -> Option<Self> {
        Some(match value {
            0 => Self::Running,
            1 => Self::Requested,
            2 => Self::Complete,
            3 => Self::RenderTimeout,
            4 => Self::HookRemovalFailed,
            5 => Self::ResourceReleaseFailed,
            6 => Self::WorkerWaitFailed,
            7 => Self::TlsCleanupFailed,
            8 => Self::LibraryCloseFailed,
            9 => Self::ImageRetained,
            10 => Self::FunctionTableRemovalFailed,
            11 => Self::ImageProtectionFailed,
            12 => Self::ImageReleaseFailed,
            13 => Self::ImportReleaseFailed,
            14 => Self::ReaperStartFailed,
            _ => return None,
        })
    }
}

impl fmt::Display for UnloadStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnloadReport {
    pub nonce: u64,
    pub image_base: u64,
    pub image_size: u64,
    pub status: UnloadStatus,
    pub native_code: i32,
    pub image_device: u64,
    pub image_inode: u64,
}

impl UnloadReport {
    pub const SIZE: usize = 48;

    pub fn new(image_base: u64, image_size: u64) -> Self {
        Self {
            nonce: fastrand::u64(1..),
            image_base,
            image_size,
            status: UnloadStatus::Running,
            native_code: 0,
            image_device: 0,
            image_inode: 0,
        }
    }

    pub fn encode(self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];

        bytes[..8].copy_from_slice(&self.nonce.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.image_base.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.image_size.to_le_bytes());
        bytes[24..28].copy_from_slice(&(self.status as u32).to_le_bytes());
        bytes[28..32].copy_from_slice(&self.native_code.to_le_bytes());
        bytes[32..40].copy_from_slice(&self.image_device.to_le_bytes());
        bytes[40..48].copy_from_slice(&self.image_inode.to_le_bytes());
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 32 && bytes.len() != Self::SIZE {
            return None;
        }

        let mut report = Self::new(
            u64::from_le_bytes(bytes[8..16].try_into().ok()?),
            u64::from_le_bytes(bytes[16..24].try_into().ok()?),
        );

        report.nonce = u64::from_le_bytes(bytes[..8].try_into().ok()?);

        if report.nonce == 0 {
            return None;
        }

        report.status = UnloadStatus::decode(u32::from_le_bytes(bytes[24..28].try_into().ok()?))?;
        report.native_code = i32::from_le_bytes(bytes[28..32].try_into().ok()?);

        if bytes.len() == Self::SIZE {
            report.image_device = u64::from_le_bytes(bytes[32..40].try_into().ok()?);
            report.image_inode = u64::from_le_bytes(bytes[40..48].try_into().ok()?);
        }
        Some(report)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileMapping {
    pub start: u64,
    pub end: u64,
    pub device: u64,
    pub inode: u64,
}

impl FileMapping {
    pub fn parse(line: &str) -> Option<Self> {
        let mut fields = line.split_whitespace();

        let (start, end) = fields.next()?.split_once('-')?;
        let _permissions = fields.next()?;
        let _offset = fields.next()?;
        let (major, minor) = fields.next()?.split_once(':')?;
        let inode = fields.next()?.parse().ok()?;
        let major = u32::from_str_radix(major, 16).ok()?;
        let minor = u32::from_str_radix(minor, 16).ok()?;

        Some(Self {
            start: u64::from_str_radix(start, 16).ok()?,
            end: u64::from_str_radix(end, 16).ok()?,
            device: (u64::from(major) << 32) | u64::from(minor),
            inode,
        })
    }

    pub fn belongs_to(self, report: &UnloadReport) -> bool {
        if self.inode == 0 {
            return false;
        }

        if report.image_inode == 0 {
            if report.status == UnloadStatus::Complete {
                return false;
            }
        } else if self.inode != report.image_inode || self.device != report.image_device {
            return false;
        }

        report
            .image_base
            .checked_add(report.image_size)
            .is_some_and(|end| self.start < end && self.end > report.image_base)
    }
}
