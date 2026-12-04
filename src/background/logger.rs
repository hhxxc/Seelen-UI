use std::sync::LazyLock;

#[cfg(debug_assertions)]
use owo_colors::OwoColorize;

use crate::{error::Result, platform::paths};

pub struct SeelenLogger {}

fn format_now() -> String {
    static FMT: LazyLock<Vec<time::format_description::BorrowedFormatItem>> = LazyLock::new(|| {
        time::format_description::parse_borrowed::<1>(
            "[[[year]-[month]-[day]][[[hour]:[minute]:[second]]",
        )
        .expect("valid time format")
    });

    time::OffsetDateTime::now_local()
        .unwrap_or_else(|_| time::OffsetDateTime::now_utc())
        .format(&FMT)
        .unwrap_or_else(|_| "?time?".to_owned())
}

impl SeelenLogger {
    const MAX_LOG_SIZE: u64 = 5 * 1024 * 1024; // 5MB

    pub fn init() -> Result<()> {
        let logs_folder = paths::local_data_dir()?.join("com.seelen.seelen-ui/logs");
        std::fs::create_dir_all(&logs_folder)?;

        let log_path = logs_folder.join("Seelen UI.log");
        if log_path.exists() {
            let metadata = std::fs::metadata(&log_path)?;
            if metadata.len() > Self::MAX_LOG_SIZE {
                let bak_path = logs_folder.join("Seelen UI.log.bak");
                std::fs::rename(&log_path, &bak_path)?;
            }
        }

        let file_dispatch = fern::Dispatch::new()
            .format(|out, message, record| {
                out.finish(format_args!(
                    "{}[{}][{}] {}",
                    format_now(),
                    record.level(),
                    record.target(),
                    message
                ))
            })
            .chain(fern::log_file(log_path)?);

        let dispatch = fern::Dispatch::new()
            // Fork tweak: upstream ships with Trace, which logs every IPC and
            // poll tick (87% of the log volume) and rotates the 5MB file every
            // couple of hours. Debug keeps state changes while cutting the noise.
            .level(log::LevelFilter::Debug)
            .level_for("tao", log::LevelFilter::Error)
            .level_for("os_info", log::LevelFilter::Error)
            .level_for("notify", log::LevelFilter::Error)
            .level_for("notify_debouncer_full", log::LevelFilter::Error)
            .level_for("discord_presence", log::LevelFilter::Error)
            .level_for("wmi", log::LevelFilter::Error)
            .level_for("tungstenite", log::LevelFilter::Error)
            .level_for("tokio_tungstenite", log::LevelFilter::Error)
            .chain(file_dispatch);

        // `cfg(dev)` was never set by any build configuration, so this coloured console output was
        // dead code; `debug_assertions` is what actually distinguishes a dev build here
        #[cfg(debug_assertions)]
        let dispatch = dispatch.chain(
            fern::Dispatch::new()
                .format(|out, message, record| {
                    out.finish(format_args!(
                        "{}[{}][{}] {}",
                        format_now(),
                        match record.level() {
                            log::Level::Error => "ERROR".red().to_string(),
                            log::Level::Warn => "WARN~".yellow().to_string(),
                            log::Level::Info => "INFO~".bright_blue().to_string(),
                            log::Level::Debug => "DEBUG".bright_green().to_string(),
                            log::Level::Trace => "TRACE".bright_black().to_string(),
                        },
                        if record.level() == log::Level::Error {
                            record
                                .file()
                                .filter(|f| !f.contains("exposed.rs"))
                                .map(|f| {
                                    format!(
                                        "{}:{}",
                                        f.replace("\\", "/"),
                                        record.line().unwrap_or_default()
                                    )
                                })
                                .unwrap_or_else(|| record.target().to_owned())
                                .bright_red()
                                .to_string()
                        } else {
                            record.target().bright_black().to_string()
                        },
                        message
                    ))
                })
                .chain(std::io::stdout()),
        );

        dispatch.apply()?;
        register_panic_hook();
        Ok(())
    }
}

pub fn register_panic_hook() {
    let base_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let cause = info
            .payload()
            .downcast_ref::<String>()
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                info.payload()
                    .downcast_ref::<&str>()
                    .unwrap_or(&"<cause unknown>")
                    .to_string()
            });

        let mut string_location = String::from("<location unknown>");
        if let Some(location) = info.location() {
            string_location = format!(
                "{}:{}:{}",
                location.file(),
                location.line(),
                location.column()
            );
        }

        log::error!("A panic occurred:\n  Cause: {cause}\n  Location: {string_location}");

        // A panic inside tao's event loop loses the loop's event handler, and from then on every
        // event panics again with "either event handler is re-entrant": the process stays alive
        // while the toolbar, dock and hotkeys are gone, so the service watchdog has nothing to
        // restart and the desktop stays broken until the next manual launch. Leaving the process
        // lets the watchdog bring the UI back in a couple of seconds instead.
        if cause.contains("either event handler is re-entrant")
            || cause.contains("cannot move state from Destroyed")
        {
            log::error!("The event loop can not continue, exiting so it gets restarted");
            base_hook(info);
            // the log writer is asynchronous, give it a moment to flush the lines above
            std::thread::sleep(std::time::Duration::from_millis(250));
            std::process::exit(70);
        }

        base_hook(info);
    }));
}
