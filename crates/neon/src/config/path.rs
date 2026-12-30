use std::{env, path::PathBuf};

use crate::config::ConfigError;

pub(super) fn global() -> Result<PathBuf, ConfigError> {
    Ok(directory()?.join("neon").join("global.json"))
}

pub(super) fn profiles() -> Result<PathBuf, ConfigError> {
    Ok(directory()?.join("neon").join("configs"))
}

pub(super) fn profile(name: &str) -> Result<PathBuf, ConfigError> {
    Ok(profiles()?.join(format!("{name}.json")))
}

pub(super) fn log() -> Result<PathBuf, ConfigError> {
    Ok(directory()?.join("neon").join("latest.log"))
}

#[cfg(target_os = "linux")]
fn directory() -> Result<PathBuf, ConfigError> {
    if let Some(directory) = env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        return Ok(directory.into());
    }

    Ok(variable("HOME")?.join(".config"))
}

#[cfg(target_os = "windows")]
fn directory() -> Result<PathBuf, ConfigError> {
    variable("APPDATA")
}

fn variable(name: &'static str) -> Result<PathBuf, ConfigError> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or(ConfigError::NoDirectory { variable: name })
}
