//! The My tools tab's work besides drawing: where its folder is, watching
//! that folder, fetching statuses while the tab is open, and starting what
//! the buttons run. Everything slow is on a thread of its own and answers
//! with `AppEvent::MyTools`.

use std::collections::HashMap;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_HIDE, SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

use super::model::{ActionDef, Level, Show, Source, Status, WidgetDef, command_status, safe_id};
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::log;

/// What the tab's threads tell it.
#[derive(Debug)]
pub enum News {
    /// Something in `widgets\` or `status\` changed.
    Files,
    /// A fetched status; `round` says which run of the fetcher it is from.
    Status { round: u64, id: String, status: Status },
    /// A program a button started has ended: its widget may have changed.
    Ended(String),
}

/// Bigger files are not read: widget files and statuses are small.
const MAX_FILE: u64 = 256 * 1024;
/// Editors and tools often write in several steps.
const SETTLE: Duration = Duration::from_millis(200);
/// How often the fetcher looks for statuses that are due.
const STEP: Duration = Duration::from_millis(250);
/// A program a button started is waited for this long, for its widget's sake.
const ENDED_WAIT_MS: u32 = 120_000;

/// The folder with `widgets\` and `status\`.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    pub root: PathBuf,
}

impl Home {
    /// The setting when there is one, else the standalone Island app's folder
    /// (it writes `HKCU\Software\Island\Home`), else `data\mytools`.
    pub fn resolve(setting: &str) -> Home {
        let setting = expand(setting.trim(), Path::new(""));
        let root = if !setting.is_empty() {
            PathBuf::from(setting)
        } else {
            island_home().unwrap_or_else(|| crate::config::data_dir().join("mytools"))
        };
        let home = Home { root };
        let _ = std::fs::create_dir_all(home.widgets());
        let _ = std::fs::create_dir_all(home.status());
        home
    }

    pub fn widgets(&self) -> PathBuf {
        self.root.join("widgets")
    }

    pub fn status(&self) -> PathBuf {
        self.root.join("status")
    }
}

fn island_home() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Island"), w!("Home"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
    };
    if r.is_err() {
        return None;
    }
    let chars = (len as usize / 2).saturating_sub(1).min(buf.len());
    let path = PathBuf::from(String::from_utf16_lossy(&buf[..chars]));
    path.is_dir().then_some(path)
}

/// `%NAME%` from the environment, and `{island}`, `{widgets}`, `{status}`.
pub fn expand(s: &str, root: &Path) -> String {
    let s = s
        .replace("{island}", &root.display().to_string())
        .replace("{widgets}", &root.join("widgets").display().to_string())
        .replace("{status}", &root.join("status").display().to_string());
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match std::env::var(&after[..end]) {
                Ok(v) => {
                    out.push_str(&v);
                    rest = &after[end + 1..];
                }
                Err(_) => {
                    out.push('%');
                    rest = after;
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Everything in the folder: widget files (with what was wrong in the
/// broken ones) and the statuses tools wrote.
#[derive(Debug, Default)]
pub struct Loaded {
    pub defs: Vec<WidgetDef>,
    pub errors: Vec<String>,
    pub statuses: Vec<(String, Status)>,
}

pub fn load(home: &Home) -> Loaded {
    let mut out = Loaded::default();
    for (stem, text) in json_files(&home.widgets()) {
        match WidgetDef::parse(&text, &stem) {
            Ok(d) if out.defs.iter().any(|o| o.id == d.id) => out.errors.push(format!("{stem}.json: \"{}\" is there twice", d.id)),
            Ok(d) => out.defs.push(d),
            Err(e) => out.errors.push(format!("{stem}.json: {e}")),
        }
    }
    for (stem, text) in json_files(&home.status()) {
        if let Some(s) = Status::parse(&text).filter(|_| safe_id(&stem)) {
            out.statuses.push((stem, s));
        }
    }
    out
}

fn json_files(dir: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<(String, String)> = entries
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE))
        .filter_map(|e| {
            let path = e.path();
            let ext = path.extension()?.to_str()?;
            if !ext.eq_ignore_ascii_case("json") {
                return None;
            }
            let stem = path.file_stem()?.to_str()?.to_string();
            Some((stem, std::fs::read_to_string(&path).ok()?))
        })
        .collect();
    files.sort_by_key(|f| f.0.to_lowercase());
    files
}

/// Waits for changes in `widgets\` and `status\` (no polling) while the tab
/// is switched on; dropping it ends the thread.
pub struct Watcher {
    stop: isize,
}

impl Watcher {
    pub fn start(home: &Home, tx: EventSender) -> Option<Watcher> {
        let stop = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.ok()?;
        let stop_raw = stop.0 as isize;
        let dirs = [home.widgets(), home.status()];
        let spawned = std::thread::Builder::new().name("mytools-watch".into()).spawn(move || unsafe {
            let stop = HANDLE(stop_raw as *mut _);
            let mut waits = Vec::new();
            for d in &dirs {
                match FindFirstChangeNotificationW(&HSTRING::from(d.as_os_str()), false, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE) {
                    Ok(h) => waits.push(h),
                    Err(e) => log::debug(&format!("mytools: can't watch {}: {e}", d.display())),
                }
            }
            if !waits.is_empty() {
                let mut handles = waits.clone();
                handles.push(stop);
                loop {
                    let r = WaitForMultipleObjects(&handles, false, INFINITE);
                    let i = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                    if i >= waits.len() {
                        break;
                    }
                    std::thread::sleep(SETTLE);
                    tx.send(AppEvent::MyTools(News::Files));
                    if FindNextChangeNotification(waits[i]).is_err() {
                        break;
                    }
                }
            }
            for h in waits {
                let _ = FindCloseChangeNotification(h);
            }
            let _ = CloseHandle(stop);
        });
        if let Err(e) = spawned {
            log::debug(&format!("mytools watch thread failed: {e}"));
            unsafe {
                let _ = CloseHandle(stop);
            }
            return None;
        }
        Some(Watcher { stop: stop_raw })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // The thread closes the event once it has seen it.
        unsafe {
            let _ = SetEvent(HANDLE(self.stop as *mut _));
        }
    }
}

/// Fetches the statuses of widgets that have a source, while the tab is
/// open; dropping it stops it.
pub struct Fetcher {
    shared: Arc<Shared>,
}

struct Shared {
    alive: AtomicBool,
    due: Mutex<HashMap<String, Instant>>,
}

impl Fetcher {
    pub fn start(round: u64, defs: &[WidgetDef], root: PathBuf, tx: EventSender) -> Option<Fetcher> {
        let jobs: Vec<(String, Source)> = defs.iter().filter(|d| d.source.every_s().is_some()).map(|d| (d.id.clone(), d.source.clone())).collect();
        if jobs.is_empty() {
            return None;
        }
        let shared = Arc::new(Shared { alive: AtomicBool::new(true), due: Mutex::new(HashMap::new()) });
        let mine = shared.clone();
        crate::net::spawn("mytools-fetch", move || {
            while mine.alive.load(Ordering::Relaxed) {
                for (id, source) in &jobs {
                    let now = Instant::now();
                    let due = mine.due.lock().map(|d| d.get(id).is_none_or(|t| *t <= now)).unwrap_or(false);
                    if !due {
                        continue;
                    }
                    let status = fetch(source, &root);
                    if !mine.alive.load(Ordering::Relaxed) {
                        return;
                    }
                    let every = Duration::from_secs_f32(source.every_s().unwrap_or(60.0));
                    if let Ok(mut d) = mine.due.lock() {
                        d.insert(id.clone(), Instant::now() + every);
                    }
                    tx.send(AppEvent::MyTools(News::Status { round, id: id.clone(), status }));
                }
                std::thread::sleep(STEP);
            }
        });
        Some(Fetcher { shared })
    }

    /// Fetches this widget's status at the next step.
    pub fn refresh(&self, id: &str) {
        if let Ok(mut d) = self.shared.due.lock() {
            d.remove(id);
        }
    }
}

impl Drop for Fetcher {
    fn drop(&mut self) {
        self.shared.alive.store(false, Ordering::Relaxed);
    }
}

fn fetch(source: &Source, root: &Path) -> Status {
    match source {
        Source::File => Status::default(),
        Source::Process { name, running, stopped, .. } => {
            if is_running(name) {
                Status { value: if running.value.is_empty() { "running".into() } else { running.value.clone() }, ..running.clone() }
            } else {
                Status { value: if stopped.value.is_empty() { "stopped".into() } else { stopped.value.clone() }, ..stopped.clone() }
            }
        }
        Source::Command { run, args, cwd, timeout_s, .. } => run_for_status(run, args, cwd, *timeout_s, root),
    }
}

fn is_running(name: &str) -> bool {
    let want = if name.to_ascii_lowercase().ends_with(".exe") { name.to_string() } else { format!("{name}.exe") };
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        let mut found = false;
        while more && !found {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            found = String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(&want);
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

/// Runs a status command without a window and reads what it prints.
fn run_for_status(run: &str, args: &str, cwd: &str, timeout_s: f32, root: &Path) -> Status {
    let mut cmd = Command::new(expand(run, root));
    cmd.raw_arg(expand(args, root)).creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.current_dir(if cwd.is_empty() { root.to_path_buf() } else { PathBuf::from(expand(cwd, root)) });
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            log::debug(&format!("mytools: status command failed: {e}"));
            return Status { text: tr("Couldn't start it").into(), level: Some(Level::Error), ..Status::default() };
        }
    };
    let reader = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_string(&mut s);
            }
            s
        })
    };
    let out = reader(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = reader(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let deadline = Instant::now() + Duration::from_secs_f32(timeout_s.clamp(1.0, 300.0));
    let exit = loop {
        match child.try_wait() {
            Ok(Some(code)) => break Some(code),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let (stdout, stderr) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    match exit {
        Some(code) => command_status(&stdout, &stderr, code.success()),
        None => Status { text: tr("Didn't answer in time").into(), level: Some(Level::Warn), ..Status::default() },
    }
}

/// Starts what a button runs; after it ends, `News::Ended(id)` follows when
/// `tell` (its widget may look different then). False: it didn't start.
pub fn launch(a: &ActionDef, id: &str, root: &Path, tell: bool, tx: &EventSender) -> bool {
    let file = expand(&a.run, root);
    let args = expand(&a.args, root);
    let cwd = if !a.cwd.is_empty() {
        expand(&a.cwd, root)
    } else {
        let p = Path::new(&file);
        match p.parent() {
            Some(dir) if p.is_absolute() && p.is_file() => dir.display().to_string(),
            _ => root.display().to_string(),
        }
    };
    let (file_w, args_w, cwd_w) = (HSTRING::from(file.as_str()), HSTRING::from(args.as_str()), HSTRING::from(cwd.as_str()));
    let show = match a.show {
        Show::Normal => SW_SHOWNORMAL,
        Show::Hidden => SW_HIDE,
        Show::Minimized => SW_SHOWMINNOACTIVE,
        Show::Maximized => SW_SHOWMAXIMIZED,
    };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: if args.is_empty() { PCWSTR::null() } else { PCWSTR(args_w.as_ptr()) },
        lpDirectory: PCWSTR(cwd_w.as_ptr()),
        nShow: show.0,
        ..Default::default()
    };
    unsafe {
        // What starts may come to the front for this click.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Err(e) = ShellExecuteExW(&mut info) {
            log::debug(&format!("mytools: \"{}\" didn't start: {e}", a.label));
            return false;
        }
    }
    let process = info.hProcess;
    if process.is_invalid() {
        return true;
    }
    if !tell {
        unsafe {
            let _ = CloseHandle(process);
        }
        return true;
    }
    let (raw, id, tx) = (process.0 as isize, id.to_string(), tx.clone());
    let waiter = std::thread::Builder::new().name("mytools-ended".into()).spawn(move || unsafe {
        let h = HANDLE(raw as *mut _);
        WaitForSingleObject(h, ENDED_WAIT_MS);
        let _ = CloseHandle(h);
        tx.send(AppEvent::MyTools(News::Ended(id)));
    });
    if let Err(e) = waiter {
        log::debug(&format!("mytools: can't wait for \"{}\": {e}", a.label));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_and_variables_in_commands_are_filled_in() {
        let root = Path::new(r"C:\tools");
        // SAFETY: tests that read this variable are in this test only.
        unsafe { std::env::set_var("PP_MYTOOLS_TEST", "D:\\x") };
        assert_eq!(expand(r"%PP_MYTOOLS_TEST%\a.ps1", root), r"D:\x\a.ps1");
        assert_eq!(expand(r"{island}\examples\s.ps1", root), r"C:\tools\examples\s.ps1");
        assert_eq!(expand("100% sure, %NOT_THERE_PP%", root), "100% sure, %NOT_THERE_PP%");
        assert_eq!(expand("mmsys.cpl,,0", root), "mmsys.cpl,,0");
    }

    #[test]
    fn the_folder_is_read_with_broken_files_reported() {
        let root = std::env::temp_dir().join(format!("pp-mytools-{}", std::process::id()));
        let home = Home { root: root.clone() };
        std::fs::create_dir_all(home.widgets()).unwrap();
        std::fs::create_dir_all(home.status()).unwrap();
        std::fs::write(home.widgets().join("a.json"), r#"{"title": "A"}"#).unwrap();
        std::fs::write(home.widgets().join("b.json"), "{ nope").unwrap();
        std::fs::write(home.widgets().join("c.json"), r#"{"id": "a"}"#).unwrap();
        std::fs::write(home.widgets().join("notes.txt"), "not a widget").unwrap();
        std::fs::write(home.status().join("backup.json"), r#"{"text": "Done", "level": "ok"}"#).unwrap();
        let got = load(&home);
        assert_eq!(got.defs.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert_eq!(got.errors.len(), 2, "{:?}", got.errors);
        assert_eq!(got.statuses.len(), 1);
        assert_eq!(got.statuses[0].1.text, "Done");
        let _ = std::fs::remove_dir_all(root);
    }
}
