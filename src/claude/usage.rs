//! The Claude plan's usage limits, as Claude Code's /usage shows them. There
//! is no documented way: this asks the address Claude Code itself uses, with
//! the sign-in token Claude Code keeps in `.claude\.credentials.json`. That
//! file is only read. The token goes only to `USAGE_URL` and is never
//! logged, shown or kept. Asked once a minute, only while the tab is open
//! (`Watch`). Anthropic may change the address at any time; the tab then
//! says so instead of showing figures (`Usage::Changed`).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::Net;

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
/// Claude Code sends this with the token; the address wants it.
const BETA: (&str, &str) = ("anthropic-beta", "oauth-2025-04-20");
const EVERY: Duration = Duration::from_secs(60);
const STEP: Duration = Duration::from_millis(250);
/// The answer is a few lines; more is not read.
const MOST: u32 = 64 * 1024;
/// Claude Code's sign-in file is small; a bigger one is not read.
const MOST_FILE: u64 = 64 * 1024;
const CREDENTIALS: &str = ".credentials.json";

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
    /// Claude Code isn't signed in on this PC.
    SignedOut,
    /// Its sign-in ran out; Claude Code renews it the next time it runs.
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

/// The token from Claude Code's sign-in file, unless it has run out.
pub fn token_from(text: &str, now_ms: i64) -> Result<String, Usage> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| Usage::SignedOut)?;
    let sign_in = v.get("claudeAiOauth").ok_or(Usage::SignedOut)?;
    let token = sign_in.get("accessToken").and_then(|t| t.as_str()).map(str::trim).filter(|t| !t.is_empty()).ok_or(Usage::SignedOut)?;
    if sign_in.get("expiresAt").and_then(|e| e.as_i64()).is_some_and(|at| at <= now_ms) {
        return Err(Usage::Expired);
    }
    Ok(token.to_string())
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

/// Reads the sign-in and asks. Nothing of the token is logged.
fn ask(net: &Net) -> Usage {
    let Some(path) = credentials_in(std::env::var("CLAUDE_CONFIG_DIR").ok(), std::env::var("USERPROFILE").ok()) else {
        return Usage::SignedOut;
    };
    let text = match std::fs::metadata(&path) {
        Ok(m) if m.len() <= MOST_FILE => std::fs::read_to_string(&path).ok(),
        _ => None,
    };
    let Some(text) = text else { return Usage::SignedOut };
    let token = match token_from(&text, now_unix_ms()) {
        Ok(t) => t,
        Err(u) => return u,
    };
    let auth = format!("Bearer {token}");
    match net.text_with_headers(USAGE_URL, &[("Authorization", auth.as_str()), BETA], MOST) {
        Ok((code, body)) => {
            let usage = from_answer(code, body.as_deref());
            if usage == Usage::Changed || usage == Usage::Unreachable {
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
            while mine.load(Ordering::Relaxed) {
                if Instant::now() >= next {
                    let usage = net.as_ref().map_or(Usage::Unreachable, ask);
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

    #[test]
    fn the_token_is_taken_only_while_it_is_valid() {
        let file = |at: i64| format!(r#"{{"claudeAiOauth": {{"accessToken": " made-up ", "expiresAt": {at}, "scopes": []}}}}"#);
        assert_eq!(token_from(&file(2_000), 1_000), Ok("made-up".to_string()));
        assert_eq!(token_from(&file(1_000), 1_000), Err(Usage::Expired));
        assert_eq!(token_from(r#"{"claudeAiOauth": {"accessToken": "made-up"}}"#, 1_000), Ok("made-up".to_string()), "no time: try it");
        assert_eq!(token_from(r#"{"claudeAiOauth": {"accessToken": ""}}"#, 1_000), Err(Usage::SignedOut));
        assert_eq!(token_from(r#"{"other": {}}"#, 1_000), Err(Usage::SignedOut));
        assert_eq!(token_from("not json", 1_000), Err(Usage::SignedOut));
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
