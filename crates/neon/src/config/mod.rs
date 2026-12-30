use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub use error::ConfigError;
use serde_json::{Map, Value, json};

mod error;
mod path;

use crate::{
    feature::{self, Category, Entry},
    hud,
    input::Key,
    menu,
    ui::theme,
};

pub fn log_file() -> Result<PathBuf, ConfigError> {
    path::log()
}

pub fn load() {
    if let Err(error) = try_load() {
        log::error!("Cannot load the config: {error} ({error:?})");
    }
}

pub fn save() {
    if let Err(error) = try_save() {
        log::error!("Cannot save the config: {error} ({error:?})");
    }
}

pub fn profiles() -> Result<Vec<String>, ConfigError> {
    let directory = path::profiles()?;
    let listing = match fs::read_dir(&directory) {
        Ok(listing) => listing,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),

        Err(source) => {
            return Err(ConfigError::List {
                path: directory,
                source,
            });
        }
    };

    let mut names: Vec<String> = listing
        .flatten()
        .map(|item| item.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .collect();

    names.sort_unstable_by_key(|name| name.to_lowercase());

    Ok(names)
}

pub fn save_profile(name: &str) -> Result<(), ConfigError> {
    let path = path::profile(valid_name(name)?)?;

    write(&path, &profile_snapshot())?;
    log::debug!("Saved profile '{name}' to {}", path.display());

    Ok(())
}

pub fn load_profile(name: &str) -> Result<(), ConfigError> {
    let path = path::profile(valid_name(name)?)?;
    let text = fs::read_to_string(&path).map_err(|source| ConfigError::Read {
        path: path.clone(),
        source,
    })?;

    let config: Value = serde_json::from_str(&text).map_err(|source| ConfigError::Parse {
        path: path.clone(),
        source,
    })?;

    apply_features(&config, is_profiled);
    log::debug!("Loaded profile '{name}' from {}", path.display());

    Ok(())
}

pub fn delete_profile(name: &str) -> Result<(), ConfigError> {
    let path = path::profile(valid_name(name)?)?;

    fs::remove_file(&path).map_err(|source| ConfigError::Delete {
        path: path.clone(),
        source,
    })?;
    log::debug!("Deleted profile '{name}' ({})", path.display());

    Ok(())
}

fn valid_name(name: &str) -> Result<&str, ConfigError> {
    let name = name.trim();
    let allowed = |character: char| character.is_alphanumeric() || " -_".contains(character);

    if name.is_empty() || name.chars().count() > 48 || !name.chars().all(allowed) {
        return Err(ConfigError::InvalidName {
            name: name.to_owned(),
        });
    }

    Ok(name)
}

fn is_profiled(entry: &Entry) -> bool {
    entry.metadata().category != Category::Visual
}

fn try_load() -> Result<(), ConfigError> {
    let path = path::global()?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,

        Err(error) if error.kind() == ErrorKind::NotFound => {
            log::debug!("No global config at {}, using defaults", path.display());
            return Ok(());
        }

        Err(source) => return Err(ConfigError::Read { path, source }),
    };

    match serde_json::from_str(&text) {
        Ok(config) => {
            apply_global(&config);
            log::debug!("Loaded global config from {}", path.display());

            Ok(())
        }

        Err(source) => {
            keep_broken_copy(&path)?;

            Err(ConfigError::Parse { path, source })
        }
    }
}

fn keep_broken_copy(path: &Path) -> Result<(), ConfigError> {
    let backup = path.with_extension("json.broken");

    fs::rename(path, &backup).map_err(|source| ConfigError::Write {
        path: backup,
        source,
    })
}

fn apply_global(config: &Value) {
    if let Some(color) = config["accent"]
        .as_str()
        .and_then(crate::ui::color::parse_hex)
    {
        theme::select_accent(color);
    }

    if let Some(key) = config["menu_key"].as_str().and_then(Key::from_id) {
        menu::select_key(key);
    }

    for entry in feature::entries().iter() {
        if let Some(key) = config["features"][entry.metadata().id]["bind"]
            .as_str()
            .and_then(Key::from_id)
        {
            entry.set_bind(Some(key));
        }
    }

    hud::load(&config["hud"]);
    apply_features(config, |_| true);

    let enabled_count = feature::entries()
        .iter()
        .filter(|entry| entry.is_enabled())
        .count();
    let bound_count = feature::entries()
        .iter()
        .filter(|entry| entry.bind().is_some())
        .count();

    log::debug!(
        "Applied global config (menu_key={}, enabled_features={enabled_count}, bound_features={bound_count})",
        menu::key().label()
    );
}

fn apply_features(config: &Value, include: impl Fn(&Entry) -> bool) {
    for entry in feature::entries().iter().filter(|entry| include(entry)) {
        let saved = &config["features"][entry.metadata().id];

        if let Some(enabled) = saved["enabled"].as_bool() {
            entry.set_enabled(enabled);
        }

        let feature = entry.lock();

        for listed in feature.settings() {
            let setting = listed.setting;
            let value = &saved["settings"][setting.id()];

            if !value.is_null() && !setting.load(value) {
                log::warn!(
                    "Ignored the saved value of {} / {}",
                    entry.metadata().id,
                    setting.id()
                );
            }
        }
    }
}

fn feature_state(entry: &Entry) -> Value {
    let feature = entry.lock();
    let settings: Map<String, Value> = feature
        .settings()
        .into_iter()
        .map(|listed| (listed.setting.id().to_owned(), listed.setting.save()))
        .collect();

    json!({ "enabled": entry.is_enabled(), "settings": settings })
}

fn global_snapshot() -> Value {
    let features: Map<String, Value> = feature::entries()
        .iter()
        .map(|entry| {
            let mut state = feature_state(entry);

            state["bind"] = json!(entry.bind().map(Key::id));

            (entry.metadata().id.to_owned(), state)
        })
        .collect();

    json!({
        "accent": crate::ui::color::Rgba::hex(theme::selected_accent()),
        "menu_key": menu::key().id(),
        "hud": hud::save(),
        "features": features,
    })
}

fn profile_snapshot() -> Value {
    let features: Map<String, Value> = feature::entries()
        .iter()
        .filter(|entry| is_profiled(entry))
        .map(|entry| (entry.metadata().id.to_owned(), feature_state(entry)))
        .collect();

    json!({ "features": features })
}

fn try_save() -> Result<(), ConfigError> {
    let path = path::global()?;

    write(&path, &global_snapshot())?;
    log::debug!("Saved global config to {}", path.display());

    Ok(())
}

fn write(path: &Path, snapshot: &Value) -> Result<(), ConfigError> {
    let temporary = path.with_extension("json.tmp");
    let text = format!("{snapshot:#}");

    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).map_err(|source| ConfigError::Write {
            path: directory.to_owned(),
            source,
        })?;
    }

    fs::write(&temporary, text).map_err(|source| ConfigError::Write {
        path: temporary.clone(),
        source,
    })?;

    fs::rename(&temporary, path).map_err(|source| ConfigError::Write {
        path: path.to_owned(),
        source,
    })
}
