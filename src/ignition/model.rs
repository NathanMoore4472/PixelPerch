//! What the Ignition tab works out without Windows: the trial from the
//! gateway's answer, how long is left now, the addresses its buttons open,
//! which window is the Designer, and where the Designer Launcher may be.

use std::path::PathBuf;

use serde_json::Value;

use super::gateways::{same_gateway, split_title};

/// A whole trial: two hours, the most a gateway gives.
pub const TRIAL_S: u64 = 2 * 60 * 60;

/// What the gateway said about its trial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trial {
    /// Not asked yet, or no gateway set.
    Unknown,
    /// Seconds left when it was asked.
    Left(u64),
    Expired,
    /// Nothing runs on the trial.
    Licensed,
    /// The gateway wants an API key, or a better one.
    NeedsKey,
    /// An older gateway: only 8.3 and later answer this.
    NoApi,
    /// No answer, or one that can't be read.
    Unreachable,
}

/// The gateway's answer to `/data/api/v1/trial` (8.3 and later):
/// `trialState` is AllInDemo, SomeInDemo or NoneInDemo, with
/// `trialSecondsLeft` and `expired`. Read leniently.
pub fn trial_from(code: u16, body: Option<&str>) -> Trial {
    match code {
        401 | 403 => return Trial::NeedsKey,
        404 => return Trial::NoApi,
        200..=299 => {}
        _ => return Trial::Unreachable,
    }
    let Some(v) = body.and_then(|b| serde_json::from_str::<Value>(b.trim_start_matches('\u{FEFF}')).ok()) else { return Trial::Unreachable };
    let has = |x: &Value| x.get("trialState").is_some() || x.get("trialSecondsLeft").is_some();
    // The fields at the top, or one level down.
    let t = if has(&v) { &v } else { v.as_object().and_then(|o| o.values().find(|x| has(x))).unwrap_or(&v) };
    let state = t.get("trialState").and_then(Value::as_str).unwrap_or("");
    let mode = t.get("licenseMode").and_then(Value::as_str).unwrap_or("");
    if state.eq_ignore_ascii_case("NoneInDemo") {
        return Trial::Licensed;
    }
    let left = t.get("trialSecondsLeft").and_then(Value::as_f64);
    let expired = t.get("expired").and_then(Value::as_bool).unwrap_or(false);
    match left {
        _ if expired => Trial::Expired,
        Some(s) if s <= 0.0 => Trial::Expired,
        Some(s) => Trial::Left(s as u64),
        None if !mode.is_empty() && !mode.eq_ignore_ascii_case("trial") => Trial::Licensed,
        None => Trial::Unreachable,
    }
}

/// What is left `since_ms` after the gateway said `left` seconds.
pub fn left_now(left: u64, since_ms: u64) -> u64 {
    left.saturating_sub(since_ms / 1000)
}

/// "1:05:09": hours, minutes, seconds.
pub fn clock(s: u64) -> String {
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// How full the trial still is, 0..=1.
pub fn fraction(left: u64) -> f32 {
    (left as f32 / TRIAL_S as f32).clamp(0.0, 1.0)
}

/// How the time left feels: plenty, running low, nearly gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urgency {
    Fine,
    Low,
    Critical,
}

pub fn urgency(left: u64) -> Urgency {
    match left {
        0..=300 => Urgency::Critical,
        301..=1800 => Urgency::Low,
        _ => Urgency::Fine,
    }
}

/// The gateway's address as set, tidied: `http://` when no scheme is
/// given, no slash at the end. Only web addresses: the buttons open it.
pub fn base(gateway: &str) -> Option<String> {
    let g = gateway.trim();
    if g.chars().any(char::is_whitespace) {
        return None;
    }
    let (scheme, rest) = g.split_once("://").unwrap_or(("http", g));
    let rest = rest.trim_end_matches('/');
    let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    (web && !rest.is_empty()).then(|| format!("{scheme}://{rest}"))
}

/// "localhost:8088", for showing.
pub fn host(base: &str) -> &str {
    let rest = base.split_once("://").map_or(base, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest)
}

pub fn trial_url(base: &str) -> String {
    format!("{base}/data/api/v1/trial")
}

/// The Perspective session of `project`, when one is set.
pub fn live_url(base: &str, project: &str) -> Option<String> {
    let p = project.trim().trim_matches('/');
    (!p.is_empty()).then(|| format!("{base}/data/perspective/client/{}", path_part(p)))
}

/// A project name in a path: unreserved characters as they are, the rest
/// as %XX.
fn path_part(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A window with a button on the dock: its handle, title and program.
#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    pub exe: String,
}

fn file_name(exe: &str) -> String {
    exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_ascii_lowercase()
}

fn is_java(w: &Win) -> bool {
    matches!(file_name(&w.exe).as_str(), "java.exe" | "javaw.exe")
}

/// The Java the Designer Launcher brings, rather than another program's.
fn is_ignition_java(w: &Win) -> bool {
    let path = w.exe.to_ascii_lowercase().replace('/', "\\");
    is_java(w) && ["\\.ignition\\", "inductive automation", "designer launcher", "designerlauncher", "ignition"].iter().any(|k| path.contains(k))
}

/// A title like a Designer's: "<project> - <gateway's name>".
fn designer_like(w: &Win) -> bool {
    let t = w.title.to_lowercase();
    !t.is_empty() && (t.contains(" - ") || t.contains("designer"))
}

/// The Designer to switch to. It runs in the launcher's Java with the title
/// "<project> - <gateway's name>", and Vision clients run in the same Java.
/// The best is on the gateway in use (`gateway`: the names it goes by), with
/// its project; of equally good ones, one that isn't in front already
/// (`front`), so the button always switches when it can.
pub fn designer_for<'a>(wins: &'a [Win], project: &str, gateway: &[&str], front: isize) -> Option<&'a Win> {
    let project = project.trim();
    let score = |w: &Win| {
        let (p, g) = split_title(&w.title).unwrap_or(("", ""));
        let on_gateway = !g.is_empty() && gateway.iter().any(|n| same_gateway(g, n));
        let on_project = !project.is_empty() && (p.eq_ignore_ascii_case(project) || w.title.trim().eq_ignore_ascii_case(project));
        2 * u8::from(on_gateway) + u8::from(on_project)
    };
    let looks_right = |w: &Win| (is_ignition_java(w) && designer_like(w)) || w.title.to_lowercase().contains("ignition designer") || score(w) > 0;
    let found: Vec<&Win> = wins.iter().filter(|w| is_java(w) && looks_right(w)).collect();
    let best = found.iter().map(|w| score(w)).max()?;
    let top: Vec<&Win> = found.into_iter().filter(|w| score(w) == best).collect();
    top.iter().copied().find(|w| w.hwnd != front).or(top.first().copied())
}

/// Every window that looks like a Designer, to tell which gateways have one
/// open.
pub fn designers(wins: &[Win]) -> Vec<&Win> {
    wins.iter().filter(|w| is_java(w) && ((is_ignition_java(w) && designer_like(w)) || w.title.to_lowercase().contains("ignition designer"))).collect()
}

/// The Designer Launcher's own window.
pub fn launcher_of(wins: &[Win]) -> Option<&Win> {
    wins.iter().find(|w| file_name(&w.exe) == "designerlauncher.exe")
}

/// Where the Designer Launcher may be, most likely first: as installed for
/// this user, for everyone, then its Start menu shortcuts. `var` reads an
/// environment variable.
pub fn launcher_places(var: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut add = |name: &str, tail: &str| {
        if let Some(v) = var(name).filter(|v| !v.trim().is_empty()) {
            out.push(PathBuf::from(v).join(tail));
        }
    };
    add("APPDATA", r"Inductive Automation\Designer Launcher\designerlauncher.exe");
    add("LOCALAPPDATA", r"Programs\Inductive Automation\Designer Launcher\designerlauncher.exe");
    add("LOCALAPPDATA", r"Inductive Automation\Designer Launcher\designerlauncher.exe");
    add("ProgramFiles", r"Inductive Automation\Designer Launcher\designerlauncher.exe");
    add("ProgramFiles(x86)", r"Inductive Automation\Designer Launcher\designerlauncher.exe");
    add("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Designer Launcher.lnk");
    add("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Inductive Automation\Designer Launcher.lnk");
    add("ProgramData", r"Microsoft\Windows\Start Menu\Programs\Designer Launcher.lnk");
    add("ProgramData", r"Microsoft\Windows\Start Menu\Programs\Inductive Automation\Designer Launcher.lnk");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trial_is_read_from_the_gateways_answer() {
        let body = r#"{"licenseMode": "Trial", "trialState": "AllInDemo", "trialSecondsLeft": 4078, "expired": false,
                      "emergency": false, "emergencySecondsLeft": 0, "development": false, "developmentSecondsLeft": 0}"#;
        assert_eq!(trial_from(200, Some(body)), Trial::Left(4078));
        assert_eq!(trial_from(200, Some(r#"{"trialState": "AllInDemo", "trialSecondsLeft": 0, "expired": true}"#)), Trial::Expired);
        assert_eq!(trial_from(200, Some(r#"{"trialState": "AllInDemo", "trialSecondsLeft": 12, "expired": true}"#)), Trial::Expired);
        assert_eq!(trial_from(200, Some(r#"{"licenseMode": "Licensed", "trialState": "NoneInDemo", "trialSecondsLeft": 7200}"#)), Trial::Licensed);
        assert_eq!(trial_from(200, Some(r#"{"licenseMode": "Licensed"}"#)), Trial::Licensed);
        assert_eq!(trial_from(200, Some(r#"{"licenseMode": "Licensed", "trialState": "SomeInDemo", "trialSecondsLeft": 600}"#)), Trial::Left(600), "a module on trial");
        assert_eq!(trial_from(200, Some(r#"{"data": {"trialState": "AllInDemo", "trialSecondsLeft": 61.5}}"#)), Trial::Left(61), "one level down");
    }

    #[test]
    fn what_the_gateway_cant_say_is_told_apart() {
        assert_eq!(trial_from(401, None), Trial::NeedsKey);
        assert_eq!(trial_from(403, Some("{}")), Trial::NeedsKey);
        assert_eq!(trial_from(404, None), Trial::NoApi);
        assert_eq!(trial_from(500, None), Trial::Unreachable);
        assert_eq!(trial_from(200, Some("<html>")), Trial::Unreachable);
        assert_eq!(trial_from(200, Some("{}")), Trial::Unreachable);
        assert_eq!(trial_from(200, None), Trial::Unreachable);
    }

    #[test]
    fn the_time_counts_down_and_shows_as_a_clock() {
        assert_eq!(left_now(4078, 0), 4078);
        assert_eq!(left_now(4078, 2999), 4076);
        assert_eq!(left_now(5, 60_000), 0, "never below nothing");
        assert_eq!(clock(4078), "1:07:58");
        assert_eq!(clock(59), "0:00:59");
        assert_eq!(clock(TRIAL_S), "2:00:00");
        assert_eq!((fraction(TRIAL_S), fraction(0), fraction(TRIAL_S * 2)), (1.0, 0.0, 1.0));
        assert_eq!((urgency(4000), urgency(1800), urgency(300), urgency(0)), (Urgency::Fine, Urgency::Low, Urgency::Critical, Urgency::Critical));
    }

    #[test]
    fn the_gateways_address_is_tidied_and_only_a_web_address() {
        assert_eq!(base("http://localhost:8088/").as_deref(), Some("http://localhost:8088"));
        assert_eq!(base("  10.0.0.5:8088 ").as_deref(), Some("http://10.0.0.5:8088"));
        assert_eq!(base("HTTPS://gw.example:8043").as_deref(), Some("HTTPS://gw.example:8043"));
        assert_eq!(base(""), None);
        assert_eq!(base("http://"), None);
        assert_eq!(base(r"file:///C:/Windows/System32/calc.exe"), None);
        assert_eq!(base("local host"), None);
        assert_eq!(host("http://localhost:8088"), "localhost:8088");
        assert_eq!(host("https://gw:8043/app"), "gw:8043");
    }

    #[test]
    fn the_buttons_open_the_gateway_and_the_project() {
        let b = "http://localhost:8088";
        assert_eq!(trial_url(b), "http://localhost:8088/data/api/v1/trial");
        assert_eq!(live_url(b, "Aldi_Bardon").as_deref(), Some("http://localhost:8088/data/perspective/client/Aldi_Bardon"));
        assert_eq!(live_url(b, " my project ").as_deref(), Some("http://localhost:8088/data/perspective/client/my%20project"));
        assert_eq!(live_url(b, "  "), None);
    }

    fn win(hwnd: isize, title: &str, exe: &str) -> Win {
        Win { hwnd, title: title.into(), exe: exe.into() }
    }

    #[test]
    fn the_designer_is_found_among_other_java_windows() {
        let java = r"C:\Users\me\.ignition\clientlauncher-data\jre-win\bin\javaw.exe";
        let other = r"C:\Program Files\Java\bin\javaw.exe";
        let wins = [
            win(1, "Inbox - Outlook", r"C:\Program Files\Microsoft Office\OUTLOOK.EXE"),
            win(2, "Minecraft", other),
            win(3, "Overview", java),
            win(4, "Demo - Local Gateway", java),
            win(5, "Designer Launcher", r"C:\Users\me\AppData\Roaming\Inductive Automation\Designer Launcher\designerlauncher.exe"),
        ];
        assert_eq!(designer_for(&wins, "", &[], 0).map(|w| w.hwnd), Some(4), "a Designer's title");
        assert_eq!(designer_for(&wins, "demo", &[], 4).map(|w| w.hwnd), Some(4), "the only one, though in front");
        assert_eq!(launcher_of(&wins).map(|w| w.hwnd), Some(5));
        assert_eq!(designer_for(&[win(2, "Minecraft - 1.21", other), win(3, "Overview", java)], "", &[], 0), None, "not another program's Java, nor a Vision client");
        assert_eq!(designer_for(&[win(8, "Ignition Designer", other)], "", &[], 0).map(|w| w.hwnd), Some(8));
        assert_eq!(designer_for(&[], "Demo", &["Local"], 0), None);
        let all: Vec<isize> = designers(&wins).iter().map(|w| w.hwnd).collect();
        assert_eq!(all, [4], "not the launcher, a Vision client or another program");
    }

    #[test]
    fn the_designer_on_the_gateway_in_use_wins_over_the_one_in_front() {
        let java = r"C:\Users\me\AppData\Roaming\Inductive Automation\Designer Launcher\jre\bin\java.exe";
        // In Z order: the one in front first.
        let wins = [win(4, "Demo - Local", java), win(9, "Lines - TestBench", java), win(7, "Demo - TestBench", java)];
        assert_eq!(designer_for(&wins, "", &["TestBench"], 4).map(|w| w.hwnd), Some(9), "its gateway");
        assert_eq!(designer_for(&wins, "Demo", &["TestBench", "Test bench"], 4).map(|w| w.hwnd), Some(7), "its gateway and project");
        assert_eq!(designer_for(&wins, "Lines", &[], 4).map(|w| w.hwnd), Some(9), "its project");
        assert_eq!(designer_for(&wins, "", &["Local"], 4).map(|w| w.hwnd), Some(4), "the right one is in front already");
        assert_eq!(designer_for(&wins, "", &[], 4).map(|w| w.hwnd), Some(9), "none better: not the one in front");
        assert_eq!(designer_for(&wins[..1], "", &[], 4).map(|w| w.hwnd), Some(4));
        let elsewhere = [win(3, "Lines - TestBench", r"D:\jdk\bin\javaw.exe")];
        assert_eq!(designer_for(&elsewhere, "", &["TestBench"], 0).map(|w| w.hwnd), Some(3), "its own Java somewhere else, but its gateway's name");
    }

    #[test]
    fn the_launcher_is_looked_for_where_it_installs() {
        let places = launcher_places(|name| match name {
            "APPDATA" => Some(r"C:\Users\me\AppData\Roaming".into()),
            "ProgramFiles" => Some(r"C:\Program Files".into()),
            "LOCALAPPDATA" => Some(" ".into()),
            _ => None,
        });
        assert_eq!(places[0], PathBuf::from(r"C:\Users\me\AppData\Roaming").join(r"Inductive Automation\Designer Launcher\designerlauncher.exe"));
        assert_eq!(places.len(), 4, "{places:?}");
        assert!(places.last().unwrap().to_string_lossy().ends_with(r"Inductive Automation\Designer Launcher.lnk"));
    }
}
