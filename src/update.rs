//! Update information published with each release (`latest.json`), version
//! comparison, and verification of a downloaded update. No AppKit here.

use std::cmp::Ordering;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

const SHA256_HEX_LEN: usize = 64;
const READ_BUFFER_BYTES: usize = 64 * 1024;

/// Where the app looks for the latest release (GitHub redirects to the newest one).
pub const UPDATE_URL: &str =
    "https://github.com/hidemikimura/rimble-launcher/releases/latest/download/latest.json";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub notes_url: String,
    #[serde(default)]
    pub minimum_system_version: String,
    pub macos_arm64: Asset,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Asset {
    /// Zipped .app used by the in-app updater.
    pub zip_url: String,
    pub zip_sha256: String,
    pub zip_size: u64,
    /// Disk image for first-time installs.
    #[serde(default)]
    pub dmg_url: String,
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(json).map_err(|e| format!("更新情報を読めません: {e}"))?;
        if Version::parse(&manifest.version).is_none() {
            return Err(format!("更新情報のバージョンが不正です: {}", manifest.version));
        }
        let asset = &manifest.macos_arm64;
        if !is_allowed_url(&asset.zip_url) {
            return Err("更新ファイルの URL が https ではありません".into());
        }
        let sha = &asset.zip_sha256;
        if sha.len() != SHA256_HEX_LEN || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("更新ファイルのチェックサムが不正です".into());
        }
        Ok(manifest)
    }

    /// True when this release is newer than `current` (the running version).
    pub fn is_newer_than(&self, current: &str) -> bool {
        match (Version::parse(&self.version), Version::parse(current)) {
            (Some(latest), Some(running)) => latest > running,
            _ => false,
        }
    }
}

/// Updates come over https; plain http only from this machine (for testing a release locally).
fn is_allowed_url(url: &str) -> bool {
    url.starts_with("https://")
        || url.starts_with("http://127.0.0.1:")
        || url.starts_with("http://localhost:")
}

/// `major.minor.patch[-pre]`. A pre-release sorts before its release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    numbers: [u64; 3],
    pre: Option<String>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_start_matches('v');
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre.to_string())),
            None => (text, None),
        };
        let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
        let numbers = [parts.next()??, parts.next()??, parts.next()??];
        if parts.next().is_some() {
            return None;
        }
        Some(Self { numbers, pre })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers.cmp(&other.numbers).then_with(|| match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        })
    }
}

/// Lower-case hex SHA-256 of everything `reader` yields.
pub fn sha256_hex(mut reader: impl Read) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; READ_BUFFER_BYTES];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Checks a downloaded file against the size and checksum in the manifest.
pub fn verify_download(path: &Path, asset: &Asset) -> Result<(), String> {
    let unreadable = |e: std::io::Error| format!("ダウンロードしたファイルを読めません: {e}");
    let size = std::fs::metadata(path).map_err(unreadable)?.len();
    if size != asset.zip_size {
        return Err(format!(
            "ダウンロードしたファイルのサイズが違います（{size} / {} バイト）",
            asset.zip_size
        ));
    }
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let actual = sha256_hex(std::io::BufReader::new(file)).map_err(unreadable)?;
    if !actual.eq_ignore_ascii_case(&asset.zip_sha256) {
        return Err("ダウンロードしたファイルのチェックサムが一致しません".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    const SHA_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn manifest_json(version: &str, sha: &str, url: &str) -> String {
        format!(
            r#"{{"version":"{version}","macos_arm64":{{"zip_url":"{url}","zip_sha256":"{sha}","zip_size":3}}}}"#
        )
    }

    fn asset() -> Asset {
        Asset { zip_url: String::new(), zip_sha256: SHA_ABC.into(), zip_size: 3, dmg_url: String::new() }
    }

    #[test]
    fn versions_compare_numerically_with_prereleases_first() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("1.0.0-beta.1"));
        assert_eq!(v("v1.2.3"), v("1.2.3"));
        assert!(Version::parse("1.2").is_none());
        assert!(Version::parse("1.2.3.4").is_none());
        assert!(Version::parse("x.1.2").is_none());
    }

    #[test]
    fn newer_release_is_detected() {
        let manifest =
            Manifest::parse(&manifest_json("0.2.0", SHA_ABC, "https://example.com/a.zip")).unwrap();
        assert!(manifest.is_newer_than("0.1.9"));
        assert!(!manifest.is_newer_than("0.2.0"));
        assert!(!manifest.is_newer_than("0.3.0"));
        assert!(!manifest.is_newer_than("not a version"));
    }

    #[test]
    fn manifest_rejects_bad_version_checksum_or_url() {
        assert!(Manifest::parse(&manifest_json("0.2", SHA_ABC, "https://e/a.zip")).is_err());
        assert!(Manifest::parse(&manifest_json("0.2.0", "abc", "https://e/a.zip")).is_err());
        assert!(Manifest::parse(&manifest_json("0.2.0", SHA_ABC, "http://e/a.zip")).is_err());
        assert!(Manifest::parse("{}").is_err());
        assert!(Manifest::parse("not json").is_err());
    }

    #[test]
    fn manifest_allows_plain_http_only_from_this_machine() {
        assert!(Manifest::parse(&manifest_json("0.2.0", SHA_ABC, "http://127.0.0.1:8000/a.zip")).is_ok());
        assert!(Manifest::parse(&manifest_json("0.2.0", SHA_ABC, "http://localhost:8000/a.zip")).is_ok());
    }

    #[test]
    fn sha256_matches_known_value() {
        assert_eq!(sha256_hex(&b"abc"[..]).unwrap(), SHA_ABC);
    }

    #[test]
    fn download_is_checked_by_size_and_checksum() {
        let dir = TempDir::new("update");
        dir.write("u.zip", "abc");
        let path = dir.path().join("u.zip");
        assert!(verify_download(&path, &asset()).is_ok());
        let wrong_size = Asset { zip_size: 4, ..asset() };
        assert!(verify_download(&path, &wrong_size).unwrap_err().contains("サイズ"));
        let wrong_sum = Asset { zip_sha256: "0".repeat(64), ..asset() };
        assert!(verify_download(&path, &wrong_sum).unwrap_err().contains("チェックサム"));
    }

    #[test]
    fn missing_download_is_an_error() {
        let dir = TempDir::new("update-missing");
        assert!(verify_download(&dir.path().join("none.zip"), &asset()).is_err());
    }
}
