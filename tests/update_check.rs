//! The weekly update check (`docs/cli-contract.md#update-check`), with a fake `curl` on `PATH`
//! and a temporary cache directory: no test touches the network. Unix only (the fake is a shell
//! script).
#![cfg(unix)]
#![allow(clippy::panic, clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/Yornik/adf-converter/main/.release-please-manifest.json";
const DAY: u64 = 24 * 60 * 60;

/// Logs its arguments, then acts on `FAKE_MODE`: `ok` prints a manifest with `FAKE_VERSION`,
/// `fail` exits 22 like `curl -f` on an HTTP error, `garbage` prints HTML, `slow` hangs.
const FAKE_CURL: &str = r#"#!/bin/sh
echo "ARGS: $*" >> "$FAKE_LOG"
case "$FAKE_MODE" in
  ok) printf '{\n  ".": "%s"\n}\n' "$FAKE_VERSION" ;;
  fail) echo "curl: (22) The requested URL returned error: 404" >&2; exit 22 ;;
  garbage) printf '<html>%s</html>\n' "$FAKE_VERSION" ;;
  slow) /bin/sleep 5 ;;
esac
exit 0
"#;

struct Sandbox {
    dir: PathBuf,
}

impl Sandbox {
    /// A sandbox with a fake `curl` in `bin/` (or none, with `with_curl` false).
    fn new(name: &str, with_curl: bool) -> Self {
        let dir =
            std::env::temp_dir().join(format!("adf-update-check-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        if with_curl {
            let curl = dir.join("bin/curl");
            fs::write(&curl, FAKE_CURL).unwrap();
            fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { dir }
    }

    fn cache_file(&self) -> PathBuf {
        self.dir.join("cache/adf/update-check.json")
    }

    fn cache(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.cache_file()).unwrap()).unwrap()
    }

    fn seed_cache(&self, checked_at: u64, next_check: u64, latest: &str) {
        fs::create_dir_all(self.cache_file().parent().unwrap()).unwrap();
        fs::write(
            self.cache_file(),
            format!(
                r#"{{"checked_at":{checked_at},"next_check":{next_check},"latest":"{latest}"}}"#
            ),
        )
        .unwrap();
    }

    /// How many times curl ran.
    fn curl_calls(&self) -> usize {
        fs::read_to_string(self.dir.join("curl.log"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn curl_log(&self) -> String {
        fs::read_to_string(self.dir.join("curl.log")).unwrap_or_default()
    }

    /// Runs adf in a clean environment: only `PATH` (the sandbox's `bin/`), `HOME`,
    /// `XDG_CACHE_HOME` and the fake's settings, plus `env`.
    fn run(&self, args: &[&str], stdin: &[u8], mode: &str, env: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_adf"));
        command
            .args(args)
            .env_clear()
            .env("PATH", self.dir.join("bin"))
            .env("HOME", &self.dir)
            .env("XDG_CACHE_HOME", self.dir.join("cache"))
            .env("FAKE_LOG", self.dir.join("curl.log"))
            .env("FAKE_MODE", mode)
            .env("FAKE_VERSION", "999.0.0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in env {
            command.env(name, value);
        }
        let mut child = command.spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(stdin);
        child.wait_with_output().unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn stderr_lines(output: &Output) -> Vec<Value> {
    text(&output.stderr)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}")))
        .collect()
}

const MD: &[u8] = b"# Hello\n\nSome *text*.\n";

/// What `adf convert` writes for [`MD`] without any update check.
fn expected_stdout(sandbox: &Sandbox) -> Vec<u8> {
    let output = sandbox.run(&["convert", "--disable-update-check"], MD, "ok", &[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    output.stdout
}

#[track_caller]
fn assert_one_notice(output: &Output, latest: &str) {
    let lines = stderr_lines(output);
    assert_eq!(lines.len(), 1, "{}", text(&output.stderr));
    let notice = &lines[0];
    assert_eq!(notice["code"], "I_UPDATE_AVAILABLE");
    assert_eq!(notice["severity"], "info");
    assert!(notice.get("exit_code").is_none(), "{notice}");
    assert!(notice.get("location").is_none(), "{notice}");
    assert_eq!(
        notice["message"],
        format!(
            "adf {latest} is available (this is {})",
            env!("CARGO_PKG_VERSION")
        )
    );
    assert!(
        notice["hint"]
            .as_str()
            .unwrap()
            .contains("--disable-update-check"),
        "{notice}"
    );
    let schema: Value = serde_json::from_str(
        &fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/schemas/diagnostic.v1.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(notice), "{notice}");
}

#[test]
fn a_newer_release_gives_one_notice_after_the_output() {
    let sandbox = Sandbox::new("newer", true);
    let expected = expected_stdout(&sandbox);
    assert_eq!(sandbox.curl_calls(), 0, "{}", sandbox.curl_log());

    let output = sandbox.run(&["convert"], MD, "ok", &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, expected, "stdout is unchanged");
    assert_one_notice(&output, "999.0.0");
    // Exactly the documented request, nothing else.
    assert_eq!(
        sandbox.curl_log(),
        format!("ARGS: -q --proto =https -fsS --max-time 2 {MANIFEST_URL}\n")
    );
    let cache = sandbox.cache();
    assert_eq!(cache["latest"], "999.0.0");
    let checked_at = cache["checked_at"].as_u64().unwrap();
    assert_eq!(cache["next_check"].as_u64().unwrap(), checked_at + 7 * DAY);
    assert!(checked_at.abs_diff(now()) < 60);

    // Within the week: curl is not run again, and the cached version still gives the notice.
    let again = sandbox.run(&["convert"], MD, "ok", &[]);
    assert_eq!(again.stdout, expected);
    assert_one_notice(&again, "999.0.0");
    assert_eq!(sandbox.curl_calls(), 1, "{}", sandbox.curl_log());

    // The notice never reaches stdout, and never changes an exit code or --strict.
    let report = sandbox.run(
        &["validate", "--from", "md", "--json", "--strict"],
        MD,
        "ok",
        &[],
    );
    assert_eq!(report.status.code(), Some(0), "{}", text(&report.stderr));
    assert!(!text(&report.stdout).contains("I_UPDATE_AVAILABLE"));
    let report_json: Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(report_json["warnings"], serde_json::json!([]));
    assert_one_notice(&report, "999.0.0");
    let missing = sandbox.run(&["convert", "/nonexistent/input.md"], b"", "ok", &[]);
    assert_eq!(missing.status.code(), Some(3));
    let lines = stderr_lines(&missing);
    assert_eq!(lines.len(), 2, "{}", text(&missing.stderr));
    assert_eq!(lines[0]["code"], "E_INPUT_READ");
    assert_eq!(
        lines[1]["code"], "I_UPDATE_AVAILABLE",
        "the notice comes last"
    );
    let usage = sandbox.run(&["convert", "--bogus"], b"", "ok", &[]);
    assert_eq!(usage.status.code(), Some(2));

    // Text format; -q hides it.
    let text_out = sandbox.run(&["--error-format", "text", "version"], b"", "ok", &[]);
    assert!(
        text(&text_out.stderr).starts_with("info[I_UPDATE_AVAILABLE]: adf 999.0.0 is available"),
        "{}",
        text(&text_out.stderr)
    );
    let quiet = sandbox.run(&["-q", "convert"], MD, "ok", &[]);
    assert!(quiet.stderr.is_empty(), "{}", text(&quiet.stderr));
    assert_eq!(quiet.stdout, expected);
    assert_eq!(sandbox.curl_calls(), 1, "{}", sandbox.curl_log());
}

#[test]
fn the_same_version_gives_no_notice() {
    let sandbox = Sandbox::new("same", true);
    let output = sandbox.run(
        &["convert"],
        MD,
        "ok",
        &[("FAKE_VERSION", env!("CARGO_PKG_VERSION"))],
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    assert_eq!(sandbox.curl_calls(), 1);
    assert_eq!(sandbox.cache()["latest"], env!("CARGO_PKG_VERSION"));
    // An older release (an old cache, or a manifest behind this build) gives none either.
    let older = Sandbox::new("older", true);
    let output = older.run(&["convert"], MD, "ok", &[("FAKE_VERSION", "0.0.1")]);
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
}

#[test]
fn failures_are_silent_and_retried_after_a_day() {
    for (name, with_curl, mode) in [
        ("fail", true, "fail"),
        ("garbage", true, "garbage"),
        ("nocurl", false, "ok"),
    ] {
        let sandbox = Sandbox::new(name, with_curl);
        let expected = expected_stdout(&sandbox);
        let output = sandbox.run(&["convert"], MD, mode, &[]);
        assert_eq!(output.status.code(), Some(0), "{name}");
        assert_eq!(output.stdout, expected, "{name}");
        assert!(output.stderr.is_empty(), "{name}: {}", text(&output.stderr));
        // The attempt is recorded: no new attempt for a day.
        let cache = sandbox.cache();
        let checked_at = cache["checked_at"].as_u64().unwrap();
        assert_eq!(
            cache["next_check"].as_u64().unwrap(),
            checked_at + DAY,
            "{name}"
        );
        assert!(cache["latest"].is_null(), "{name}: {cache}");
        let calls = sandbox.curl_calls();
        assert_eq!(calls, usize::from(with_curl), "{name}");
        let again = sandbox.run(&["convert"], MD, mode, &[]);
        assert!(again.stderr.is_empty(), "{name}");
        assert_eq!(sandbox.curl_calls(), calls, "{name}: retried too soon");
    }
}

#[test]
fn a_failure_keeps_the_known_release() {
    let sandbox = Sandbox::new("keep", true);
    let now = now();
    sandbox.seed_cache(now - 8 * DAY, now - DAY, "999.0.0");
    let output = sandbox.run(&["convert"], MD, "fail", &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_one_notice(&output, "999.0.0");
    assert_eq!(sandbox.curl_calls(), 1);
    assert_eq!(sandbox.cache()["latest"], "999.0.0");
}

#[test]
fn a_stale_cache_is_refreshed() {
    let sandbox = Sandbox::new("stale", true);
    let now = now();
    sandbox.seed_cache(now - 8 * DAY, now - DAY, "0.0.1");
    let output = sandbox.run(&["convert"], MD, "ok", &[]);
    assert_one_notice(&output, "999.0.0");
    assert_eq!(sandbox.curl_calls(), 1);
    // A fresh cache is trusted without asking curl, even when curl is missing.
    let fresh = Sandbox::new("fresh", false);
    fresh.seed_cache(now - DAY, now + 6 * DAY, "998.0.0");
    let output = fresh.run(&["convert"], MD, "ok", &[]);
    assert_one_notice(&output, "998.0.0");
    // A broken cache file counts as missing.
    let broken = Sandbox::new("broken", true);
    fs::create_dir_all(broken.cache_file().parent().unwrap()).unwrap();
    fs::write(broken.cache_file(), "{not json").unwrap();
    let output = broken.run(&["convert"], MD, "ok", &[]);
    assert_one_notice(&output, "999.0.0");
    assert_eq!(broken.curl_calls(), 1);
}

#[test]
fn a_slow_network_costs_at_most_the_budget() {
    let sandbox = Sandbox::new("slow", true);
    let started = Instant::now();
    let output = sandbox.run(&["convert"], MD, "slow", &[]);
    let took = started.elapsed();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.starts_with(b"{"), "{}", text(&output.stdout));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    assert!(took < Duration::from_millis(4500), "took {took:?}");
    // The unfinished attempt was recorded before curl started.
    let cache = sandbox.cache();
    let checked_at = cache["checked_at"].as_u64().unwrap();
    assert_eq!(cache["next_check"].as_u64().unwrap(), checked_at + DAY);
}

#[test]
fn the_switches_turn_off_the_fetch_and_the_notice() {
    let now = now();
    for (name, args, env) in [
        ("flag", &["convert", "--disable-update-check"][..], &[][..]),
        (
            "flag-first",
            &["--disable-update-check", "convert"][..],
            &[][..],
        ),
        (
            "env",
            &["convert"][..],
            &[("ADF_DISABLE_UPDATE_CHECK", "1")][..],
        ),
        ("ci", &["convert"][..], &[("CI", "true")][..]),
    ] {
        // Neither a fetch (no cache yet) nor a notice from a cache that knows a newer release.
        let empty = Sandbox::new(&format!("off-{name}"), true);
        let output = empty.run(args, MD, "ok", env);
        assert_eq!(output.status.code(), Some(0), "{name}");
        assert!(output.stderr.is_empty(), "{name}: {}", text(&output.stderr));
        assert_eq!(empty.curl_calls(), 0, "{name}: {}", empty.curl_log());
        assert!(!empty.cache_file().exists(), "{name}");
        let seeded = Sandbox::new(&format!("off-seeded-{name}"), true);
        seeded.seed_cache(now, now + DAY, "999.0.0");
        let output = seeded.run(args, MD, "ok", env);
        assert!(output.stderr.is_empty(), "{name}: {}", text(&output.stderr));
    }
    // CI=false and ADF_DISABLE_UPDATE_CHECK=0 leave it on.
    let on = Sandbox::new("on", true);
    let output = on.run(
        &["convert"],
        MD,
        "ok",
        &[("CI", "false"), ("ADF_DISABLE_UPDATE_CHECK", "0")],
    );
    assert_one_notice(&output, "999.0.0");
    assert_eq!(on.curl_calls(), 1);
}
