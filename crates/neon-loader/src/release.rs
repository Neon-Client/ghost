use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::Once,
    time::Duration,
};

use serde_json::Value;
use sha2::{Digest, Sha256};
use ureq::Agent;

use crate::LIBRARY_NAME;

#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    #[error("the environment variable {variable} is not set")]
    NoCacheDirectory { variable: &'static str },

    #[error("no Neon release is available")]
    NotPublished,

    #[error("could not check for the latest release")]
    Query(#[source] Box<ureq::Error>),

    #[error("could not read the release information")]
    Parse(#[source] serde_json::Error),

    #[error("the latest release has no {name}")]
    MissingAsset { name: &'static str },

    #[error("the latest release has no checksum for {name}")]
    MissingChecksum { name: &'static str },

    #[error("could not download {name}")]
    Download {
        name: &'static str,
        #[source]
        source: Box<ureq::Error>,
    },

    #[error("the downloaded {name} is corrupt")]
    ChecksumMismatch {
        name: &'static str,
        expected: String,
        found: String,
    },

    #[error("could not read {path}")]
    ReadCache {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("could not write {path}")]
    WriteCache {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

struct Asset {
    url: String,
    sha256: String,
}

impl Asset {
    fn from_release(release: &Value) -> Result<Self, ReleaseError> {
        let missing = || ReleaseError::MissingAsset { name: LIBRARY_NAME };
        let asset = release["assets"]
            .as_array()
            .and_then(|assets| assets.iter().find(|asset| asset["name"] == LIBRARY_NAME))
            .ok_or_else(missing)?;

        Ok(Self {
            url: asset["browser_download_url"]
                .as_str()
                .ok_or_else(missing)?
                .to_owned(),
            sha256: asset["digest"]
                .as_str()
                .and_then(|digest| digest.strip_prefix("sha256:"))
                .ok_or(ReleaseError::MissingChecksum { name: LIBRARY_NAME })?
                .to_ascii_lowercase(),
        })
    }
}

pub fn download_library() -> Result<PathBuf, ReleaseError> {
    let agent = agent();
    let asset = latest_asset(&agent)?;
    let path = cache_directory()?.join(LIBRARY_NAME);

    match fs::read(&path) {
        Ok(cached) if sha256(&cached) == asset.sha256 => return Ok(path),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(source) => return Err(ReleaseError::ReadCache { path, source }),
    }

    let library = download(&agent, &asset)?;

    store(&path, &library).map_err(|source| ReleaseError::WriteCache {
        path: path.clone(),
        source,
    })?;

    Ok(path)
}

fn agent() -> Agent {
    static PROVIDER: Once = Once::new();

    PROVIDER.call_once(|| {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });

    Agent::new_with_config(
        Agent::config_builder()
            .https_only(true)
            .user_agent(concat!(
                env!("CARGO_PKG_NAME"),
                "/",
                env!("CARGO_PKG_VERSION")
            ))
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(300)))
            .build(),
    )
}

fn latest_asset(agent: &Agent) -> Result<Asset, ReleaseError> {
    const LATEST_RELEASE_URL: &str =
        "https://api.github.com/repos/Neon-Client/ghost/releases/latest";

    let body = agent
        .get(LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut response| response.body_mut().read_to_string())
        .map_err(|error| match error {
            ureq::Error::StatusCode(404) => ReleaseError::NotPublished,
            error => ReleaseError::Query(Box::new(error)),
        })?;
    let release = serde_json::from_str(&body).map_err(ReleaseError::Parse)?;

    Asset::from_release(&release)
}

fn download(agent: &Agent, asset: &Asset) -> Result<Vec<u8>, ReleaseError> {
    const MAX_SIZE: u64 = 64 * 1024 * 1024;

    let library = agent
        .get(&asset.url)
        .call()
        .and_then(|mut response| {
            response
                .body_mut()
                .with_config()
                .limit(MAX_SIZE)
                .read_to_vec()
        })
        .map_err(|source| ReleaseError::Download {
            name: LIBRARY_NAME,
            source: Box::new(source),
        })?;
    let found = sha256(&library);

    if found != asset.sha256 {
        return Err(ReleaseError::ChecksumMismatch {
            name: LIBRARY_NAME,
            expected: asset.sha256.clone(),
            found,
        });
    }

    Ok(library)
}

fn store(path: &Path, library: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let temporary = path.with_added_extension(format!("{}.tmp", std::process::id()));

    fs::write(&temporary, library)?;
    fs::rename(&temporary, path)
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(target_os = "linux")]
fn cache_directory() -> Result<PathBuf, ReleaseError> {
    if let Some(directory) = env::var_os("XDG_CACHE_HOME").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(directory).join("neon"));
    }

    Ok(directory_variable("HOME")?.join(".cache").join("neon"))
}

#[cfg(target_os = "windows")]
fn cache_directory() -> Result<PathBuf, ReleaseError> {
    Ok(directory_variable("LOCALAPPDATA")?.join("neon"))
}

fn directory_variable(variable: &'static str) -> Result<PathBuf, ReleaseError> {
    env::var_os(variable)
        .map(PathBuf::from)
        .ok_or(ReleaseError::NoCacheDirectory { variable })
}
