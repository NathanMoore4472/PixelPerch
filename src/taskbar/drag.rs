//! Dragging app buttons, and tray icons, along the dock to put them in
//! another order. The others make way as the pointer passes them. Pinned
//! apps and tray icons keep their new order for good; the rest, until they
//! close. A tray icon dragged from "^" onto the dock stays there, and one
//! dragged from the dock onto "^" or well off the dock goes under it: the
//! dock's count of tray icons follows.

use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXDRAG};

use super::Host;
use super::bar::BarHit;
use super::tray::order_key;
use crate::layout::{RectF, RectI};

/// A button held down, and dragged once the pointer has moved enough.
pub(super) struct Press {
    /// The dock (index), the app's group key, and where it was pressed (px).
    bar: usize,
    key: String,
    at: (i32, i32),
    dragging: bool,
    /// A tray icon, `key` its order key.
    tray: bool,
}

/// The button a pointer at `pos` (along the dock) is on, the ends reaching
/// to infinity.
pub fn slot_at(cells: &[RectF], pos: f32, vertical: bool) -> Option<usize> {
    let end = |r: &RectF| if vertical { r.y + r.h } else { r.x + r.w };
    let last = cells.len().checked_sub(1)?;
    Some(cells.iter().position(|r| pos < end(r)).unwrap_or(last))
}

/// The tray order after icon `from` is dragged to `to`, on the dock or (`in_more`)
/// in the "^" flyout: the dock's icons, then the flyout's, then those of apps
/// not running now, as `before` had them.
pub fn tray_order_after(dock: &[String], more: &[String], before: &[String], in_more: bool, from: usize, to: usize) -> Vec<String> {
    let (dock, more) = if in_more { (dock.to_vec(), moved(more, from, to)) } else { (moved(dock, from, to), more.to_vec()) };
    let mut all = [dock, more].concat();
    let away: Vec<String> = before.iter().filter(|k| !all.contains(k)).cloned().collect();
    all.extend(away);
    all
}

/// A tray icon crossing between the dock and "^".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Across {
    /// The flyout's icon `from`, onto the dock before its icon `to`.
    ToDock { from: usize, to: usize },
    /// The dock's icon `from`, to the front of "^".
    ToMore { from: usize },
}

/// The tray order and the dock's count of icons after one crosses: the
/// dock's icons, then the flyout's, then those of apps not running now.
/// `counted`: how many of the dock's icons count (microphone and location
/// in use don't). `None` when the dock would keep none: a count of 0 means
/// "as Windows chose".
pub fn tray_across(dock: &[String], more: &[String], before: &[String], counted: usize, how: Across) -> Option<(Vec<String>, u32)> {
    let (mut dock, mut more) = (dock.to_vec(), more.to_vec());
    let count = match how {
        Across::ToDock { from, to } if from < more.len() => {
            let key = more.remove(from);
            dock.insert(to.min(dock.len()), key);
            counted + 1
        }
        Across::ToMore { from } if from < dock.len() && counted >= 2 => {
            more.insert(0, dock.remove(from));
            counted - 1
        }
        _ => return None,
    };
    let mut all = [dock, more].concat();
    let away: Vec<String> = before.iter().filter(|k| !all.contains(k)).cloned().collect();
    all.extend(away);
    Some((all, u32::try_from(count).ok()?))
}

/// Where among the dock's tray `cells` an icon dropped at `pos` (along the
/// dock) goes: before the first one whose middle is past it.
pub fn insert_at(cells: &[RectF], pos: f32, vertical: bool) -> usize {
    let mid = |r: &RectF| if vertical { r.y + r.h / 2.0 } else { r.x + r.w / 2.0 };
    cells.iter().take_while(|r| mid(r) < pos).count()
}

/// The pointer is well off `dock` (more than its thickness away): an icon
/// let go there leaves it. Just past its edge is still a drag along it.
pub fn far_off(dock: RectI, x: i32, y: i32) -> bool {
    let t = (dock.right - dock.left).min(dock.bottom - dock.top);
    x < dock.left - t || x >= dock.right + t || y < dock.top - t || y >= dock.bottom + t
}

/// A press on an icon in the "^" flyout: which, where (px), and whether it
/// is being dragged.
#[derive(Clone, Copy)]
pub(super) struct FlyoutPress {
    icon: usize,
    at: (i32, i32),
    dragging: bool,
}

/// `list` with the item at `from` moved to `to`.
pub fn moved<T: Clone>(list: &[T], from: usize, to: usize) -> Vec<T> {
    let mut v = list.to_vec();
    if from < v.len() && to < v.len() {
        let item = v.remove(from);
        v.insert(to, item);
    }
    v
}

impl Host {
    /// The button went down on the "^" flyout's icon `icon`, at `at` (px).
    pub(super) fn flyout_press(&mut self, icon: Option<usize>, at: (i32, i32)) {
        self.flyout_press = icon.map(|icon| FlyoutPress { icon, at, dragging: false });
    }

    /// The pointer moved in the "^" flyout with the button down, over icon
    /// `over`; whether a drag is on.
    pub(super) fn flyout_drag(&mut self, hwnd: windows::Win32::Foundation::HWND, at: (i32, i32), over: Option<usize>) -> bool {
        let far = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4) * 2;
        let Some(mut p) = self.flyout_press else { return false };
        if !p.dragging {
            if (at.0 - p.at.0).abs().max((at.1 - p.at.1).abs()) < far {
                return false;
            }
            p.dragging = true;
            unsafe {
                SetCapture(hwnd);
            }
            self.tip.hide();
        }
        if let Some(to) = over.filter(|to| *to != p.icon) {
            self.move_tray_icon(true, p.icon, to);
            p.icon = to;
        }
        self.flyout_press = Some(p);
        true
    }

    /// The button came up in the "^" flyout (`dropped`), or the drag was
    /// broken off; whether it ends a drag (and so isn't a click). Let go on
    /// the dock, the icon goes there.
    pub(super) fn flyout_release(&mut self, dropped: bool) -> bool {
        let Some(p) = self.flyout_press.take().filter(|p| p.dragging) else { return false };
        unsafe {
            let _ = ReleaseCapture();
        }
        let onto = if dropped { self.tray_drop_slot() } else { None };
        if !onto.is_some_and(|to| self.tray_across(Across::ToDock { from: p.icon, to })) {
            self.save_tray_order();
        }
        true
    }

    pub(super) fn save_tray_order(&self) {
        self.save("tray_order", &crate::settings::edit::toml_array(&self.cfg.tray_order));
    }

    pub(super) fn on_press(&mut self, i: usize, x: i32, y: i32) {
        self.press = match self.bars[i].hit(x, y) {
            Some(BarHit::Task(g)) => self.bar_groups(i).get(g).map(|g| Press { bar: i, key: g.key.clone(), at: (x, y), dragging: false, tray: false }),
            Some(BarHit::Tray(k)) => self.tray_view.shown.get(k).map(|ic| Press { bar: i, key: order_key(ic), at: (x, y), dragging: false, tray: true }),
            _ => None,
        };
    }

    /// The pointer moved with the button down; whether a drag is on.
    pub(super) fn on_drag(&mut self, i: usize, x: i32, y: i32) -> bool {
        let far = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4) * 2;
        let Some(p) = self.press.as_mut().filter(|p| p.bar == i) else { return false };
        if !p.dragging {
            if (x - p.at.0).abs().max((y - p.at.1).abs()) < far {
                return false;
            }
            p.dragging = true;
            let hwnd = self.bars[i].hwnd;
            unsafe {
                SetCapture(hwnd);
            }
            self.tip.hide();
            self.close_peek();
        }
        self.drag_to(i, x, y);
        true
    }

    fn drag_to(&mut self, i: usize, x: i32, y: i32) {
        let Some((key, tray)) = self.press.as_ref().map(|p| (p.key.clone(), p.tray)) else { return };
        let vertical = self.side.is_vertical();
        let pos = if vertical { y } else { x } as f32 / self.bars[i].monitor.scale;
        if tray {
            return self.drag_tray_to(i, &key, pos, vertical);
        }
        let groups = self.bar_groups(i);
        let Some(to) = slot_at(&self.bars[i].parts.tasks, pos, vertical) else { return };
        let Some(from) = groups.iter().position(|g| g.key == key) else { return };
        let Some(target) = groups.get(to).filter(|_| to != from).cloned() else { return };
        match (groups[from].pin, target.pin) {
            (Some(a), Some(b)) => {
                let list = self.cfg.pinned.clone().unwrap_or_default();
                self.cfg.pinned = Some(moved(&list, a, b));
                // Pins without an app of their own are told apart by place.
                if groups.iter().any(|g| g.key.starts_with("pin:")) {
                    self.icons.clear();
                }
                self.load_pins();
            }
            (None, None) => self.tasks.move_group(&key, &target.key),
            // Pinned apps stay in front of the rest.
            _ => return,
        }
        self.redraw_all();
        self.set_hover(i, Some(BarHit::Task(to)));
    }

    fn drag_tray_to(&mut self, i: usize, key: &str, pos: f32, vertical: bool) {
        let Some(to) = slot_at(&self.bars[i].parts.tray, pos, vertical) else { return };
        let Some(from) = self.tray_view.shown.iter().position(|ic| order_key(ic) == key) else { return };
        if from == to {
            return;
        }
        self.move_tray_icon(false, from, to);
        self.redraw(i);
        self.set_hover(i, Some(BarHit::Tray(to)));
    }

    /// The button came up (`dropped`), or the drag was broken off. Whether
    /// it ends a drag (and so isn't a click). A tray icon let go on "^" or
    /// well off the dock goes under "^".
    pub(super) fn end_press(&mut self, dropped: bool) -> bool {
        let Some(p) = self.press.take().filter(|p| p.dragging) else { return false };
        unsafe {
            let _ = ReleaseCapture();
        }
        if p.tray {
            let from = self.tray_view.shown.iter().position(|ic| order_key(ic) == p.key);
            let off = dropped && self.tray_leaves_dock(p.bar);
            if !(off && from.is_some_and(|from| self.tray_across(Across::ToMore { from }))) {
                self.save_tray_order();
            }
            return true;
        }
        if self.tasks.groups().iter().any(|g| g.key == p.key && g.pin.is_some())
            && let Some(list) = self.cfg.pinned.clone()
        {
            self.save("pinned", &crate::settings::edit::toml_array(&list));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn an_icon_dragged_onto_the_dock_stays_there_and_the_count_grows() {
        let (dock, more, before) = (keys(&["a", "b"]), keys(&["c", "d", "e"]), keys(&["e", "gone", "a"]));
        let (order, count) = tray_across(&dock, &more, &before, 2, Across::ToDock { from: 1, to: 1 }).unwrap();
        assert_eq!(order, keys(&["a", "d", "b", "c", "e", "gone"]));
        assert_eq!(count, 3);
        // Past the last icon, or onto an empty tray.
        assert_eq!(tray_across(&dock, &more, &[], 2, Across::ToDock { from: 0, to: 9 }).unwrap().0, keys(&["a", "b", "c", "d", "e"]));
        assert_eq!(tray_across(&[], &more, &[], 0, Across::ToDock { from: 2, to: 0 }).unwrap(), (keys(&["e", "c", "d"]), 1));
        assert_eq!(tray_across(&dock, &more, &[], 2, Across::ToDock { from: 3, to: 0 }), None, "no such icon");
    }

    #[test]
    fn an_icon_dragged_off_the_dock_goes_first_under_the_arrow_but_one_always_stays() {
        let (dock, more) = (keys(&["mic", "a", "b"]), keys(&["c"]));
        // The microphone sign doesn't count: two icons count here.
        let (order, count) = tray_across(&dock, &more, &[], 2, Across::ToMore { from: 2 }).unwrap();
        assert_eq!(order, keys(&["mic", "a", "b", "c"]));
        assert_eq!(count, 1);
        assert_eq!(tray_across(&dock, &more, &[], 2, Across::ToMore { from: 1 }).unwrap().0, keys(&["mic", "b", "a", "c"]));
        // A count of 0 would hand the choice back to Windows.
        assert_eq!(tray_across(&keys(&["a"]), &more, &[], 1, Across::ToMore { from: 0 }), None);
    }

    #[test]
    fn a_dropped_icon_goes_before_the_first_one_past_the_pointer() {
        let cells: Vec<RectF> = (0..3).map(|k| RectF { x: 100.0 + 30.0 * k as f32, y: 0.0, w: 30.0, h: 48.0 }).collect();
        assert_eq!(insert_at(&cells, 10.0, false), 0, "left of the tray");
        assert_eq!(insert_at(&cells, 120.0, false), 1, "right half of the first");
        assert_eq!(insert_at(&cells, 131.0, false), 1, "left half of the second");
        assert_eq!(insert_at(&cells, 500.0, false), 3, "past the last");
        assert_eq!(insert_at(&[], 50.0, false), 0);
        // A dock on the side goes by height: these all have their middle at 24.
        assert_eq!(insert_at(&cells, 20.0, true), 0);
        assert_eq!(insert_at(&cells, 30.0, true), 3);
    }

    #[test]
    fn only_a_pointer_well_off_the_dock_takes_an_icon_off_it() {
        let dock = RectI { left: 600, top: 1020, right: 1320, bottom: 1068 };
        assert!(!far_off(dock, 1000, 1040), "on it");
        assert!(!far_off(dock, 1000, 1000), "just above it");
        assert!(far_off(dock, 1000, 960), "well above it");
        assert!(far_off(dock, 1400, 1040), "past its end");
    }

    #[test]
    fn the_pointer_is_always_over_some_button() {
        let cells: Vec<RectF> = (0..3).map(|i| RectF { x: 0.0, y: 50.0 + 36.0 * i as f32, w: 36.0, h: 36.0 }).collect();
        assert_eq!(slot_at(&cells, 0.0, true), Some(0));
        assert_eq!(slot_at(&cells, 100.0, true), Some(1));
        assert_eq!(slot_at(&cells, 900.0, true), Some(2));
        assert_eq!(slot_at(&[], 10.0, true), None);
    }

    #[test]
    fn a_tray_drag_keeps_the_order_of_the_other_place_and_of_apps_not_running() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (dock, more, before) = (v(&["a", "b"]), v(&["c", "d", "e"]), v(&["gone", "a", "b", "c", "d", "e"]));
        // In the "^" flyout: e goes first there.
        assert_eq!(tray_order_after(&dock, &more, &before, true, 2, 0), v(&["a", "b", "e", "c", "d", "gone"]));
        // On the dock.
        assert_eq!(tray_order_after(&dock, &more, &before, false, 0, 1), v(&["b", "a", "c", "d", "e", "gone"]));
    }

    #[test]
    fn the_others_make_way() {
        assert_eq!(moved(&["a", "b", "c", "d"], 0, 2), ["b", "c", "a", "d"]);
        assert_eq!(moved(&["a", "b", "c", "d"], 3, 1), ["a", "d", "b", "c"]);
        assert_eq!(moved(&["a"], 0, 4), ["a"]);
    }
}
