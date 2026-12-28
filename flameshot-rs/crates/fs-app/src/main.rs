#![forbid(unsafe_code)]

use std::{env, fs, path::PathBuf, process::ExitCode};

enum Command {
    Help,
    Version,
    Preview,
    PreviewConfig(PathBuf),
    CheckConfig(PathBuf),
}

fn parse(args: &[String]) -> Result<Command, String> {
    match args {
        [] => Ok(Command::Help),
        [flag] if flag == "--help" || flag == "-h" => Ok(Command::Help),
        [flag] if flag == "--version" || flag == "-v" => Ok(Command::Version),
        [command] if command == "preview" => Ok(Command::Preview),
        [command, flag, path] if command == "preview" && flag == "--config" => {
            Ok(Command::PreviewConfig(PathBuf::from(path)))
        }
        [command, flag, path] if command == "config" && flag == "--check" => {
            Ok(Command::CheckConfig(PathBuf::from(path)))
        }
        _ => Err("unsupported arguments; see --help".into()),
    }
}

fn execute(command: Command) -> Result<(), String> {
    match command {
        Command::Help => {
            println!(
                "Flameshot Rust port — development build\n\n\
                 Usage: flameshot-rs <command>\n\n\
                 Commands:\n  \
                 preview                 Open the synthetic editor preview\n  \
                 preview --config <path> Use editor settings from an INI file\n  \
                 config --check <path>   Validate an INI file without modifying it\n  \
                 --version               Print version\n  \
                 --help                  Show this help\n\n\
                 Native screenshot capture and upstream CLI parity are not yet implemented."
            );
            Ok(())
        }
        Command::Version => {
            println!("flameshot-rs {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Command::Preview => fs_ui::run_preview().map_err(|error| error.to_string()),
        Command::PreviewConfig(path) => {
            let config = read_config(&path)?;
            for diagnostic in config.validate() {
                eprintln!("flameshot-rs: warning: {diagnostic}");
            }
            fs_ui::run_preview_with_config(config.editor().clone())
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

fn read_config(path: &std::path::Path) -> Result<fs_config::Config, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    fs_config::Config::from_ini(&text).map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    match parse(&args).and_then(execute) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("flameshot-rs: error: {error}");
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
    fn default_does_not_open_a_window() {
        assert!(matches!(parse(&[]), Ok(Command::Help)));
    }

    #[test]
    fn configuration_path_is_preserved() {
        let command = parse(&["config".into(), "--check".into(), "a b.ini".into()]).unwrap();
        assert!(
            matches!(command, Command::CheckConfig(path) if path == std::path::Path::new("a b.ini"))
        );
    }
}
