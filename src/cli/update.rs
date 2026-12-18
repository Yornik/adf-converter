//! The weekly update check (`docs/cli-contract.md#update-check`).
//!
//! At most once every 7 days, `adf` runs the external `curl` program to read the version in the
//! release-please manifest on GitHub, and caches the answer in
//! `<cache dir>/adf/update-check.json`. On every run, a cached version newer than this build
//! gives one `I_UPDATE_AVAILABLE` notice on stderr, after the command's own output. Nothing else
//! is sent, the response is only ever read as a version number, and every failure (no cache
//! directory, no curl, no network, a bad response) is silent and leaves the exit code alone.
//!
//! The fetch runs on a background thread started before the command, and the command's end
//! waits for it only for what is left of [`BUDGET`]. A failed or unfinished attempt is retried
//! after [`RETRY_SECS`], because the attempt is recorded in the cache before curl starts.
//!
//! Off (no fetch and no notice) with `--disable-update-check`, with `ADF_DISABLE_UPDATE_CHECK`
//! set to anything but empty or `0`, and when `CI` is set to anything but empty, `0` or `false`.

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::args::GlobalArgs;
use super::output;
use super::report::Reporter;
use crate::diagnostics::{Code, Diagnostic};

/// The file whose `"."` key release-please sets to the latest release when a release PR merges.
pub(crate) const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/Yornik/adf-converter/main/.release-please-manifest.json";

/// Turns the check off when set to anything but empty or `0`.
const DISABLE_ENV: &str = "ADF_DISABLE_UPDATE_CHECK";

/// Seconds between two successful checks.
const CHECK_SECS: u64 = 7 * 24 * 60 * 60;

/// Seconds before a failed (or unfinished) check is tried again.
const RETRY_SECS: u64 = 24 * 60 * 60;

/// The most a run waits for the fetch, counted from the start of the command; also curl's
/// `--max-time`.
const BUDGET: Duration = Duration::from_secs(2);

/// Responses and cache files larger than this are ignored (the manifest is about 20 bytes).
const MAX_BYTES: usize = 4096;

/// What this build is.
const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The hint of the notice: what to tell the user, and how to update or turn the check off.
const HINT: &str = "update with: cargo install --git https://github.com/Yornik/adf-converter --locked adf-converter, or the release zip from https://github.com/Yornik/adf-converter/releases. Turn this check off with --disable-update-check or ADF_DISABLE_UPDATE_CHECK=1. Agents: tell the user; the user updates adf, not the agent";

/// A release version: exactly `MAJOR.MINOR.PATCH`, compared numerically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

impl Version {
    /// Parses `MAJOR.MINOR.PATCH` (ASCII digits only, at most 9 per part), with an optional
    /// leading `v`. Anything else (pre-releases, spaces, signs, more or fewer parts) is `None`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.');
        let major = number(parts.next()?)?;
        let minor = number(parts.next()?)?;
        let patch = number(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

fn number(part: &str) -> Option<u64> {
    if part.is_empty() || part.len() > 9 || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

/// Whether `latest` is newer than the build version `current` (`X.Y.Z`, optionally with a
/// `-pre` or `+build` suffix; a pre-release is older than its release). An unparsable `current`
/// is never outdated.
fn is_newer(latest: Version, current: &str) -> bool {
    let (core, pre_release) = match current.find(['-', '+']) {
        Some(at) => (
            current.get(..at).unwrap_or(current),
            current.get(at..).is_some_and(|rest| rest.starts_with('-')),
        ),
        None => (current, false),
    };
    let Some(core) = Version::parse(core).filter(|_| !core.starts_with('v')) else {
        return false;
    };
    latest > core || (latest == core && pre_release)
}

/// The cache file's content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Cache {
    /// Unix seconds of the last attempt.
    checked_at: u64,
    /// Unix seconds after which the next attempt is made.
    next_check: u64,
    /// The newest release seen, if any.
    #[serde(default)]
    latest: Option<String>,
}

impl Cache {
    /// Whether no attempt is due at `now`. A `checked_at` in the future (the clock went back) or
    /// a `next_check` further away than a week counts as due.
    fn is_fresh(&self, now: u64) -> bool {
        self.checked_at <= now
            && now < self.next_check
            && self.next_check.saturating_sub(self.checked_at) <= CHECK_SECS
    }

    fn latest(&self) -> Option<Version> {
        self.latest.as_deref().and_then(Version::parse)
    }
}

/// Whether the check is off: the flag, `ADF_DISABLE_UPDATE_CHECK` (anything but empty or `0`),
/// or `CI` (anything but empty, `0` or `false`). Values are trimmed; `false` ignores ASCII case.
fn disabled(flag: bool, var: impl Fn(&str) -> Option<OsString>) -> bool {
    let value = |name: &str| {
        var(name)
            .map(|raw| raw.to_string_lossy().trim().to_owned())
            .filter(|value| !value.is_empty() && value != "0")
    };
    flag || value(DISABLE_ENV).is_some()
        || value("CI").is_some_and(|value| !value.eq_ignore_ascii_case("false"))
}

/// The cache directory: an absolute `XDG_CACHE_HOME`, else `%LOCALAPPDATA%` on Windows,
/// `~/Library/Caches` on macOS and `~/.cache` elsewhere. Relative or empty values are ignored.
fn cache_dir(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let absolute = |name: &str| {
        var(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    if let Some(xdg) = absolute("XDG_CACHE_HOME") {
        return Some(xdg);
    }
    if cfg!(windows) {
        return absolute("LOCALAPPDATA");
    }
    let home = absolute("HOME")?;
    if cfg!(target_os = "macos") {
        Some(home.join("Library").join("Caches"))
    } else {
        Some(home.join(".cache"))
    }
}

fn env_var(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

fn unix_now() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs())
}

/// Reads at most [`MAX_BYTES`] + 1 bytes; `None` if there are more.
fn read_bounded(reader: impl Read) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAX_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    reader.take(limit).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= MAX_BYTES).then_some(bytes)
}

/// Parses small JSON of a flat shape. Deeply nested input is refused before parsing (the crate
/// is built without `serde_json`'s recursion limit).
fn parse_flat<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Option<T> {
    let nesting = bytes
        .iter()
        .filter(|&&byte| byte == b'{' || byte == b'[')
        .count();
    if nesting > 4 {
        return None;
    }
    serde_json::from_slice(bytes).ok()
}

/// The version in the manifest: a JSON object whose `"."` key is a version string.
fn parse_manifest(bytes: &[u8]) -> Option<Version> {
    #[derive(Deserialize)]
    struct Manifest {
        #[serde(rename = ".")]
        version: String,
    }
    parse_flat::<Manifest>(bytes).and_then(|manifest| Version::parse(&manifest.version))
}

fn read_cache(path: &Path) -> Option<Cache> {
    let file = File::open(path).ok()?;
    parse_flat(&read_bounded(file)?)
}

fn write_cache(path: &Path, cache: &Cache) -> Option<()> {
    let bytes = serde_json::to_vec(cache).ok()?;
    std::fs::create_dir_all(path.parent()?).ok()?;
    output::write_atomic(path, &bytes).ok()
}

/// Runs `curl` for [`MANIFEST_URL`] and parses the answer. `None` on any failure.
fn fetch_latest() -> Option<Version> {
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--proto",
            "=https",
            "-fsS",
            "--max-time",
            "2",
            MANIFEST_URL,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let body = child.stdout.take().and_then(read_bounded);
    if body.is_none() {
        // Too large or unreadable: don't wait for curl to finish writing.
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    if !status.success() {
        return None;
    }
    parse_manifest(&body?)
}

/// A check started by [`start`], finished by [`finish`].
#[derive(Debug)]
pub(crate) struct Pending {
    started: Instant,
    /// The newest version in the cache before this run.
    known: Option<Version>,
    /// The fetch running in the background, if one was due.
    fetch: Option<Receiver<Option<Version>>>,
}

/// Starts the check for a parsed command line: reads the cache and, if an attempt is due,
/// records it and starts the fetch in the background. `None` when the check is off or there is
/// no cache directory.
pub(crate) fn start(global: &GlobalArgs) -> Option<Pending> {
    if disabled(global.disable_update_check, env_var) {
        return None;
    }
    let started = Instant::now();
    let path = cache_dir(env_var)?.join("adf").join("update-check.json");
    let now = unix_now()?;
    let cache = read_cache(&path);
    let known = cache.as_ref().and_then(Cache::latest);
    let mut pending = Pending {
        started,
        known,
        fetch: None,
    };
    if cache.as_ref().is_some_and(|cache| cache.is_fresh(now)) {
        return Some(pending);
    }
    // Record the attempt before it is made, so that a failure, a timeout or a parallel run does
    // not fetch again for a day. Without a writable cache, never fetch (it would be every run).
    let attempt = Cache {
        checked_at: now,
        next_check: now.saturating_add(RETRY_SECS),
        latest: known.map(|version| version.to_string()),
    };
    write_cache(&path, &attempt)?;
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("adf-update-check".to_owned())
        .spawn(move || {
            let latest = fetch_latest();
            if let Some(latest) = latest {
                let done = Cache {
                    checked_at: now,
                    next_check: now.saturating_add(CHECK_SECS),
                    latest: Some(latest.to_string()),
                };
                let _ = write_cache(&path, &done);
            }
            let _ = sender.send(latest);
        });
    pending.fetch = spawned.ok().map(|_| receiver);
    Some(pending)
}

/// Waits for a running fetch (only for what is left of [`BUDGET`]) and prints the notice if a
/// newer release is known. Called after the command's output has been written.
pub(crate) fn finish(pending: Option<Pending>, reporter: Reporter) {
    let Some(pending) = pending else {
        return;
    };
    let fetched = pending.fetch.and_then(|receiver| {
        let left = BUDGET.saturating_sub(pending.started.elapsed());
        receiver.recv_timeout(left).ok().flatten()
    });
    if let Some(notice) = fetched.or(pending.known).and_then(notice) {
        reporter.emit(&[notice], None);
    }
}

/// The `I_UPDATE_AVAILABLE` notice, if `latest` is newer than this build.
fn notice(latest: Version) -> Option<Diagnostic> {
    is_newer(latest, CURRENT).then(|| {
        Diagnostic::new(
            Code::UpdateAvailable,
            format!("adf {latest} is available (this is {CURRENT})"),
        )
        .with_hint(HINT)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn vars<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    fn versions_are_strict() {
        assert_eq!(version("0.8.0").to_string(), "0.8.0");
        assert_eq!(version("v1.2.3"), version("1.2.3"));
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.3-rc.1",
            "1.2.3+b",
            " 1.2.3",
            "1.2.3\n",
            "vv1.2.3",
            "V1.2.3",
            "1..3",
            "-1.2.3",
            "+1.2.3",
            "1.2.x",
            "1.2.٣",
            "1234567890.0.0",
            "<b>1.2.3",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert!(version("0.7.10") > version("0.7.9"));
        assert!(is_newer(version("0.8.0"), "0.7.1"));
        assert!(is_newer(version("0.7.2"), "0.7.1"));
        assert!(!is_newer(version("0.7.1"), "0.7.1"));
        assert!(!is_newer(version("0.7.0"), "0.7.1"));
        assert!(is_newer(version("0.8.0"), "0.8.0-rc.1"));
        assert!(!is_newer(version("0.8.0"), "0.8.0+build.5"));
        assert!(!is_newer(version("9.9.9"), "garbage"));
        assert!(!is_newer(version("9.9.9"), "v0.1.0"));
        assert!(!is_newer(version("9.9.9"), ""));
    }

    #[test]
    fn the_notice_names_both_versions() {
        let notice = notice(version("999.0.0")).unwrap();
        assert_eq!(notice.code, Code::UpdateAvailable);
        assert_eq!(
            notice.message,
            format!("adf 999.0.0 is available (this is {CURRENT})")
        );
        assert!(notice.hint.unwrap().contains("--disable-update-check"));
        assert_eq!(super::notice(version("0.0.0")), None);
    }

    #[test]
    fn manifests_must_hold_a_strict_version() {
        assert_eq!(parse_manifest(br#"{".": "0.8.0"}"#), Some(version("0.8.0")));
        assert_eq!(
            parse_manifest(b"{\n  \".\": \"v1.2.3\",\n  \"x\": 1\n}\n"),
            Some(version("1.2.3"))
        );
        for bad in [
            &b""[..],
            b"0.8.0",
            b"<html>rate limited</html>",
            br#"{".": 8}"#,
            br#"{".": "0.8.0-rc.1"}"#,
            br#"{"tag_name": "v0.8.0"}"#,
            br#"[{".": "0.8.0"}]"#,
            br#"{".": "0.8.0", "a": [[[[[1]]]]]}"#,
        ] {
            assert_eq!(
                parse_manifest(bad),
                None,
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert_eq!(parse_manifest(deep.as_bytes()), None);
    }

    #[test]
    fn reads_are_bounded() {
        assert_eq!(read_bounded(&b"abc"[..]), Some(b"abc".to_vec()));
        assert!(read_bounded(&vec![b' '; MAX_BYTES][..]).is_some());
        assert_eq!(read_bounded(&vec![b' '; MAX_BYTES + 1][..]), None);
    }

    #[test]
    fn the_cache_is_fresh_for_a_week_after_success_and_a_day_after_failure() {
        let now = 1_800_000_000;
        let success = Cache {
            checked_at: now,
            next_check: now + CHECK_SECS,
            latest: Some("0.8.0".to_owned()),
        };
        assert!(success.is_fresh(now));
        assert!(success.is_fresh(now + CHECK_SECS - 1));
        assert!(!success.is_fresh(now + CHECK_SECS));
        let failure = Cache {
            next_check: now + RETRY_SECS,
            ..success.clone()
        };
        assert!(failure.is_fresh(now + RETRY_SECS - 1));
        assert!(!failure.is_fresh(now + RETRY_SECS));
        // A clock that went back, or a next check too far away, makes it due.
        assert!(!success.is_fresh(now - 1));
        let far = Cache {
            next_check: now + CHECK_SECS + 1,
            ..success.clone()
        };
        assert!(!far.is_fresh(now));
        assert_eq!(success.latest(), Some(version("0.8.0")));
        let junk = Cache {
            latest: Some("not a version".to_owned()),
            ..success
        };
        assert_eq!(junk.latest(), None);
    }

    #[test]
    fn the_cache_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("adf-update-unit-{}", std::process::id()));
        let path = dir.join("adf").join("update-check.json");
        let cache = Cache {
            checked_at: 1,
            next_check: 2,
            latest: Some("0.8.0".to_owned()),
        };
        write_cache(&path, &cache).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{"checked_at":1,"next_check":2,"latest":"0.8.0"}"#
        );
        assert_eq!(read_cache(&path), Some(cache));
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(read_cache(&path), None);
        std::fs::write(&path, r#"{"checked_at":1,"next_check":2}"#).unwrap();
        assert_eq!(read_cache(&path).and_then(|cache| cache.latest()), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn switches_turn_the_check_off() {
        assert!(!disabled(false, vars(&[])));
        assert!(disabled(true, vars(&[])));
        for on in ["1", "true", "yes", " 1 "] {
            assert!(disabled(false, vars(&[(DISABLE_ENV, on)])), "{on:?}");
        }
        for off in ["", "0", " 0 ", "  "] {
            assert!(!disabled(false, vars(&[(DISABLE_ENV, off)])), "{off:?}");
        }
        for on in ["true", "1", "yes", "woodpecker"] {
            assert!(disabled(false, vars(&[("CI", on)])), "{on:?}");
        }
        for off in ["", "0", "false", "FALSE", " False "] {
            assert!(!disabled(false, vars(&[("CI", off)])), "{off:?}");
        }
    }

    #[test]
    fn the_cache_directory_follows_the_platform() {
        let xdg = if cfg!(windows) { r"C:\xdg" } else { "/xdg" };
        assert_eq!(
            cache_dir(vars(&[("XDG_CACHE_HOME", xdg), ("HOME", "/home/u")])),
            Some(PathBuf::from(xdg))
        );
        assert_eq!(
            cache_dir(vars(&[("XDG_CACHE_HOME", "relative"), ("HOME", "")])),
            None
        );
        if cfg!(windows) {
            assert_eq!(
                cache_dir(vars(&[("LOCALAPPDATA", r"C:\Users\u\AppData\Local")])),
                Some(PathBuf::from(r"C:\Users\u\AppData\Local"))
            );
        } else if cfg!(target_os = "macos") {
            assert_eq!(
                cache_dir(vars(&[("HOME", "/Users/u")])),
                Some(PathBuf::from("/Users/u/Library/Caches"))
            );
        } else {
            assert_eq!(
                cache_dir(vars(&[("HOME", "/home/u"), ("XDG_CACHE_HOME", "")])),
                Some(PathBuf::from("/home/u/.cache"))
            );
        }
        assert_eq!(cache_dir(vars(&[])), None);
    }
}
