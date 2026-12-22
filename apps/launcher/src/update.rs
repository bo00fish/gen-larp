//! New versions: at the start the launcher asks GitHub for the newest release of GEN-LARP and,
//! if there is a newer one, the player whether to take it. On a yes its update file is fetched,
//! checked against the SHA-256 GitHub gives for it, and run: it replaces the files and opens
//! the launcher again. Nothing about the player or the PC is sent, and with the option off
//! nothing is asked at all.
//!
//! The Kerosene mod menu (MIT) is fetched from its own releases in the same way, when the
//! player asks for it, and put in `mods`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/bo00fish/gen-larp/releases/latest";
/// Files are taken from here alone, whatever the answer says.
const FILES: &str = "https://github.com/bo00fish/gen-larp/releases/download/";
const KEROSENE: &str = "https://api.github.com/repos/ACDevkit/Kerosene/releases/latest";
const KEROSENE_FILES: &str = "https://github.com/ACDevkit/Kerosene/releases/download/";
const MOST_BYTES: u64 = 1 << 30;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Newest,
    /// There is a newer one; the player has not said yes.
    Offered(Offer),
    Fetching { version: String, percent: u8 },
    Ready { version: String, file: PathBuf },
    /// Fetched and put in place (Kerosene).
    Done,
    Failed,
}

#[derive(Clone, Default)]
pub struct Updater(Arc<Mutex<State>>);

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    url: String,
    name: String,
    pub size: u64,
    sha256: String,
}

/// "v0.2.1" or "0.2.1" as numbers; `None` for anything else (a test build's name).
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    let v = [next()?, next()?, next()?];
    parts.next().is_none().then_some(v)
}

/// The update file of a release newer than `mine`, if its answer names a sound one.
fn offer(answer: &str, mine: &str) -> Option<Offer> {
    let release: serde_json::Value = serde_json::from_str(answer).ok()?;
    let tag = release["tag_name"].as_str()?;
    let version = numbers(tag)?;
    if version <= numbers(mine)? || release["draft"] == true || release["prerelease"] == true {
        return None;
    }
    let version = version.map(|n| n.to_string()).join(".");
    let name = format!("GEN-LARP-Update-{version}.exe");
    asset(&release, version, FILES, |n| n == name)
}

/// Kerosene's newest build for engines of this family.
fn kerosene(answer: &str) -> Option<Offer> {
    let release: serde_json::Value = serde_json::from_str(answer).ok()?;
    let version = release["tag_name"].as_str()?.trim_start_matches('v').to_owned();
    asset(&release, version, KEROSENE_FILES, |n| n.starts_with("Kerosene-") && n.ends_with("-larp.zip"))
}

/// The file of `release` whose name `is` the one, with its size and SHA-256, if it lies
/// under `files`.
fn asset(release: &serde_json::Value, version: String, files: &str, is: impl Fn(&str) -> bool) -> Option<Offer> {
    let file = release["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(&is))?;
    let name = file["name"].as_str()?.to_owned();
    let plain = name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) && !name.contains("..");
    let url = file["browser_download_url"].as_str()?;
    let sha256 = file["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let size = file["size"].as_u64()?;
    let sound = plain && url.starts_with(files) && sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    (sound && (1..=MOST_BYTES).contains(&size)).then(|| Offer { version, url: url.to_owned(), name, size, sha256 })
}

/// Which of the two DLSS 5 model files a file is, by its SHA-256 (as VODKA tells them apart).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// NVIDIA's own, signed: RTX 50 cards, from `dlss`.
    Signed,
    /// The one for RTX 20 to 40: never where NVIDIA's own loader looks.
    Compat,
    /// Another version: treated as `Compat`, as before.
    Unknown,
}

pub fn model(file: &Path) -> Option<Model> {
    Some(model_of(&sha256(&std::fs::read(file).ok()?)?))
}

fn model_of(sha256: &str) -> Model {
    match sha256 {
        "2bc19bc09a7b89dd44f73e2ac0108fcc586e2154bdd0830f242f4f040e28789f" => Model::Signed,
        "cdfa6c1ec784867182164c7836f324f087b5c9f374d0c9fe46f54999feabf3ed" => Model::Compat,
        _ => Model::Unknown,
    }
}

fn sha256(bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut hash = [0u8; 32];
    let len = u32::try_from(bytes.len()).ok()?;
    // SAFETY: the two buffers with their own lengths; no key.
    let status = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, bytes.as_ptr(), len, hash.as_mut_ptr(), 32)
    };
    (status == 0).then(|| hash.iter().map(|b| format!("{b:02x}")).collect())
}

/// A program of Windows' own, without a window.
fn quiet(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut c = Command::new(windows.join("System32").join(program));
    c.creation_flags(0x0800_0000).stdin(Stdio::null()).stderr(Stdio::null());
    c
}

/// curl, over HTTPS alone, redirects too.
fn curl(args: &[&str]) -> Command {
    let mut c = quiet("curl.exe");
    c.args(["-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https", "-A", "GEN-LARP-Launcher"]).args(args);
    c
}

/// GitHub's answer about a release.
fn asked(url: &str) -> Option<String> {
    let answer = curl(&["--max-time", "20", "-H", "Accept: application/vnd.github+json", url]).output().ok()?;
    answer.status.success().then(|| String::from_utf8_lossy(&answer.stdout).into_owned())
}

/// Runs the update over the launcher in `root`; it opens the launcher again at its end.
pub fn install(file: &Path, root: &Path) -> std::io::Result<()> {
    let mut c = Command::new(file);
    c.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"]);
    c.arg(format!("/DIR={}", root.display()));
    c.spawn().map(|_| ())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        // Neither a link nor anything else that is not a plain file or folder.
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

fn whole(file: &Path, offer: &Offer) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.len() == offer.size)
        && std::fs::read(file).ok().and_then(|b| sha256(&b)).as_deref() == Some(&offer.sha256)
}

impl Updater {
    pub fn state(&self) -> State {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, state: State) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = state;
    }

    /// Asks for a newer version on a thread of its own; `repaint` when something changed.
    pub fn begin(&self, repaint: impl Fn() + Send + 'static) {
        if matches!(self.state(), State::Checking | State::Fetching { .. } | State::Ready { .. }) {
            return;
        }
        self.set(State::Checking);
        let me = self.clone();
        std::thread::spawn(move || {
            me.set(match asked(LATEST) {
                None => State::Failed,
                Some(answer) => offer(&answer, env!("CARGO_PKG_VERSION")).map_or(State::Newest, State::Offered),
            });
            repaint();
        });
    }

    /// The player said yes: fetches and checks what is offered.
    pub fn accept(&self, folder: PathBuf, repaint: impl Fn() + Send + 'static) {
        let State::Offered(offer) = self.state() else { return };
        self.set(State::Fetching { version: offer.version.clone(), percent: 0 });
        let me = self.clone();
        std::thread::spawn(move || {
            me.set(match me.fetch(&offer, &folder, &repaint) {
                Some(file) => State::Ready { version: offer.version, file },
                None => State::Failed,
            });
            repaint();
        });
    }

    /// Fetches Kerosene and puts it in `mods`, on a thread of its own. The player's settings
    /// of it (`settings.ini`, `state.ini`) are not among its files and stay.
    pub fn begin_kerosene(&self, folder: PathBuf, mods: PathBuf, repaint: impl Fn() + Send + 'static) {
        if matches!(self.state(), State::Checking | State::Fetching { .. }) {
            return;
        }
        self.set(State::Checking);
        let me = self.clone();
        std::thread::spawn(move || {
            let put = || {
                let offer = kerosene(&asked(KEROSENE)?)?;
                let file = me.fetch(&offer, &folder, &repaint)?;
                let open = folder.join("kerosene");
                let _ = std::fs::remove_dir_all(&open);
                std::fs::create_dir_all(&open).ok()?;
                let unpacked = quiet("tar.exe").arg("-xf").arg(&file).arg("-C").arg(&open).arg("mods").status().ok()?.success();
                let from = open.join("mods");
                let sound = unpacked && from.join("Kerosene.asi").is_file() && from.join("ViceHook.dll").is_file();
                let done = sound && copy_tree(&from, &mods).is_ok();
                let _ = std::fs::remove_dir_all(&open);
                done.then_some(())
            };
            me.set(if put().is_some() { State::Done } else { State::Failed });
            repaint();
        });
    }

    /// The offer's file in `folder`, fetched if it is not there whole.
    fn fetch(&self, offer: &Offer, folder: &Path, repaint: &impl Fn()) -> Option<PathBuf> {
        let file = folder.join(&offer.name);
        if !whole(&file, offer) {
            let part = folder.join(format!("{}.part", offer.name));
            std::fs::create_dir_all(folder).ok()?;
            let _ = std::fs::remove_file(&part);
            let most = offer.size.to_string();
            let mut child = curl(&["--max-time", "3600", "--max-filesize", &most, "-o"])
                .arg(&part)
                .arg(&offer.url)
                .stdout(Stdio::null())
                .spawn()
                .ok()?;
            let done = loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Err(_) => break false,
                    Ok(None) => {}
                }
                let have = std::fs::metadata(&part).map_or(0, |m| m.len());
                self.set(State::Fetching { version: offer.version.clone(), percent: (have * 100 / offer.size).min(100) as u8 });
                repaint();
                std::thread::sleep(Duration::from_millis(400));
            };
            if !done || !whole(&part, offer) || std::fs::rename(&part, &file).is_err() {
                let _ = std::fs::remove_file(&part);
                return None;
            }
        }
        Some(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, url: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[
            {{"name":"GEN-LARP-Setup-0.3.0.exe","size":9,"digest":"{digest}","browser_download_url":"{url}"}},
            {{"name":"GEN-LARP-Update-0.3.0.exe","size":7,"digest":"{digest}","browser_download_url":"{url}"}}]}}"#
        )
    }

    #[test]
    fn only_a_newer_release_with_a_sound_file_is_offered() {
        let hash = format!("sha256:{}", "ab".repeat(32));
        let url = format!("{FILES}v0.3.0/GEN-LARP-Update-0.3.0.exe");
        let good = offer(&answer("v0.3.0", &url, &hash), "0.2.0").unwrap();
        assert_eq!((good.version.as_str(), good.size), ("0.3.0", 7));
        assert_eq!(offer(&answer("v0.3.0", &url, &hash), "0.3.0"), None, "the same");
        assert_eq!(offer(&answer("v0.3.0", &url, &hash), "0.10.0"), None, "an older one");
        assert_eq!(offer(&answer("v0.3.0", "https://example.com/x.exe", &hash), "0.2.0"), None, "from elsewhere");
        assert_eq!(offer(&answer("v0.3.0", &url, ""), "0.2.0"), None, "nothing to check it by");
        assert_eq!(offer("not an answer", "0.2.0"), None);
    }

    #[test]
    fn kerosene_is_taken_from_its_own_releases_alone() {
        let answer = |url: &str| {
            format!(
                r#"{{"tag_name":"v0.14.5-alpha","assets":[{{"name":"Kerosene-0.14.5-alpha-victory-darner.zip","size":1}},
                {{"name":"Kerosene-0.14.5-alpha-larp.zip","size":5,"digest":"sha256:{}","browser_download_url":"{url}"}}]}}"#,
                "0f".repeat(32)
            )
        };
        let good = kerosene(&answer(&format!("{KEROSENE_FILES}v0.14.5-alpha/Kerosene-0.14.5-alpha-larp.zip"))).unwrap();
        assert_eq!((good.version.as_str(), good.name.as_str()), ("0.14.5-alpha", "Kerosene-0.14.5-alpha-larp.zip"));
        assert_eq!(kerosene(&answer("https://github.com/someone/Kerosene/releases/download/x.zip")), None);
    }

    /// Asks GitHub: run by hand (`--ignored`).
    #[test]
    #[ignore = "uses the network"]
    fn kerosene_is_fetched_and_put_in_place() {
        let folder = std::env::temp_dir().join(format!("gen-larp-update-{}", std::process::id()));
        let (me, mods) = (Updater::default(), folder.join("mods"));
        std::fs::create_dir_all(mods.join("Kerosene")).unwrap();
        std::fs::write(mods.join("Kerosene").join("settings.ini"), "mine").unwrap();
        me.begin_kerosene(folder.join("got"), mods.clone(), || {});
        while matches!(me.state(), State::Checking | State::Fetching { .. }) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(me.state(), State::Done);
        assert!(mods.join("Kerosene.asi").is_file() && mods.join("Kerosene").join("weapons.txt").is_file());
        assert_eq!(std::fs::read_to_string(mods.join("Kerosene").join("settings.ini")).unwrap(), "mine");
        let own = Updater::default();
        own.begin(|| {});
        while matches!(own.state(), State::Checking | State::Fetching { .. }) {
            std::thread::sleep(Duration::from_millis(100));
        }
        println!("own: {:?}", own.state());
        assert_ne!(own.state(), State::Failed);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_two_models_are_told_apart() {
        assert_eq!(model_of("2bc19bc09a7b89dd44f73e2ac0108fcc586e2154bdd0830f242f4f040e28789f"), Model::Signed);
        assert_eq!(model_of("cdfa6c1ec784867182164c7836f324f087b5c9f374d0c9fe46f54999feabf3ed"), Model::Compat);
        assert_eq!(model_of(""), Model::Unknown);
    }

    #[test]
    fn a_file_is_checked_by_its_sha256() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
