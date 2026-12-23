//! Checking GitHub for a newer release and installing it.
//!
//! The check asks the GitHub API for the latest release (no account, no
//! data about you beyond the request itself) and compares its tag with this
//! build's version. Installing downloads the release asset for this
//! platform, verifies it against the release's `SHA256SUMS.txt`, and swaps
//! it in: macOS replaces the running `DataBug.app`, Windows runs the setup
//! silently, Linux reruns the bundled `install.sh`. DataBug then restarts.
//! Nothing is installed unless you click Update.
//!
//! Downloads use the system `curl` (part of macOS, Windows 10+ and most
//! Linux distributions), so no TLS stack is compiled into DataBug for this.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const REPO: &str = "hayes-roach/DataBug";

/// This build's version.
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// A dot-separated SemVer pre-release identifier.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum PreId {
    Numeric(u64),
    AlphaNum(String),
}

/// Parsed semantic version with SemVer 2.0.0 precedence ordering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Vec<PreId>,
}

impl Version {
    pub const ZERO: Self = Self { major: 0, minor: 0, patch: 0, prerelease: Vec::new() };
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.prerelease.is_empty() {
            f.write_str("-")?;
            for (i, id) in self.prerelease.iter().enumerate() {
                if i > 0 {
                    f.write_str(".")?;
                }
                match id {
                    PreId::Numeric(n) => write!(f, "{n}")?,
                    PreId::AlphaNum(s) => f.write_str(s)?,
                }
            }
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)).then_with(|| match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            (false, false) => self.prerelease.cmp(&other.prerelease),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone)]
pub struct Release {
    /// Tag as published, e.g. `v0.2.0`.
    pub tag: String,
    pub version: Version,
    pub notes: String,
    pub page: String,
    /// (file name, download URL)
    pub assets: Vec<(String, String)>,
    /// (file name, size in bytes), for the download's progress
    pub sizes: Vec<(String, u64)>,
}

impl Release {
    pub fn version_string(&self) -> String {
        self.version.to_string()
    }

    fn asset(&self, name: &str) -> Option<&str> {
        self.assets.iter().find(|(n, _)| n == name).map(|(_, u)| u.as_str())
    }
}

/// Parse `v1.2.3`, `1.2`, `1.2.3-beta.1`, `1.2.3+build` into a [`Version`]; anything else → `None`.
pub fn parse_version(s: &str) -> Option<Version> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let without_build = s.split('+').next()?;
    let (core, pre_str) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };
    let mut it = core.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next().unwrap_or("0").parse().ok()?;
    let patch = it.next().unwrap_or("0").parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    let prerelease = match pre_str {
        None => Vec::new(),
        Some("") => return None,
        Some(p) => {
            let mut ids = Vec::new();
            for part in p.split('.') {
                if part.is_empty() {
                    return None;
                }
                if part.bytes().all(|b| b.is_ascii_digit()) {
                    ids.push(PreId::Numeric(part.parse().ok()?));
                } else {
                    ids.push(PreId::AlphaNum(part.to_string()));
                }
            }
            ids
        }
    };
    Some(Version { major, minor, patch, prerelease })
}

/// Where the release information comes from. `DATABUG_UPDATE_URL` points
/// somewhere else (a mirror, or a local file for testing).
fn latest_url() -> String {
    std::env::var("DATABUG_UPDATE_URL").unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}/releases/latest"))
}

fn curl() -> Command {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-time",
        "600",
        "--retry",
        "2",
    ]);
    c.arg("--user-agent").arg(format!("DataBug/{}", current_version()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

fn fetch_text(url: &str) -> Result<String, String> {
    let out = curl().arg("--header").arg("Accept: application/vnd.github+json").arg("--").arg(url).output().map_err(|e| format!("Couldn't run curl to check for updates: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Couldn't reach GitHub: {}", err.trim().lines().last().unwrap_or("request failed")));
    }
    String::from_utf8(out.stdout).map_err(|_| "GitHub sent an unreadable answer".to_string())
}

/// Download `url` to `to`, reporting how far it got (bytes so far, and the
/// fraction when the size is known) about four times a second.
fn download_progress(url: &str, to: &Path, size: Option<u64>, progress: &dyn Fn(u64, Option<f32>)) -> Result<(), String> {
    download_progress_with(curl(), url, to, size, progress)
}

fn download_progress_with(mut cmd: Command, url: &str, to: &Path, size: Option<u64>, progress: &dyn Fn(u64, Option<f32>)) -> Result<(), String> {
    let _ = std::fs::remove_file(to);
    let mut child = cmd.arg("--output").arg(to).arg("--").arg(url).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().map_err(|e| format!("Couldn't run curl: {e}"))?;
    loop {
        let got = std::fs::metadata(to).map(|m| m.len()).unwrap_or(0);
        progress(got, size.filter(|&s| s > 0).map(|s| (got as f32 / s as f32).min(1.0)));
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                let mut err = String::new();
                if let Some(mut e) = child.stderr.take() {
                    use std::io::Read as _;
                    let _ = e.read_to_string(&mut err);
                }
                return Err(format!("Download failed: {}", err.trim().lines().last().unwrap_or("request failed")));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(250)),
            Err(e) => return Err(format!("Download failed: {e}")),
        }
    }
}

fn download(url: &str, to: &Path) -> Result<(), String> {
    let out = curl().arg("--output").arg(to).arg("--").arg(url).output().map_err(|e| format!("Couldn't run curl: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("Download failed: {}", String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or("request failed")))
    }
}

/// Parse the GitHub "latest release" JSON.
pub fn parse_release(json: &str) -> Result<Release, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("Unexpected answer from GitHub: {e}"))?;
    let tag = v["tag_name"].as_str().ok_or("The latest release has no tag")?.to_string();
    let version = parse_version(&tag).ok_or_else(|| format!("Can't read the release version “{tag}”"))?;
    let assets = v["assets"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| Some((x["name"].as_str()?.to_string(), x["browser_download_url"].as_str()?.to_string()))).collect())
        .unwrap_or_default();
    let sizes = v["assets"].as_array().map(|a| a.iter().filter_map(|x| Some((x["name"].as_str()?.to_string(), x["size"].as_u64()?))).collect()).unwrap_or_default();
    Ok(Release {
        tag,
        version,
        notes: v["body"].as_str().unwrap_or("").to_string(),
        page: v["html_url"].as_str().map(str::to_string).unwrap_or_else(|| format!("https://github.com/{REPO}/releases/latest")),
        assets,
        sizes,
    })
}

/// The latest release if it's newer than this build, with its notes
/// replaced by what changed since this build: the CHANGELOG entries of every
/// version in between, read from the release's tag.
pub fn check() -> Result<Option<Release>, String> {
    let mut r = parse_release(&fetch_text(&latest_url())?)?;
    let current = parse_version(current_version()).unwrap_or(Version::ZERO);
    if r.version <= current {
        return Ok(None);
    }
    let changelog = fetch_text(&format!("https://raw.githubusercontent.com/{REPO}/{}/CHANGELOG.md", r.tag)).unwrap_or_default();
    let changes = changes_since(&changelog, &current, &r.version);
    r.notes = if changes.is_empty() { release_notes_only(&r.notes) } else { changes };
    Ok(Some(r))
}

/// The CHANGELOG entries of the versions after `current` up to `latest`,
/// newest first, as plain text: each version's number, then its sections
/// (Added, Fixed, …) and their items as bullets.
pub fn changes_since(changelog: &str, current: &Version, latest: &Version) -> String {
    let mut out = String::new();
    let mut take = false;
    for line in changelog.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            // `## [0.38.0] - 2026-12-20`; `## [Unreleased]` isn't a version
            let v = head.trim_start_matches('[').split([']', ' ']).next().and_then(parse_version);
            take = v.as_ref().is_some_and(|v| v > current && v <= latest);
            if let Some(v) = v.filter(|_| take) {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&format!("{v}\n"));
            }
            continue;
        }
        if !take {
            continue;
        }
        let line = line.trim_end();
        if let Some(section) = line.strip_prefix("### ") {
            out.push_str(&format!("{}\n", section.trim()));
        } else if let Some(item) = line.trim_start().strip_prefix("- ") {
            let indent = if line.starts_with("  ") { "    " } else { "  " };
            out.push_str(&format!("{indent}• {}\n", plain(item)));
        } else if !line.trim().is_empty() && out.ends_with('\n') && !out.is_empty() {
            // a wrapped item continues on the next line
            out.pop();
            out.push_str(&format!(" {}\n", plain(line.trim())));
        }
    }
    out.trim_end().to_string()
}

/// Markdown emphasis and code marks dropped, for a plain label; links keep
/// their text.
fn plain(s: &str) -> String {
    let s = strip_code_marks(&s.replace("**", ""));
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    // [text](url) -> text
    while let Some(i) = rest.find('[') {
        let Some(j) = rest[i..].find("](").map(|j| i + j) else { break };
        let Some(k) = rest[j..].find(')').map(|k| j + k) else { break };
        out.push_str(&rest[..i]);
        out.push_str(&rest[i + 1..j]);
        rest = &rest[k + 1..];
    }
    out.push_str(rest);
    out.replace('*', "")
}

/// Code spans without their backticks: `` `a` `` -> `a`, and a span of
/// two backticks keeps a backtick inside it (`` ` `` -> `).
fn strip_code_marks(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('`') {
        out.push_str(&rest[..i]);
        let run = rest[i..].chars().take_while(|&c| c == '`').count();
        let after = &rest[i + run..];
        let close = "`".repeat(run);
        // the closing run of the same length
        match after.find(&close).filter(|&j| !after[j + run..].starts_with('`')) {
            Some(j) => {
                let code = &after[..j];
                let code = if code.len() > 2 && code.starts_with(' ') && code.ends_with(' ') { &code[1..code.len() - 1] } else { code };
                out.push_str(code);
                rest = &after[j + run..];
            }
            None => {
                out.push_str(&rest[i..i + run]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A release's notes without its install instructions, for when the
/// CHANGELOG can't be read.
fn release_notes_only(body: &str) -> String {
    let mut out = Vec::new();
    let mut skip = false;
    for line in body.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            skip = h.trim().eq_ignore_ascii_case("install");
        }
        if !skip {
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

/// How this copy of DataBug was installed, which decides how it updates.
#[derive(Debug, Clone, PartialEq)]
pub enum InstallKind {
    /// `…/DataBug.app` on macOS
    MacApp(PathBuf),
    /// Installed by the Windows setup; `true` when installed for all users.
    WindowsSetup(bool),
    /// `databug` from the Linux install script (`~/.local/bin` or the folder
    /// chosen on first install)
    LinuxLocal(PathBuf),
    /// Built from source or run from somewhere else: update by hand.
    Manual(String),
}

/// How this copy was installed. Worked out once per run: the update window
/// asks every frame, and on Windows the answer needs a registry query.
pub fn install_kind() -> InstallKind {
    static KIND: std::sync::OnceLock<InstallKind> = std::sync::OnceLock::new();
    KIND.get_or_init(detect_install_kind).clone()
}

fn detect_install_kind() -> InstallKind {
    let Ok(exe) = std::env::current_exe().and_then(|p| p.canonicalize().or(Ok(p))) else { return InstallKind::Manual("Can't tell where DataBug is running from".into()) };
    if exe.components().any(|c| c.as_os_str() == "target") {
        return InstallKind::Manual("This is a build from source. Update it with `git pull` and `cargo build --release`.".into());
    }
    if let Some(how) = package_manager(&exe) {
        return InstallKind::Manual(how.into());
    }
    if cfg!(target_os = "macos") {
        if let Some(app) = exe.ancestors().nth(3).filter(|p| p.extension().map(|e| e == "app").unwrap_or(false)) {
            return InstallKind::MacApp(app.to_path_buf());
        }
        return InstallKind::Manual("DataBug isn't running from DataBug.app, so it can't replace itself.".into());
    }
    if cfg!(windows) {
        let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        if dir.join("unins000.exe").exists() {
            // the setup registers a per-user install under HKCU, wherever its folder is
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
            let per_user = local.map(|l| dir.starts_with(l)).unwrap_or(false) || windows_per_user_install();
            return InstallKind::WindowsSetup(!per_user);
        }
        return InstallKind::Manual("This copy wasn't installed with the DataBug setup (portable zip), so update it by downloading the new version.".into());
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if exe == home.join(".local/bin/databug") || linux_install_dir(&home).is_some_and(|d| exe == d.join("databug")) {
        return InstallKind::LinuxLocal(exe);
    }
    InstallKind::Manual("DataBug wasn't installed with install.sh, so update it the way you installed it.".into())
}

/// How to update a copy that a package manager installed (it would undo an
/// update DataBug made itself, or refuse to), or None.
fn package_manager(exe: &Path) -> Option<&'static str> {
    let path = exe.to_string_lossy().replace('\\', "/").to_lowercase();
    if path.contains("/scoop/apps/") {
        Some("DataBug was installed with Scoop, so update it with `scoop update databug`.")
    } else if path.contains("/cellar/databug/") || path.contains("/linuxbrew/") {
        Some("DataBug was installed with Homebrew, so update it with `brew upgrade databug`.")
    } else if path.starts_with("/usr/bin/") {
        Some("DataBug was installed with your system's package manager, so update it there.")
    } else {
        None
    }
}

/// The folder install.sh put DataBug in on Linux, when it wasn't the default.
fn linux_install_dir(home: &Path) -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let text = std::fs::read_to_string(config.join("databug").join("install-dir")).ok()?;
    let dir = text.lines().next()?.trim();
    (!dir.is_empty()).then(|| PathBuf::from(dir))
}

/// Whether the Windows setup registered DataBug for this user only.
fn windows_per_user_install() -> bool {
    if !cfg!(windows) {
        return false;
    }
    let mut c = Command::new("reg");
    c.args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6F0C1D8E-3B7A-4E52-9C1D-DA7ABA6B0001}_is1"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c.output().map(|o| o.status.success()).unwrap_or(false)
}

/// Delete what earlier updates left in the temp folder (`databug-update-*`:
/// the download, the unpacked app and the swap script). Run at startup, when
/// any update has finished; a file still in use is skipped and goes next time.
pub fn remove_old_downloads() {
    remove_old_downloads_in(&std::env::temp_dir());
}

fn remove_old_downloads_in(tmp: &Path) {
    let Ok(entries) = std::fs::read_dir(tmp) else { return };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with("databug-update-") && e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn random_hex_16() -> String {
    #[cfg(unix)]
    {
        use std::io::Read as _;
        let mut buf = [0u8; 16];
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(&mut buf).is_ok() {
                return buf.iter().map(|b| format!("{b:02x}")).collect();
            }
        }
    }
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut h1 = RandomState::new().build_hasher();
    h1.write_u32(std::process::id());
    h1.write_u64(n);
    h1.write_u128(nanos);
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(h1.finish());
    h2.write_u128(nanos ^ 0x9e37_79b9_7f4a_7c15);
    format!("{:016x}{:016x}", h1.finish(), h2.finish())
}

fn create_dir_0700(path: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

fn create_private_temp_dir_in(base: &Path) -> Result<PathBuf, String> {
    for _ in 0..16 {
        let dir = base.join(format!("databug-update-{}", random_hex_16()));
        match create_dir_0700(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Couldn't create {}: {e}", dir.display())),
        }
    }
    Err("Couldn't create a private temporary directory for the update".into())
}

fn asset_name() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("DataBug-macos-universal.zip")
    } else if cfg!(windows) {
        Some("DataBug-windows-x86_64-setup.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("DataBug-linux-x86_64.tar.gz")
    } else {
        None
    }
}

/// SHA-256 of a file, lower-case hex.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).map_err(|e| e.to_string())?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Find `name`'s checksum in a `sha256sum` style list.
pub fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let sum = it.next()?;
        let file = it.next()?.trim_start_matches('*');
        (file == name).then(|| sum.to_ascii_lowercase())
    })
}

/// What happened after an install step, for the UI.
pub enum Installed {
    /// The new version is in place (or the installer is running); quit so
    /// the helper can finish and start the new version.
    Restart,
}

/// Download, verify and install `r`. Runs for a while; call it off the UI thread.
/// Download, verify and install `r`. `progress` gets a line to show and,
/// while downloading, how far along it is (0 to 1).
pub fn install(r: &Release, progress: &dyn Fn(&str, Option<f32>)) -> Result<Installed, String> {
    let kind = install_kind();
    if let InstallKind::Manual(why) = &kind {
        return Err(why.clone());
    }
    let name = asset_name().ok_or("There's no download for this platform yet")?;
    let url = r.asset(name).ok_or_else(|| format!("The release has no {name}"))?;
    let dir = create_private_temp_dir_in(&std::env::temp_dir())?;
    let file = dir.join(name);

    let size = r.sizes.iter().find(|(n, _)| n == name).map(|(_, s)| *s);
    let mb = |b: u64| b as f64 / 1_048_576.0;
    let version = r.version_string();
    download_progress(url, &file, size, &|got, frac| {
        let line = match size {
            Some(total) if total > 0 => format!("Downloading DataBug {version}: {:.1} of {:.1} MB", mb(got), mb(total)),
            _ => format!("Downloading DataBug {version}: {:.1} MB", mb(got)),
        };
        progress(&line, frac);
    })?;

    progress("Verifying the download…", None);
    let sums_url = r.asset("SHA256SUMS.txt").ok_or("The release has no SHA256SUMS.txt, so the download can't be verified")?;
    let sums_file = dir.join("SHA256SUMS.txt");
    download(sums_url, &sums_file)?;
    let sums = std::fs::read_to_string(&sums_file).map_err(|e| e.to_string())?;
    let want = expected_sum(&sums, name).ok_or_else(|| format!("SHA256SUMS.txt doesn't list {name}"))?;
    let got = sha256_file(&file)?;
    if got != want {
        return Err(format!("The download is damaged or was changed (checksum {got} instead of {want}). Nothing was installed."));
    }

    progress("Installing…", None);
    match kind {
        InstallKind::MacApp(app) => install_mac(&app, &file, &dir, progress),
        InstallKind::WindowsSetup(all_users) => install_windows(&file, all_users),
        InstallKind::LinuxLocal(exe) => install_linux(&exe, &file, &dir),
        InstallKind::Manual(why) => Err(why),
    }
}

fn run(cmd: &mut Command, what: &str) -> Result<(), String> {
    let out = cmd.output().map_err(|e| format!("{what}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("{what}: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn relaunch_wanted() -> bool {
    std::env::var_os("DATABUG_UPDATE_NO_RELAUNCH").is_none()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const SWAP_SCRIPT: &str = r#"#!/bin/sh
set -u
PID="$1"; APP="$2"; NEW="$3"; OPEN="$4"
case "$APP" in *.app) ;; *) exit 1 ;; esac
while kill -0 "$PID" 2>/dev/null; do sleep 0.3; done
OLD="$APP.previous"
rm -rf "$OLD"
if mv "$APP" "$OLD" && ditto "$NEW" "$APP"; then
  rm -rf "$OLD"
else
  rm -rf "$APP"; mv "$OLD" "$APP"
fi
xattr -dr com.apple.quarantine "$APP" 2>/dev/null || true
# a new icon shows in Finder and the Dock only once macOS re-reads the bundle
touch "$APP"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP" 2>/dev/null || true
[ "$OPEN" = 1 ] && open "$APP"
exit 0
"#;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn verify_mac_app(app: &Path) -> Result<(), String> {
    run(Command::new("codesign").args(["--verify", "--deep", "--strict"]).arg(app), "The update's code signature could not be verified")?;
    run(Command::new("spctl").args(["--assess", "--type", "execute"]).arg(app), "The update failed macOS Gatekeeper assessment")?;
    Ok(())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn install_mac(app: &Path, zip: &Path, dir: &Path, progress: &dyn Fn(&str, Option<f32>)) -> Result<Installed, String> {
    let parent = app.parent().ok_or("Can't find the folder DataBug.app is in")?;
    let probe = parent.join(".databug-update-check");
    std::fs::write(&probe, b"").map_err(|_| format!("DataBug can't write to {}. Move DataBug.app to a folder you can change (like Applications), or update from the release page.", parent.display()))?;
    let _ = std::fs::remove_file(&probe);
    let unpacked = dir.join("unpacked");
    let _ = std::fs::remove_dir_all(&unpacked);
    run(Command::new("ditto").arg("-x").arg("-k").arg(zip).arg(&unpacked), "Couldn't unpack the update")?;
    let new_app = find_named(&unpacked, "DataBug.app", 3).ok_or("The download doesn't contain DataBug.app")?;
    // Verify code signature and Gatekeeper notarization before replacing the running app.
    progress("Checking the new version…", None);
    verify_mac_app(&new_app)?;
    progress("Installing…", None);
    // A helper waits for DataBug to quit, swaps the app (keeping the old one
    // until the new one is in place) and opens the new version.
    let script = dir.join("swap.sh");
    std::fs::write(&script, SWAP_SCRIPT).map_err(|e| e.to_string())?;
    Command::new("/bin/sh")
        .arg(&script)
        .arg(std::process::id().to_string())
        .arg(app)
        .arg(&new_app)
        .arg(if relaunch_wanted() { "1" } else { "0" })
        .spawn()
        .map_err(|e| format!("Couldn't start the updater: {e}"))?;
    Ok(Installed::Restart)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn install_windows(setup: &Path, all_users: bool) -> Result<Installed, String> {
    // The setup closes DataBug if it's still open, installs over the same
    // folder, and starts the new version (`/relaunch=1`).
    let mut c = Command::new(setup);
    c.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]);
    c.arg(if all_users { "/ALLUSERS" } else { "/CURRENTUSER" });
    if relaunch_wanted() {
        c.arg("/relaunch=1");
    }
    c.spawn().map_err(|e| format!("Couldn't start the installer: {e}"))?;
    Ok(Installed::Restart)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn install_linux(exe: &Path, tarball: &Path, dir: &Path) -> Result<Installed, String> {
    let unpacked = dir.join("unpacked");
    let _ = std::fs::remove_dir_all(&unpacked);
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    run(Command::new("tar").arg("xzf").arg(tarball).arg("-C").arg(&unpacked), "Couldn't unpack the update")?;
    let script = unpacked.join("DataBug").join("install.sh");
    if !script.exists() {
        return Err("The download doesn't contain install.sh".into());
    }
    // install.sh replaces the file rather than writing into it, so the
    // running copy keeps working until it quits
    run(Command::new("sh").arg(&script), "The install script failed")?;
    if relaunch_wanted() {
        Command::new("/bin/sh")
            .arg("-c")
            .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.3; done; exec \"$2\"")
            .arg("databug-relaunch")
            .arg(std::process::id().to_string())
            .arg(exe)
            .spawn()
            .map_err(|e| format!("Couldn't restart DataBug: {e}"))?;
    }
    Ok(Installed::Restart)
}

fn find_named(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let p = dir.join(name);
    if p.exists() {
        return Some(p);
    }
    if depth == 0 {
        return None;
    }
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        if e.path().is_dir() {
            if let Some(f) = find_named(&e.path(), name, depth - 1) {
                return Some(f);
            }
        }
    }
    None
}

/// Check that `url` is a well-formed `https://` URL with a host and no control/whitespace characters.
pub fn is_valid_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.is_empty() && !authority.starts_with(':')
}

/// Open an `https://` release page in the browser. Non-`https://` URLs are rejected.
pub fn open_page(url: &str) {
    if !is_valid_https_url(url) {
        return;
    }
    let _ = if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else if cfg!(windows) {
        Command::new("explorer").arg(url).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
}

/// Open a locally saved file with the system's default application.
pub fn open_local_file(path: &Path) {
    let _ = if cfg!(target_os = "macos") {
        Command::new("open").arg(path).spawn()
    } else if cfg!(windows) {
        Command::new("explorer").arg(path).spawn()
    } else {
        Command::new("xdg-open").arg(path).spawn()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whats_new_reads_the_real_changelog() {
        let changelog = include_str!("../../../CHANGELOG.md");
        let v = |s: &str| parse_version(s).unwrap();
        let notes = changes_since(changelog, &v("0.35.0"), &v("0.38.0"));
        println!("{notes}");
        for ver in ["0.38.0\n", "0.37.2\n", "0.37.1\n", "0.37.0\n", "0.36.0\n"] {
            assert!(notes.contains(ver), "{ver}");
        }
        assert!(!notes.contains("0.35.0\n") && !notes.contains("Unreleased"));
        assert!(notes.lines().any(|l| l.starts_with("  • ")));
        assert!(notes.contains("typing ', \" or ` adds"), "{notes}");
    }

    #[test]
    fn whats_new_lists_every_version_since_this_one() {
        let changelog = "# Changelog\n\n## [Unreleased]\n\n- not released yet\n\n## [0.38.0] - 2026-12-20\n\n### Added\n\n- Query editor: typing `'` adds the closing quote (Settings → *Auto-close quotes*)\n\n## [0.37.2] - 2026-12-20\n\n### Fixed\n\n- Exporting results no longer crashes on Linux\n- A **long** item\n  that wraps, see [the docs](https://example.com)\n\n## [0.37.1] - 2026-12-20\n\n### Fixed\n\n- Older fix\n";
        let v = |s: &str| parse_version(s).unwrap();
        assert_eq!(
            changes_since(changelog, &v("0.37.1"), &v("0.38.0")),
            "0.38.0\nAdded\n  • Query editor: typing ' adds the closing quote (Settings → Auto-close quotes)\n\n0.37.2\nFixed\n  • Exporting results no longer crashes on Linux\n  • A long item that wraps, see the docs"
        );
        // only the newest when one version behind; nothing when up to date
        assert!(changes_since(changelog, &v("0.37.2"), &v("0.38.0")).starts_with("0.38.0\nAdded"));
        assert!(!changes_since(changelog, &v("0.37.2"), &v("0.38.0")).contains("0.37.2"));
        assert_eq!(changes_since(changelog, &v("0.38.0"), &v("0.38.0")), "");
        // without a CHANGELOG, the release notes lose their install section
        assert_eq!(release_notes_only("## Install\n\ncurl … | sh\n\n## What's Changed\n* fix by @a"), "## What's Changed\n* fix by @a");
    }

    #[test]
    fn curl_enforces_https_only_protocols() {
        let cmd = curl();
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        let has_pair = |flag: &str, val: &str| args.windows(2).any(|w| w[0] == flag && w[1] == val);
        assert!(has_pair("--proto", "=https"), "missing --proto =https in {args:?}");
        assert!(has_pair("--proto-redir", "=https"), "missing --proto-redir =https in {args:?}");
    }

    #[test]
    fn downloads_report_their_progress() {
        let dir = create_private_temp_dir_in(&std::env::temp_dir()).unwrap();
        let src = dir.join("src.bin");
        std::fs::write(&src, vec![7u8; 3 * 1024 * 1024]).unwrap();
        let to = dir.join("out.bin");
        let seen = std::sync::Mutex::new(Vec::new());
        let url = format!("file://{}", src.display());
        // Production curl() must refuse file:// because of --proto =https.
        assert!(download_progress(&url, &to, Some(3 * 1024 * 1024), &|_, _| {}).is_err());
        // Progress tracking itself still works with an unrestricted curl command.
        let mut raw_curl = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        raw_curl.args(["--fail", "--silent", "--show-error"]);
        download_progress_with(raw_curl, &url, &to, Some(3 * 1024 * 1024), &|got, frac| seen.lock().unwrap().push((got, frac))).unwrap();
        let seen = seen.into_inner().unwrap();
        assert_eq!(std::fs::metadata(&to).unwrap().len(), 3 * 1024 * 1024);
        assert!(seen.iter().all(|(_, f)| f.map(|f| (0.0..=1.0).contains(&f)).unwrap_or(false)));
        assert_eq!(seen.last().map(|(g, f)| (*g, *f)), Some((3 * 1024 * 1024, Some(1.0))));
        // a failing download says so
        let mut raw_curl2 = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        raw_curl2.args(["--fail", "--silent", "--show-error"]);
        assert!(download_progress_with(raw_curl2, &format!("file://{}/missing", dir.display()), &dir.join("x"), None, &|_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn private_temp_dir_creation_and_permissions() {
        let base = create_private_temp_dir_in(&std::env::temp_dir()).unwrap();
        let d1 = create_private_temp_dir_in(&base).unwrap();
        let d2 = create_private_temp_dir_in(&base).unwrap();
        assert_ne!(d1, d2);
        assert!(d1.file_name().unwrap().to_string_lossy().starts_with("databug-update-"));
        assert!(d2.file_name().unwrap().to_string_lossy().starts_with("databug-update-"));
        assert!(d1.is_dir());

        // Refuses pre-existing directory.
        assert!(create_dir_0700(&d1).is_err());

        #[cfg(unix)]
        {
            use std::os::unix::fs::{symlink, PermissionsExt};
            let mode = std::fs::metadata(&d1).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "expected 0700 permissions, got {mode:o}");

            // Refuses pre-existing symlink (both live and dangling).
            let live_link = base.join("databug-update-live-link");
            symlink(&d1, &live_link).unwrap();
            assert!(create_dir_0700(&live_link).is_err());

            let dangling_link = base.join("databug-update-dangling-link");
            symlink(base.join("does-not-exist"), &dangling_link).unwrap();
            assert!(create_dir_0700(&dangling_link).is_err());
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn old_downloads_are_removed() {
        let tmp = create_private_temp_dir_in(&std::env::temp_dir()).unwrap();
        for d in ["databug-update-0.8.2/unpacked", "databug-update-0.9.0", "other-app"] {
            std::fs::create_dir_all(tmp.join(d)).unwrap();
        }
        std::fs::write(tmp.join("databug-update-0.9.0/DataBug.zip"), b"x").unwrap();
        std::fs::write(tmp.join("databug-update-note.txt"), b"x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(tmp.join("other-app"), tmp.join("databug-update-symlink")).unwrap();
        }
        remove_old_downloads_in(&tmp);
        assert!(!tmp.join("databug-update-0.8.2").exists());
        assert!(!tmp.join("databug-update-0.9.0").exists());
        assert!(tmp.join("other-app").exists());
        assert!(tmp.join("databug-update-note.txt").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn versions() {
        let v020 = parse_version("v0.2.0").unwrap();
        assert_eq!((v020.major, v020.minor, v020.patch), (0, 2, 0));
        assert!(v020.prerelease.is_empty());
        assert_eq!(v020.to_string(), "0.2.0");

        let v110 = parse_version("1.10").unwrap();
        assert_eq!((v110.major, v110.minor, v110.patch), (1, 10, 0));

        let v201b = parse_version("v2.0.1-beta.1").unwrap();
        assert_eq!((v201b.major, v201b.minor, v201b.patch), (2, 0, 1));
        assert_eq!(v201b.prerelease, vec![PreId::AlphaNum("beta".into()), PreId::Numeric(1)]);
        assert_eq!(v201b.to_string(), "2.0.1-beta.1");

        assert_eq!(parse_version("latest"), None);
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("v"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("1.2.3-"), None);
        assert_eq!(parse_version("1.2.3-alpha..1"), None);
        assert_eq!(parse_version("1.2.3-alpha."), None);
        assert!(parse_version("v0.10.0") > parse_version("v0.9.9"));
        assert_eq!(parse_version("1.0.0+build.1"), parse_version("1.0.0+build.2"));
    }

    #[test]
    fn version_prerelease_ordering() {
        assert!(parse_version("v0.2.1-beta.1") < parse_version("v0.2.1"));
        assert!(parse_version("v0.2.0") < parse_version("v0.2.1-beta.1"));
        assert!(parse_version("1.0.0-1") < parse_version("1.0.0-alpha"));

        let ordered = [
            "v1.0.0-alpha",
            "v1.0.0-alpha.1",
            "v1.0.0-alpha.beta",
            "v1.0.0-beta",
            "v1.0.0-beta.2",
            "v1.0.0-beta.11",
            "v1.0.0-rc.1",
            "v1.0.0",
        ];
        let parsed: Vec<Version> = ordered.iter().map(|s| parse_version(s).unwrap()).collect();
        for w in parsed.windows(2) {
            assert!(w[0] < w[1], "expected {} < {}", w[0], w[1]);
        }
    }

    #[test]
    fn https_url_validation() {
        assert!(is_valid_https_url("https://github.com/hayes-roach/DataBug/releases/latest"));
        assert!(is_valid_https_url("https://example.com"));
        assert!(is_valid_https_url("https://example.com:8443/path?a=1#frag"));

        for bad in [
            "",
            "http://github.com/hayes-roach/DataBug",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "smb://evil.example/share",
            "-a",
            "--help",
            "-b /bin/sh",
            "/Applications/Calculator.app",
            "https://",
            "https:///etc/passwd",
            "https://?q=1",
            "https://#frag",
            "https://:443/path",
            " https://example.com",
            "https://example.com/a b",
            "https://example.com/\nfoo",
            "https://example.com/\0",
        ] {
            assert!(!is_valid_https_url(bad), "expected {bad:?} to be rejected");
        }
    }

    #[test]
    fn package_manager_installs_update_through_it() {
        let pm = |p: &str| package_manager(Path::new(p));
        assert!(pm(r"C:\Users\me\scoop\apps\databug\current\DataBug.exe").unwrap().contains("scoop update"));
        assert!(pm("/home/linuxbrew/.linuxbrew/Cellar/databug/0.35.0/bin/databug").unwrap().contains("brew upgrade"));
        assert!(pm("/usr/bin/databug").is_some());
        assert!(pm("/home/me/.local/bin/databug").is_none());
        assert!(pm("/Applications/DataBug.app/Contents/MacOS/databug").is_none());
    }

    #[test]
    fn swap_script_does_not_delete_other_app_copies() {
        assert!(!SWAP_SCRIPT.contains("/Applications/DataBug.app"));
        assert!(!SWAP_SCRIPT.contains("HOME/Applications"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn verify_mac_app_fails_closed_on_unsigned_bundle() {
        let dir = create_private_temp_dir_in(&std::env::temp_dir()).unwrap();
        let fake_app = dir.join("DataBug.app");
        std::fs::create_dir_all(fake_app.join("Contents/MacOS")).unwrap();
        std::fs::write(fake_app.join("Contents/MacOS/databug"), b"not-a-signed-binary").unwrap();
        assert!(verify_mac_app(&fake_app).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_json() {
        let r = parse_release(
            r#"{"tag_name":"v0.3.1","body":"Fixes","html_url":"https://github.com/x/y/releases/tag/v0.3.1",
               "assets":[{"name":"SHA256SUMS.txt","browser_download_url":"https://example.com/s"},
                         {"name":"DataBug-macos-universal.zip","browser_download_url":"https://example.com/m"}]}"#,
        )
        .unwrap();
        assert_eq!(r.version, parse_version("0.3.1").unwrap());
        assert_eq!(r.version_string(), "0.3.1");
        assert_eq!(r.asset("DataBug-macos-universal.zip"), Some("https://example.com/m"));
        assert!(r.asset("nope").is_none());
    }

    #[test]
    fn checksums() {
        let sums = "abc123  DataBug-linux-x86_64.tar.gz\nDEF456 *DataBug-windows-x86_64-setup.exe\n";
        assert_eq!(expected_sum(sums, "DataBug-linux-x86_64.tar.gz").as_deref(), Some("abc123"));
        assert_eq!(expected_sum(sums, "DataBug-windows-x86_64-setup.exe").as_deref(), Some("def456"));
        assert!(expected_sum(sums, "other").is_none());
        let p = std::env::temp_dir().join(format!("databug-sha-test-{}", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(sha256_file(&p).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = std::fs::remove_file(&p);
    }
}
