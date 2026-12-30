use auto_launch::{AutoLaunch, AutoLaunchBuilder, MacOSLaunchMode};
use std::{
    fs,
    io::{Read, Write},
    net::Shutdown,
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
};

pub(crate) struct Session {
    receiver: mpsc::Receiver<()>,
    context: Arc<Mutex<Option<eframe::egui::Context>>>,
    _listener: UnixListener,
}

fn data_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("kendan")
}

fn socket_path() -> PathBuf {
    data_dir().join("instance.sock")
}

impl Session {
    pub(crate) fn acquire() -> Result<Self, String> {
        fs::create_dir_all(data_dir()).map_err(|error| error.to_string())?;
        let socket = socket_path();
        if UnixStream::connect(&socket).is_ok() {
            return Err("another instance is running".into());
        }
        let _ = fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let listener_thread = listener.try_clone().map_err(|error| error.to_string())?;
        let (sender, receiver) = mpsc::channel();
        let context = Arc::new(Mutex::new(None::<eframe::egui::Context>));
        let listener_context = context.clone();
        thread::spawn(move || {
            loop {
                match listener_thread.accept() {
                    Ok((mut stream, _)) => {
                        let mut command = String::new();
                        if stream.read_to_string(&mut command).is_ok() && command.trim() == "show" {
                            let _ = sender.send(());
                            if let Some(context) = listener_context.lock().unwrap().clone() {
                                context.send_viewport_cmd(eframe::egui::ViewportCommand::Visible(
                                    true,
                                ));
                                context.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
                                context.request_repaint();
                            }
                            let _ = stream.write_all(b"ok");
                            let _ = stream.shutdown(Shutdown::Both);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(std::time::Duration::from_millis(50));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            receiver,
            context,
            _listener: listener,
        })
    }

    pub(crate) fn show_existing() -> Result<(), String> {
        let mut stream = UnixStream::connect(socket_path()).map_err(|error| error.to_string())?;
        stream
            .write_all(b"show")
            .map_err(|error| error.to_string())?;
        stream
            .shutdown(Shutdown::Write)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn set_context(&self, context: eframe::egui::Context) {
        *self.context.lock().unwrap() = Some(context);
    }

    pub(crate) fn show_requested(&self) -> bool {
        self.receiver.try_recv().is_ok()
    }
}

pub(crate) fn bundle_path() -> Result<PathBuf, String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .map(PathBuf::from)
        .ok_or_else(|| "Kendan must run from the application bundle".into())
}

pub(crate) fn set_start_at_login(enabled: bool) -> Result<(), String> {
    let app_path = bundle_path()?;
    let auto = AutoLaunchBuilder::new()
        .set_app_name("Kendan")
        .set_app_path(app_path.to_string_lossy().as_ref())
        .set_macos_launch_mode(MacOSLaunchMode::LaunchAgent)
        .set_args(&["--login-start"])
        .build()
        .map_err(|error| error.to_string())?;
    if enabled {
        auto.enable()
    } else {
        auto.disable()
    }
    .map_err(|error| error.to_string())
}

pub(crate) fn start_at_login_enabled() -> Result<bool, String> {
    let app_path = bundle_path()?;
    AutoLaunch::new(
        "Kendan",
        app_path.to_string_lossy().as_ref(),
        MacOSLaunchMode::LaunchAgent,
        &["--login-start"],
        &["dev.mniak.kendan"],
        "",
    )
    .is_enabled()
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::socket_path;

    #[test]
    fn socket_stays_inside_user_cache() {
        assert!(socket_path().ends_with("kendan/instance.sock"));
    }
}
