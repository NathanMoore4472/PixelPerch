//! The Claude tab: the plan's session and weekly limits on the left, and on
//! the right the Claude app's chats that wait for the user, newest first.
//! Those are the Claude app's Windows notifications, from the list the
//! Notifications tab reads (so they show only while it is on). A click
//! opens Claude. The closed island counts the ones not yet seen here; their
//! popups come from the Notifications tab, as for any app.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use super::usage::{Limit, Limits, News, Usage, Watch};
use crate::clipboard::panel::relative_time;
use crate::config::Rgba;
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::notifications::store::NotifItem;
use crate::panels::{Ctx, Panel, PanelId, StripIndicator};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaudeAction {
    OpenClaude,
    /// A chat's notification, by its id: opens Claude.
    Chat(u32),
}

/// The Claude app from the Microsoft Store.
const CLAUDE_APP: &str = "Claude_pzs8sxrjxfjjc!Claude";
/// Opens Claude however it was installed.
const CLAUDE_LINK: &str = "claude://";
const GAP: f32 = 10.0;
const PAD: f32 = 14.0;
const RADIUS: f32 = 14.0;
const HEAD_H: f32 = 18.0;
const ROW_H: f32 = 40.0;
const LIMIT_H: f32 = 46.0;
const BAR_H: f32 = 6.0;
const BUTTON_H: f32 = 22.0;
/// Chats kept; more would not fit anyway.
const MOST_CHATS: usize = 20;
const BADGE_MOST: usize = 9;
/// The reset times and "5m ago" move on by themselves.
const TICK_MS: u32 = 30_000;
const GLYPH_CHAT: char = '\u{E8F2}';
const WARN: Rgba = Rgba(0xF7, 0xB9, 0x55, 0xFF);
const DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const CLAUDE: Rgba = Rgba(0xD9, 0x77, 0x57, 0xFF);

/// Whether a notification comes from the Claude app: the Store's package,
/// or the one installed from claude.ai.
pub fn is_claude(aumid: &str) -> bool {
    let a = aumid.to_ascii_lowercase();
    a.starts_with("claude_") || a.contains("anthropicclaude") || a.contains("anthropic.claude")
}

/// The Claude app's chats among `items`, newest first.
fn chats_in(items: &[NotifItem]) -> Vec<NotifItem> {
    let mut out: Vec<NotifItem> = items.iter().filter(|i| is_claude(&i.aumid)).cloned().collect();
    out.sort_by_key(|i| std::cmp::Reverse(i.at_ms));
    out.truncate(MOST_CHATS);
    out
}

/// "Resets in 2 h 14 min", or in days and hours for the week.
fn resets_in(now_ms: i64, at_ms: i64) -> String {
    let s = (at_ms - now_ms).max(0) / 1000;
    let (d, h, m) = (s / 86_400, s / 3600 % 24, s / 60 % 60);
    let left = match s {
        0..60 => tr("under 1 min").to_string(),
        60..3600 => trf("{} min", &[&m]),
        3600..86_400 => trf("{} h {} min", &[&h, &m]),
        _ => format!("{} {}", trf("{}d", &[&d]), trf("{}h", &[&h])),
    };
    trf("Resets in {}", &[&left])
}

/// How full a limit looks: the accent, then amber, then red near the end.
fn level_colour(used: f32, accent: Rgba) -> Rgba {
    match used {
        u if u >= 0.9 => DANGER,
        u if u >= 0.75 => WARN,
        _ => accent,
    }
}

/// What to say in place of figures, or beside old ones.
fn problem_text(u: &Usage) -> Option<&'static str> {
    match u {
        Usage::Limits(_) => None,
        Usage::SignedOut => Some(tr("Sign in to Claude Code to see your limits")),
        Usage::Expired => Some(tr("Open Claude Code to renew its sign-in")),
        Usage::Unreachable => Some(tr("Couldn't reach Claude")),
        Usage::Changed => Some(tr("Claude's answer changed, so usage can't be shown")),
    }
}

fn badge(n: usize) -> Option<String> {
    match n {
        0 => None,
        n if n > BADGE_MOST => Some(format!("{BADGE_MOST}+")),
        n => Some(n.to_string()),
    }
}

fn now_unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn fade(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

/// Opens Claude: the Store's app, else whatever answers its link.
fn open_claude(aumid: Option<&str>) {
    let launched = aumid.filter(|a| !a.is_empty()).is_some_and(crate::taskbar::pins::launch_app) || crate::taskbar::pins::launch_app(CLAUDE_APP);
    if !launched {
        crate::controls::system::open(CLAUDE_LINK);
    }
}

pub struct ClaudePanel {
    tx: EventSender,
    /// Which opening of the tab answers belong to.
    round: u64,
    watch: Option<Watch>,
    open: bool,
    /// The last figures, kept while asking fails for a while.
    limits: Option<Limits>,
    /// Why there are no (new) figures.
    problem: Option<Usage>,
    chats: Vec<NotifItem>,
    /// Chats shown while the tab was open.
    seen: HashSet<u32>,
    /// Whether the Notifications tab has sent its list at all.
    heard: bool,
}

impl ClaudePanel {
    pub fn new(tx: EventSender) -> Self {
        ClaudePanel { tx, round: 0, watch: None, open: false, limits: None, problem: None, chats: Vec::new(), seen: HashSet::new(), heard: false }
    }

    fn unread(&self) -> usize {
        self.chats.iter().filter(|c| !self.seen.contains(&c.id)).count()
    }

    fn take_usage(&mut self, usage: &Usage) {
        match usage {
            Usage::Limits(l) => {
                self.limits = Some(*l);
                self.problem = None;
            }
            // Old figures would say the wrong account, or nothing anyone can see.
            Usage::SignedOut | Usage::Expired => {
                self.limits = None;
                self.problem = Some(usage.clone());
            }
            Usage::Unreachable | Usage::Changed => self.problem = Some(usage.clone()),
        }
    }

    fn draw_usage(&self, p: &mut Painter, card: RectF) {
        let theme = p.theme.clone();
        let inner = card.inset(PAD);
        let head = TextStyle { size: 12.0, weight: 700, color: theme.subtext, ..TextStyle::default() };
        p.text(tr("Usage"), RectF { h: HEAD_H, ..inner }, &head);
        let body = RectF { y: inner.y + HEAD_H + 8.0, h: inner.h - HEAD_H - 8.0, ..inner };
        let note = self.problem.as_ref().and_then(problem_text);
        let Some(limits) = self.limits else {
            let say = note.unwrap_or(tr("Asking Claude\u{2026}"));
            let st = TextStyle { size: 13.0, weight: 400, color: theme.subtext, ..TextStyle::default() };
            if let Some(lines) = p.lines(say, body.w, &st) {
                p.draw_lines(&lines, body.x, body.y + 4.0, theme.subtext);
            }
            return;
        };
        if let Some(n) = note {
            let st = TextStyle { size: 11.0, weight: 400, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
            p.text(n, RectF { x: inner.x + 60.0, w: inner.w - 60.0, h: HEAD_H, ..inner }, &st);
        }
        let now = now_unix_ms();
        let top = body.y + ((body.h - 2.0 * LIMIT_H - GAP) / 2.0).max(0.0).floor();
        for (i, (name, limit)) in [(tr("Current session"), limits.session), (tr("This week"), limits.week)].into_iter().enumerate() {
            let r = RectF { y: top + i as f32 * (LIMIT_H + GAP), h: LIMIT_H, ..body };
            draw_limit(p, r, name, limit, now, theme.accent);
        }
    }

    fn draw_chats(&self, p: &mut Painter, card: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let inner = card.inset(PAD);
        let head = TextStyle { size: 12.0, weight: 700, color: theme.subtext, ..TextStyle::default() };
        p.text(tr("Needs you"), RectF { h: HEAD_H, ..inner }, &head);
        let label = TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
        let w = p.text_width(tr("Open Claude"), &label).ceil() + 20.0;
        let button = RectF { x: inner.x + inner.w - w, y: inner.y + (HEAD_H - BUTTON_H) / 2.0, w, h: BUTTON_H };
        p.round_rect(button, BUTTON_H / 2.0, fade(theme.text, 0x1C));
        p.text(tr("Open Claude"), button, &label);
        hits.push(HitRegion { rect: button, action: Action::Claude(ClaudeAction::OpenClaude), drag: false });

        let list = RectF { y: inner.y + HEAD_H + 8.0, h: inner.h - HEAD_H - 8.0, ..inner };
        if self.chats.is_empty() {
            let say = if self.heard { tr("No chats need you") } else { tr("Turn on the Notifications tab to see chats that need you") };
            let st = TextStyle { size: 13.0, weight: 400, color: theme.subtext, ..TextStyle::default() };
            if let Some(lines) = p.lines(say, list.w, &st) {
                p.draw_lines(&lines, list.x, list.y + 4.0, theme.subtext);
            }
            return;
        }
        let now = now_unix_ms();
        let fits = ((list.h + 2.0) / ROW_H).floor().max(1.0) as usize;
        for (i, chat) in self.chats.iter().take(fits).enumerate() {
            let row = RectF { y: list.y + i as f32 * ROW_H, h: ROW_H - 2.0, ..list };
            let new = !self.seen.contains(&chat.id);
            if new {
                p.circle(row.x + 4.0, row.y + 11.0, 3.5, CLAUDE);
            }
            let text_x = row.x + 14.0;
            let when = TextStyle { size: 11.0, weight: 400, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
            let ago = relative_time(now, chat.at_ms);
            let ago_w = p.text_width(&ago, &when).ceil();
            p.text(&ago, RectF { x: row.x + row.w - ago_w, w: ago_w, y: row.y + 2.0, h: 18.0 }, &when);
            let title = TextStyle { size: 13.0, weight: if new { 700 } else { 600 }, color: theme.text, ..TextStyle::default() };
            let name = if chat.title.is_empty() { chat.app.as_str() } else { chat.title.as_str() };
            p.text(name, RectF { x: text_x, w: row.x + row.w - ago_w - 8.0 - text_x, y: row.y + 2.0, h: 18.0 }, &title);
            let body = TextStyle { size: 11.5, weight: 400, color: theme.subtext, ..TextStyle::default() };
            let first = chat.body.lines().next().unwrap_or_default();
            p.text(first, RectF { x: text_x, w: row.x + row.w - text_x, y: row.y + 20.0, h: 16.0 }, &body);
            hits.push(HitRegion { rect: row, action: Action::Claude(ClaudeAction::Chat(chat.id)), drag: false });
        }
    }
}

/// A limit's name and how much is used, its bar, and when it starts again.
fn draw_limit(p: &mut Painter, r: RectF, name: &str, limit: Option<Limit>, now_ms: i64, accent: Rgba) {
    let theme = p.theme.clone();
    let used = limit.map_or(0.0, |l| l.used);
    let colour = level_colour(used, accent);
    let label = TextStyle { size: 13.5, weight: 600, color: theme.text, ..TextStyle::default() };
    p.text(name, RectF { h: 18.0, w: r.w - 50.0, ..r }, &label);
    let pct = TextStyle { size: 13.5, weight: 700, color: colour, align: Align::Right, ..TextStyle::default() };
    p.text(&format!("{}%", (used * 100.0).round() as u32), RectF { h: 18.0, ..r }, &pct);
    p.progress(RectF { y: r.y + 22.0, h: BAR_H, ..r }, used, colour);
    if let Some(at) = limit.and_then(|l| l.resets_at) {
        let st = TextStyle { size: 11.5, weight: 400, color: theme.subtext, ..TextStyle::default() };
        p.text(&resets_in(now_ms, at), RectF { y: r.y + 30.0, h: 16.0, ..r }, &st);
    }
}

impl Panel for ClaudePanel {
    fn id(&self) -> PanelId {
        PanelId::Claude
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.open = true;
        self.seen.extend(self.chats.iter().map(|c| c.id));
        self.round += 1;
        self.watch = Some(Watch::start(self.round, self.tx.clone()));
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.open = false;
        self.watch = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let left_w = (area.w * 0.46).floor();
        let left = RectF { w: left_w, ..area };
        let right = RectF { x: area.x + left_w + GAP, w: area.w - left_w - GAP, ..area };
        for card in [left, right] {
            p.round_rect(card, RADIUS, fade(theme.text, 0x10));
        }
        self.draw_usage(p, left);
        self.draw_chats(p, right, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Claude(a) = a else { return false };
        match a {
            ClaudeAction::OpenClaude => open_claude(self.chats.first().map(|c| c.aumid.as_str())),
            ClaudeAction::Chat(id) => {
                self.seen.insert(*id);
                open_claude(self.chats.iter().find(|c| c.id == *id).map(|c| c.aumid.as_str()));
            }
        }
        ctx.tx.send(AppEvent::CloseIsland);
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Claude(News::Usage { round, usage }) if *round == self.round => {
                self.take_usage(usage);
                self.open
            }
            AppEvent::Notifications(items) => {
                let before = (self.unread(), self.chats.len());
                self.heard = true;
                self.chats = chats_in(items);
                let ids: HashSet<u32> = self.chats.iter().map(|c| c.id).collect();
                self.seen.retain(|id| ids.contains(id));
                if self.open {
                    self.seen.extend(ids);
                }
                before != (self.unread(), self.chats.len()) || self.open
            }
            _ => false,
        }
    }

    fn tick_ms(&self) -> Option<u32> {
        self.open.then_some(TICK_MS)
    }

    fn strip_indicator(&self) -> Option<StripIndicator> {
        badge(self.unread()).map(|n| StripIndicator { glyph: GLYPH_CHAT, color: CLAUDE, badge: Some(n) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    fn chat(id: u32, aumid: &str, at_ms: i64, title: &str) -> NotifItem {
        NotifItem { id, aumid: aumid.into(), app: "Claude".into(), title: title.into(), body: "Waiting for your answer".into(), at_ms }
    }

    #[test]
    fn only_the_claude_apps_notifications_are_chats() {
        assert!(is_claude(CLAUDE_APP));
        assert!(is_claude("com.squirrel.AnthropicClaude.claude"));
        assert!(!is_claude("Microsoft.Teams_8wekyb3d8bbwe!App"));
        assert!(!is_claude("Chrome"));
        let items = [chat(1, CLAUDE_APP, 10, "a"), chat(2, "Chrome", 30, "b"), chat(3, CLAUDE_APP, 20, "c")];
        assert_eq!(chats_in(&items).iter().map(|c| c.id).collect::<Vec<_>>(), [3, 1], "newest first");
    }

    #[test]
    fn reset_times_read_in_minutes_hours_or_days() {
        let (min, hour) = (60_000, 3_600_000);
        assert_eq!(resets_in(0, 30_000), "Resets in under 1 min");
        assert_eq!(resets_in(0, 14 * min), "Resets in 14 min");
        assert_eq!(resets_in(0, 2 * hour + 14 * min), "Resets in 2 h 14 min");
        assert_eq!(resets_in(0, 53 * hour), "Resets in 2d 5h");
        assert_eq!(resets_in(5 * min, 0), "Resets in under 1 min", "already past");
    }

    #[test]
    fn a_limit_turns_amber_then_red_near_its_end() {
        let accent = Rgba(1, 2, 3, 255);
        assert_eq!(level_colour(0.5, accent), accent);
        assert_eq!(level_colour(0.8, accent), WARN);
        assert_eq!(level_colour(0.95, accent), DANGER);
    }

    fn panel() -> ClaudePanel {
        let (tx, _rx) = EventSender::new(Default::default());
        ClaudePanel::new(tx)
    }

    #[test]
    fn old_figures_stay_through_a_failed_look_but_not_a_sign_out() {
        let mut p = panel();
        let l = Limits { session: Some(Limit { used: 0.4, resets_at: None }), week: None };
        p.take_usage(&Usage::Limits(l));
        p.take_usage(&Usage::Unreachable);
        assert_eq!((p.limits, p.problem.clone()), (Some(l), Some(Usage::Unreachable)));
        p.take_usage(&Usage::Limits(l));
        assert_eq!(p.problem, None);
        p.take_usage(&Usage::Expired);
        assert_eq!(p.limits, None);
    }

    #[test]
    fn chats_not_seen_in_the_tab_are_counted_on_the_closed_island() {
        let mut p = panel();
        p.chats = vec![chat(1, CLAUDE_APP, 10, "a"), chat(2, CLAUDE_APP, 20, "b")];
        assert_eq!(p.strip_indicator().and_then(|s| s.badge), Some("2".to_string()));
        p.seen.insert(2);
        assert_eq!(p.unread(), 1);
        p.seen.insert(1);
        assert_eq!(p.strip_indicator(), None);
        assert_eq!(badge(12), Some("9+".to_string()));
    }

    fn filled() -> ClaudePanel {
        let mut p = panel();
        let now = now_unix_ms();
        let l = Limits {
            session: Some(Limit { used: 0.37, resets_at: Some(now + 2 * 3_600_000 + 14 * 60_000) }),
            week: Some(Limit { used: 0.81, resets_at: Some(now + 53 * 3_600_000) }),
        };
        p.take_usage(&Usage::Limits(l));
        p.heard = true;
        p.chats = vec![
            chat(1, CLAUDE_APP, now - 2 * 60_000, "Refactor the parser"),
            chat(2, CLAUDE_APP, now - 3 * 3_600_000, "Trip ideas for March, with a very long title that goes on"),
        ];
        p.seen.insert(2);
        p
    }

    #[test]
    fn every_chat_and_the_open_button_can_be_clicked() {
        let mut p = filled();
        let mut hits = Vec::new();
        shot::take("claude-test", 560, 240, |painter| p.draw(painter, RectF { x: 16.0, y: 10.0, w: 528.0, h: 200.0 }, &mut hits));
        let actions: Vec<Action> = hits.into_iter().map(|h| h.action).collect();
        assert_eq!(actions, [Action::Claude(ClaudeAction::OpenClaude), Action::Claude(ClaudeAction::Chat(1)), Action::Claude(ClaudeAction::Chat(2))]);
    }

    #[test]
    #[ignore = "a picture to look at"]
    fn picture_claude() {
        let mut p = filled();
        shot::tab(PanelId::Claude, |painter, area, hits| p.draw(painter, area, hits));
    }

    #[test]
    #[ignore = "a picture to look at"]
    fn picture_claude_signed_out() {
        let mut p = panel();
        p.take_usage(&Usage::Expired);
        shot::tab_as("tab-claude-signed-out", PanelId::Claude, |painter, area, hits| p.draw(painter, area, hits));
    }
}
