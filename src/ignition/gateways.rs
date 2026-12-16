//! The gateways the Ignition tab knows: those saved in the Designer
//! Launcher, those with a Designer open, those pasted as an address, and the
//! one in use. What the user adds (stars, pasted gateways, projects learned
//! from open Designers) is kept in `data\ignition.json`. All pure but the
//! file reads at the end.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model::{base, host};

/// More are not kept: an address pasted every day shouldn't grow the file
/// for ever.
pub const MAX_KEPT: usize = 100;

/// A gateway saved in the Designer Launcher.
#[derive(Clone, Debug, PartialEq)]
pub struct Launcher {
    /// The name the launcher shows (its "application").
    pub name: String,
    /// The gateway's own name, the one an open Designer's title ends with.
    pub gateway_name: String,
    pub address: String,
}

/// The launcher's `designer-launcher.json`: `applications`, each with
/// `name` and `gateway.info` (`gateway.name`, `gateway.address`). Entries
/// without a web address are left out.
pub fn launcher_gateways(json: &str) -> Vec<Launcher> {
    let Ok(v) = serde_json::from_str::<Value>(json.trim_start_matches('\u{FEFF}')) else { return Vec::new() };
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    v.get("applications")
        .and_then(Value::as_array)
        .map(|apps| {
            apps.iter()
                .filter_map(|a| {
                    let info = a.get("gateway.info")?;
                    let address = base(&text(info, "gateway.address"))?;
                    let gateway_name = text(info, "gateway.name");
                    let name = Some(text(a, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| gateway_name.clone());
                    Some(Launcher { name: if name.is_empty() { host(&address).to_string() } else { name }, gateway_name, address })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What is kept about one gateway.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub address: String,
    pub name: String,
    pub project: String,
    pub starred: bool,
    /// Added by pasting its address: it can be forgotten again.
    pub pasted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub gateways: Vec<Saved>,
}

impl Kept {
    fn find(&mut self, address: &str) -> Option<&mut Saved> {
        let k = key(address);
        self.gateways.iter_mut().find(|s| key(&s.address) == k)
    }

    /// The entry for `address`, made when there is none.
    fn entry(&mut self, address: &str, name: &str) -> &mut Saved {
        if self.find(address).is_none() {
            self.gateways.push(Saved { address: address.into(), name: name.into(), ..Saved::default() });
        }
        self.find(address).expect("just added")
    }

    pub fn star(&mut self, address: &str, name: &str, on: bool) {
        self.entry(address, name).starred = on;
        self.tidy();
    }

    /// A pasted gateway, with its project when the address had one.
    pub fn paste(&mut self, address: &str, project: Option<&str>) {
        let name = host(address).to_string();
        let s = self.entry(address, &name);
        s.pasted = true;
        if let Some(p) = project {
            s.project = p.to_string();
        }
        self.tidy();
    }

    pub fn forget(&mut self, address: &str) {
        let k = key(address);
        self.gateways.retain(|s| key(&s.address) != k);
    }

    /// The project last seen open in a Designer on this gateway, for its Live
    /// button. True: something changed.
    pub fn learn(&mut self, address: &str, name: &str, project: &str) -> bool {
        let s = self.entry(address, name);
        if s.project == project {
            return false;
        }
        s.project = project.to_string();
        true
    }

    /// Entries that say nothing go, and the oldest go past `MAX_KEPT`; starred
    /// ones are kept longest.
    fn tidy(&mut self) {
        self.gateways.retain(|s| s.starred || s.pasted || !s.project.is_empty());
        while self.gateways.len() > MAX_KEPT {
            let i = self.gateways.iter().position(|s| !s.starred).unwrap_or(0);
            self.gateways.remove(i);
        }
    }
}

/// The same gateway however it is written: case, a slash at the end and the
/// usual port make no difference.
pub fn key(address: &str) -> String {
    let Some(b) = base(address) else { return address.trim().to_lowercase() };
    let lower = b.to_lowercase();
    let (scheme, rest) = lower.split_once("://").unwrap_or(("http", &lower));
    let default = if scheme == "https" { ":443" } else { ":80" };
    let rest = rest.strip_suffix(default).unwrap_or(rest);
    format!("{scheme}://{rest}")
}

/// A gateway address and project from pasted text: any page of the gateway
/// (`/web/home`, `/app/...`), a Perspective session
/// (`/data/perspective/client/<project>/...`), a WebDev resource
/// (`/system/webdev/<project>/...`), or just `host:port`.
pub fn from_pasted(text: &str) -> Option<(String, Option<String>)> {
    text.split_whitespace().find_map(one_pasted)
}

fn one_pasted(word: &str) -> Option<(String, Option<String>)> {
    let t = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | ',' | '.' | ';'));
    let (scheme, rest) = match t.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => (s, r),
        Some(_) => return None,
        None => ("http", t),
    };
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(cut);
    let host_part = authority.rsplit('@').next().unwrap_or(authority);
    let (name, port) = match host_part.split_once(':') {
        Some((n, p)) => (n, Some(p)),
        None => (host_part, None),
    };
    let name_ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()));
    // Without a scheme, a lone word is a host only when it looks like one.
    let hostish = t.contains("://") || port.is_some() || name.contains('.') || name.eq_ignore_ascii_case("localhost");
    if !(name_ok && port_ok && hostish) {
        return None;
    }
    let address = base(&format!("{scheme}://{host_part}"))?;
    let path = path.split(['?', '#']).next().unwrap_or("");
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let after = |prefix: &[&str]| {
        (parts.len() > prefix.len() && parts.iter().zip(prefix).all(|(a, b)| a.eq_ignore_ascii_case(b))).then(|| decode(parts[prefix.len()]))
    };
    let project = after(&["data", "perspective", "client"]).or_else(|| after(&["system", "webdev"])).filter(|p| !p.trim().is_empty());
    Some((address, project))
}

/// `%20` and the like, as written in a path.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// An open Designer's title, "<project> - <gateway's name>": both parts.
pub fn split_title(title: &str) -> Option<(&str, &str)> {
    let (project, gateway) = title.split_once(" - ")?;
    let (project, gateway) = (project.trim(), gateway.trim());
    (!project.is_empty() && !gateway.is_empty()).then_some((project, gateway))
}

/// Whether the gateway part of a Designer's title names this gateway: the
/// same name, or that name followed by more (" - Dev").
pub fn same_gateway(part: &str, name: &str) -> bool {
    let (part, name) = (part.trim().to_lowercase(), name.trim().to_lowercase());
    !name.is_empty() && (part == name || part.starts_with(&format!("{name} - ")))
}

/// One gateway as the lists show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gw {
    pub address: String,
    pub name: String,
    /// The gateway's own name, from the Designer Launcher; empty when not
    /// from there.
    pub gateway_name: String,
    /// The project its Live button opens: kept, else the one open in its
    /// Designer, else the one in the settings when it is the one in use.
    pub project: String,
    pub starred: bool,
    pub pasted: bool,
    /// The project of a Designer open on it.
    pub designer: Option<String>,
    /// The gateway the overview uses now.
    pub active: bool,
}

/// Every gateway known, in the order the list shows them: those with a
/// Designer open, the one in use, starred ones, then by name.
/// `current` is the gateway and project in the settings.
pub fn merge(launcher: &[Launcher], kept: &Kept, designers: &[String], current: (&str, &str)) -> Vec<Gw> {
    let mut out: Vec<(Gw, String)> = Vec::new();
    let add = |out: &mut Vec<(Gw, String)>, address: &str, name: &str, gateway_name: &str| {
        let k = key(address);
        if let Some(i) = out.iter().position(|(g, _)| key(&g.address) == k) {
            return i;
        }
        out.push((Gw { address: address.into(), name: name.into(), ..Gw::default() }, gateway_name.into()));
        out.len() - 1
    };
    for l in launcher {
        add(&mut out, &l.address, &l.name, &l.gateway_name);
    }
    for s in &kept.gateways {
        let Some(address) = base(&s.address) else { continue };
        let name = if s.name.is_empty() { host(&address).to_string() } else { s.name.clone() };
        let i = add(&mut out, &address, &name, "");
        let g = &mut out[i].0;
        g.starred = s.starred;
        g.pasted = s.pasted;
        g.project = s.project.clone();
    }
    let active = base(current.0).map(|b| key(&b));
    if let Some(b) = base(current.0) {
        let i = add(&mut out, &b, host(&b), "");
        let g = &mut out[i].0;
        if g.project.is_empty() {
            g.project = current.1.trim().to_string();
        }
    }
    for t in designers {
        let Some((project, gateway)) = split_title(t) else { continue };
        if let Some((g, _)) = out.iter_mut().find(|(g, gn)| same_gateway(gateway, gn) || same_gateway(gateway, &g.name)) {
            g.designer.get_or_insert_with(|| project.to_string());
            if g.project.is_empty() {
                g.project = project.to_string();
            }
        }
    }
    let mut list: Vec<Gw> = out.into_iter().map(|(mut g, gn)| {
        g.active = active.as_deref() == Some(key(&g.address).as_str());
        g.gateway_name = gn;
        g
    }).collect();
    list.sort_by(|a, b| {
        let rank = |g: &Gw| (g.designer.is_none(), !g.active, !g.starred);
        rank(a).cmp(&rank(b)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    list
}

/// Where the Designer Launcher keeps its gateways: under the user's own
/// folder for everyone who installed it for themselves.
pub fn launcher_file(home: &Path) -> PathBuf {
    home.join(".ignition").join("clientlauncher-data").join("designer-launcher.json")
}

/// The launcher's gateways on this PC; none when it isn't there. The file is
/// small and only read.
pub fn read_launcher() -> Vec<Launcher> {
    let Some(home) = std::env::var_os("USERPROFILE") else { return Vec::new() };
    let file = launcher_file(Path::new(&home));
    match std::fs::metadata(&file) {
        Ok(m) if m.len() <= 4 * 1024 * 1024 => std::fs::read_to_string(&file).map(|t| launcher_gateways(&t)).unwrap_or_default(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAUNCHER: &str = r#"{
      "version": 1,
      "global": { "default.application": "", "multicast.address": "231.1.1.1" },
      "applications": [
        { "name": "Local", "favorite": false, "jvm.arguments": [],
          "gateway.info": { "gateway.name": "Local", "gateway.address": "http://localhost:8088", "redundant.gateways": [] } },
        { "name": "Site test bench", "favorite": false,
          "gateway.info": { "gateway.name": "TestBench", "gateway.address": "http://10.0.0.7:80" } },
        { "name": "broken", "gateway.info": { "gateway.name": "x", "gateway.address": "" } },
        { "name": "no info" }
      ]
    }"#;

    #[test]
    fn the_launchers_gateways_are_read() {
        let got = launcher_gateways(LAUNCHER);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[1], Launcher { name: "Site test bench".into(), gateway_name: "TestBench".into(), address: "http://10.0.0.7:80".into() });
        assert!(launcher_gateways("not json").is_empty());
        assert!(launcher_gateways("{}").is_empty());
        assert_eq!(launcher_file(Path::new(r"C:\Users\me")), Path::new(r"C:\Users\me").join(".ignition").join("clientlauncher-data").join("designer-launcher.json"));
    }

    #[test]
    fn one_gateway_written_several_ways_is_one() {
        assert_eq!(key("http://10.0.0.7:80"), key("HTTP://10.0.0.7/"));
        assert_eq!(key("https://gw:443"), key("https://gw"));
        assert_ne!(key("http://gw:8088"), key("https://gw:8088"));
        assert_ne!(key("http://gw:8088"), key("http://gw:8089"));
    }

    #[test]
    fn a_pasted_address_gives_the_gateway_and_its_project() {
        let p = |t: &str| from_pasted(t);
        assert_eq!(p("http://10.0.0.7:8088/data/perspective/client/Aldi_Bardon/overview?x=1"), Some(("http://10.0.0.7:8088".into(), Some("Aldi_Bardon".into()))));
        assert_eq!(p("  https://gw.example.com/data/perspective/client/My%20Project "), Some(("https://gw.example.com".into(), Some("My Project".into()))));
        assert_eq!(p("http://localhost:8088/system/webdev/Api/status"), Some(("http://localhost:8088".into(), Some("Api".into()))));
        assert_eq!(p("http://localhost:8088/web/home?3"), Some(("http://localhost:8088".into(), None)));
        assert_eq!(p("http://localhost:8088/data/perspective/client/"), Some(("http://localhost:8088".into(), None)));
        assert_eq!(p("10.0.0.7:8088"), Some(("http://10.0.0.7:8088".into(), None)));
        assert_eq!(p("Gateway: <http://gw.local:8088/app/home>"), Some(("http://gw.local:8088".into(), None)));
        assert_eq!(p("localhost"), Some(("http://localhost".into(), None)));
    }

    #[test]
    fn other_text_on_the_clipboard_is_no_gateway() {
        for t in ["", "hello world", "file:///C:/Windows/notepad.exe", "ftp://gw:21", "just-a-word", "https://", "javascript:alert(1)"] {
            assert_eq!(from_pasted(t), None, "{t:?}");
        }
    }

    #[test]
    fn a_designers_title_names_its_project_and_gateway() {
        assert_eq!(split_title("Aldi_Bardon - Bardon SCADA - Dev"), Some(("Aldi_Bardon", "Bardon SCADA - Dev")));
        assert_eq!(split_title("Ignition Designer"), None);
        assert_eq!(split_title(" - Local"), None);
        assert!(same_gateway("Bardon SCADA", "bardon scada") && same_gateway("Bardon SCADA - Dev", "Bardon SCADA"));
        assert!(!same_gateway("Bardon SCADA2", "Bardon SCADA") && !same_gateway("Local", ""));
    }

    #[test]
    fn the_list_joins_every_source_once_in_a_useful_order() {
        let launcher = launcher_gateways(LAUNCHER);
        let mut kept = Kept::default();
        kept.star("http://10.0.0.7", "Site test bench", true);
        kept.paste("http://192.168.1.5:8088", Some("Demo"));
        let designers = vec!["Lines - TestBench".to_string(), "Overview".to_string()];
        let list = merge(&launcher, &kept, &designers, ("http://localhost:8088/", "Main"));
        let names: Vec<&str> = list.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Site test bench", "Local", "192.168.1.5:8088"], "a Designer open, the one in use, then the rest");
        assert_eq!((list[0].designer.as_deref(), list[0].starred, list[0].project.as_str()), (Some("Lines"), true, "Lines"));
        assert!(list[1].active && list[1].project == "Main");
        assert!(list[2].pasted && list[2].project == "Demo" && !list[2].active);
    }

    #[test]
    fn the_gateway_in_use_is_listed_even_when_found_nowhere_else() {
        let list = merge(&[], &Kept::default(), &[], ("10.9.9.9:8088", ""));
        assert_eq!(list.len(), 1);
        assert!(list[0].active && list[0].address == "http://10.9.9.9:8088");
        assert!(merge(&[], &Kept::default(), &[], ("", "")).is_empty());
    }

    #[test]
    fn what_is_kept_stays_small_and_says_something() {
        let mut kept = Kept::default();
        kept.star("http://a:8088", "A", true);
        kept.star("http://a:8088/", "A", false);
        assert!(kept.gateways.is_empty(), "an unstarred gateway with nothing else goes");
        kept.paste("http://b:8088", None);
        assert!(kept.learn("http://b:8088", "b", "P"));
        assert!(!kept.learn("http://b:8088", "b", "P"), "no change");
        kept.forget("HTTP://b:8088");
        assert!(kept.gateways.is_empty());
        kept.star("http://keep:1", "keep", true);
        for i in 0..MAX_KEPT + 5 {
            kept.paste(&format!("http://h{i}:8088"), None);
        }
        assert_eq!(kept.gateways.len(), MAX_KEPT);
        assert!(kept.gateways.iter().any(|s| s.name == "keep"), "starred ones are kept longest");
    }
}
