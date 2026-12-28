//! The update check (P17-S2, no egui). Opt-in: nothing is sent unless the user
//! asks, and then only the request to GitHub. A portable Windows copy can
//! replace itself after checking the download against the release's SHA-256
//! sums; the sums guard against a damaged download, not a forged release (the
//! builds are unsigned).

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub const LATEST: &str = "https://api.github.com/repos/azam-data/DocuRevised/releases/latest";
/// Downloads are only taken from the project's own releases.
const DOWNLOADS: &str = "https://github.com/azam-data/DocuRevised/releases/";
const ZIP: &str = "Ledger-windows-x64-portable.zip";
const SUMS: &str = "SHA256SUMS";
const MARKER: &str = "installed.txt";
const DAY: u64 = 24 * 60 * 60;
const FILE: &str = "update.txt";
const LIMIT: u64 = 300 << 20;

pub trait Fetch: Send {
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// The real network.
pub struct Web;

impl Fetch for Web {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        use ureq::tls::{RootCerts, TlsConfig};
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(std::time::Duration::from_secs(600)))
            .timeout_connect(Some(std::time::Duration::from_secs(15)))
            .tls_config(
                TlsConfig::builder()
                    .root_certs(RootCerts::PlatformVerifier)
                    .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
                    .build(),
            )
            .build()
            .into();
        let mut response = agent.get(url).header("User-Agent", "Ledger").call().map_err(|e| e.to_string())?;
        response.body_mut().with_config().limit(LIMIT).read_to_vec().map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    zip: Option<String>,
    sums: Option<String>,
}

pub fn parse_release(json: &[u8]) -> Result<Release, String> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("the answer names no release")?;
    let ours = |url: &serde_json::Value| url.as_str().filter(|u| u.starts_with(DOWNLOADS)).map(str::to_string);
    let asset = |name: &str| {
        v["assets"].as_array()?.iter().find(|a| a["name"] == name).and_then(|a| ours(&a["browser_download_url"]))
    };
    Ok(Release {
        version: tag.trim_start_matches('v').to_string(),
        notes: v["body"].as_str().unwrap_or_default().to_string(),
        page: ours(&v["html_url"]).unwrap_or_else(|| format!("{DOWNLOADS}latest")),
        zip: asset(ZIP),
        sums: asset(SUMS),
    })
}

/// Whether version `a` is newer than `b` (major.minor.patch).
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| {
        let mut p = v.split(['.', '-', '+']).map(|x| x.parse::<u64>().unwrap_or(0));
        [p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0)]
    };
    parts(a) > parts(b)
}

/// The newer release, if there is one.
pub fn check(fetch: &dyn Fetch, current: &str) -> Result<Option<Release>, String> {
    let release = parse_release(&fetch.get(LATEST)?)?;
    Ok(newer(&release.version, current).then_some(release))
}

/// A portable Windows copy replaces itself; other copies get the download page.
pub fn can_replace(exe: &Path) -> bool {
    cfg!(windows) && !exe.with_file_name(MARKER).exists()
}

impl Release {
    pub fn has_download(&self) -> bool {
        self.zip.is_some() && self.sums.is_some()
    }
}

/// Download, check and put the new program where `exe` is. The running one is
/// renamed aside (Windows allows that) and removed at the next start.
pub fn install(fetch: &dyn Fetch, release: &Release, exe: &Path) -> Result<(), String> {
    let (Some(zip), Some(sums)) = (&release.zip, &release.sums) else {
        return Err("this release has no portable download".into());
    };
    let sums = String::from_utf8_lossy(&fetch.get(sums)?).into_owned();
    let wanted = sums
        .lines()
        .filter_map(|l| l.split_once(char::is_whitespace))
        .find(|(_, name)| name.trim().trim_start_matches('*') == ZIP)
        .map(|(sum, _)| sum.to_lowercase())
        .ok_or("the release lists no checksum for the download")?;
    let bytes = fetch.get(zip)?;
    let found: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if found != wanted {
        return Err("the download is damaged (checksum differs); nothing was changed".into());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let name = archive
        .file_names()
        .filter_map(Result::ok)
        .find(|n| n.replace('\\', "/").ends_with("ledger.exe"))
        .map(|n| n.into_owned())
        .ok_or("the download holds no program")?;
    let mut program = vec![];
    archive
        .by_name(&name)
        .map_err(|e| e.to_string())?
        .take(LIMIT)
        .read_to_end(&mut program)
        .map_err(|e| e.to_string())?;
    let (new, old) = (beside(exe, "new"), beside(exe, "old"));
    fs::write(&new, program).map_err(|e| format!("cannot write next to the program: {e}"))?;
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).map_err(|e| format!("cannot replace the program: {e}"))?;
    if let Err(e) = fs::rename(&new, exe) {
        let _ = fs::rename(&old, exe);
        return Err(format!("cannot replace the program: {e}"));
    }
    Ok(())
}

fn beside(exe: &Path, what: &str) -> PathBuf {
    exe.with_extension(format!("{what}.exe"))
}

/// Remove what the last update left.
pub fn remove_old(exe: &Path) {
    let _ = fs::remove_file(beside(exe, "old"));
}

/// Whether to check at start, and when it last did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settings {
    pub at_start: bool,
    pub last: u64,
    file: Option<PathBuf>,
}

impl Settings {
    pub fn load(profile: &Path) -> Self {
        let file = profile.join(FILE);
        let text = fs::read_to_string(&file).unwrap_or_default();
        let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key));
        Self {
            at_start: value("at_start=") == Some("true"),
            last: value("last=").and_then(|v| v.parse().ok()).unwrap_or(0),
            file: Some(file),
        }
    }

    pub fn store(&self) {
        if let Some(file) = &self.file {
            let _ = file.parent().map(fs::create_dir_all);
            let _ = fs::write(file, format!("at_start={}\nlast={}\n", self.at_start, self.last));
        }
    }

    /// At most once a day, and only if the user turned it on.
    pub fn due(&self, now: u64) -> bool {
        self.at_start && (now >= self.last + DAY || now < self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::Write;

    struct Fake(HashMap<String, Vec<u8>>);

    impl Fetch for Fake {
        fn get(&self, url: &str) -> Result<Vec<u8>, String> {
            self.0.get(url).cloned().ok_or_else(|| "offline".into())
        }
    }

    fn release(sum_of: Option<&[u8]>) -> Fake {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("Ledger/ledger.exe", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"new program").unwrap();
        let zip = zip.finish().unwrap().into_inner();
        let sum: String = Sha256::digest(sum_of.unwrap_or(&zip)).iter().map(|b| format!("{b:02x}")).collect();
        let at = |name: &str| format!("{DOWNLOADS}download/v1.2.0/{name}");
        let json = serde_json::json!({
            "tag_name": "v1.2.0", "body": "Fixes.", "html_url": format!("{DOWNLOADS}tag/v1.2.0"),
            "assets": [
                {"name": ZIP, "browser_download_url": at(ZIP)},
                {"name": SUMS, "browser_download_url": at(SUMS)},
            ],
        });
        Fake(HashMap::from([
            (LATEST.to_string(), serde_json::to_vec(&json).unwrap()),
            (at(ZIP), zip),
            (at(SUMS), format!("{sum}  {ZIP}\n").into_bytes()),
        ]))
    }

    #[test]
    fn only_a_newer_version_is_offered() {
        assert!(check(&release(None), "1.1.9").unwrap().is_some());
        assert_eq!(check(&release(None), "1.2.0").unwrap(), None);
        assert_eq!(check(&release(None), "1.10.0").unwrap(), None);
        assert!(check(&Fake(HashMap::new()), "0.1.0").is_err());
    }

    #[test]
    fn downloads_from_elsewhere_are_ignored() {
        let json = br#"{"tag_name":"v9.0.0","assets":[{"name":"SHA256SUMS","browser_download_url":"https://example.com/x"}]}"#;
        let r = parse_release(json).unwrap();
        assert!(!r.has_download());
        assert!(r.page.starts_with(DOWNLOADS));
    }

    #[test]
    fn install_checks_the_sum_before_touching_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("ledger.exe");
        fs::write(&exe, "old program").unwrap();
        let bad = release(Some(b"something else"));
        let r = check(&bad, "0.1.0").unwrap().unwrap();
        assert!(install(&bad, &r, &exe).unwrap_err().contains("checksum"));
        assert_eq!(fs::read_to_string(&exe).unwrap(), "old program");

        let good = release(None);
        install(&good, &r, &exe).unwrap();
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new program");
        remove_old(&exe);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn off_until_turned_on_and_once_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings::load(dir.path());
        assert!(!s.due(10 * DAY));
        (s.at_start, s.last) = (true, 10 * DAY);
        s.store();
        let s = Settings::load(dir.path());
        assert!(!s.due(10 * DAY + 60));
        assert!(s.due(11 * DAY));
    }
}
