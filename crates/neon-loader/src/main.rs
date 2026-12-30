fn main() -> std::process::ExitCode {
    env_logger::Builder::new()
        .filter_level(if cfg!(debug_assertions) {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Info
        })
        .init();

    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,

        Err(error) => {
            log::error!("{error}: {error:?}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), neon_loader::LoaderError> {
    let mut arguments = std::env::args_os().skip(1);

    let library = match arguments.next() {
        Some(library) => library.into(),
        None => match neon_loader::local_library()? {
            Some(library) => library,

            None => {
                log::info!("No local library found, using the latest release");
                neon_loader::download_library()?
            }
        },
    };

    let pid = match arguments.next() {
        Some(argument) => argument
            .to_str()
            .and_then(|pid| pid.parse().ok())
            .ok_or(neon_loader::LoaderError::InvalidPid { argument })?,

        None => {
            neon_loader::find_minecraft()?.ok_or(neon_loader::LoaderError::MinecraftNotFound)?
        }
    };

    let handle = neon_loader::load_into(pid, &library)?;

    log::info!("Loaded, handle {handle:#x}");
    Ok(())
}
