//! The My tools tab: the user's own tools, each with its status, its
//! choices and its buttons. A list on the left, the chosen tool on the right.

use std::collections::HashMap;

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::model::{ActionDef, Level, Status, WidgetDef, glyph, should_announce};
use super::run::{Fetcher, Home, News, Watcher, launch, load};
use crate::config::{Rgba, Theme};
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

#[derive(Clone, Debug, PartialEq)]
pub enum MyToolsAction {
    Select(String),
    /// A choice of a tool (its id, the option's number).
    Choice(String, usize),
    /// A button: the tool's id, the button's number in `actions`.
    Button(String, usize),
    /// A toolbar button: the tool's id, its number in `toolbar`.
    Tool(String, usize),
    OpenFolder,
}

const GAP: f32 = 8.0;
const ROW_H: f32 = 38.0;
const ROW_GAP: f32 = 2.0;
const PAD: f32 = 12.0;
const BUTTON_H: f32 = 28.0;
const SEGMENT_H: f32 = 30.0;
const RADIUS: f32 = 14.0;
const WHEEL_STEP: f32 = 40.0;
/// How long a button that didn't start says so.
const FLASH_MS: u64 = 5000;
/// The list row for broken widget files.
const ERRORS: &str = "\u{0}errors";

const GLYPH_FOLDER: char = '\u{E8B7}';
const GLYPH_WARNING: char = '\u{E7BA}';
const GLYPH_TOOL: char = '\u{EA86}';
const OK: Rgba = Rgba(0x6C, 0xCB, 0x5F, 0xFF);
const WARN: Rgba = Rgba(0xF7, 0xB9, 0x55, 0xFF);
const DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const ON_ACCENT: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn fade(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

/// The colour of a status: its own, else its level's.
fn status_color(s: Option<&Status>, theme: &Theme) -> Rgba {
    match s {
        Some(Status { color: Some(c), .. }) => *c,
        Some(Status { level: Some(l), .. }) => match l {
            Level::Ok => OK,
            Level::Info => theme.accent,
            Level::Warn => WARN,
            Level::Error => DANGER,
            Level::Idle => theme.subtext,
        },
        _ => theme.subtext,
    }
}

/// The list's width for an area: room for names, the rest for the tool.
fn list_width(area: RectF) -> f32 {
    (area.w * 0.38).floor().clamp(160.0, 230.0)
}

/// Button `i` of `n` in a grid of `cols` columns starting at `top`.
fn grid_cell(i: usize, n: usize, cols: usize, x: f32, top: f32, w: f32) -> RectF {
    let cols = cols.clamp(1, n.max(1));
    let cw = (w - GAP * (cols - 1) as f32) / cols as f32;
    RectF { x: x + (i % cols) as f32 * (cw + GAP), y: top + (i / cols) as f32 * (BUTTON_H + 6.0), w: cw, h: BUTTON_H }
}

pub struct MyToolsPanel {
    tx: EventSender,
    setting: String,
    home: Home,
    /// Widget files, then tools known only by a status, in their order.
    items: Vec<WidgetDef>,
    errors: Vec<String>,
    statuses: HashMap<String, Status>,
    selected: Option<String>,
    scroll: f32,
    list_rect: RectF,
    list_content_h: f32,
    pointer: (f32, f32),
    flash: Option<(String, u64)>,
    round: u64,
    fetcher: Option<Fetcher>,
    _watcher: Option<Watcher>,
    open: bool,
    popups: Vec<PopupKind>,
}

impl MyToolsPanel {
    pub fn new(tx: EventSender, setting: &str) -> Self {
        let home = Home::resolve(setting);
        let watcher = Watcher::start(&home, tx.clone());
        let mut p = MyToolsPanel {
            tx,
            setting: setting.to_string(),
            home,
            items: Vec::new(),
            errors: Vec::new(),
            statuses: HashMap::new(),
            selected: None,
            scroll: 0.0,
            list_rect: RectF { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
            list_content_h: 0.0,
            pointer: (0.0, 0.0),
            flash: None,
            round: 0,
            fetcher: None,
            _watcher: watcher,
            open: false,
            popups: Vec::new(),
        };
        p.reload(false);
        p
    }

    /// Reads the folder again. Statuses that changed may pop up (`announce`).
    fn reload(&mut self, announce: bool) {
        let loaded = load(&self.home);
        let not_here: Vec<String> = loaded.defs.iter().filter(|d| !d.panel).map(|d| d.id.clone()).collect();
        let defs: Vec<WidgetDef> = loaded.defs.into_iter().filter(|d| d.panel).collect();
        let changed_defs = defs != self.items.iter().filter(|d| !d.status_only).cloned().collect::<Vec<_>>();
        let mut items = defs;
        let file_ids: Vec<String> = loaded.statuses.iter().map(|(id, _)| id.clone()).collect();
        for (id, status) in loaded.statuses.into_iter().filter(|(id, _)| !not_here.contains(id)) {
            if !items.iter().any(|d| d.id == id) {
                if status.hidden {
                    continue;
                }
                items.push(WidgetDef::from_status(&id));
            }
            let old = self.statuses.get(&id);
            if old != Some(&status) {
                let def = items.iter().find(|d| d.id == id);
                if announce && let Some(def) = def
                    && should_announce(def, old, &status)
                {
                    let glyph = glyph(def.icon_with(Some(&status))).unwrap_or(GLYPH_TOOL);
                    let detail = if status.detail.is_empty() { status.text.clone() } else { format!("{} · {}", status.text, status.detail) };
                    self.popups.push(PopupKind::Note { glyph, title: def.title_with(Some(&status)).to_string(), detail });
                }
                self.statuses.insert(id, status);
            }
        }
        // A status-only tool whose file went away goes too.
        self.statuses.retain(|id, _| file_ids.contains(id) || items.iter().any(|d| d.id == *id && !d.status_only));
        for d in &items {
            if let Some(initial) = &d.initial {
                self.statuses.entry(d.id.clone()).or_insert_with(|| initial.clone());
            }
        }
        items.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.title_with(None).to_lowercase().cmp(&b.title_with(None).to_lowercase())));
        self.items = items;
        self.errors = loaded.errors;
        if changed_defs && self.open {
            self.start_fetching();
        }
    }

    fn start_fetching(&mut self) {
        self.round += 1;
        self.fetcher = Fetcher::start(self.round, &self.items, self.home.root.clone(), self.tx.clone());
    }

    /// The tool shown on the right: the chosen one while it is there.
    fn shown(&self) -> Option<String> {
        let ids: Vec<&str> = self.items.iter().map(|d| d.id.as_str()).chain((!self.errors.is_empty()).then_some(ERRORS)).collect();
        match &self.selected {
            Some(s) if ids.contains(&s.as_str()) => Some(s.clone()),
            _ => ids.first().map(|s| s.to_string()),
        }
    }

    fn status(&self, d: &WidgetDef) -> Option<&Status> {
        self.statuses.get(&d.id)
    }

    /// Runs a choice, a button or a toolbar button of the tool `id`.
    fn run(&mut self, id: &str, a: &ActionDef, choice: bool) {
        let Some(def) = self.items.iter().find(|d| d.id == id) else { return };
        let refresh = a.refresh_after.unwrap_or(choice || def.source.every_s().is_some());
        if choice && !a.value.is_empty() {
            // Shown at once; the fetched status follows.
            let s = self.statuses.entry(id.to_string()).or_default();
            if s.text == s.value {
                s.text = a.label.clone();
            }
            s.value = a.value.clone();
        }
        if let Some(vk) = a.key {
            crate::controls::system::send_keys(&[vk]);
            if refresh && let Some(f) = &self.fetcher {
                f.refresh(id);
            }
        }
        if !a.run.is_empty() && !launch(a, id, &self.home.root, refresh, &self.tx) {
            self.flash = Some((id.to_string(), now_ms() + FLASH_MS));
        }
    }

    fn draw_list(&mut self, p: &mut Painter, r: RectF, shown: Option<&str>, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        self.list_rect = r;
        let rows = self.items.len() + usize::from(!self.errors.is_empty());
        self.list_content_h = rows as f32 * (ROW_H + ROW_GAP);
        self.scroll = self.scroll.clamp(0.0, (self.list_content_h - r.h).max(0.0));
        p.push_clip(r);
        let title = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
        let sub = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
        let mut y = r.y - self.scroll;
        let mut row = |p: &mut Painter, id: &str, glyph_c: char, color: Rgba, name: &str, line: &str, dot: Option<Rgba>| {
            let rect = RectF { x: r.x, y, w: r.w, h: ROW_H };
            y += ROW_H + ROW_GAP;
            if rect.y + rect.h < r.y || rect.y > r.y + r.h {
                return;
            }
            if shown == Some(id) {
                p.round_rect(rect, 10.0, fade(theme.accent, 0x30));
            }
            p.icon(glyph_c, RectF { x: rect.x + 6.0, w: 24.0, ..rect }, 14.0, color);
            let text_x = rect.x + 36.0;
            let text_w = rect.w - 42.0;
            p.text(name, RectF { x: text_x, y: rect.y + 3.0, w: text_w, h: 17.0 }, &title);
            let mut lx = text_x;
            if let Some(c) = dot {
                p.round_rect(RectF { x: lx, y: rect.y + 24.0, w: 6.0, h: 6.0 }, 3.0, c);
                lx += 11.0;
            }
            p.text(line, RectF { x: lx, y: rect.y + 19.0, w: text_x + text_w - lx, h: 15.0 }, &sub);
            hits.push(HitRegion { rect, action: Action::MyTools(MyToolsAction::Select(id.to_string())), drag: false });
        };
        for d in &self.items {
            let s = self.statuses.get(&d.id);
            let color = status_color(s, &theme);
            let g = glyph(d.icon_with(s)).unwrap_or(GLYPH_TOOL);
            let line = s.map(|s| s.text.as_str()).unwrap_or("");
            row(p, &d.id, g, color, d.title_with(s), line, s.and_then(|s| s.level.or(s.color.map(|_| Level::Ok))).map(|_| color));
        }
        if !self.errors.is_empty() {
            row(p, ERRORS, GLYPH_WARNING, DANGER, tr("Widget file errors"), &self.errors.len().to_string(), None);
        }
        p.pop_clip();
    }

    fn draw_tool(&self, p: &mut Painter, r: RectF, d: &WidgetDef, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let s = self.status(d);
        let color = status_color(s, &theme);
        let inner = RectF { x: r.x + PAD, y: r.y + PAD - 2.0, w: r.w - 2.0 * PAD, h: r.h - 2.0 * PAD + 2.0 };
        p.push_clip(r);
        // Name, and the folder button at the right.
        let head = RectF { h: 26.0, ..inner };
        p.icon(glyph(d.icon_with(s)).unwrap_or(GLYPH_TOOL), RectF { w: 22.0, ..head }, 16.0, color);
        let folder = RectF { x: head.x + head.w - 26.0, w: 26.0, ..head };
        p.icon(GLYPH_FOLDER, folder, 12.0, theme.subtext);
        hits.push(HitRegion { rect: folder, action: Action::MyTools(MyToolsAction::OpenFolder), drag: false });
        let name = TextStyle { size: 14.0, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(d.title_with(s), RectF { x: head.x + 30.0, w: head.w - 62.0, ..head }, &name);
        let mut y = head.y + head.h + 4.0;

        let line = TextStyle { size: 12.0, color: theme.text, ..TextStyle::default() };
        let quiet = TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() };
        if let Some(s) = s.filter(|s| !s.text.is_empty()) {
            let mut x = inner.x;
            if s.level.is_some() || s.color.is_some() {
                p.round_rect(RectF { x, y: y + 6.0, w: 7.0, h: 7.0 }, 3.5, color);
                x += 13.0;
            }
            p.text(&s.text, RectF { x, y, w: inner.x + inner.w - x, h: 18.0 }, &line);
            y += 18.0;
        }
        if let Some(s) = s.filter(|s| !s.detail.is_empty()) {
            p.text(&s.detail, RectF { x: inner.x, y, w: inner.w, h: 16.0 }, &quiet);
            y += 16.0;
        }
        if self.flash.as_ref().is_some_and(|(id, until)| *id == d.id && now_ms() < *until) {
            p.text(tr("Couldn't start it"), RectF { x: inner.x, y, w: inner.w, h: 16.0 }, &TextStyle { color: DANGER, ..quiet });
            y += 16.0;
        }
        y += 8.0;

        let choices: Vec<(usize, &ActionDef)> = d.choices.iter().enumerate().filter(|(_, a)| a.when.matches(s)).collect();
        if !choices.is_empty() {
            let seg = RectF { x: inner.x, y, w: inner.w, h: SEGMENT_H };
            p.round_rect(seg, 9.0, fade(theme.text, 0x10));
            let ow = (seg.w - 4.0 - 2.0 * (choices.len() - 1) as f32) / choices.len() as f32;
            for (k, (j, a)) in choices.iter().enumerate() {
                let opt = RectF { x: seg.x + 2.0 + k as f32 * (ow + 2.0), y: seg.y + 2.0, w: ow, h: seg.h - 4.0 };
                let on = s.is_some_and(|s| !a.value.is_empty() && s.value.eq_ignore_ascii_case(&a.value));
                if on {
                    p.round_rect(opt, 7.0, theme.accent);
                }
                let st = TextStyle { size: 12.0, weight: 600, color: if on { ON_ACCENT } else { theme.text }, align: Align::Center, ..TextStyle::default() };
                p.text(&a.label, opt, &st);
                hits.push(HitRegion { rect: opt, action: Action::MyTools(MyToolsAction::Choice(d.id.clone(), *j)), drag: false });
            }
            y += SEGMENT_H + 8.0;
        }

        let tools: Vec<(usize, &ActionDef)> = d.toolbar.iter().enumerate().filter(|(_, a)| a.when.matches(s)).collect();
        if !tools.is_empty() {
            for (k, (j, a)) in tools.iter().enumerate() {
                let b = grid_cell(k, tools.len(), tools.len(), inner.x, y, inner.w);
                p.round_rect(b, 9.0, fade(theme.text, 0x12));
                match glyph(&a.icon) {
                    Some(g) => p.icon(g, b, 13.0, theme.text),
                    None => p.text(&a.label, b, &TextStyle { size: 11.5, color: theme.text, align: Align::Center, ..TextStyle::default() }),
                }
                hits.push(HitRegion { rect: b, action: Action::MyTools(MyToolsAction::Tool(d.id.clone(), *j)), drag: false });
            }
            y += BUTTON_H + 8.0;
        }

        let buttons: Vec<(usize, &ActionDef)> = d.actions.iter().enumerate().filter(|(_, a)| a.when.matches(s)).collect();
        let label = TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() };
        for (k, (j, a)) in buttons.iter().enumerate() {
            let b = grid_cell(k, buttons.len(), 2, inner.x, y, inner.w);
            p.round_rect(b, 9.0, fade(theme.text, 0x12));
            let mut tx = b.x + 10.0;
            if let Some(g) = glyph(&a.icon) {
                p.icon(g, RectF { x: tx - 2.0, w: 18.0, ..b }, 11.0, theme.subtext);
                tx += 20.0;
            }
            p.text(&a.label, RectF { x: tx, w: b.x + b.w - 8.0 - tx, ..b }, &label);
            hits.push(HitRegion { rect: b, action: Action::MyTools(MyToolsAction::Button(d.id.clone(), *j)), drag: false });
        }
        p.pop_clip();
    }

    fn draw_errors(&self, p: &mut Painter, r: RectF) {
        let theme = p.theme.clone();
        let inner = r.inset(PAD);
        p.icon(GLYPH_WARNING, RectF { w: 22.0, h: 26.0, ..inner }, 15.0, DANGER);
        let name = TextStyle { size: 14.0, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(tr("Widget file errors"), RectF { x: inner.x + 30.0, w: inner.w - 30.0, h: 26.0, ..inner }, &name);
        let st = TextStyle { size: 11.5, color: theme.subtext, ellipsis: false, ..TextStyle::default() };
        let mut y = inner.y + 32.0;
        for e in self.errors.iter().take(4) {
            p.text(e, RectF { x: inner.x, y, w: inner.w, h: 30.0 }, &st);
            y += 32.0;
        }
    }

    fn draw_empty(&self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let r = RectF { x: area.x + area.w * 0.15, y: area.y + area.h / 2.0 - 52.0, w: area.w * 0.7, h: 104.0 };
        let head = TextStyle { size: 14.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() };
        p.text(tr("No tools yet"), RectF { h: 22.0, ..r }, &head);
        let sub = TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ellipsis: false, ..TextStyle::default() };
        p.text(tr("Put a widget file in the widgets folder, or let a tool write its status."), RectF { y: r.y + 26.0, h: 36.0, ..r }, &sub);
        let folder = RectF { x: r.x + r.w / 2.0 - 18.0, y: r.y + 68.0, w: 36.0, h: 32.0 };
        p.round_rect(folder, 10.0, fade(theme.text, 0x12));
        p.icon(GLYPH_FOLDER, folder, 13.0, theme.text);
        hits.push(HitRegion { rect: folder, action: Action::MyTools(MyToolsAction::OpenFolder), drag: false });
    }
}

impl Panel for MyToolsPanel {
    fn id(&self) -> PanelId {
        PanelId::MyTools
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if ctx.cfg.mytools.folder != self.setting {
            // Another folder in the settings: start over there.
            *self = MyToolsPanel::new(self.tx.clone(), &ctx.cfg.mytools.folder);
        }
        self.open = true;
        self.start_fetching();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.open = false;
        self.fetcher = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        if self.items.is_empty() && self.errors.is_empty() {
            return self.draw_empty(p, area, hits);
        }
        let theme = p.theme.clone();
        let list = RectF { w: list_width(area), ..area };
        let right = RectF { x: list.x + list.w + GAP, w: area.w - list.w - GAP, ..area };
        let shown = self.shown();
        self.draw_list(p, list, shown.as_deref(), hits);
        p.round_rect(right, RADIUS, fade(theme.text, 0x10));
        match shown.as_deref() {
            Some(ERRORS) => self.draw_errors(p, right),
            Some(id) => {
                if let Some(d) = self.items.iter().find(|d| d.id == id) {
                    self.draw_tool(p, right, d, hits);
                }
            }
            None => {}
        }
    }

    fn on_action(&mut self, a: &Action, _ctx: &mut Ctx) -> bool {
        let Action::MyTools(a) = a else { return false };
        let find = |items: &[WidgetDef], id: &str| items.iter().find(|d| d.id == id).cloned();
        match a {
            MyToolsAction::Select(id) => {
                self.selected = Some(id.clone());
                true
            }
            MyToolsAction::Choice(id, j) => {
                let Some(a) = find(&self.items, id).and_then(|d| d.choices.get(*j).cloned()) else { return false };
                self.run(id, &a, true);
                true
            }
            MyToolsAction::Button(id, j) => {
                let Some(a) = find(&self.items, id).and_then(|d| d.actions.get(*j).cloned()) else { return false };
                self.run(id, &a, false);
                true
            }
            MyToolsAction::Tool(id, j) => {
                let Some(a) = find(&self.items, id).and_then(|d| d.toolbar.get(*j).cloned()) else { return false };
                self.run(id, &a, false);
                true
            }
            MyToolsAction::OpenFolder => {
                crate::controls::system::open(&self.home.root.display().to_string());
                false
            }
        }
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        let AppEvent::MyTools(news) = e else { return false };
        match news {
            News::Files => {
                self.reload(true);
                self.open
            }
            News::Status { round, id, status } if *round == self.round => {
                let changed = self.statuses.get(id) != Some(status);
                self.statuses.insert(id.clone(), status.clone());
                changed && self.open
            }
            News::Status { .. } => false,
            News::Ended(id) => {
                if let Some(f) = &self.fetcher {
                    f.refresh(id);
                }
                false
            }
        }
    }

    fn tick_ms(&self) -> Option<u32> {
        // Takes away a "couldn't start" note once its time is up.
        self.flash.as_ref().filter(|(_, until)| now_ms() < *until + 500).map(|_| 500)
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        if !self.list_rect.contains(self.pointer.0, self.pointer.1) || self.list_content_h <= self.list_rect.h {
            return false;
        }
        self.scroll = (self.scroll - delta as f32 / 120.0 * WHEEL_STEP).clamp(0.0, self.list_content_h - self.list_rect.h);
        true
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::HWND;

    /// Made-up tools, without a folder or threads.
    fn sample() -> MyToolsPanel {
        let (tx, _rx) = EventSender::new(HWND(std::ptr::null_mut()));
        let q20i = WidgetDef::parse(
            r#"{"id": "q20i", "title": "Q20i", "icon": "headphones", "order": 10,
                "choices": {"options": [{"label": "Music", "value": "Music"}, {"label": "Headset", "value": "Headset"}]},
                "actions": [{"label": "Repair Q20i", "icon": "repair"}, {"label": "Volume mixer", "icon": "volume"}, {"label": "Sound settings", "icon": "settings"}]}"#,
            "q20i",
        )
        .unwrap();
        let icons = WidgetDef::parse(r#"{"id": "icons", "title": "Designer Icons", "icon": "palette", "order": 20, "actions": [{"label": "Stop tray app"}]}"#, "icons").unwrap();
        let mut p = MyToolsPanel {
            tx,
            setting: String::new(),
            home: Home { root: std::env::temp_dir() },
            items: vec![q20i, icons, WidgetDef::from_status("backup")],
            errors: Vec::new(),
            statuses: HashMap::new(),
            selected: None,
            scroll: 0.0,
            list_rect: RectF::default(),
            list_content_h: 0.0,
            pointer: (0.0, 0.0),
            flash: None,
            round: 0,
            fetcher: None,
            _watcher: None,
            open: true,
            popups: Vec::new(),
        };
        let st = |text: &str, level, detail: &str| Status { text: text.into(), value: text.into(), level: Some(level), detail: detail.into(), ..Status::default() };
        p.statuses.insert("q20i".into(), st("Music", Level::Ok, "Stereo, laptop mic"));
        p.statuses.insert("icons".into(), st("Running", Level::Ok, ""));
        p.statuses.insert("backup".into(), Status { title: "Backup".into(), ..st("Done", Level::Info, "") });
        p
    }

    #[test]
    fn the_first_tool_shows_with_everything_inside_the_tab() {
        let area = RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 };
        let mut hits = Vec::new();
        let mut panel = sample();
        crate::ui::painter::shot::take("mytools", 528, 202, |p| panel.draw(p, area, &mut hits));
        let selects = hits.iter().filter(|h| matches!(h.action, Action::MyTools(MyToolsAction::Select(_)))).count();
        assert_eq!(selects, 3);
        let choices = hits.iter().filter(|h| matches!(&h.action, Action::MyTools(MyToolsAction::Choice(id, _)) if id == "q20i")).count();
        assert_eq!(choices, 2, "the first tool is shown until another is picked");
        for h in &hits {
            assert!(h.rect.x >= area.x && h.rect.x + h.rect.w <= area.x + area.w + 0.01 && h.rect.y + h.rect.h <= area.y + area.h + 0.01, "{:?}", h);
        }
    }

    #[test]
    fn a_choice_shows_at_once_before_the_real_status_comes() {
        let mut panel = sample();
        let headset = ActionDef { label: "Headset".into(), value: "Headset".into(), ..ActionDef::default() };
        panel.run("q20i", &headset, true);
        let s = &panel.statuses["q20i"];
        assert_eq!((s.text.as_str(), s.value.as_str()), ("Headset", "Headset"));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_mytools() {
        let mut panel = sample();
        crate::ui::painter::shot::tab(PanelId::MyTools, |p, area, hits| panel.draw(p, area, hits));
    }

    #[test]
    fn buttons_fill_their_row_in_up_to_two_columns() {
        let a = grid_cell(0, 3, 2, 10.0, 50.0, 200.0);
        let b = grid_cell(1, 3, 2, 10.0, 50.0, 200.0);
        let c = grid_cell(2, 3, 2, 10.0, 50.0, 200.0);
        assert_eq!((a.y, b.y), (50.0, 50.0));
        assert!(a.x + a.w < b.x && (b.x + b.w - 210.0).abs() < 0.01);
        assert_eq!((c.x, c.y), (10.0, 50.0 + BUTTON_H + 6.0));
        let alone = grid_cell(0, 1, 2, 10.0, 0.0, 200.0);
        assert_eq!(alone.w, 200.0, "a lone button takes the whole row");
    }

    #[test]
    fn the_list_keeps_room_for_the_tool_at_any_width() {
        for w in [480.0, 528.0, 700.0] {
            let area = RectF { x: 0.0, y: 0.0, w, h: 200.0 };
            let l = list_width(area);
            assert!((160.0..=230.0).contains(&l) && w - l - GAP >= 240.0, "{w}: {l}");
        }
    }

    #[test]
    fn a_status_takes_its_own_colour_else_its_levels() {
        let theme = crate::config::Config::default().active_theme().clone();
        let s = |level, color| Status { level, color, ..Status::default() };
        assert_eq!(status_color(Some(&s(Some(Level::Ok), None)), &theme), OK);
        assert_eq!(status_color(Some(&s(Some(Level::Info), None)), &theme), theme.accent);
        assert_eq!(status_color(Some(&s(Some(Level::Ok), Some(Rgba(1, 2, 3, 255)))), &theme), Rgba(1, 2, 3, 255));
        assert_eq!(status_color(None, &theme), theme.subtext);
    }
}
