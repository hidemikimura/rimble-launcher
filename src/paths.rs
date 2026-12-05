//! Locations of the user's files.

use std::path::{Path, PathBuf};

const APP_DIR_NAME: &str = "RimbleLauncher";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    home: PathBuf,
}

impl Paths {
    pub fn new(home: PathBuf) -> Self {
        Self { home }
    }

    /// Uses `$HOME`; fails when it is unset or not absolute.
    pub fn from_env() -> Result<Self, String> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("HOME が設定されていません")?;
        Ok(Self::new(home))
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// `~/Library/Application Support/RimbleLauncher`
    pub fn support_dir(&self) -> PathBuf {
        self.home.join("Library/Application Support").join(APP_DIR_NAME)
    }

    pub fn config_file(&self) -> PathBuf {
        self.support_dir().join("config.toml")
    }

    pub fn history_file(&self) -> PathBuf {
        self.support_dir().join("clipboard_history.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_live_in_application_support() {
        let paths = Paths::new(PathBuf::from("/Users/me"));
        assert_eq!(
            paths.config_file(),
            PathBuf::from("/Users/me/Library/Application Support/RimbleLauncher/config.toml")
        );
        assert!(paths.history_file().ends_with("RimbleLauncher/clipboard_history.json"));
    }
}
