#![forbid(unsafe_code)]

mod app;
mod session;
mod state;

use std::{env, fs, path::PathBuf, process::ExitCode};

enum Command {
    Help,
    Resident {
        hidden: bool,
    },
    Version,
    Preview,
    PreviewConfig(PathBuf),
    CheckConfig(PathBuf),
    Monitors,
    RequestPermission,
    Capture {
        monitor: usize,
        config: Option<PathBuf>,
    },
}

fn parse(args: &[String]) -> Result<Command, String> {
    match args {
        [] => Ok(Command::Resident { hidden: false }),
        [flag] if flag == "--login-start" => Ok(Command::Resident { hidden: true }),
        [flag] if flag == "--help" || flag == "-h" => Ok(Command::Help),
        [flag] if flag == "--version" || flag == "-v" => Ok(Command::Version),
        [command] if command == "preview" => Ok(Command::Preview),
        [command] if command == "monitors" => Ok(Command::Monitors),
        [command] if command == "request-permission" => Ok(Command::RequestPermission),
        [command, rest @ ..] if command == "gui" => parse_capture(rest),
        [command, flag, path] if command == "preview" && flag == "--config" => {
            Ok(Command::PreviewConfig(PathBuf::from(path)))
        }
        [command, flag, path] if command == "config" && flag == "--check" => {
            Ok(Command::CheckConfig(PathBuf::from(path)))
        }
        _ => Err("unsupported arguments; see --help".into()),
    }
}

fn parse_capture(args: &[String]) -> Result<Command, String> {
    let mut monitor = None;
    let mut config = None;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--monitor" if monitor.is_none() => {
                let value = args.next().ok_or("--monitor requires an index")?;
                monitor = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| "invalid monitor index")?,
                );
            }
            "--config" if config.is_none() => {
                config = Some(PathBuf::from(
                    args.next().ok_or("--config requires a path")?,
                ));
            }
            _ => return Err(format!("unsupported or repeated option: {flag}")),
        }
    }
    Ok(Command::Capture {
        monitor: monitor.unwrap_or(0),
        config,
    })
}

fn execute(command: Command) -> Result<(), String> {
    match command {
        Command::Resident { hidden } => run_resident(hidden),
        Command::Help => {
            println!(
                "Kendan — development build\n\n\
                 Usage: kendan <command>\n\n\
                 Commands:\n  \
                 preview                 Open the synthetic editor preview\n  \
                 preview --config <path> Use editor settings from an INI file\n  \
                 monitors                List available macOS displays\n  \
                 request-permission      Request macOS Screen Recording access\n  \
                 gui [--monitor N] [--config path]\n                          Capture display N (default 0) and open the editor\n  \
                 config --check <path>   Validate an INI file without modifying it\n  \
                 --version               Print version\n  \
                 --help                  Show this help\n\n\
                 Native capture requires macOS 14+ and Screen Recording permission.\n\
                 Full upstream CLI parity is not yet implemented."
            );
            Ok(())
        }
        Command::Version => {
            println!("kendan {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Command::Preview => kendan_ui::run_preview().map_err(|error| error.to_string()),
        Command::Monitors => {
            for (index, monitor) in kendan_platform::monitors()?.iter().enumerate() {
                println!(
                    "{index}: display {} ({}x{} pixels)",
                    monitor.id, monitor.width, monitor.height
                );
            }
            Ok(())
        }
        Command::RequestPermission => {
            println!(
                "Requesting Screen Recording access. A cargo-run executable may be listed under its terminal host, not kendan. To use a separate app identity, build with python3 scripts/bundle-macos.py and launch the generated Kendan.app through open."
            );
            if kendan_platform::request_permission()? {
                println!("Screen Recording access is granted.");
                Ok(())
            } else {
                Err("Screen Recording access is not yet granted. Enable the terminal host used by cargo run, or add the generated Kendan.app with the + button in System Settings, then quit and reopen the authorised app.".into())
            }
        }
        Command::Capture { monitor, config } => {
            let config = match config {
                Some(path) => read_config(&path)?,
                None => kendan_config::Config::default(),
            };
            for diagnostic in config.validate() {
                eprintln!("kendan: warning: {diagnostic}");
            }
            let capture = kendan_platform::capture_monitor(monitor)?;
            kendan_ui::run_capture_overlay(
                kendan_render::Image {
                    width: capture.width,
                    height: capture.height,
                    rgba: capture.rgba,
                },
                config.editor().clone(),
                capture.display_id,
            )
            .map_err(|error| error.to_string())
        }
        Command::PreviewConfig(path) => {
            let config = read_config(&path)?;
            for diagnostic in config.validate() {
                eprintln!("kendan: warning: {diagnostic}");
            }
            kendan_ui::run_preview_with_config(config.editor().clone())
                .map_err(|error| error.to_string())
        }
        Command::CheckConfig(path) => {
            let config = read_config(&path)?;
            let diagnostics = config.validate();
            if diagnostics.is_empty() {
                println!("No errors detected in the supported configuration subset.");
                Ok(())
            } else {
                Err(diagnostics
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
        }
    }
}

fn run_resident(hidden: bool) -> Result<(), String> {
    let instance = match session::Session::acquire() {
        Ok(instance) => instance,
        Err(error) if error == "another instance is running" && !hidden => {
            return session::Session::show_existing();
        }
        Err(error) => return Err(error),
    };
    eframe::run_native(
        "Kendan",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([560.0, 760.0])
                .with_min_inner_size([540.0, 720.0])
                .with_visible(!hidden),
            ..Default::default()
        },
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            instance.set_context(cc.egui_ctx.clone());
            Ok(Box::new(app::ResidentApp::new(
                instance,
                hidden,
                cc.egui_ctx.clone(),
            )?))
        }),
    )
    .map_err(|error| error.to_string())
}

fn read_config(path: &std::path::Path) -> Result<kendan_config::Config, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    kendan_config::Config::from_ini(&text).map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    match parse(&args).and_then(execute) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("kendan: error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_arguments_fail_instead_of_succeeding() {
        assert!(parse(&["unknown".into()]).is_err());
        assert!(parse(&["--help".into(), "extra".into()]).is_err());
        assert!(parse(&["config".into(), "--check".into()]).is_err());
    }

    #[test]
    fn default_opens_the_resident_app() {
        assert!(matches!(
            parse(&[]),
            Ok(Command::Resident { hidden: false })
        ));
        assert!(matches!(
            parse(&["--login-start".into()]),
            Ok(Command::Resident { hidden: true })
        ));
    }

    #[test]
    fn configuration_path_is_preserved() {
        let command = parse(&["config".into(), "--check".into(), "a b.ini".into()]).unwrap();
        assert!(
            matches!(command, Command::CheckConfig(path) if path == std::path::Path::new("a b.ini"))
        );
    }

    #[test]
    fn capture_options_validate_before_native_calls() {
        for arguments in [
            vec!["gui", "--monitor"],
            vec!["gui", "--monitor", "-1"],
            vec!["gui", "--monitor", "NaN"],
            vec!["gui", "--monitor", "0", "--monitor", "1"],
            vec!["gui", "--config"],
            vec!["gui", "unknown"],
        ] {
            assert!(parse(&arguments.into_iter().map(String::from).collect::<Vec<_>>()).is_err());
        }
        let command =
            parse(&["gui", "--config", "a b.ini", "--monitor", "2"].map(String::from)).unwrap();
        assert!(
            matches!(command, Command::Capture { monitor: 2, config: Some(path) } if path == std::path::Path::new("a b.ini"))
        );
        assert!(matches!(
            parse(&["gui".into()]),
            Ok(Command::Capture {
                monitor: 0,
                config: None
            })
        ));
    }
}
