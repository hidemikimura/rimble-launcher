//! User configuration stored as TOML.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::hotkey_spec::{self, HotkeySpec};

pub const DEFAULT_LAUNCHER_HOTKEY: &str = "option+space";
pub const DEFAULT_CLIPBOARD_HOTKEY: &str = "cmd+option+c";
const DEFAULT_HISTORY_LIMIT: usize = 200;
const DEFAULT_VISIBLE_ROWS: usize = 8;
const DEFAULT_RETENTION_DAYS: u64 = 90;
const SECONDS_PER_DAY: u64 = 86_400;
const HISTORY_LIMIT_RANGE: (usize, usize) = (1, 5_000);
const VISIBLE_ROWS_RANGE: (usize, usize) = (1, 20);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Shortcut that opens the launcher, e.g. `"option+space"`.
    pub launcher_hotkey: String,
    /// Shortcut that opens clipboard history, e.g. `"cmd+option+c"`.
    pub clipboard_hotkey: String,
    /// Number of clipboard entries kept.
    pub clipboard_history_limit: usize,
    /// Days a clipboard entry is kept; `0` keeps entries forever.
    pub clipboard_retention_days: u64,
    /// Number of result rows visible at once.
    pub visible_rows: usize,
    /// Extra folders searched for applications (`~` is the home folder).
    pub search_paths: Vec<String>,
    /// Check for a new version shortly after launch and then once a day.
    pub check_for_updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            launcher_hotkey: DEFAULT_LAUNCHER_HOTKEY.into(),
            clipboard_hotkey: DEFAULT_CLIPBOARD_HOTKEY.into(),
            clipboard_history_limit: DEFAULT_HISTORY_LIMIT,
            clipboard_retention_days: DEFAULT_RETENTION_DAYS,
            visible_rows: DEFAULT_VISIBLE_ROWS,
            search_paths: Vec::new(),
            check_for_updates: true,
        }
    }
}

impl Config {
    /// Parses TOML, filling missing keys with defaults and clamping numbers
    /// into their valid ranges.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let parsed: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        Ok(parsed.clamped())
    }

    fn clamped(self) -> Self {
        Self {
            clipboard_history_limit: self
                .clipboard_history_limit
                .clamp(HISTORY_LIMIT_RANGE.0, HISTORY_LIMIT_RANGE.1),
            visible_rows: self.visible_rows.clamp(VISIBLE_ROWS_RANGE.0, VISIBLE_ROWS_RANGE.1),
            ..self
        }
    }

    /// Clipboard retention in seconds, `None` when unlimited.
    pub fn clipboard_max_age_secs(&self) -> Option<u64> {
        (self.clipboard_retention_days > 0)
            .then(|| self.clipboard_retention_days.saturating_mul(SECONDS_PER_DAY))
    }

    /// `search_paths` with a leading `~` expanded to `home`.
    pub fn expanded_search_paths(&self, home: &Path) -> Vec<PathBuf> {
        self.search_paths
            .iter()
            .map(|p| match p.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None if p == "~" => home.to_path_buf(),
                None => PathBuf::from(p),
            })
            .collect()
    }

    pub fn launcher_hotkey(&self) -> Result<HotkeySpec, String> {
        hotkey_spec::parse(&self.launcher_hotkey)
    }

    pub fn clipboard_hotkey(&self) -> Result<HotkeySpec, String> {
        hotkey_spec::parse(&self.clipboard_hotkey)
    }
}

/// Loads the config at `path`, writing the defaults there first if the file
/// does not exist. Returns the config plus a warning when the file was
/// unreadable or invalid (defaults are used in that case).
pub fn load_or_create(path: &Path) -> (Config, Option<String>) {
    match fs::read_to_string(path) {
        Ok(text) => match Config::from_toml(&text) {
            Ok(config) => (config, None),
            Err(e) => (Config::default(), Some(format!("設定ファイルが不正です ({}): {e}", path.display()))),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let warning = write_default(path)
                .err()
                .map(|e| format!("設定ファイルを作成できません ({}): {e}", path.display()));
            (Config::default(), warning)
        }
        Err(e) => (Config::default(), Some(format!("設定ファイルを読めません ({}): {e}", path.display()))),
    }
}

const FILE_HEADER: &str = "# Rimble Launcher 設定\n\
     # メニューバーの「設定…」から変更できます。このファイルを直接編集した場合はアプリを再起動してください。\n\
     # 修飾キー: cmd / option / ctrl / shift  キー: a-z 0-9 space return tab f1-f12 など\n";

impl Config {
    /// Writes the config atomically (temp file + rename).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let body = toml::to_string(self).map_err(io::Error::other)?;
        write_atomically(path, &format!("{FILE_HEADER}\n{body}"))
    }
}

fn write_atomically(path: &Path, contents: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path)
}

fn write_default(path: &Path) -> io::Result<()> {
    write_atomically(path, &default_file_contents())
}

fn default_file_contents() -> String {
    format!(
        "{FILE_HEADER}\
         launcher_hotkey = \"{DEFAULT_LAUNCHER_HOTKEY}\"\n\
         clipboard_hotkey = \"{DEFAULT_CLIPBOARD_HOTKEY}\"\n\
         # クリップボード履歴の最大件数と保持日数 (0 = 無期限)\n\
         clipboard_history_limit = {DEFAULT_HISTORY_LIMIT}\n\
         clipboard_retention_days = {DEFAULT_RETENTION_DAYS}\n\
         # 一度に表示する候補の行数\n\
         visible_rows = {DEFAULT_VISIBLE_ROWS}\n\
         # アプリを探す追加フォルダ (例: [\"~/Developer/Apps\", \"/opt/homebrew/Caskroom\"])\n\
         search_paths = []\n\
         # 新しいバージョンを自動で確認する (起動後と 1 日 1 回)\n\
         check_for_updates = true\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn default_file_round_trips_to_default_config() {
        assert_eq!(Config::from_toml(&default_file_contents()).unwrap(), Config::default());
    }

    #[test]
    fn update_checks_are_on_unless_turned_off() {
        assert!(Config::default().check_for_updates);
        assert!(Config::from_toml("visible_rows = 5").unwrap().check_for_updates);
        assert!(!Config::from_toml("check_for_updates = false").unwrap().check_for_updates);
    }

    #[test]
    fn missing_keys_fall_back_to_defaults() {
        let config = Config::from_toml("launcher_hotkey = \"cmd+space\"").unwrap();
        assert_eq!(config.launcher_hotkey, "cmd+space");
        assert_eq!(config.clipboard_hotkey, DEFAULT_CLIPBOARD_HOTKEY);
    }

    #[test]
    fn numbers_are_clamped() {
        let config = Config::from_toml("clipboard_history_limit = 0\nvisible_rows = 999").unwrap();
        assert_eq!(config.clipboard_history_limit, 1);
        assert_eq!(config.visible_rows, 20);
    }

    #[test]
    fn invalid_toml_is_an_error() {
        assert!(Config::from_toml("visible_rows = \"many\"").is_err());
    }

    #[test]
    fn load_creates_default_file_when_missing() {
        let dir = TempDir::new("config-create");
        let path = dir.path().join("sub/config.toml");
        let (config, warning) = load_or_create(&path);
        assert_eq!(config, Config::default());
        assert_eq!(warning, None);
        assert!(path.exists());
    }

    #[test]
    fn load_warns_and_uses_defaults_for_invalid_file() {
        let dir = TempDir::new("config-invalid");
        dir.write("config.toml", "visible_rows = [");
        let (config, warning) = load_or_create(&dir.path().join("config.toml"));
        assert_eq!(config, Config::default());
        assert!(warning.is_some());
    }

    #[test]
    fn retention_zero_means_unlimited() {
        let config = Config::from_toml("clipboard_retention_days = 0").unwrap();
        assert_eq!(config.clipboard_max_age_secs(), None);
        assert_eq!(Config::default().clipboard_max_age_secs(), Some(90 * 86_400));
    }

    #[test]
    fn search_paths_expand_tilde() {
        let config = Config::from_toml("search_paths = [\"~/Apps\", \"/opt/x\", \"~\"]").unwrap();
        let home = Path::new("/Users/me");
        assert_eq!(
            config.expanded_search_paths(home),
            vec![PathBuf::from("/Users/me/Apps"), PathBuf::from("/opt/x"), PathBuf::from("/Users/me")]
        );
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = TempDir::new("config-save");
        let path = dir.path().join("config.toml");
        let config = Config {
            launcher_hotkey: "ctrl+space".into(),
            search_paths: vec!["~/Apps".into()],
            clipboard_retention_days: 0,
            ..Config::default()
        };

        config.save(&path).unwrap();

        assert_eq!(load_or_create(&path), (config, None));
    }

    #[test]
    fn default_hotkeys_parse() {
        let config = Config::default();
        assert!(config.launcher_hotkey().is_ok());
        assert!(config.clipboard_hotkey().is_ok());
    }
}
