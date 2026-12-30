use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct AppState {
    #[serde(default)]
    pub onboarding_complete: bool,
    #[serde(default)]
    pub start_at_login: bool,
}

pub(crate) fn state_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("kendan")
        .join("state.json")
}

impl AppState {
    pub(crate) fn load() -> Self {
        let path = state_path();
        fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(crate) fn save(&self) -> io::Result<()> {
        let path = state_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(
            path,
            serde_json::to_vec_pretty(self).map_err(io::Error::other)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::AppState;

    #[test]
    fn defaults_keep_first_run_and_autostart_disabled() {
        let state = AppState::default();
        assert!(!state.onboarding_complete);
        assert!(!state.start_at_login);
    }
}
