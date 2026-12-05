//! In-app updates: fetches `latest.json`, downloads the zipped app, verifies it
//! (size, SHA-256, and a Developer ID signature from the same team that signed
//! the running app) and swaps it in place of the running bundle.
//!
//! Only system tools are used (curl, ditto, codesign, PlistBuddy, open), so the
//! app carries no HTTP or archive code of its own. Everything here blocks; call
//! it from a background thread.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::update::{self, Manifest};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Overrides the manifest URL (for testing a release from a local server).
const UPDATE_URL_ENV: &str = "RIMBLE_UPDATE_URL";
const MANIFEST_TIMEOUT_SECS: &str = "20";
const DOWNLOAD_TIMEOUT_SECS: &str = "900";
const NOT_UPDATABLE: &str = "このアプリは Developer ID で署名された配布版ではないため、自動更新を使えません";

/// Checks for the latest release. Fails for builds that could not install it.
pub fn check() -> Result<Manifest, String> {
    let bundle = current_bundle().ok_or(NOT_UPDATABLE)?;
    own_team_id(&bundle)?;
    fetch_manifest()
}

/// Downloads, verifies and installs `manifest`'s release over the running app.
/// Returns the bundle path to relaunch.
pub fn install(manifest: &Manifest) -> Result<PathBuf, String> {
    let bundle = current_bundle().ok_or(NOT_UPDATABLE)?;
    if let Some(problem) = location_problem(&bundle) {
        return Err(problem.into());
    }
    let team = own_team_id(&bundle)?;
    let parent = bundle.parent().ok_or("アプリの場所がわかりません")?;
    let staging = Staging(parent.join(format!(".rimble-update-{}", std::process::id())));
    std::fs::create_dir_all(&staging.0).map_err(|e| {
        format!(
            "{} に書き込めません（{e}）。書き込めるフォルダにアプリを移してから更新してください",
            parent.display()
        )
    })?;

    let zip = staging.0.join("update.zip");
    download(&manifest.macos_arm64.zip_url, &zip)?;
    update::verify_download(&zip, &manifest.macos_arm64)?;

    let extracted = staging.0.join("extracted");
    run("ditto", &["-x".as_ref(), "-k".as_ref(), zip.as_os_str(), extracted.as_os_str()])
        .map_err(|e| format!("更新を展開できません: {e}"))?;
    let new_app = find_app(&extracted)?;
    verify_signature(&new_app, &team)?;
    verify_version(&new_app, &manifest.version)?;
    swap(&bundle, &new_app, &staging.0)?;
    Ok(bundle)
}

/// Starts the (new) app a moment after this one has quit.
pub fn relaunch(bundle: &Path) -> Result<(), String> {
    Command::new("/bin/sh")
        .args(["-c", "sleep 1; /usr/bin/open \"$0\""])
        .arg(bundle)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("再起動できません: {e}"))
}

/// The running .app bundle, or `None` for a bare binary (e.g. `cargo run`).
fn current_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

/// Team identifier of the Developer ID that signed `bundle`.
fn own_team_id(bundle: &Path) -> Result<String, String> {
    let output = command_output("codesign", &["-dv".as_ref(), "--verbose=2".as_ref(), bundle.as_os_str()])?;
    // codesign prints the details on stderr.
    parse_team_id(&String::from_utf8_lossy(&output.stderr)).ok_or_else(|| NOT_UPDATABLE.into())
}

/// The `TeamIdentifier=` value of `codesign -dv` output, unless unsigned/ad-hoc.
fn parse_team_id(details: &str) -> Option<String> {
    let team = details.lines().find_map(|line| line.strip_prefix("TeamIdentifier="))?.trim();
    let valid = !team.is_empty() && team.chars().all(|c| c.is_ascii_alphanumeric());
    valid.then(|| team.to_string())
}

fn update_url() -> String {
    std::env::var(UPDATE_URL_ENV).unwrap_or_else(|_| update::UPDATE_URL.into())
}

fn user_agent() -> String {
    format!("User-Agent: Rimble-Launcher/{APP_VERSION} (macOS)")
}

fn fetch_manifest() -> Result<Manifest, String> {
    let (url, agent) = (update_url(), user_agent());
    let args = ["-fsSL", "--max-time", MANIFEST_TIMEOUT_SECS, "-H", &agent, &url].map(OsStr::new);
    let body = run("curl", &args).map_err(|e| format!("更新情報を取得できません: {e}"))?;
    Manifest::parse(&String::from_utf8_lossy(&body))
}

fn download(url: &str, to: &Path) -> Result<(), String> {
    let agent = user_agent();
    let mut args: Vec<&OsStr> =
        ["-fsSL", "--max-time", DOWNLOAD_TIMEOUT_SECS, "-H", &agent, "-o"].map(OsStr::new).to_vec();
    args.extend([to.as_os_str(), OsStr::new(url)]);
    run("curl", &args).map(|_| ()).map_err(|e| format!("更新をダウンロードできません: {e}"))
}

/// Why the app cannot replace itself where it is, if it cannot.
fn location_problem(bundle: &Path) -> Option<&'static str> {
    let path = bundle.to_string_lossy();
    let in_disk_image = path.contains("/AppTranslocation/") || path.starts_with("/Volumes/");
    in_disk_image.then_some(
        "ディスクイメージの中から起動しています。アプリを「アプリケーション」フォルダに移してから更新してください",
    )
}

/// A hidden working folder next to the bundle (same volume, so the swap is a
/// rename). Removed when dropped, together with the replaced app.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn find_app(dir: &Path) -> Result<PathBuf, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("展開した更新を読めません: {e}"))?;
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .ok_or_else(|| "更新の中にアプリが見つかりません".into())
}

/// The update must be intact and carry a Developer ID signature from `team`.
fn verify_signature(app: &Path, team: &str) -> Result<(), String> {
    let requirement = format!(
        "=anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] \
         and certificate leaf[subject.OU] = \"{team}\""
    );
    let args = [
        "--verify".as_ref(),
        "--deep".as_ref(),
        "--strict".as_ref(),
        "-R".as_ref(),
        requirement.as_ref(),
        app.as_os_str(),
    ];
    run("codesign", &args).map(|_| ()).map_err(|e| format!("更新の署名を確認できません: {e}"))
}

fn verify_version(app: &Path, expected: &str) -> Result<(), String> {
    let plist = app.join("Contents/Info.plist");
    let args = ["-c".as_ref(), "Print :CFBundleShortVersionString".as_ref(), plist.as_os_str()];
    let out = run("/usr/libexec/PlistBuddy", &args)
        .map_err(|e| format!("更新のバージョンを確認できません: {e}"))?;
    let actual = String::from_utf8_lossy(&out).trim().to_string();
    if actual == expected {
        Ok(())
    } else {
        Err(format!("更新のバージョンが一致しません（{actual} / {expected}）"))
    }
}

/// Moves the running bundle aside and the new one into its place, putting the
/// old one back if the second move fails.
fn swap(bundle: &Path, new_app: &Path, staging: &Path) -> Result<(), String> {
    let old = staging.join("previous.app");
    std::fs::rename(bundle, &old).map_err(|e| format!("アプリを置き換えられません: {e}"))?;
    if let Err(e) = std::fs::rename(new_app, bundle) {
        let note = match std::fs::rename(&old, bundle) {
            Ok(()) => String::new(),
            Err(_) => format!("（元のアプリは {} に残っています）", old.display()),
        };
        return Err(format!("アプリを置き換えられません: {e}{note}"));
    }
    Ok(())
}

fn command_output(program: &str, args: &[&OsStr]) -> Result<Output, String> {
    Command::new(program).args(args).output().map_err(|e| format!("{program} を実行できません: {e}"))
}

fn run(program: &str, args: &[&OsStr]) -> Result<Vec<u8>, String> {
    let output = command_output(program, args)?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn team_id_is_read_from_codesign_details() {
        let details =
            "Executable=/x\nAuthority=Developer ID Application: X (AB12CD34EF)\nTeamIdentifier=AB12CD34EF\n";
        assert_eq!(parse_team_id(details), Some("AB12CD34EF".into()));
    }

    #[test]
    fn ad_hoc_or_unsigned_builds_have_no_team() {
        assert_eq!(parse_team_id("Signature=adhoc\nTeamIdentifier=not set\n"), None);
        assert_eq!(parse_team_id("code object is not signed at all"), None);
    }

    #[test]
    fn disk_images_and_translocated_apps_cannot_update_in_place() {
        assert!(location_problem(Path::new("/Volumes/Rimble Launcher/Rimble Launcher.app")).is_some());
        assert!(location_problem(Path::new("/private/var/folders/x/AppTranslocation/y/d/R.app")).is_some());
        assert!(location_problem(Path::new("/Applications/Rimble Launcher.app")).is_none());
    }

    #[test]
    fn swap_replaces_the_bundle() {
        let dir = TempDir::new("swap");
        ["App.app", "new/App.app", "staging"].iter().for_each(|p| dir.mkdir(p));
        dir.write("App.app/v", "old");
        dir.write("new/App.app/v", "new");
        let bundle = dir.path().join("App.app");
        swap(&bundle, &dir.path().join("new/App.app"), &dir.path().join("staging")).unwrap();
        assert_eq!(std::fs::read_to_string(bundle.join("v")).unwrap(), "new");
    }

    #[test]
    fn failed_swap_puts_the_current_app_back() {
        let dir = TempDir::new("swap-fail");
        ["App.app", "staging"].iter().for_each(|p| dir.mkdir(p));
        dir.write("App.app/v", "current");
        let bundle = dir.path().join("App.app");
        assert!(swap(&bundle, &dir.path().join("missing.app"), &dir.path().join("staging")).is_err());
        assert_eq!(std::fs::read_to_string(bundle.join("v")).unwrap(), "current");
    }

    #[test]
    fn find_app_locates_the_bundle_in_the_extracted_zip() {
        let dir = TempDir::new("find-app");
        dir.mkdir("Rimble Launcher.app");
        assert!(find_app(dir.path()).unwrap().ends_with("Rimble Launcher.app"));
        let empty = TempDir::new("find-app-empty");
        assert!(find_app(empty.path()).is_err());
    }
}
