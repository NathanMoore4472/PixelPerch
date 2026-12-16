//! The Ignition tab's work besides drawing: asking the gateway for its trial
//! and looking for an open Designer, only while the tab is open, on a thread
//! of its own that answers with `AppEvent::Ignition`; and finding the
//! Designer Launcher.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{PCWSTR, w};

use super::model::{Trial, Win, designer_for, designers, launcher_places, trial_from};
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::Net;

/// What the tab's thread tells it; `round` says which opening it is from.
#[derive(Debug)]
pub enum News {
    Trial { round: u64, trial: Trial },
    /// The Designer the overview's button switches to (its title; `None`:
    /// none is open), and the titles of every open Designer.
    Designer { round: u64, title: Option<String>, all: Vec<String> },
}

/// How often the gateway is asked. Between answers the tab counts down by
/// itself, so this only catches a reset or a stopped gateway.
const TRIAL_EVERY: Duration = Duration::from_secs(30);
/// How often the windows are looked through for a Designer.
const DESIGNER_EVERY: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(250);
/// The trial's answer is a few lines; more is not read.
const MOST: u32 = 64 * 1024;
/// The header an 8.3 gateway reads its API keys from.
const KEY_HEADER: &str = "X-Ignition-API-Token";

/// Asks the gateway and looks for a Designer while the tab is open;
/// dropping it stops the thread.
pub struct Watch {
    alive: Arc<AtomicBool>,
}

impl Watch {
    /// `trial_url`: `None` when no gateway is set, and then it isn't asked.
    /// `gateway`: the names the gateway in use goes by, to tell its Designer.
    pub fn start(round: u64, trial_url: Option<String>, api_key: String, project: String, gateway: Vec<String>, tx: EventSender) -> Watch {
        let alive = Arc::new(AtomicBool::new(true));
        let mine = alive.clone();
        crate::net::spawn("ignition-watch", move || {
            let net = trial_url.as_ref().and_then(|_| Net::new().map_err(|e| log::debug(&format!("ignition: no web client: {e}"))).ok());
            let mut next_trial = Instant::now();
            let mut next_look = Instant::now();
            let mut seen: Option<(Option<String>, Vec<String>)> = None;
            while mine.load(Ordering::Relaxed) {
                if Instant::now() >= next_look {
                    let wins = windows_now();
                    let names: Vec<&str> = gateway.iter().map(String::as_str).collect();
                    let title = designer_for(&wins, &project, &names, 0).map(|w| w.title.clone());
                    let all: Vec<String> = designers(&wins).into_iter().map(|w| w.title.clone()).collect();
                    let now = (title, all);
                    if seen.as_ref() != Some(&now) {
                        tx.send(AppEvent::Ignition(News::Designer { round, title: now.0.clone(), all: now.1.clone() }));
                        seen = Some(now);
                    }
                    next_look = Instant::now() + DESIGNER_EVERY;
                }
                if let Some(url) = &trial_url
                    && Instant::now() >= next_trial
                {
                    let trial = match &net {
                        Some(net) => ask(net, url, &api_key),
                        None => Trial::Unreachable,
                    };
                    if !mine.load(Ordering::Relaxed) {
                        return;
                    }
                    tx.send(AppEvent::Ignition(News::Trial { round, trial }));
                    next_trial = Instant::now() + TRIAL_EVERY;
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

/// The trial, as the gateway tells it. The key is sent only to the gateway
/// the user set, and never logged.
fn ask(net: &Net, url: &str, api_key: &str) -> Trial {
    let key = api_key.trim();
    let header = (!key.is_empty()).then_some((KEY_HEADER, key));
    match net.text_with(url, header, MOST) {
        Ok((code, body)) => trial_from(code, body.as_deref()),
        Err(e) => {
            log::debug(&format!("ignition: the gateway didn't answer: {e}"));
            Trial::Unreachable
        }
    }
}

/// The windows that have a button on the dock now.
pub fn windows_now() -> Vec<Win> {
    crate::taskbar::winwatch::enum_tasks().into_iter().map(|t| Win { hwnd: t.hwnd, title: t.title, exe: t.exe }).collect()
}

/// The Designer Launcher: the setting when there is one, else where its
/// setup put it, else one of the usual places.
pub fn find_launcher(setting: &str) -> Option<PathBuf> {
    let setting = crate::mytools::run::expand(setting.trim().trim_matches('"'), Path::new(""));
    if !setting.is_empty() {
        let p = PathBuf::from(setting);
        return p.is_file().then_some(p);
    }
    installed().into_iter().chain(launcher_places(|name| std::env::var(name).ok())).find(|p| p.is_file())
}

/// Where the launcher's setup says it installed it, for this user or for
/// everyone (its uninstall entry).
fn installed() -> Vec<PathBuf> {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{57F8AFB3-9A6A-4427-BB1A-8E43DF038247}_is1");
    let wow = w!(r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{57F8AFB3-9A6A-4427-BB1A-8E43DF038247}_is1");
    [(HKEY_CURRENT_USER, key), (HKEY_LOCAL_MACHINE, key), (HKEY_LOCAL_MACHINE, wow)]
        .into_iter()
        .filter_map(|(root, key)| reg_text(root, key, w!("InstallLocation")))
        .map(|dir| PathBuf::from(dir.trim().trim_matches('"')).join("designerlauncher.exe"))
        .collect()
}

fn reg_text(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(root, key, value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    if r.is_err() {
        return None;
    }
    let chars = (len as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..chars])).filter(|s| !s.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launcher_set_by_hand_must_be_there() {
        assert_eq!(find_launcher(r"C:\no\such\designerlauncher.exe"), None, "not one of the usual places instead");
        let here = std::env::current_exe().unwrap();
        assert_eq!(find_launcher(&format!("\"{}\"", here.display())), Some(here), "quotes around it are fine");
    }
}
