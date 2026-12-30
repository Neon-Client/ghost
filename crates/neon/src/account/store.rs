use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::account::{
    crypto,
    error::StoreError,
    model::{Account, unix_seconds},
};

fn directory() -> Result<PathBuf, StoreError> {
    #[cfg(target_os = "linux")]
    {
        if let Some(base) = env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
            return Ok(PathBuf::from(base).join("neon"));
        }

        let home = env::var_os("HOME").ok_or(StoreError::NoDirectory { variable: "HOME" })?;

        Ok(PathBuf::from(home).join(".config").join("neon"))
    }

    #[cfg(target_os = "windows")]
    {
        let base = env::var_os("APPDATA").ok_or(StoreError::NoDirectory {
            variable: "APPDATA",
        })?;

        Ok(PathBuf::from(base).join("neon"))
    }
}

fn file() -> Result<PathBuf, StoreError> {
    Ok(directory()?.join("accounts.dat"))
}

fn key() -> Result<Zeroizing<[u8; crypto::KEY_LEN]>, StoreError> {
    let path = directory()?.join("accounts.key");

    match fs::read(&path).map(Zeroizing::new) {
        Ok(stored) => {
            if let Ok(key) = stored.as_slice().try_into() {
                return Ok(Zeroizing::new(key));
            }
        }

        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(source) => return Err(StoreError::Key { path, source }),
    }

    let key = Zeroizing::new(crypto::generate_key());

    replace_private(&path, key.as_slice()).map_err(|source| StoreError::Key { path, source })?;

    Ok(key)
}

pub fn load() -> Result<Vec<Account>, StoreError> {
    let path = file()?;
    let blob = match fs::read(&path) {
        Ok(blob) => blob,

        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(Vec::new());
        }

        Err(source) => return Err(StoreError::Read { path, source }),
    };

    let plaintext = crypto::decrypt(&*key()?, &blob)?;
    let document: Value =
        serde_json::from_slice(&plaintext).map_err(|source| StoreError::Parse { source })?;

    Ok(document["accounts"]
        .as_array()
        .map(|items| items.iter().filter_map(Account::from_json).collect())
        .unwrap_or_default())
}

pub fn set_aside() -> Result<PathBuf, StoreError> {
    let path = file()?;
    let kept = path.with_extension(format!("{}.bak", unix_seconds()));

    fs::rename(&path, &kept).map_err(|source| StoreError::SetAside { path, source })?;

    Ok(kept)
}

fn write_private(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();

    options.write(true).create(true).truncate(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }

    let mut file = options.open(path)?;

    file.write_all(contents)?;
    file.sync_all()
}

fn replace_private(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let temporary = path.with_added_extension("tmp");

    write_private(&temporary, contents)?;
    fs::rename(&temporary, path)
}

pub fn save(accounts: &[Account]) -> Result<(), StoreError> {
    let document = json!({
        "version": 1,
        "accounts": accounts.iter().map(Account::to_json).collect::<Vec<_>>(),
    });
    let plaintext = serde_json::to_vec(&document).map_err(|source| StoreError::Parse { source })?;
    let blob = crypto::encrypt(&*key()?, &plaintext)?;

    let path = file()?;

    replace_private(&path, &blob).map_err(|source| StoreError::Write { path, source })
}
