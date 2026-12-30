use std::fs::{self, File};

use log::{Log, Metadata, Record};
use parking_lot::RwLock;
use simplelog::{
    ColorChoice, CombinedLogger, ConfigBuilder, LevelFilter, SharedLogger, TermLogger,
    TerminalMode, WriteLogger,
};

use crate::config;

struct Logger(RwLock<Option<Box<dyn Log>>>);

static LOGGER: Logger = Logger(RwLock::new(None));

impl Logger {
    fn stop(&self) {
        let logger = self.0.write().take();

        if let Some(logger) = logger {
            logger.flush();
        }
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.0
            .read()
            .as_ref()
            .is_some_and(|logger| logger.enabled(metadata))
    }

    fn log(&self, record: &Record<'_>) {
        if let Some(logger) = self.0.read().as_ref() {
            logger.log(record);
        }
    }

    fn flush(&self) {
        if let Some(logger) = self.0.read().as_ref() {
            logger.flush();
        }
    }
}

pub(super) fn shutdown() {
    log::set_max_level(LevelFilter::Off);
    LOGGER.stop();
}

pub(super) fn init() {
    let level = if cfg!(debug_assertions) {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    };

    let config = ConfigBuilder::new()
        .set_thread_level(LevelFilter::Off)
        .add_filter_ignore_str("jni")
        .build();

    let mut loggers: Vec<Box<dyn SharedLogger>> = vec![TermLogger::new(
        level,
        config.clone(),
        TerminalMode::Stderr,
        ColorChoice::Auto,
    )];

    let path = config::log_file().ok();

    if let Some(file) = path.as_deref().and_then(create_log_file) {
        loggers.push(WriteLogger::new(level, config, file));
    }

    let logger = CombinedLogger::new(loggers);

    if log::set_logger(&LOGGER).is_ok() {
        *LOGGER.0.write() = Some(logger);
        log::set_max_level(level);
    }

    if let Some(path) = path {
        log::debug!(
            "Logger initialized (level={level}, file={})",
            path.display()
        );
    }
}

fn create_log_file(path: &std::path::Path) -> Option<File> {
    fs::create_dir_all(path.parent()?).ok()?;
    File::create(path).ok()
}
