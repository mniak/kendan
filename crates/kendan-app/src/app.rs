use crate::{session, state::AppState};
use eframe::egui::{self, Color32, RichText, ViewportCommand};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager,
    hotkey::{Code, HotKey},
};
use std::{
    process::Command,
    sync::Arc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(crate) struct ResidentApp {
    state: AppState,
    session: session::Session,
    _hotkeys: GlobalHotKeyManager,
    status: Option<(String, Instant)>,
    visible: bool,
    capture_requested: Arc<AtomicBool>,
    shortcut_received: Arc<AtomicBool>,
    shortcut_test_until: Option<Instant>,
    registered_hotkeys: usize,
}

impl ResidentApp {
    pub(crate) fn new(
        session: session::Session,
        initially_hidden: bool,
        context: egui::Context,
    ) -> Result<Self, String> {
        let capture_hotkeys = [Code::PrintScreen, Code::F13, Code::Help, Code::Insert]
            .map(|code| HotKey::new(None, code));
        let hotkeys = GlobalHotKeyManager::new().map_err(|error| error.to_string())?;
        let registered: Vec<_> = capture_hotkeys
            .iter()
            .copied()
            .filter_map(|hotkey| hotkeys.register(hotkey).ok().map(|()| hotkey.id()))
            .collect();
        if registered.is_empty() {
            return Err("Could not register any Print Screen key variant".into());
        }
        let registered_hotkeys = registered.len();
        let hotkey_ids = registered;
        let shortcut_received = Arc::new(AtomicBool::new(false));
        let capture_requested = Arc::new(AtomicBool::new(false));
        let callback_received = shortcut_received.clone();
        let callback_capture = capture_requested.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if hotkey_ids.contains(&event.id) {
                callback_received.store(true, Ordering::Relaxed);
                callback_capture.store(true, Ordering::Relaxed);
                context.send_viewport_cmd(ViewportCommand::Visible(true));
                context.send_viewport_cmd(ViewportCommand::Focus);
                context.request_repaint();
            }
        }));
        let mut state = AppState::load();
        if let Ok(enabled) = session::start_at_login_enabled() {
            state.start_at_login = enabled;
        }
        Ok(Self {
            visible: !initially_hidden,
            session,
            _hotkeys: hotkeys,
            capture_requested,
            shortcut_received,
            shortcut_test_until: None,
            registered_hotkeys,
            status: None,
            state,
        })
    }

    fn hide(&mut self, ctx: &egui::Context) {
        self.visible = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }

    fn show(&mut self, ctx: &egui::Context) {
        self.visible = true;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn complete_onboarding(&mut self) -> Result<(), String> {
        self.state.onboarding_complete = true;
        self.state.save().map_err(|error| error.to_string())
    }

    fn set_status(&mut self, status: impl Into<String>) {
        self.status = Some((status.into(), Instant::now()));
    }

    fn capture(&mut self, _ctx: &egui::Context) {
        self.capture_requested.store(true, Ordering::Relaxed);
        self.complete_onboarding().ok();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if self.shortcut_received.swap(false, Ordering::Relaxed) {
            self.shortcut_test_until = None;
            self.set_status("Shortcut received — Print Screen is working.");
            self.show(ctx);
        }
        if self
            .shortcut_test_until
            .is_some_and(|deadline| Instant::now() > deadline)
        {
            self.shortcut_test_until = None;
            self.set_status("No shortcut event arrived. Check macOS Input Monitoring permission.");
            self.show(ctx);
        }
        if self.session.show_requested() {
            self.show(ctx);
        }
        if self
            .status
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(5))
        {
            self.status = None;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

impl eframe::App for ResidentApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        if self.capture_requested.swap(false, Ordering::Relaxed) {
            match kendan_platform::screen_recording_allowed() {
                Ok(true) => {
                    let executable = std::env::current_exe().map_err(|error| error.to_string());
                    let monitor = kendan_platform::monitor_at_cursor();
                    match executable.and_then(|path| {
                        let monitor = monitor?;
                        Command::new(path)
                            .arg("gui")
                            .arg("--monitor")
                            .arg(monitor.to_string())
                            .spawn()
                            .map_err(|error| error.to_string())
                    }) {
                        Ok(_) => self.hide(&ctx),
                        Err(error) => self.set_status(format!("Could not start capture: {error}")),
                    }
                }
                Ok(false) => {
                    self.show(&ctx);
                    self.set_status("Screen Recording is required. Enable Kendan in System Settings, then try again.");
                    let _ = Command::new("open")
                        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
                        .spawn();
                }
                Err(error) => self.set_status(format!("Could not check Screen Recording: {error}")),
            }
        }

        if ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.complete_onboarding().ok();
            self.hide(&ctx);
        }
        if !self.visible {
            return;
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(26.0);
                ui.label(
                    RichText::new("K")
                        .size(54.0)
                        .strong()
                        .color(Color32::from_rgb(255, 118, 87)),
                );
                ui.add_space(8.0);
                ui.heading(RichText::new("Kendan is ready").size(26.0).strong());
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Kendan stays in the background, ready when you need it.")
                        .size(15.0),
                );
                ui.label(
                    RichText::new("Press Print Screen at any time to capture your screen.")
                        .size(15.0),
                );
                ui.add_space(24.0);
                egui::Frame::group(ui.style())
                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 8))
                    .corner_radius(14.0)
                    .inner_margin(18.0)
                    .show(ui, |ui| {
                        ui.set_min_width(420.0);
                        let mut enabled = self.state.start_at_login;
                        if ui
                            .checkbox(&mut enabled, "Start Kendan when I log in")
                            .changed()
                        {
                            match session::set_start_at_login(enabled) {
                                Ok(()) => {
                                    self.state.start_at_login = enabled;
                                    if let Err(error) = self.state.save() {
                                        self.set_status(format!(
                                            "Could not save preference: {error}"
                                        ));
                                    }
                                }
                                Err(error) => self
                                    .set_status(format!("Could not update login startup: {error}")),
                            }
                        }
                        ui.add_space(6.0);
                        ui.small("Off by default. You can change this immediately at any time.");
                    });
                ui.add_space(18.0);
                egui::Frame::group(ui.style())
                    .corner_radius(14.0)
                    .inner_margin(18.0)
                    .show(ui, |ui| {
                        ui.set_min_width(420.0);
                        ui.label(RichText::new("Capture shortcut").strong());
                        let screen_allowed = kendan_platform::screen_recording_allowed().unwrap_or(false);
                        ui.colored_label(
                            if screen_allowed {
                                Color32::from_rgb(94, 210, 145)
                            } else {
                                Color32::from_rgb(255, 183, 74)
                            },
                            if screen_allowed {
                                "Screen Recording is allowed"
                            } else {
                                "Screen Recording permission is required"
                            },
                        );
                        if !screen_allowed
                            && ui.link("Request Screen Recording access").clicked()
                            && let Err(error) = kendan_platform::request_permission()
                        {
                            self.set_status(error);
                        }
                        ui.small(format!("{} compatible key variants registered", self.registered_hotkeys));
                        ui.add_space(4.0);
                        let listening = objc2_core_graphics::CGPreflightListenEventAccess();
                        ui.colored_label(
                            if listening {
                                Color32::from_rgb(94, 210, 145)
                            } else {
                                Color32::from_rgb(255, 183, 74)
                            },
                            if listening {
                                "Input Monitoring is allowed"
                            } else {
                                "Input Monitoring permission is not confirmed"
                            },
                        );
                        if let Some(deadline) = self.shortcut_test_until {
                            ui.label(format!(
                                "Press Print Screen now… {}s remaining",
                                deadline.saturating_duration_since(Instant::now()).as_secs() + 1
                            ));
                        } else if ui.button("Test Print Screen").clicked() {
                            self.shortcut_received.store(false, Ordering::Relaxed);
                            self.shortcut_test_until = Some(Instant::now() + Duration::from_secs(10));
                            self.status = None;
                        }
                        if ui.link("Open Input Monitoring settings").clicked() {
                            if !listening {
                                objc2_core_graphics::CGRequestListenEventAccess();
                            }
                            let _ = Command::new("open")
                                .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
                                .spawn();
                        }
                        if !listening && ui.link("Request Input Monitoring access").clicked() {
                            objc2_core_graphics::CGRequestListenEventAccess();
                        }
                    });
                ui.add_space(22.0);
                if ui
                    .add_sized([190.0, 42.0], egui::Button::new("Capture now"))
                    .clicked()
                {
                    self.capture(&ctx);
                }
                ui.add_space(9.0);
                if ui.link("Continue in the background").clicked() {
                    self.complete_onboarding().ok();
                    self.hide(&ctx);
                }
                if let Some((status, _)) = &self.status {
                    ui.add_space(12.0);
                    ui.colored_label(Color32::from_rgb(255, 142, 112), status);
                }
                ui.add_space(18.0);
                ui.small("No menu-bar icon. Close this window and Kendan keeps listening.");
            });
        });
    }
}
