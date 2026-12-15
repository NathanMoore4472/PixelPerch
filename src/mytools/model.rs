//! What the My tools tab reads: widget files (`widgets\<id>.json`) and live
//! statuses (`status\<id>.json`), the same files as the standalone Island
//! app. Read leniently: a missing field takes its default, and a broken
//! file is reported in the tab instead of stopping the others.

use serde_json::Value;

use crate::config::Rgba;

/// How a status feels: it sets the colour of its dot and icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Ok,
    Info,
    Warn,
    Error,
    Idle,
}

impl Level {
    pub fn parse(s: &str) -> Option<Level> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "ok" | "good" | "success" | "running" | "on" => Level::Ok,
            "info" => Level::Info,
            "warn" | "warning" => Level::Warn,
            "error" | "err" | "fail" | "failed" | "critical" => Level::Error,
            "idle" | "off" | "stopped" | "disabled" | "none" => Level::Idle,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub text: String,
    pub level: Option<Level>,
    pub detail: String,
    /// A machine value: choices light up when theirs matches.
    pub value: String,
    pub color: Option<Rgba>,
    /// For a tool that has no widget file, only a status.
    pub title: String,
    pub icon: String,
    pub hidden: bool,
    /// One-off: show this update in a popup.
    pub announce: bool,
}

impl Status {
    pub fn from_value(v: &Value) -> Option<Status> {
        v.as_object()?;
        Some(Status {
            text: text(v, "text"),
            level: v.get("level").and_then(Value::as_str).and_then(Level::parse),
            detail: text(v, "detail"),
            value: text(v, "value"),
            color: v.get("color").and_then(Value::as_str).and_then(|c| Rgba::parse(&format!("#{}", c.trim_start_matches('#')))),
            title: text(v, "title"),
            icon: text(v, "icon"),
            hidden: flag(v, "hidden", false),
            announce: flag(v, "announce", false),
        })
    }

    pub fn parse(json: &str) -> Option<Status> {
        Status::from_value(&serde_json::from_str(json.trim_start_matches('\u{FEFF}')).ok()?)
    }

    fn simple(text: &str, level: Level) -> Status {
        Status { text: text.into(), level: Some(level), ..Status::default() }
    }
}

/// `{ "level": [...], "value": [...] }`: empty lists match anything.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct When {
    pub level: Vec<Level>,
    pub value: Vec<String>,
}

impl When {
    fn from_value(v: Option<&Value>) -> When {
        let Some(v) = v else { return When::default() };
        When { level: strings(v, "level").iter().filter_map(|s| Level::parse(s)).collect(), value: strings(v, "value") }
    }

    pub fn matches(&self, s: Option<&Status>) -> bool {
        let level = s.and_then(|s| s.level);
        let value = s.map(|s| s.value.as_str()).unwrap_or("");
        (self.level.is_empty() || level.is_some_and(|l| self.level.contains(&l)))
            && (self.value.is_empty() || self.value.iter().any(|v| v.eq_ignore_ascii_case(value)))
    }
}

/// How a started program's window opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Normal,
    Hidden,
    Minimized,
    Maximized,
}

/// A button: runs a program (anything Win+R can open) or presses a media key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionDef {
    pub label: String,
    pub run: String,
    pub args: String,
    pub cwd: String,
    pub show: Show,
    pub refresh_after: Option<bool>,
    /// Choices: the status value this one stands for.
    pub value: String,
    pub icon: String,
    pub when: When,
    /// A media or volume key to press instead of running something.
    pub key: Option<u16>,
}

impl ActionDef {
    fn from_value(v: &Value) -> ActionDef {
        ActionDef {
            label: text(v, "label"),
            run: text(v, "run"),
            args: text(v, "args"),
            cwd: text(v, "cwd"),
            show: match text(v, "window").to_ascii_lowercase().as_str() {
                "hidden" => Show::Hidden,
                "minimized" => Show::Minimized,
                "maximized" => Show::Maximized,
                _ => Show::Normal,
            },
            refresh_after: v.get("refreshAfter").and_then(Value::as_bool),
            value: text(v, "value"),
            icon: text(v, "icon"),
            when: When::from_value(v.get("when")),
            key: v.get("key").and_then(Value::as_str).and_then(media_key),
        }
    }
}

/// The virtual key for a media or volume key's name.
pub fn media_key(name: &str) -> Option<u16> {
    Some(match name.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "media_play_pause" | "play_pause" => 0xB3,
        "media_next" | "next_track" => 0xB0,
        "media_prev" | "media_previous" | "previous_track" => 0xB1,
        "media_stop" => 0xB2,
        "volume_mute" => 0xAD,
        "volume_down" => 0xAE,
        "volume_up" => 0xAF,
        _ => return None,
    })
}

/// Where a widget's status comes from while the tab is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Source {
    /// Only what tools write into `status\`.
    #[default]
    File,
    /// A program that prints a status (a JSON line, or plain text).
    Command { run: String, args: String, cwd: String, every_s: f32, timeout_s: f32 },
    /// Whether a program is running.
    Process { name: String, running: Status, stopped: Status, every_s: f32 },
}

impl Source {
    pub fn every_s(&self) -> Option<f32> {
        match self {
            Source::File => None,
            Source::Command { every_s, .. } | Source::Process { every_s, .. } => Some(every_s.max(1.0)),
        }
    }
}

/// When a changed status pops up by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnounceOn {
    Value,
    Text,
    Any,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Announce {
    pub on: AnnounceOn,
    pub when: When,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WidgetDef {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub order: i32,
    pub source: Source,
    pub initial: Option<Status>,
    pub choices: Vec<ActionDef>,
    pub actions: Vec<ActionDef>,
    pub toolbar: Vec<ActionDef>,
    pub announce: Option<Announce>,
    /// Made from a status file alone, without a widget file.
    pub status_only: bool,
    /// False: for the standalone Island app's pill only, not for this tab.
    pub panel: bool,
}

impl WidgetDef {
    /// A widget file's text; `stem` is its file name, the id when none is given.
    pub fn parse(json: &str, stem: &str) -> Result<WidgetDef, String> {
        let v: Value = serde_json::from_str(json.trim_start_matches('\u{FEFF}')).map_err(|e| e.to_string())?;
        if !v.is_object() {
            return Err("not a JSON object".into());
        }
        let id = Some(text(&v, "id")).filter(|s| !s.is_empty()).unwrap_or_else(|| stem.to_string());
        if !safe_id(&id) {
            return Err(format!("the id \"{id}\" may only use letters, digits, - _ and ."));
        }
        let status = v.get("status");
        let provider = status.map(|s| text(s, "provider").to_ascii_lowercase()).unwrap_or_default();
        let num = |key: &str, default: f32| status.and_then(|s| s.get(key)).and_then(Value::as_f64).map_or(default, |n| n as f32);
        let source = match (provider.as_str(), status) {
            ("command", Some(s)) | ("", Some(s)) if s.get("run").is_some() => Source::Command {
                run: text(s, "run"),
                args: text(s, "args"),
                cwd: text(s, "cwd"),
                every_s: num("intervalSeconds", 60.0),
                timeout_s: num("timeoutSeconds", 20.0),
            },
            ("process", Some(s)) => {
                let side = |key: &str, text: &str, level: Level| s.get(key).and_then(Status::from_value).unwrap_or_else(|| Status::simple(text, level));
                Source::Process {
                    name: text(s, "name"),
                    running: side("running", "Running", Level::Ok),
                    stopped: side("stopped", "Stopped", Level::Idle),
                    every_s: num("intervalSeconds", 5.0),
                }
            }
            _ => Source::File,
        };
        let announce = match v.get("announce") {
            Some(Value::Bool(true)) => Some(Announce { on: AnnounceOn::Value, when: When::default() }),
            Some(a @ Value::Object(_)) if flag(a, "enabled", true) => Some(Announce {
                on: match text(a, "on").to_ascii_lowercase().as_str() {
                    "text" => AnnounceOn::Text,
                    "any" => AnnounceOn::Any,
                    _ => AnnounceOn::Value,
                },
                when: When::from_value(a.get("when")),
            }),
            _ => None,
        };
        let list = |key: &str| v.get(key).and_then(Value::as_array).map(|a| a.iter().map(ActionDef::from_value).collect()).unwrap_or_default();
        let choices = v.get("choices").and_then(|c| c.get("options")).and_then(Value::as_array).map(|a| a.iter().map(ActionDef::from_value).collect()).unwrap_or_default();
        Ok(WidgetDef {
            title: Some(text(&v, "title")).filter(|s| !s.is_empty()).unwrap_or_else(|| id.clone()),
            id,
            icon: text(&v, "icon"),
            order: v.get("order").and_then(Value::as_i64).map_or(100, |n| n as i32),
            source,
            initial: status.and_then(|s| s.get("initial")).and_then(Status::from_value),
            choices,
            actions: list("actions"),
            toolbar: list("toolbar"),
            announce,
            status_only: false,
            panel: match v.get("panel") {
                Some(Value::Bool(b)) => *b,
                Some(p @ Value::Object(_)) => flag(p, "show", true),
                _ => true,
            },
        })
    }

    /// A tool known only by the status it wrote.
    pub fn from_status(id: &str) -> WidgetDef {
        WidgetDef { id: id.into(), title: id.into(), order: 500, status_only: true, panel: true, ..WidgetDef::default() }
    }

    /// Its title, or the one its status gives when it has no widget file.
    pub fn title_with<'a>(&'a self, s: Option<&'a Status>) -> &'a str {
        match s {
            Some(s) if self.status_only && !s.title.is_empty() => &s.title,
            _ => &self.title,
        }
    }

    pub fn icon_with<'a>(&'a self, s: Option<&'a Status>) -> &'a str {
        match s {
            Some(s) if !s.icon.is_empty() => &s.icon,
            _ => &self.icon,
        }
    }
}

/// Whether `new` replacing `old` should pop up: asked for by the status
/// itself, or by the widget when what it watches changed. Never the first
/// status seen (`old` is None): that is how things already were.
pub fn should_announce(def: &WidgetDef, old: Option<&Status>, new: &Status) -> bool {
    let Some(old) = old else { return false };
    if new.announce {
        return true;
    }
    let Some(a) = &def.announce else { return false };
    let changed = match a.on {
        AnnounceOn::Value => old.value != new.value,
        AnnounceOn::Text => old.text != new.text,
        AnnounceOn::Any => old.text != new.text || old.value != new.value || old.level != new.level || old.detail != new.detail,
    };
    changed && a.when.matches(Some(new))
}

/// A status command's output: a JSON status on any line (the last one wins),
/// or else its first line as the text, an error when it failed.
pub fn command_status(stdout: &str, stderr: &str, exit_ok: bool) -> Status {
    if let Some(s) = Status::parse(stdout.trim()) {
        return s;
    }
    let lines: Vec<&str> = stdout.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if let Some(s) = lines.iter().rev().filter(|l| l.starts_with('{')).find_map(|l| Status::parse(l)) {
        return s;
    }
    let first = |text: &str| text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
    if exit_ok {
        Status { text: lines.first().copied().unwrap_or("").into(), detail: lines.get(1).copied().unwrap_or("").into(), ..Status::default() }
    } else {
        let text = lines.first().map_or_else(|| first(stderr), |l| (*l).to_string());
        Status { text, level: Some(Level::Error), detail: if lines.is_empty() { String::new() } else { first(stderr) }, ..Status::default() }
    }
}

/// Ids name files: letters, digits, - _ and . only.
pub fn safe_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && id.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A Segoe Fluent glyph by name, or by its code ("E7F6", "glyph:E7F6").
pub fn glyph(name: &str) -> Option<char> {
    let named = match name.trim().to_ascii_lowercase().as_str() {
        "headphones" => 0xE7F6,
        "speaker" => 0xE7F5,
        "volume" => 0xE767,
        "mic" => 0xE720,
        "music" => 0xE8D6,
        "palette" => 0xE790,
        "grid" => 0xE80A,
        "apps" => 0xE71D,
        "developer" => 0xEC7A,
        "code" => 0xE943,
        "wrench" | "repair" => 0xE90F,
        "settings" => 0xE713,
        "clock" => 0xE121,
        "play" => 0xE768,
        "pause" => 0xE769,
        "stop" => 0xE71A,
        "previous" => 0xE892,
        "next" => 0xE893,
        "refresh" => 0xE72C,
        "cloud" => 0xE753,
        "globe" => 0xE774,
        "mail" => 0xE715,
        "calendar" => 0xE787,
        "warning" => 0xE7BA,
        "info" => 0xE946,
        "check" => 0xE73E,
        "power" => 0xE7E8,
        "folder" => 0xE8B7,
        "open" => 0xE8A7,
        "flash" => 0xE945,
        "bug" => 0xEBE8,
        "network" => 0xE968,
        "wifi" => 0xE701,
        "game" => 0xE7FC,
        "home" => 0xE80F,
        "people" => 0xE716,
        "search" => 0xE721,
        "link" => 0xE71B,
        "lock" => 0xE72E,
        "pin" => 0xE718,
        "heart" => 0xEB51,
        "mute" => 0xE74F,
        _ => 0,
    };
    if named != 0 {
        return char::from_u32(named);
    }
    let hex = name.strip_prefix("glyph:").unwrap_or(name);
    if hex.len() == 4 && hex.starts_with(['E', 'e', 'F', 'f']) {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    }
    None
}

fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn flag(v: &Value, key: &str, default: bool) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => match s.to_ascii_lowercase().as_str() {
            "true" | "1" => true,
            "false" | "0" => false,
            _ => default,
        },
        _ => default,
    }
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    match v.get(key) {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q20I: &str = r#"{
      "id": "q20i", "title": "Q20i", "icon": "headphones", "order": 10,
      "status": { "provider": "command", "run": "powershell.exe", "args": "-File x.ps1 -Json", "intervalSeconds": 60,
                  "initial": { "text": "Checking...", "level": "idle" } },
      "choices": { "options": [ { "label": "Music", "value": "Music", "run": "a" }, { "label": "Headset", "value": "Headset", "run": "b" } ] },
      "actions": [ { "label": "Repair", "run": "powershell.exe", "window": "hidden", "when": { "level": ["warn", "error"] } } ],
      "toolbar": [ { "label": "Next", "icon": "next", "key": "media_next" } ],
      "announce": { "on": "value", "when": { "level": ["ok"] } }
    }"#;

    #[test]
    fn a_widget_file_reads_with_its_source_buttons_and_announce() {
        let w = WidgetDef::parse(Q20I, "file").unwrap();
        assert_eq!((w.id.as_str(), w.title.as_str(), w.icon.as_str(), w.order), ("q20i", "Q20i", "headphones", 10));
        assert!(matches!(&w.source, Source::Command { every_s, .. } if *every_s == 60.0));
        assert_eq!(w.initial.as_ref().map(|s| s.level), Some(Some(Level::Idle)));
        assert_eq!(w.choices.len(), 2);
        assert_eq!(w.actions[0].show, Show::Hidden);
        assert_eq!(w.actions[0].when.level, [Level::Warn, Level::Error]);
        assert_eq!(w.toolbar[0].key, Some(0xB0));
        assert_eq!(w.announce.as_ref().map(|a| a.on), Some(AnnounceOn::Value));
    }

    #[test]
    fn a_widget_file_needs_little_and_reports_what_is_wrong() {
        let w = WidgetDef::parse("{}", "backup").unwrap();
        assert_eq!((w.id.as_str(), w.title.as_str(), w.order, &w.source), ("backup", "backup", 100, &Source::File));
        assert!(w.panel);
        assert!(!WidgetDef::parse(r#"{"panel": false}"#, "clock").unwrap().panel, "for the Island app's pill only");
        assert!(!WidgetDef::parse(r#"{"panel": {"show": false}}"#, "clock").unwrap().panel);
        assert!(WidgetDef::parse("{ broken", "x").is_err());
        assert!(WidgetDef::parse("[1]", "x").is_err());
        assert!(WidgetDef::parse(r#"{"id": "../evil"}"#, "x").is_err());
        let p = WidgetDef::parse(r#"{"status": {"provider": "process", "name": "DesignerIcons"}}"#, "icons").unwrap();
        assert!(matches!(&p.source, Source::Process { running, every_s, .. } if running.text == "Running" && *every_s == 5.0));
    }

    #[test]
    fn statuses_read_leniently() {
        let s = Status::parse(r##"{"text": "Music", "level": "running", "value": "Music", "color": "1DB954", "announce": "true"}"##).unwrap();
        assert_eq!((s.text.as_str(), s.level, s.color, s.announce), ("Music", Some(Level::Ok), Some(Rgba(0x1D, 0xB9, 0x54, 0xFF)), true));
        assert_eq!(Status::parse("\u{FEFF}{\"text\": 3}").unwrap().text, "3");
        assert!(Status::parse("not json").is_none());
    }

    #[test]
    fn when_filters_on_level_and_value() {
        let w = When { level: vec![Level::Ok], value: vec!["music".into()] };
        let s = Status { level: Some(Level::Ok), value: "Music".into(), ..Status::default() };
        assert!(w.matches(Some(&s)));
        assert!(!w.matches(Some(&Status { level: Some(Level::Idle), ..s.clone() })));
        assert!(!w.matches(None));
        assert!(When::default().matches(None));
    }

    #[test]
    fn a_change_pops_up_only_when_asked_for_and_never_the_first_status() {
        let w = WidgetDef::parse(Q20I, "q20i").unwrap();
        let st = |v: &str, level| Status { value: v.into(), level: Some(level), ..Status::default() };
        assert!(!should_announce(&w, None, &st("Music", Level::Ok)), "how things already were");
        assert!(should_announce(&w, Some(&st("Music", Level::Ok)), &st("Headset", Level::Ok)));
        assert!(!should_announce(&w, Some(&st("Music", Level::Ok)), &st("Music", Level::Ok)), "no change");
        assert!(!should_announce(&w, Some(&st("Music", Level::Ok)), &st("Headset", Level::Idle)), "filtered by when");
        let plain = WidgetDef::parse("{}", "build").unwrap();
        let once = Status { announce: true, ..Status::default() };
        assert!(should_announce(&plain, Some(&Status::default()), &once), "a status may ask for itself");
        assert!(!should_announce(&plain, Some(&Status::default()), &Status { text: "x".into(), ..Status::default() }));
    }

    #[test]
    fn command_output_is_json_on_any_line_or_else_text() {
        let s = command_status("WARNING: slow\r\n{\"text\":\"Music\",\"level\":\"ok\"}\r\n", "", true);
        assert_eq!((s.text.as_str(), s.level), ("Music", Some(Level::Ok)));
        let t = command_status("Current mode: Music\nsecond", "", true);
        assert_eq!((t.text.as_str(), t.detail.as_str(), t.level), ("Current mode: Music", "second", None));
        let e = command_status("", "boom\n", false);
        assert_eq!((e.text.as_str(), e.level), ("boom", Some(Level::Error)));
    }

    #[test]
    fn ids_glyphs_and_keys() {
        assert!(safe_id("designer-icons_2.x") && !safe_id("a/b") && !safe_id("") && !safe_id(".."));
        assert_eq!(glyph("headphones"), Some('\u{E7F6}'));
        assert_eq!(glyph("glyph:E8D6"), Some('\u{E8D6}'));
        assert_eq!(glyph("Q"), None);
        assert_eq!(media_key("media-play-pause"), Some(0xB3));
        assert_eq!(media_key("nope"), None);
    }
}
