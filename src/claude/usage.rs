//! The Claude plan's usage limits, as Claude Code's /usage shows them. There
//! is no documented way: this asks the address Claude Code itself uses, with
//! the sign-in Claude Code keeps in `.claude\.credentials.json`. Asked once a
//! minute, only while the tab is open (`Watch`). Anthropic may change the
//! address at any time; the tab then says so (`Usage::Changed`).
//!
//! That sign-in lasts hours, and only the terminal's Claude Code renews it,
//! so for someone who uses Claude Code in the desktop app it is nearly always
//! out of date. When it has run out, this renews it as Claude Code does
//! (`renew`) and writes it back in the file at once: each renewal token works
//! only once, so the file must hold the new one or Claude Code is signed out.
//! Nothing of the sign-in is logged or shown. It goes only to Anthropic.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::Net;

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
/// Claude Code sends this with the token; the address wants it.
const BETA: (&str, &str) = ("anthropic-beta", "oauth-2025-04-20");
/// Where Claude Code renews its sign-in, and the app it says it is (both
/// as in Claude Code 2.1).
const TOKEN_URL: &str = "https://platform.claude.com/v1/oauth/token";
const CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
/// Renewed this long before it runs out, so a request never meets the end.
const EARLY_MS: i64 = 5 * 60_000;
const EVERY: Duration = Duration::from_secs(60);
const STEP: Duration = Duration::from_millis(250);
/// The answers are a few lines; more is not read.
const MOST: u32 = 64 * 1024;
/// Claude Code's sign-in file is small; a bigger one is not read.
const MOST_FILE: u64 = 64 * 1024;
const CREDENTIALS: &str = ".credentials.json";
/// Written first, then put in the file's place, so the file is never half
/// written.
const NEXT: &str = ".credentials.json.pixelperch";

/// One limit: how much of it is used (0..=1) and when it starts again
/// (Unix ms; `None` when the answer didn't say).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub used: f32,
    pub resets_at: Option<i64>,
}

/// The five-hour session and the week. Either may be missing: the plan has
/// no such limit, or it hasn't been used since it last started again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    pub session: Option<Limit>,
    pub week: Option<Limit>,
}

/// What asking gave.
#[derive(Clone, Debug, PartialEq)]
pub enum Usage {
    Limits(Limits),
    /// Claude Code isn't signed in on this PC, or its sign-in can't be
    /// renewed any more.
    SignedOut,
    /// Its sign-in ran out and couldn't be renewed here.
    Expired,
    /// No answer, or a refusal for now (too many requests).
    Unreachable,
    /// An answer that can't be read: the address has changed.
    Changed,
}

/// What the tab's thread tells it; `round` says which opening it is from.
#[derive(Debug)]
pub enum News {
    Usage { round: u64, usage: Usage },
}

/// What the address answered, as the tab shows it.
pub fn from_answer(code: u16, body: Option<&str>) -> Usage {
    match code {
        200..=299 => body.and_then(limits_from).map_or(Usage::Changed, Usage::Limits),
        401 | 403 => Usage::Expired,
        _ => Usage::Unreachable,
    }
}

/// `five_hour` and `seven_day`, each with `utilization` in per cent and
/// `resets_at` as an RFC 3339 time. Either may be null. An answer with
/// neither is not the one known.
fn limits_from(body: &str) -> Option<Limits> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let window = |name: &str| -> Option<Limit> {
        let w = v.get(name)?;
        let used = w.get("utilization")?.as_f64().filter(|u| u.is_finite())?;
        let resets_at = w.get("resets_at").and_then(|r| r.as_str()).and_then(unix_ms);
        Some(Limit { used: (used / 100.0).clamp(0.0, 1.0) as f32, resets_at })
    };
    let known = v.get("five_hour").is_some() || v.get("seven_day").is_some();
    known.then(|| Limits { session: window("five_hour"), week: window("seven_day") })
}

fn unix_ms(time: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(time.trim()).ok().map(|t| t.timestamp_millis())
}

/// Claude Code's sign-in, as its file holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct SignIn {
    pub access: String,
    pub refresh: Option<String>,
    /// Unix ms; `None`: the file doesn't say, and it is tried.
    pub expires_at: Option<i64>,
    pub scopes: Vec<String>,
}

impl SignIn {
    /// Whether it must be renewed before it is used.
    pub fn runs_out(&self, now_ms: i64) -> bool {
        self.expires_at.is_some_and(|at| at - EARLY_MS <= now_ms)
    }
}

fn text_of(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|t| t.as_str()).map(str::trim).filter(|t| !t.is_empty()).map(String::from)
}

/// The sign-in in Claude Code's file; `SignedOut` when there is none.
pub fn sign_in_from(text: &str) -> Result<SignIn, Usage> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| Usage::SignedOut)?;
    let s = v.get("claudeAiOauth").ok_or(Usage::SignedOut)?;
    Ok(SignIn {
        access: text_of(s, "accessToken").ok_or(Usage::SignedOut)?,
        refresh: text_of(s, "refreshToken"),
        expires_at: s.get("expiresAt").and_then(|e| e.as_i64()),
        scopes: s.get("scopes").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
    })
}

/// What Claude Code sends to renew its sign-in.
pub fn renewal_body(refresh: &str, scopes: &[String]) -> String {
    let mut body = serde_json::json!({ "grant_type": "refresh_token", "refresh_token": refresh, "client_id": CLIENT_ID });
    if !scopes.is_empty() {
        body["scope"] = serde_json::Value::from(scopes.join(" "));
    }
    body.to_string()
}

/// Claude Code's file with the renewed sign-in from `answer` put in, as
/// Claude Code writes it, everything else in it as it was; and the new
/// token. `None` when the answer isn't one.
pub fn renewed(file: &str, answer: &str, now_ms: i64) -> Option<(String, String)> {
    let a: serde_json::Value = serde_json::from_str(answer).ok()?;
    let access = text_of(&a, "access_token")?;
    let lasts_s = a.get("expires_in")?.as_i64().filter(|s| *s > 0)?;
    let mut v: serde_json::Value = serde_json::from_str(file).ok()?;
    let s = v.get_mut("claudeAiOauth")?.as_object_mut()?;
    s.insert("accessToken".into(), access.clone().into());
    // Without a new one, the one sent stays good.
    if let Some(refresh) = text_of(&a, "refresh_token") {
        s.insert("refreshToken".into(), refresh.into());
    }
    s.insert("expiresAt".into(), (now_ms + lasts_s * 1000).into());
    if let Some(lasts) = a.get("refresh_token_expires_in").and_then(|e| e.as_i64()).filter(|e| *e > 0) {
        s.insert("refreshTokenExpiresAt".into(), (now_ms + lasts * 1000).into());
    }
    if let Some(scope) = text_of(&a, "scope") {
        s.insert("scopes".into(), scope.split_whitespace().collect::<Vec<_>>().into());
    }
    Some((serde_json::to_string(&v).ok()?, access))
}

/// What renewing gave, from the token address's status code.
fn renewal_refused(code: u16) -> Option<Usage> {
    match code {
        200..=299 => None,
        // The renewal token is no good any more: Claude Code must sign in.
        400 | 401 | 403 => Some(Usage::SignedOut),
        _ => Some(Usage::Unreachable),
    }
}

/// Where Claude Code keeps its sign-in: its own folder when
/// `CLAUDE_CONFIG_DIR` names one, else `.claude` in the user's folder.
pub fn credentials_in(config_dir: Option<String>, home: Option<String>) -> Option<PathBuf> {
    let dir = match config_dir.filter(|d| !d.trim().is_empty()) {
        Some(d) => PathBuf::from(d.trim()),
        None => PathBuf::from(home.filter(|h| !h.trim().is_empty())?.trim()).join(".claude"),
    };
    Some(dir.join(CREDENTIALS))
}

fn now_unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn changed_at(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The file written whole, in place of the old one.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let next = path.with_file_name(NEXT);
    std::fs::write(&next, text)?;
    std::fs::rename(&next, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&next);
    })
}

/// Renews the sign-in and writes it back; the new token. Only a file that
/// can be written is renewed: the old renewal token stops working.
fn renew(net: &Net, path: &Path, file: &str, s: &SignIn) -> Result<String, Usage> {
    let Some(refresh) = &s.refresh else { return Err(Usage::Expired) };
    if std::fs::OpenOptions::new().write(true).open(path).is_err() {
        log::debug("claude: Claude Code's sign-in file can't be written; not renewed");
        return Err(Usage::Expired);
    }
    let (code, body) = net.post_json(TOKEN_URL, &renewal_body(refresh, &s.scopes), MOST).map_err(|e| {
        log::debug(&format!("claude: renewing didn't answer: {e}"));
        Usage::Unreachable
    })?;
    if let Some(no) = renewal_refused(code) {
        log::debug(&format!("claude: renewing answered {code}"));
        return Err(no);
    }
    let (text, access) = renewed(file, body.as_deref().unwrap_or_default(), now_unix_ms()).ok_or_else(|| {
        log::debug("claude: renewing gave an answer that can't be read");
        Usage::Changed
    })?;
    if let Err(e) = write_whole(path, &text) {
        // The old renewal token is spent: Claude Code must sign in again.
        log::debug(&format!("claude: the renewed sign-in couldn't be written: {e}"));
        return Err(Usage::SignedOut);
    }
    log::debug("claude: renewed Claude Code's sign-in");
    Ok(access)
}

/// Reads the sign-in, renews it when it has run out, and asks.
/// `refused`: when the file last refused renewing; not tried again until
/// it changes (Claude Code signed in again), so a dead one isn't sent each
/// minute.
fn ask(net: &Net, refused: &mut Option<Option<SystemTime>>) -> Usage {
    let Some(path) = credentials_in(std::env::var("CLAUDE_CONFIG_DIR").ok(), std::env::var("USERPROFILE").ok()) else {
        return Usage::SignedOut;
    };
    let text = match std::fs::metadata(&path) {
        Ok(m) if m.len() <= MOST_FILE => std::fs::read_to_string(&path).ok(),
        _ => None,
    };
    let Some(text) = text else { return Usage::SignedOut };
    let s = match sign_in_from(&text) {
        Ok(s) => s,
        Err(u) => return u,
    };
    let token = if s.runs_out(now_unix_ms()) {
        if refused.is_some_and(|at| at == changed_at(&path)) {
            return Usage::SignedOut;
        }
        match renew(net, &path, &text, &s) {
            Ok(t) => t,
            Err(u) => {
                if u == Usage::SignedOut {
                    *refused = Some(changed_at(&path));
                }
                return u;
            }
        }
    } else {
        s.access
    };
    *refused = None;
    let auth = format!("Bearer {token}");
    match net.text_with_headers(USAGE_URL, &[("Authorization", auth.as_str()), BETA], MOST) {
        Ok((code, body)) => {
            let usage = from_answer(code, body.as_deref());
            if !matches!(usage, Usage::Limits(_)) {
                log::debug(&format!("claude: usage answered {code}"));
            }
            usage
        }
        Err(e) => {
            log::debug(&format!("claude: usage didn't answer: {e}"));
            Usage::Unreachable
        }
    }
}

/// Asks once a minute while the tab is open; dropping it stops the thread.
pub struct Watch {
    alive: Arc<AtomicBool>,
}

impl Watch {
    pub fn start(round: u64, tx: EventSender) -> Watch {
        let alive = Arc::new(AtomicBool::new(true));
        let mine = alive.clone();
        crate::net::spawn("claude-usage", move || {
            let net = Net::new().map_err(|e| log::debug(&format!("claude: no web client: {e}"))).ok();
            let mut next = Instant::now();
            let mut refused = None;
            while mine.load(Ordering::Relaxed) {
                if Instant::now() >= next {
                    let usage = net.as_ref().map_or(Usage::Unreachable, |n| ask(n, &mut refused));
                    if !mine.load(Ordering::Relaxed) {
                        return;
                    }
                    tx.send(AppEvent::Claude(News::Usage { round, usage }));
                    next = Instant::now() + EVERY;
                }
                std::thread::sleep(STEP);
            }
        });
        Watch { alive }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{
        "five_hour": { "utilization": 37.0, "resets_at": "2026-12-16T18:59:59.943648+00:00" },
        "seven_day": { "utilization": 12, "resets_at": "2026-12-19T09:00:00Z" },
        "seven_day_opus": null,
        "extra_usage": { "is_enabled": false }
    }"#;

    #[test]
    fn the_session_and_the_week_are_read_from_the_answer() {
        let Usage::Limits(l) = from_answer(200, Some(ANSWER)) else { panic!("not read") };
        let s = l.session.unwrap();
        assert!((s.used - 0.37).abs() < 1e-6);
        assert_eq!(s.resets_at, Some(1_797_447_599_943));
        let w = l.week.unwrap();
        assert!((w.used - 0.12).abs() < 1e-6);
        assert_eq!(w.resets_at, Some(1_797_670_800_000));
    }

    #[test]
    fn missing_or_odd_parts_of_an_answer_are_left_out() {
        let Usage::Limits(l) = from_answer(200, Some(r#"{"five_hour": null, "seven_day": {"utilization": 140, "resets_at": "soon"}}"#)) else {
            panic!("not read")
        };
        assert_eq!(l.session, None, "not used since it started again");
        assert_eq!(l.week, Some(Limit { used: 1.0, resets_at: None }), "capped, and no time when it can't be read");
    }

    #[test]
    fn answers_that_are_not_figures_say_why() {
        assert_eq!(from_answer(200, Some(r#"{"limits": []}"#)), Usage::Changed, "another answer");
        assert_eq!(from_answer(200, Some("<html>")), Usage::Changed);
        assert_eq!(from_answer(200, None), Usage::Changed);
        assert_eq!(from_answer(401, None), Usage::Expired);
        assert_eq!(from_answer(403, None), Usage::Expired);
        assert_eq!(from_answer(429, None), Usage::Unreachable, "asked too often: later");
        assert_eq!(from_answer(500, Some(ANSWER)), Usage::Unreachable);
    }

    /// Made up, in the shape of Claude Code's file.
    const FILE: &str = r#"{"claudeAiOauth": {"accessToken": " old-access ", "refreshToken": "old-refresh", "expiresAt": 2000000,
        "refreshTokenExpiresAt": 9000000, "scopes": ["user:inference", "user:profile"], "subscriptionType": "pro"}, "other": {"kept": true}}"#;

    #[test]
    fn the_sign_in_is_read_from_claude_codes_file() {
        let s = sign_in_from(FILE).unwrap();
        assert_eq!(s.access, "old-access");
        assert_eq!(s.refresh.as_deref(), Some("old-refresh"));
        assert_eq!(s.scopes, ["user:inference", "user:profile"]);
        assert!(!s.runs_out(2_000_000 - EARLY_MS - 1));
        assert!(s.runs_out(2_000_000 - EARLY_MS), "renewed a little early");
        let bare = sign_in_from(r#"{"claudeAiOauth": {"accessToken": "a"}}"#).unwrap();
        assert!(!bare.runs_out(i64::MAX), "no time: try it");
        assert_eq!(bare.refresh, None);
        assert_eq!(sign_in_from(r#"{"claudeAiOauth": {"accessToken": ""}}"#), Err(Usage::SignedOut));
        assert_eq!(sign_in_from(r#"{"other": {}}"#), Err(Usage::SignedOut));
        assert_eq!(sign_in_from("not json"), Err(Usage::SignedOut));
    }

    #[test]
    fn renewing_asks_as_claude_code_does() {
        let body: serde_json::Value = serde_json::from_str(&renewal_body("old-refresh", &["a:b".into(), "c".into()])).unwrap();
        assert_eq!(body["grant_type"], "refresh_token");
        assert_eq!(body["refresh_token"], "old-refresh");
        assert_eq!(body["client_id"], CLIENT_ID);
        assert_eq!(body["scope"], "a:b c");
        let none: serde_json::Value = serde_json::from_str(&renewal_body("r", &[])).unwrap();
        assert!(none.get("scope").is_none());
    }

    #[test]
    fn a_renewed_sign_in_replaces_only_its_own_parts_of_the_file() {
        let answer = r#"{"access_token": "new-access", "refresh_token": "new-refresh", "expires_in": 28800, "scope": "user:inference user:profile"}"#;
        let (file, access) = renewed(FILE, answer, 1_000).unwrap();
        assert_eq!(access, "new-access");
        let v: serde_json::Value = serde_json::from_str(&file).unwrap();
        let s = &v["claudeAiOauth"];
        assert_eq!(s["accessToken"], "new-access");
        assert_eq!(s["refreshToken"], "new-refresh");
        assert_eq!(s["expiresAt"], 1_000 + 28_800_000);
        assert_eq!(s["refreshTokenExpiresAt"], 9_000_000, "not said: as it was");
        assert_eq!(s["subscriptionType"], "pro");
        assert_eq!(v["other"]["kept"], true);
        assert_eq!(sign_in_from(&file).unwrap().scopes, ["user:inference", "user:profile"]);
    }

    #[test]
    fn without_a_new_renewal_token_the_old_one_stays() {
        let (file, _) = renewed(FILE, r#"{"access_token": "new-access", "expires_in": 60}"#, 0).unwrap();
        assert_eq!(sign_in_from(&file).unwrap().refresh.as_deref(), Some("old-refresh"));
    }

    #[test]
    fn an_answer_that_is_not_a_sign_in_changes_nothing() {
        assert_eq!(renewed(FILE, r#"{"error": "invalid_grant"}"#, 0), None);
        assert_eq!(renewed(FILE, r#"{"access_token": "a"}"#, 0), None, "no lifetime");
        assert_eq!(renewed(FILE, r#"{"access_token": "a", "expires_in": 0}"#, 0), None);
        assert_eq!(renewed(r#"{"other": {}}"#, r#"{"access_token": "a", "expires_in": 60}"#, 0), None, "not Claude Code's file");
        assert_eq!(renewed(FILE, "", 0), None);
    }

    #[test]
    fn a_refused_renewal_means_signing_in_again() {
        assert_eq!(renewal_refused(200), None);
        assert_eq!(renewal_refused(400), Some(Usage::SignedOut), "invalid_grant");
        assert_eq!(renewal_refused(401), Some(Usage::SignedOut));
        assert_eq!(renewal_refused(429), Some(Usage::Unreachable), "later");
        assert_eq!(renewal_refused(503), Some(Usage::Unreachable));
    }

    #[test]
    fn the_file_is_replaced_whole() {
        let dir = std::env::temp_dir().join(format!("pixelperch-claude-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(CREDENTIALS);
        std::fs::write(&path, "old").unwrap();
        write_whole(&path, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(!dir.join(NEXT).exists(), "nothing left beside it");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn claude_codes_folder_can_be_moved() {
        let home = Some(r"C:\Users\someone".to_string());
        assert_eq!(credentials_in(None, home.clone()), Some(PathBuf::from(r"C:\Users\someone\.claude\.credentials.json")));
        assert_eq!(credentials_in(Some(r"D:\cc".into()), home.clone()), Some(PathBuf::from(r"D:\cc\.credentials.json")));
        assert_eq!(credentials_in(Some(" ".into()), home), Some(PathBuf::from(r"C:\Users\someone\.claude\.credentials.json")));
        assert_eq!(credentials_in(None, None), None);
    }
}
