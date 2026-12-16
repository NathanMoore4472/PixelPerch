//! Clickable regions recorded while drawing, and hit testing (pure).

use crate::layout::RectF;
use crate::panels::PanelId;

/// Something the user can do by clicking. Panel tasks add their own variants.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    SelectTab(PanelId),
    /// Put the fetched update in place.
    Update,
    Music(crate::music::MusicAction),
    /// While dragging a seek bar: the fraction under the pointer.
    SeekPreview(f32),
    Task(crate::taskmgr::panel::TaskAction),
    Clip(crate::clipboard::panel::ClipAction),
    Notif(crate::notifications::panel::NotifAction),
    Ctl(crate::controls::panel::CtlAction),
    Cal(crate::calendar::panel::CalAction),
    Todo(crate::todo::panel::TodoAction),
    Note(crate::notes::panel::NoteAction),
    Widget(crate::widgets::panel::WidgetAction),
    Wall(crate::wallpaper::panel::WallAction),
    Search(crate::search::panel::SearchAction),
    Tool(crate::tools::panel::ToolAction),
    Shelf(crate::shelf::panel::ShelfAction),
    Time(crate::screentime::panel::TimeAction),
    MyTools(crate::mytools::panel::MyToolsAction),
    Ignition(crate::ignition::panel::IgnitionAction),
    Claude(crate::claude::panel::ClaudeAction),
    /// Opens an assistant from the AI tab.
    Ai(usize),
    /// One of the places the empty Music tab offers.
    Listen(usize),
    /// Show the Music tab's player with this app id, chosen in the tab.
    MusicPlayer(String),
    /// The music panel's volume bar (a drag region).
    VolumeBar,
    /// Set the speaker volume (0..=1), from the volume bar.
    SetVolume(f32),
    /// Mute or unmute the speakers, from the volume bar's icon.
    ToggleMute,
}

/// A clickable rectangle (DIPs, relative to the island content) and what it does.
#[derive(Clone, Debug, PartialEq)]
pub struct HitRegion {
    pub rect: RectF,
    pub action: Action,
    /// The region can start a drag (clipboard drag-out).
    pub drag: bool,
}

/// What a drag on a `drag` region reports at fraction `f` across it;
/// `done` on release. A seek bar previews while moving and seeks on release.
pub fn drag_action(base: &Action, f: f32, done: bool) -> Action {
    use crate::controls::panel::CtlAction;
    match base {
        Action::VolumeBar => Action::SetVolume(f),
        Action::Ctl(CtlAction::Slider(s)) => Action::Ctl(CtlAction::Slide(*s, f, done)),
        _ if done => Action::Music(crate::music::MusicAction::Seek(f)),
        _ => Action::SeekPreview(f),
    }
}

/// What holding and moving a region does instead of its click: dragging
/// something out of the island.
pub fn drag_out(a: &Action) -> Option<Action> {
    use crate::clipboard::panel::ClipAction;
    use crate::shelf::panel::ShelfAction;
    match a {
        Action::Clip(ClipAction::Copy(id)) => Some(Action::Clip(ClipAction::DragStart(*id))),
        Action::Shelf(ShelfAction::Show(path)) => Some(Action::Shelf(ShelfAction::Drag(path.clone()))),
        Action::Shelf(ShelfAction::All) => Some(Action::Shelf(ShelfAction::DragAll)),
        _ => None,
    }
}

/// The region under a point; the last drawn (topmost) wins.
pub fn hit_test(regions: &[HitRegion], x: f32, y: f32) -> Option<&HitRegion> {
    regions.iter().rev().find(|r| r.rect.contains(x, y))
}

/// How long a hover takes to show fully.
pub const HOVER_MS: u64 = 140;

/// What the pointer at (x, y) lights up in `area`: something to click. Not
/// a slider or seek bar (they show their own state) and not a region that
/// covers much of the area (it would wash it all out).
pub fn hover_region(regions: &[HitRegion], x: f32, y: f32, area: RectF) -> Option<RectF> {
    let h = hit_test(regions, x, y)?;
    let slider = h.drag && drag_out(&h.action).is_none();
    let big = h.rect.w * h.rect.h > area.w * area.h * 0.3;
    (!slider && !big).then_some(h.rect)
}

/// How strongly a hover shows `age_ms` after it began, 0..=1: quick at
/// first, then settling.
pub fn hover_strength(age_ms: u64) -> f32 {
    let t = (age_ms as f32 / HOVER_MS as f32).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Corners for a hover: round for small square buttons, else soft corners.
pub fn hover_radius(r: RectF) -> f32 {
    if r.w <= r.h * 1.25 && r.h <= 44.0 { r.w.min(r.h) / 2.0 } else { (r.h / 2.0).min(10.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hover_lights_buttons_but_not_sliders_or_whole_areas() {
        use crate::controls::panel::{CtlAction, Slider};
        let area = RectF { x: 0.0, y: 0.0, w: 500.0, h: 200.0 };
        let button = HitRegion { rect: RectF { x: 10.0, y: 10.0, w: 28.0, h: 28.0 }, action: Action::Update, drag: false };
        let slider = HitRegion { rect: RectF { x: 50.0, y: 10.0, w: 200.0, h: 16.0 }, action: Action::Ctl(CtlAction::Slider(Slider::Volume)), drag: true };
        let clip = HitRegion { rect: RectF { x: 10.0, y: 60.0, w: 200.0, h: 30.0 }, action: Action::Clip(crate::clipboard::panel::ClipAction::Copy(1)), drag: true };
        let whole = HitRegion { rect: area, action: Action::Update, drag: false };
        let regions = [whole, button.clone(), slider, clip.clone()];
        assert_eq!(hover_region(&regions, 20.0, 20.0, area), Some(button.rect));
        assert_eq!(hover_region(&regions, 60.0, 15.0, area), None, "a slider");
        assert_eq!(hover_region(&regions, 20.0, 70.0, area), Some(clip.rect), "dragged out, but clicked too");
        assert_eq!(hover_region(&regions, 400.0, 150.0, area), None, "the whole area");
    }

    #[test]
    fn a_hover_eases_in_and_rounds_like_its_button() {
        assert_eq!(hover_strength(0), 0.0);
        assert!(hover_strength(HOVER_MS / 2) > 0.5, "quick at first");
        assert_eq!(hover_strength(HOVER_MS * 3), 1.0);
        assert_eq!(hover_radius(RectF { x: 0.0, y: 0.0, w: 28.0, h: 28.0 }), 14.0);
        assert_eq!(hover_radius(RectF { x: 0.0, y: 0.0, w: 200.0, h: 38.0 }), 10.0);
    }
    use crate::layout::RectF;
    use crate::panels::PanelId;

    #[test]
    fn dragging_the_music_volume_bar_sets_the_volume_not_a_seek() {
        assert_eq!(drag_action(&Action::VolumeBar, 0.4, false), Action::SetVolume(0.4));
        assert_eq!(drag_action(&Action::VolumeBar, 0.7, true), Action::SetVolume(0.7));
    }

    fn region(x: f32, id: PanelId) -> HitRegion {
        HitRegion { rect: RectF { x, y: 0.0, w: 10.0, h: 10.0 }, action: Action::SelectTab(id), drag: false }
    }

    #[test]
    fn hit_test_last_drawn_wins_and_misses_return_none() {
        let regions = [region(0.0, PanelId::Music), region(5.0, PanelId::Clipboard)];
        assert_eq!(hit_test(&regions, 7.0, 5.0).unwrap().action, Action::SelectTab(PanelId::Clipboard));
        assert_eq!(hit_test(&regions, 2.0, 5.0).unwrap().action, Action::SelectTab(PanelId::Music));
        assert!(hit_test(&regions, 50.0, 5.0).is_none());
    }

    #[test]
    fn dragging_a_control_slider_reports_that_slider_not_a_seek() {
        use crate::controls::panel::{CtlAction, Slider};
        let vol = Action::Ctl(CtlAction::Slider(Slider::Volume));
        assert_eq!(drag_action(&vol, 0.4, false), Action::Ctl(CtlAction::Slide(Slider::Volume, 0.4, false)));
        assert_eq!(drag_action(&vol, 0.7, true), Action::Ctl(CtlAction::Slide(Slider::Volume, 0.7, true)));
        let seek = Action::Music(crate::music::MusicAction::Seek(0.0));
        assert_eq!(drag_action(&seek, 0.3, false), Action::SeekPreview(0.3));
        assert_eq!(drag_action(&seek, 0.3, true), Action::Music(crate::music::MusicAction::Seek(0.3)));
    }
}
