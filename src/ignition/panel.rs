//! The Ignition tab. Overview: the gateway's trial on the left, counting
//! down, three buttons on the right (the Designer, the gateway, the live
//! project), and the starred gateways along the bottom, one click away.
//! Gateways and Starred: every gateway known, to star and to pick the one
//! the overview uses. A pasted address is added to them.

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::gateways::{Gw, Kept, Launcher, from_pasted, key, merge, read_launcher};
use super::model::{Trial, Urgency, base, clock, designer_for, fraction, host, launcher_of, left_now, live_url, trial_url, urgency};
use super::run::{News, Watch, find_launcher, windows_now};
use crate::config::{IgnitionCfg, Rgba};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

/// What the tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Overview,
    Gateways,
    Starred,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IgnitionAction {
    /// Switch to the open Designer, else open the Designer Launcher.
    Designer,
    Gateway,
    Live,
    Show(View),
    /// Take a gateway's address from the clipboard.
    Paste,
    /// Star or unstar the gateway at this address.
    Star(String),
    /// Make it the gateway the overview uses.
    Use(String),
    /// Its page in the browser.
    Page(String),
    /// Leave out a pasted gateway again.
    Forget(String),
}

/// Where a note that something didn't work shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Designer,
    Top,
}

const GAP: f32 = 8.0;
const PAD: f32 = 14.0;
const RADIUS: f32 = 14.0;
const TOP_H: f32 = 26.0;
const ROW_H: f32 = 40.0;
/// The starred gateways along the bottom of the overview.
const CHIP_H: f32 = 28.0;
const CHIP_GAP: f32 = 6.0;
const CHIP_MAX_W: f32 = 170.0;
/// The chip that stands for the starred gateways that didn't fit.
const MORE_W: f32 = 44.0;
const ROW_GAP: f32 = 2.0;
const WHEEL_STEP: f32 = 40.0;
/// How long a button that couldn't do its job says so.
const FLASH_MS: u64 = 5000;
/// The Designer's name in "Open {}" and "Switch to {}": a product's name.
const DESIGNER: &str = "Designer";
/// What the tab keeps, in the data folder.
const KEPT_FILE: &str = "ignition.json";

const GLYPH_TIMER: char = '\u{E916}';
const GLYPH_DESIGNER: char = '\u{EC7A}';
const GLYPH_GATEWAY: char = '\u{E774}';
const GLYPH_LIVE: char = '\u{E768}';
const GLYPH_PASTE: char = '\u{E77F}';
const GLYPH_STAR: char = '\u{E734}';
const GLYPH_STARRED: char = '\u{E735}';
const GLYPH_FORGET: char = '\u{E711}';
const OK: Rgba = Rgba(0x6C, 0xCB, 0x5F, 0xFF);
const WARN: Rgba = Rgba(0xF7, 0xB9, 0x55, 0xFF);
const DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const STAR: Rgba = Rgba(0xFF, 0xC8, 0x3D, 0xFF);
const ON_ACCENT: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn fade(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

/// The trial card's width: room for the clock, the rest for the buttons.
fn card_width(area: RectF) -> f32 {
    (area.w * 0.46).floor().clamp(200.0, 300.0)
}

/// Button `i` of `n`, stacked in `r`.
fn stacked(r: RectF, i: usize, n: usize) -> RectF {
    let h = (r.h - GAP * (n.max(1) - 1) as f32) / n.max(1) as f32;
    RectF { y: r.y + i as f32 * (h + GAP), h, ..r }
}

/// Where the trial card puts its clock, bar and note. With starred gateways
/// along the bottom the card is lower, and they are packed tighter.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TrialRows {
    inner: RectF,
    big: RectF,
    clock: f32,
    word: RectF,
    word_size: f32,
    bar: RectF,
    detail: RectF,
}

fn trial_rows(card: RectF) -> TrialRows {
    let compact = card.h < 160.0;
    let inner = card.inset(if compact { 12.0 } else { PAD });
    // Below the heading: the clock, its bar and a note, sharing what is left
    // above and below them.
    let (head, big_h, bar_at, detail_at, detail_h) = if compact { (22.0, 40.0, 44.0, 54.0, 32.0) } else { (28.0, 48.0, 58.0, 76.0, 34.0) };
    let block = detail_at + detail_h;
    let top = inner.y + head + ((inner.h - head - block) / 2.0).max(0.0);
    let big = RectF { y: top, h: big_h, ..inner };
    TrialRows {
        inner,
        big,
        clock: if compact { 30.0 } else { 38.0 },
        word: RectF { y: top + if compact { 5.0 } else { 8.0 }, h: 30.0, ..inner },
        word_size: if compact { 17.0 } else { 19.0 },
        bar: RectF { y: top + bar_at, h: 6.0, ..inner },
        detail: RectF { y: top + detail_at, h: detail_h, ..inner },
    }
}

/// The part of `a` inside `r`: what can be clicked of a row scrolled half
/// out of the list.
fn within(a: RectF, r: RectF) -> Option<RectF> {
    let (x0, y0) = (a.x.max(r.x), a.y.max(r.y));
    let (x1, y1) = ((a.x + a.w).min(r.x + r.w), (a.y + a.h).min(r.y + r.h));
    (x1 - x0 >= 1.0 && y1 - y0 >= 1.0).then_some(RectF { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
}

/// A chip on the overview: a starred gateway (its number), or how many more
/// there are.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Chip {
    Gateway(usize, RectF),
    More(usize, RectF),
}

/// Chips of `widths` from the left of `r`, as many as fit; when not all do,
/// the last place says how many more.
fn chip_row(r: RectF, widths: &[f32]) -> Vec<Chip> {
    let mut out = Vec::new();
    let mut x = r.x;
    for (i, w) in widths.iter().enumerate() {
        let after = widths.len() - i - 1;
        let room = r.x + r.w - if after > 0 { MORE_W + CHIP_GAP } else { 0.0 };
        if x + w > room {
            out.push(Chip::More(widths.len() - i, RectF { x, w: MORE_W, ..r }));
            return out;
        }
        out.push(Chip::Gateway(i, RectF { x, w: *w, ..r }));
        x += w + CHIP_GAP;
    }
    out
}

/// "localhost:8088 · Demo": where it is, and its project when one is known.
fn where_line(g: &Gw) -> String {
    let h = host(&g.address);
    if g.project.is_empty() { h.to_string() } else { format!("{h} · {}", g.project) }
}

fn kept_file() -> std::path::PathBuf {
    crate::config::data_dir().join(KEPT_FILE)
}

pub struct IgnitionPanel {
    tx: EventSender,
    cfg: IgnitionCfg,
    round: u64,
    watch: Option<Watch>,
    trial: Trial,
    /// When the trial came (ms): the clock counts down from then.
    asked_ms: u64,
    /// The Designer the overview's button switches to.
    designer: Option<String>,
    /// Every open Designer's title.
    designers: Vec<String>,
    view: View,
    launcher: Vec<Launcher>,
    kept: Kept,
    kept_path: std::path::PathBuf,
    /// The list's scroll, where it is and how tall its rows are.
    scroll: f32,
    list_rect: RectF,
    list_h: f32,
    pointer: (f32, f32),
    /// Something that didn't work: where, what to say (a key) and until when.
    flash: Option<(Spot, &'static str, u64)>,
    open: bool,
}

impl IgnitionPanel {
    pub fn new(tx: EventSender) -> Self {
        Self::keeping(tx, kept_file())
    }

    /// With what it keeps in `kept_path`.
    fn keeping(tx: EventSender, kept_path: std::path::PathBuf) -> Self {
        IgnitionPanel {
            tx,
            cfg: IgnitionCfg::default(),
            round: 0,
            watch: None,
            trial: Trial::Unknown,
            asked_ms: 0,
            designer: None,
            designers: Vec::new(),
            view: View::Overview,
            launcher: Vec::new(),
            kept: crate::kept::load(&kept_path),
            kept_path,
            scroll: 0.0,
            list_rect: RectF::default(),
            list_h: 0.0,
            pointer: (0.0, 0.0),
            flash: None,
            open: false,
        }
    }

    fn base(&self) -> Option<String> {
        base(&self.cfg.gateway)
    }

    /// Every gateway known, in the list's order.
    fn gateways(&self) -> Vec<Gw> {
        merge(&self.launcher, &self.kept, &self.designers, (&self.cfg.gateway, &self.cfg.project))
    }

    /// The gateways the open list shows.
    fn shown(&self) -> Vec<Gw> {
        let all = self.gateways();
        match self.view {
            View::Starred => all.into_iter().filter(|g| g.starred).collect(),
            _ => all,
        }
    }

    /// Seconds left now, while the trial runs.
    fn left(&self) -> Option<u64> {
        match self.trial {
            Trial::Left(s) => Some(left_now(s, now_ms().saturating_sub(self.asked_ms))),
            _ => None,
        }
    }

    fn flash(&mut self, at: Spot, key: &'static str) {
        self.flash = Some((at, key, now_ms() + FLASH_MS));
    }

    fn flashing(&self, at: Spot) -> Option<&'static str> {
        self.flash.filter(|(a, _, until)| *a == at && now_ms() < *until).map(|(_, key, _)| key)
    }

    fn save_kept(&self) {
        if let Err(e) = crate::kept::save(&self.kept_path, &self.kept) {
            log::debug(&format!("ignition: can't keep the gateways: {e}"));
        }
    }

    /// The names the gateway in use goes by, as an open Designer's title
    /// would end: the launcher's name for it, and its own.
    fn gateway_names(&self) -> Vec<String> {
        self.gateways().into_iter().find(|g| g.active).map(|g| vec![g.gateway_name, g.name]).unwrap_or_default().into_iter().filter(|n| !n.is_empty()).collect()
    }

    /// Asks the gateway in use and looks for Designers, from now on.
    fn start_watch(&mut self) {
        self.round += 1;
        let url = self.base().map(|b| trial_url(&b));
        self.watch = Some(Watch::start(self.round, url, self.cfg.api_key.clone(), self.cfg.project.clone(), self.gateway_names(), self.tx.clone()));
    }

    /// Makes the gateway at `address` the one in use, with its project:
    /// written to `[ignition]` in config.toml, as if typed there.
    fn use_gateway(&mut self, address: &str) {
        let Some(g) = self.gateways().into_iter().find(|g| key(&g.address) == key(address)) else { return };
        if g.active && g.project == self.cfg.project.trim() {
            self.view = View::Overview;
            return;
        }
        use crate::settings::edit::{save_keys, toml_string};
        match save_keys("ignition", &[("gateway", &toml_string(&g.address)), ("project", &toml_string(&g.project))]) {
            Ok(cfg) => {
                self.cfg = cfg.ignition;
                self.trial = Trial::Unknown;
                self.designer = None;
                self.view = View::Overview;
                if self.open {
                    self.start_watch();
                }
            }
            Err(e) => {
                log::debug(&format!("ignition: {e}"));
                self.flash(Spot::Top, k!("Couldn't save the settings"));
            }
        }
    }

    /// A gateway's address from the clipboard: kept, and then in use.
    fn paste(&mut self, ctx: &Ctx) {
        let text = crate::clipboard::watch::read_text(ctx.hwnd).unwrap_or_default();
        let Some((address, project)) = from_pasted(&text) else {
            self.flash(Spot::Top, k!("No gateway address on the clipboard"));
            return;
        };
        self.kept.paste(&address, project.as_deref());
        self.save_kept();
        self.use_gateway(&address);
    }

    /// Projects seen open in a Designer are kept for their gateway, for its
    /// Live button later, unless one is kept already.
    fn learn_projects(&mut self) {
        let mut changed = false;
        for g in self.gateways() {
            let Some(project) = &g.designer else { continue };
            let known = self.kept.gateways.iter().any(|s| key(&s.address) == key(&g.address) && !s.project.is_empty());
            if !known {
                changed |= self.kept.learn(&g.address, &g.name, project);
            }
        }
        if changed {
            self.save_kept();
        }
    }

    /// Switches to the Designer, else to the launcher, else starts the
    /// launcher. False: there was nothing to do it with.
    fn designer(&mut self) -> bool {
        let wins = windows_now();
        let names = self.gateway_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let front = crate::taskbar::winwatch::foreground().unwrap_or(0);
        if let Some(w) = designer_for(&wins, &self.cfg.project, &names, front).or_else(|| launcher_of(&wins)) {
            crate::taskbar::winwatch::activate(w.hwnd);
            return true;
        }
        match find_launcher(&self.cfg.launcher) {
            Some(path) => {
                crate::controls::system::open(&path.display().to_string());
                true
            }
            None => {
                self.flash(Spot::Designer, k!("Designer Launcher not found"));
                false
            }
        }
    }

    /// What the thread found. True: draw again.
    fn take(&mut self, news: &News) -> bool {
        match news {
            News::Trial { round, trial } if *round == self.round => {
                self.trial = trial.clone();
                self.asked_ms = now_ms();
                self.open
            }
            News::Designer { round, title, all } if *round == self.round => {
                let changed = self.designer != *title || self.designers != *all;
                self.designer = title.clone();
                self.designers = all.clone();
                self.learn_projects();
                changed && self.open
            }
            _ => false,
        }
    }

    /// The views on the left, Paste URL on the right.
    fn draw_top(&self, p: &mut Painter, r: RectF, starred: usize, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let label = TextStyle { size: 12.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
        let views = [(View::Overview, tr("Overview").to_string()), (View::Gateways, tr("Gateways").to_string()), (View::Starred, if starred > 0 { format!("{} {starred}", tr("Starred")) } else { tr("Starred").to_string() })];
        let widths: Vec<f32> = views.iter().map(|(_, l)| (p.text_width(l, &label) + 22.0).ceil()).collect();
        let seg = RectF { w: widths.iter().sum::<f32>() + 4.0 + 2.0 * (views.len() - 1) as f32, ..r };
        p.round_rect(seg, 9.0, fade(theme.text, 0x10));
        let mut x = seg.x + 2.0;
        for ((v, l), w) in views.iter().zip(&widths) {
            let opt = RectF { x, y: seg.y + 2.0, w: *w, h: seg.h - 4.0 };
            let on = self.view == *v;
            if on {
                p.round_rect(opt, 7.0, theme.accent);
            }
            p.text(l, opt, &TextStyle { color: if on { ON_ACCENT } else { theme.text }, ..label });
            hits.push(HitRegion { rect: opt, action: Action::Ignition(IgnitionAction::Show(*v)), drag: false });
            x += w + 2.0;
        }
        // Paste URL, with a note left of it when the clipboard had none.
        let st = TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() };
        let pw = (p.text_width(tr("Paste URL"), &st) + 40.0).ceil();
        let paste = RectF { x: r.x + r.w - pw, w: pw, ..r };
        p.round_rect(paste, 9.0, fade(theme.text, 0x12));
        p.icon(GLYPH_PASTE, RectF { x: paste.x + 6.0, w: 20.0, ..paste }, 11.0, theme.subtext);
        p.text(tr("Paste URL"), RectF { x: paste.x + 28.0, w: pw - 34.0, ..paste }, &st);
        hits.push(HitRegion { rect: paste, action: Action::Ignition(IgnitionAction::Paste), drag: false });
        if let Some(key) = self.flashing(Spot::Top) {
            let room = RectF { x: seg.x + seg.w + 8.0, w: (paste.x - 8.0 - seg.x - seg.w - 8.0).max(0.0), ..r };
            p.text(tr(key), room, &TextStyle { size: 11.0, color: DANGER, align: Align::Right, ..TextStyle::default() });
        }
    }

    fn draw_trial(&self, p: &mut Painter, r: RectF) {
        let theme = p.theme.clone();
        p.round_rect(r, RADIUS, fade(theme.text, 0x10));
        let rows = trial_rows(r);
        let inner = rows.inner;
        p.push_clip(r);
        let small = TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() };
        let head = RectF { h: 18.0, ..inner };
        p.icon(GLYPH_TIMER, RectF { w: 16.0, ..head }, 12.0, theme.subtext);
        let base = self.base();
        let host_w = (inner.w * 0.45).floor();
        p.text(tr("Trial time left"), RectF { x: head.x + 21.0, w: head.w - 21.0 - host_w - 4.0, ..head }, &small);
        if let Some(b) = &base {
            p.text(host(b), RectF { x: head.x + head.w - host_w, w: host_w, ..head }, &TextStyle { align: Align::Right, ..small });
        }

        let word = |p: &mut Painter, text: &str, color: Rgba| {
            p.text(text, rows.word, &TextStyle { size: rows.word_size, weight: 700, color, ..TextStyle::default() });
        };
        let clock_style = |color| TextStyle { size: rows.clock, weight: 700, color, mono: true, ..TextStyle::default() };
        let wrap = TextStyle { size: 11.5, color: theme.subtext, ellipsis: false, ..TextStyle::default() };
        match (&self.trial, self.left()) {
            (_, Some(left)) => {
                let color = match urgency(left) {
                    Urgency::Fine => OK,
                    Urgency::Low => WARN,
                    Urgency::Critical => DANGER,
                };
                p.text(&clock(left), rows.big, &clock_style(color));
                p.progress(rows.bar, fraction(left), color);
            }
            (Trial::Expired, _) => {
                p.text(&clock(0), rows.big, &clock_style(DANGER));
                p.progress(rows.bar, 0.0, DANGER);
                p.text(&format!("{} · {}", tr("Trial expired"), tr("Reset it on the gateway's page")), rows.detail, &wrap);
            }
            (Trial::Licensed, _) => word(p, tr("Licensed"), OK),
            (Trial::NeedsKey, _) => {
                word(p, tr("Needs an API key"), WARN);
                p.text(tr("Add an API key under [ignition] in config.toml"), rows.detail, &wrap);
            }
            (Trial::NoApi, _) => word(p, tr("Needs Ignition 8.3"), theme.subtext),
            (Trial::Unreachable, _) => word(p, tr("Gateway not reachable"), theme.subtext),
            (Trial::Unknown, _) if base.is_none() => word(p, tr("Not set up"), theme.subtext),
            (Trial::Unknown, _) | (Trial::Left(_), None) => word(p, "…", theme.subtext),
        }
        p.pop_clip();
    }

    /// One of the overview's buttons: off ones are drawn faintly and can't
    /// be clicked.
    #[allow(clippy::too_many_arguments)]
    fn button(&self, p: &mut Painter, r: RectF, glyph: char, title: &str, sub: &str, action: IgnitionAction, main: bool, on: bool, dot: bool, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let back = match (main, on) {
            (_, false) => fade(theme.text, 0x08),
            (true, true) => fade(theme.accent, 0x2C),
            (false, true) => fade(theme.text, 0x12),
        };
        p.round_rect(r, 12.0, back);
        let ink = if on { theme.text } else { theme.subtext };
        p.icon(glyph, RectF { x: r.x + 10.0, w: 26.0, ..r }, 16.0, if main && on { theme.accent } else { ink });
        let tx = r.x + 46.0;
        let tw = r.x + r.w - 10.0 - tx;
        let mid = r.y + r.h / 2.0;
        p.text(title, RectF { x: tx, y: mid - 18.0, w: tw, h: 18.0 }, &TextStyle { size: 13.0, weight: 600, color: ink, ..TextStyle::default() });
        let flash = if action == IgnitionAction::Designer { self.flashing(Spot::Designer) } else { None };
        let (sub, color) = match flash {
            Some(key) => (tr(key), DANGER),
            None => (sub, theme.subtext),
        };
        let mut sx = tx;
        if dot && color != DANGER {
            p.round_rect(RectF { x: sx, y: mid + 5.0, w: 6.0, h: 6.0 }, 3.0, OK);
            sx += 11.0;
        }
        p.text(sub, RectF { x: sx, y: mid + 1.0, w: tx + tw - sx, h: 16.0 }, &TextStyle { size: 11.0, color, ..TextStyle::default() });
        if on {
            hits.push(HitRegion { rect: r, action: Action::Ignition(action), drag: false });
        }
    }

    fn draw_overview(&self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        // Starred gateways take the bottom, when there are any.
        let starred: Vec<Gw> = self.gateways().into_iter().filter(|g| g.starred).collect();
        let area = if starred.is_empty() {
            area
        } else {
            let main = RectF { h: area.h - CHIP_H - GAP, ..area };
            self.draw_chips(p, RectF { y: main.y + main.h + GAP, h: CHIP_H, ..area }, &starred, hits);
            main
        };
        let card = RectF { w: card_width(area), ..area };
        let right = RectF { x: card.x + card.w + GAP, w: area.w - card.w - GAP, ..area };
        self.draw_trial(p, card);

        let open = self.designer.is_some();
        let title = if open { trf("Switch to {}", &[&DESIGNER]) } else { trf("Open {}", &[&DESIGNER]) };
        let sub = self.designer.clone().unwrap_or_else(|| tr("Not open").to_string());
        self.button(p, stacked(right, 0, 3), GLYPH_DESIGNER, &title, &sub, IgnitionAction::Designer, true, true, open, hits);

        let base = self.base();
        let sub = match &base {
            None => tr("Not set up").to_string(),
            Some(b) => {
                // Its name too, when the launcher or the user gave it one.
                let named = self.gateways().into_iter().find(|g| g.active).map(|g| g.name).filter(|n| n != host(b));
                named.map_or_else(|| host(b).to_string(), |n| format!("{n} · {}", host(b)))
            }
        };
        self.button(p, stacked(right, 1, 3), GLYPH_GATEWAY, tr("Gateway"), &sub, IgnitionAction::Gateway, false, base.is_some(), false, hits);

        let live = base.as_deref().and_then(|b| live_url(b, &self.cfg.project));
        let project = self.cfg.project.trim();
        let sub = if project.is_empty() { tr("No project set") } else { project };
        self.button(p, stacked(right, 2, 3), GLYPH_LIVE, tr("Live project"), sub, IgnitionAction::Live, false, live.is_some(), false, hits);
    }

    /// The starred gateways in a row, the one in use filled in; those that
    /// don't fit become one "+3" that opens Starred.
    fn draw_chips(&self, p: &mut Painter, r: RectF, gws: &[Gw], hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let st = TextStyle { size: 11.5, weight: 600, color: theme.text, ..TextStyle::default() };
        let widths: Vec<f32> = gws.iter().map(|g| (p.text_width(&g.name, &st) + 24.0 + if g.designer.is_some() { 11.0 } else { 0.0 }).ceil().min(CHIP_MAX_W)).collect();
        for chip in chip_row(r, &widths) {
            match chip {
                Chip::Gateway(i, b) => {
                    let g = &gws[i];
                    p.round_rect(b, 9.0, if g.active { theme.accent } else { fade(theme.text, 0x12) });
                    let mut tx = b.x + 12.0;
                    if g.designer.is_some() {
                        p.round_rect(RectF { x: tx, y: b.y + b.h / 2.0 - 3.0, w: 6.0, h: 6.0 }, 3.0, OK);
                        tx += 11.0;
                    }
                    p.text(&g.name, RectF { x: tx, w: b.x + b.w - 12.0 - tx, ..b }, &TextStyle { color: if g.active { ON_ACCENT } else { theme.text }, ..st });
                    hits.push(HitRegion { rect: b, action: Action::Ignition(IgnitionAction::Use(g.address.clone())), drag: false });
                }
                Chip::More(n, b) => {
                    p.round_rect(b, 9.0, fade(theme.text, 0x12));
                    p.text(&format!("+{n}"), b, &TextStyle { color: theme.subtext, align: Align::Center, ..st });
                    hits.push(HitRegion { rect: b, action: Action::Ignition(IgnitionAction::Show(View::Starred)), drag: false });
                }
            }
        }
    }

    fn draw_list(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let list = self.shown();
        self.list_rect = r;
        self.list_h = list.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP;
        self.scroll = self.scroll.clamp(0.0, (self.list_h - r.h).max(0.0));
        if list.is_empty() {
            let (head, sub) = match self.view {
                View::Starred => (tr("No starred gateways"), tr("Star a gateway in Gateways to keep it here.")),
                _ => (tr("No gateways found"), tr("Add one in the Designer Launcher, or copy a gateway's address and press Paste URL.")),
            };
            let mid = r.y + r.h / 2.0;
            p.text(head, RectF { y: mid - 30.0, h: 22.0, ..r }, &TextStyle { size: 14.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() });
            let w = (r.w * 0.8).floor();
            let sub_r = RectF { x: r.x + (r.w - w) / 2.0, y: mid - 4.0, w, h: 34.0 };
            p.text(sub, sub_r, &TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ellipsis: false, ..TextStyle::default() });
            return;
        }
        p.push_clip(r);
        let name = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
        let sub = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
        let mut y = r.y - self.scroll;
        let mut hit = |rect: RectF, a: IgnitionAction| {
            if let Some(rect) = within(rect, r) {
                hits.push(HitRegion { rect, action: Action::Ignition(a), drag: false });
            }
        };
        for g in &list {
            let row = RectF { x: r.x, y, w: r.w, h: ROW_H };
            y += ROW_H + ROW_GAP;
            if row.y + row.h < r.y || row.y > r.y + r.h {
                continue;
            }
            p.round_rect(row, 10.0, if g.active { fade(theme.accent, 0x30) } else { fade(theme.text, 0x0A) });
            hit(row, IgnitionAction::Use(g.address.clone()));

            let star = RectF { x: row.x + 4.0, w: 32.0, ..row };
            let (glyph, color) = if g.starred { (GLYPH_STARRED, STAR) } else { (GLYPH_STAR, theme.subtext) };
            p.icon(glyph, star, 14.0, color);
            hit(star, IgnitionAction::Star(g.address.clone()));

            // From the right: forget (pasted ones), the page, whether a Designer is open.
            let mut right = row.x + row.w - 4.0;
            if g.pasted {
                let b = RectF { x: right - 30.0, w: 30.0, ..row };
                p.icon(GLYPH_FORGET, b, 10.0, theme.subtext);
                hit(b, IgnitionAction::Forget(g.address.clone()));
                right = b.x;
            }
            let page = RectF { x: right - 30.0, w: 30.0, ..row };
            p.icon(GLYPH_GATEWAY, page, 12.0, theme.subtext);
            hit(page, IgnitionAction::Page(g.address.clone()));
            right = page.x - 4.0;
            if g.designer.is_some() {
                let st = TextStyle { size: 11.0, color: OK, align: Align::Right, ..TextStyle::default() };
                let w = p.text_width(tr("Designer open"), &st).ceil().min((row.w * 0.3).floor());
                p.text(tr("Designer open"), RectF { x: right - w, w, y: row.y + 12.0, h: 16.0 }, &st);
                p.round_rect(RectF { x: right - w - 11.0, y: row.y + 17.0, w: 6.0, h: 6.0 }, 3.0, OK);
                right -= w + 17.0;
            }
            let tx = star.x + star.w + 2.0;
            let tw = (right - tx).max(0.0);
            p.text(&g.name, RectF { x: tx, y: row.y + 4.0, w: tw, h: 17.0 }, &name);
            p.text(&where_line(g), RectF { x: tx, y: row.y + 21.0, w: tw, h: 15.0 }, &sub);
        }
        p.pop_clip();
    }
}

impl Panel for IgnitionPanel {
    fn id(&self) -> PanelId {
        PanelId::Ignition
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if ctx.cfg.ignition != self.cfg {
            // Another gateway or project: what was known is not about it.
            self.cfg = ctx.cfg.ignition.clone();
            self.trial = Trial::Unknown;
            self.designer = None;
        }
        self.open = true;
        self.launcher = read_launcher();
        self.start_watch();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.open = false;
        self.watch = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let starred = self.gateways().iter().filter(|g| g.starred).count();
        self.draw_top(p, RectF { h: TOP_H, ..area }, starred, hits);
        let body = RectF { y: area.y + TOP_H + GAP, h: area.h - TOP_H - GAP, ..area };
        match self.view {
            View::Overview => self.draw_overview(p, body, hits),
            View::Gateways | View::Starred => self.draw_list(p, body, hits),
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Ignition(a) = a else { return false };
        let opened = match a {
            IgnitionAction::Designer => self.designer(),
            IgnitionAction::Gateway => self.base().inspect(|b| crate::controls::system::open(b)).is_some(),
            IgnitionAction::Live => self.base().and_then(|b| live_url(&b, &self.cfg.project)).inspect(|url| crate::controls::system::open(url)).is_some(),
            IgnitionAction::Page(address) => base(address).inspect(|b| crate::controls::system::open(b)).is_some(),
            IgnitionAction::Show(v) => {
                if self.view != *v {
                    self.view = *v;
                    self.scroll = 0.0;
                    if *v != View::Overview {
                        self.launcher = read_launcher();
                    }
                }
                false
            }
            IgnitionAction::Paste => {
                self.paste(ctx);
                false
            }
            IgnitionAction::Star(address) => {
                let g = self.gateways().into_iter().find(|g| key(&g.address) == key(address));
                if let Some(g) = g {
                    self.kept.star(&g.address, &g.name, !g.starred);
                    self.save_kept();
                }
                false
            }
            IgnitionAction::Use(address) => {
                self.use_gateway(address);
                false
            }
            IgnitionAction::Forget(address) => {
                self.kept.forget(address);
                self.save_kept();
                false
            }
        };
        if opened {
            // What was opened comes to the front; the island makes way.
            ctx.tx.send(AppEvent::CloseIsland);
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        let AppEvent::Ignition(news) = e else { return false };
        self.take(news)
    }

    fn tick_ms(&self) -> Option<u32> {
        // The clock counts the seconds; a note goes once its time is up.
        if self.view == View::Overview && self.left().is_some_and(|s| s > 0) {
            return Some(1000);
        }
        self.flash.filter(|(_, _, until)| now_ms() < *until + 500).map(|_| 500)
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        if self.view == View::Overview || !self.list_rect.contains(self.pointer.0, self.pointer.1) || self.list_h <= self.list_rect.h {
            return false;
        }
        self.scroll = (self.scroll - delta as f32 / 120.0 * WHEEL_STEP).clamp(0.0, self.list_h - self.list_rect.h);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ignition::gateways::Saved;
    use windows::Win32::Foundation::HWND;

    /// Made-up gateways, without files or threads.
    fn sample(trial: Trial, designer: Option<&str>) -> IgnitionPanel {
        let (tx, _rx) = EventSender::new(HWND(std::ptr::null_mut()));
        let mut p = IgnitionPanel::keeping(tx, crate::kept::test_file("ignition"));
        p.cfg.project = "Demo".into();
        p.trial = trial;
        p.asked_ms = now_ms();
        p.designer = designer.map(String::from);
        p.launcher = vec![
            Launcher { name: "Local".into(), gateway_name: "Local".into(), address: "http://localhost:8088".into() },
            Launcher { name: "Test bench".into(), gateway_name: "TestBench".into(), address: "http://10.0.0.7:8088".into() },
        ];
        p.kept = Kept { gateways: vec![Saved { address: "http://192.168.1.5:8088".into(), name: "192.168.1.5:8088".into(), project: "Lines".into(), starred: true, pasted: true }] };
        p.designers = designer.map(|d| vec![d.to_string()]).unwrap_or_default();
        p
    }

    fn draw(panel: &mut IgnitionPanel, name: &str, w: f32) -> Vec<HitRegion> {
        let area = RectF { x: 0.0, y: 0.0, w, h: 202.0 };
        let mut hits = Vec::new();
        crate::ui::painter::shot::take(name, w as u32, 202, |p| panel.draw(p, area, &mut hits));
        for h in &hits {
            assert!(h.rect.x >= area.x - 0.01 && h.rect.x + h.rect.w <= area.x + area.w + 0.01 && h.rect.y >= area.y - 0.01 && h.rect.y + h.rect.h <= area.y + area.h + 0.01, "{h:?}");
        }
        hits
    }

    fn actions(hits: &[HitRegion]) -> Vec<IgnitionAction> {
        hits.iter().filter_map(|h| if let Action::Ignition(a) = &h.action { Some(a.clone()) } else { None }).collect()
    }

    #[test]
    fn three_buttons_fit_beside_the_clock_at_any_width() {
        for w in [496.0, 528.0, 700.0] {
            for stars in [true, false] {
                let mut p = sample(Trial::Left(4078), Some("Demo - Local"));
                if !stars {
                    p.kept.gateways.clear();
                }
                let hits = draw(&mut p, "ignition", w);
                let main = [IgnitionAction::Designer, IgnitionAction::Gateway, IgnitionAction::Live];
                let buttons: Vec<&HitRegion> = hits.iter().filter(|h| matches!(&h.action, Action::Ignition(a) if main.contains(a))).collect();
                assert_eq!(buttons.len(), 3);
                let got = actions(&hits);
                assert!(got.contains(&IgnitionAction::Paste) && got.contains(&IgnitionAction::Show(View::Starred)));
                let card = card_width(RectF { x: 0.0, y: 0.0, w, h: 202.0 });
                assert!(buttons.iter().all(|h| h.rect.x > card && h.rect.w >= 180.0 && h.rect.h >= 36.0), "{w}: {hits:?}");
            }
        }
    }

    #[test]
    fn the_overview_shows_the_starred_gateways_below() {
        let mut p = sample(Trial::Left(4078), None);
        p.kept.star("http://10.0.0.7:8088", "Test bench", true);
        let hits = draw(&mut p, "ignition-stars", 528.0);
        let chips: Vec<&HitRegion> = hits.iter().filter(|h| matches!(&h.action, Action::Ignition(IgnitionAction::Use(_)))).collect();
        assert_eq!(chips.len(), 2);
        assert!(chips.iter().all(|h| h.rect.y + h.rect.h <= 202.01 && h.rect.y >= 202.0 - CHIP_H - 0.01), "along the bottom: {chips:?}");
        let buttons = hits.iter().filter(|h| h.action == Action::Ignition(IgnitionAction::Live)).count();
        assert_eq!(buttons, 1, "the buttons stay");
        p.kept.gateways.clear();
        let hits = draw(&mut p, "ignition-no-stars", 528.0);
        assert!(!hits.iter().any(|h| matches!(&h.action, Action::Ignition(IgnitionAction::Use(_)))));
    }

    #[test]
    fn starred_gateways_that_dont_fit_are_counted_in_one_chip() {
        let r = RectF { x: 0.0, y: 170.0, w: 500.0, h: CHIP_H };
        assert_eq!(chip_row(r, &[100.0, 100.0]), [Chip::Gateway(0, RectF { w: 100.0, ..r }), Chip::Gateway(1, RectF { x: 106.0, w: 100.0, ..r })]);
        let many = chip_row(r, &[150.0; 6]);
        assert_eq!(many.len(), 3, "{many:?}");
        assert_eq!(many[2], Chip::More(4, RectF { x: 312.0, w: MORE_W, ..r }));
        let last = chip_row(r, &[150.0, 150.0, 150.0]);
        assert!(matches!(last[2], Chip::Gateway(2, b) if b.x + b.w <= 500.0), "the last one may use the room kept for the count");
        assert!(chip_row(r, &[]).is_empty());
    }

    #[test]
    fn the_trial_card_fits_low_and_tall() {
        for h in [132.0, 168.0] {
            let card = RectF { x: 0.0, y: 34.0, w: 243.0, h };
            let rows = trial_rows(card);
            for (what, r) in [("clock", rows.big), ("bar", rows.bar), ("note", rows.detail), ("word", rows.word)] {
                assert!(r.y >= rows.inner.y + 18.0 && r.y + r.h <= card.y + card.h + 0.01, "{h}: the {what} at {r:?}");
            }
            assert!(rows.bar.y >= rows.big.y + rows.big.h - 4.0 && rows.detail.y >= rows.bar.y + rows.bar.h, "{h}: in order");
        }
        assert!(trial_rows(RectF { x: 0.0, y: 0.0, w: 243.0, h: 132.0 }).clock < trial_rows(RectF { x: 0.0, y: 0.0, w: 243.0, h: 168.0 }).clock);
    }

    #[test]
    fn without_a_project_or_gateway_their_buttons_are_off() {
        let mut p = sample(Trial::Unknown, None);
        p.cfg.project = String::new();
        assert!(!actions(&draw(&mut p, "ignition-no-project", 528.0)).contains(&IgnitionAction::Live));
        p.cfg.gateway = String::new();
        let got = actions(&draw(&mut p, "ignition-no-gateway", 528.0));
        assert!(got.contains(&IgnitionAction::Designer) && !got.contains(&IgnitionAction::Gateway));
    }

    #[test]
    fn the_lists_show_every_gateway_or_the_starred_ones() {
        let mut p = sample(Trial::Unknown, Some("Lines - TestBench"));
        p.view = View::Gateways;
        let got = actions(&draw(&mut p, "ignition-gateways", 528.0));
        let used: Vec<&str> = got.iter().filter_map(|a| if let IgnitionAction::Use(x) = a { Some(x.as_str()) } else { None }).collect();
        assert_eq!(used, ["http://10.0.0.7:8088", "http://localhost:8088", "http://192.168.1.5:8088"], "a Designer open, the one in use, then the rest");
        assert_eq!(got.iter().filter(|a| matches!(a, IgnitionAction::Star(_))).count(), 3);
        assert_eq!(got.iter().filter(|a| matches!(a, IgnitionAction::Forget(_))).count(), 1, "only the pasted one");
        p.view = View::Starred;
        let got = actions(&draw(&mut p, "ignition-starred", 520.0));
        assert_eq!(got.iter().filter(|a| matches!(a, IgnitionAction::Use(_))).count(), 1);
        p.kept.gateways.clear();
        let got = actions(&draw(&mut p, "ignition-none-starred", 520.0));
        assert!(!got.iter().any(|a| matches!(a, IgnitionAction::Use(_))));
    }

    #[test]
    fn a_long_list_scrolls_inside_the_tab() {
        let mut p = sample(Trial::Unknown, None);
        p.view = View::Gateways;
        p.launcher = (0..12).map(|i| Launcher { name: format!("Site {i}"), gateway_name: format!("S{i}"), address: format!("http://10.0.1.{i}:8088") }).collect();
        draw(&mut p, "ignition-long", 528.0);
        p.pointer = (100.0, 100.0);
        assert!(p.on_wheel(-120));
        assert!(p.scroll > 0.0);
        draw(&mut p, "ignition-long-scrolled", 528.0);
    }

    #[test]
    fn a_row_half_out_of_the_list_is_clicked_only_where_it_shows() {
        let list = RectF { x: 0.0, y: 34.0, w: 500.0, h: 168.0 };
        assert_eq!(within(RectF { x: 0.0, y: 20.0, w: 500.0, h: 40.0 }, list), Some(RectF { x: 0.0, y: 34.0, w: 500.0, h: 26.0 }));
        assert_eq!(within(RectF { x: 0.0, y: 0.0, w: 500.0, h: 34.0 }, list), None, "hidden under the views");
    }

    #[test]
    fn the_clock_runs_only_while_there_is_time_left() {
        assert_eq!(sample(Trial::Left(100), None).tick_ms(), Some(1000));
        assert_eq!(sample(Trial::Expired, None).tick_ms(), None);
        assert_eq!(sample(Trial::Licensed, None).tick_ms(), None);
        let mut p = sample(Trial::Left(100), None);
        p.asked_ms = now_ms().saturating_sub(200_000);
        assert_eq!(p.left(), Some(0));
        assert_eq!(p.tick_ms(), None);
    }

    #[test]
    fn news_from_an_earlier_opening_is_left_out() {
        let mut p = sample(Trial::Unknown, None);
        p.round = 2;
        p.open = true;
        assert!(!p.take(&News::Trial { round: 1, trial: Trial::Licensed }));
        assert_eq!(p.trial, Trial::Unknown);
        assert!(p.take(&News::Trial { round: 2, trial: Trial::Left(60) }));
        assert_eq!(p.left(), Some(60));
        let open = News::Designer { round: 2, title: Some("Demo - Local".into()), all: vec!["Demo - Local".into()] };
        assert!(p.take(&open));
        assert!(!p.take(&open), "no change, no redraw");
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_ignition() {
        let mut panel = sample(Trial::Left(4078), Some("Demo - Local"));
        crate::ui::painter::shot::tab(PanelId::Ignition, |p, area, hits| panel.draw(p, area, hits));
        panel.view = View::Gateways;
        crate::ui::painter::shot::tab_as("tab-ignition-gateways", PanelId::Ignition, |p, area, hits| panel.draw(p, area, hits));
    }
}
