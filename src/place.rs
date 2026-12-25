//! Where the window goes, so that all of it can be seen. In points.

use eframe::egui::{Pos2, Rect, Vec2, vec2};

/// The size of the inside, and where the top left corner of the outside goes. `outer` and `inner`
/// are how it is now, `wanted` is the inside that would show everything, and `free` is the part of
/// the screen without the taskbar.
///
/// `inner` is empty for a window that opens. After that it is only moved for a side that grows, so
/// that it can stay partly off the screen if that is where someone put it.
pub fn fit(outer: Rect, inner: Vec2, wanted: Vec2, free: Rect) -> (Vec2, Pos2) {
    // The title bar and the edges.
    let frame = (outer.size() - inner).max(Vec2::ZERO);
    let highest = (free.height() - frame.y).max(100.0);
    let size = vec2(wanted.x, wanted.y.min(highest)).round();
    let new = size + frame;
    let mut place = outer.min;
    if new.x > outer.width() {
        place.x = place.x.min(free.right() - new.x).max(free.left());
    }
    if new.y > outer.height() {
        place.y = place.y.min(free.bottom() - new.y).max(free.top());
    }
    (size, place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    const FREE: Rect = Rect { min: Pos2::ZERO, max: pos2(1920.0, 1032.0) };
    const FRAME: Vec2 = vec2(16.0, 39.0);

    fn grow(at: Pos2, from: Vec2, to: Vec2) -> (Vec2, Pos2) {
        fit(Rect::from_min_size(at, from + FRAME), from, to, FREE)
    }

    #[test]
    fn a_window_that_grows_stays_above_the_taskbar() {
        let (small, list) = (vec2(440.0, 760.0), vec2(864.0, 962.0));
        let (size, place) = grow(pos2(740.0, 180.0), small, list);
        assert_eq!((size, place), (list, pos2(740.0, 31.0)));
        // Also at the right.
        assert_eq!(grow(pos2(1400.0, 10.0), small, list).1, pos2(1040.0, 10.0));
        // With room enough it stays where it is.
        assert_eq!(grow(pos2(100.0, 20.0), small, list).1, pos2(100.0, 20.0));
    }

    #[test]
    fn a_very_long_list_gets_the_whole_height_and_scrolls() {
        let (size, place) = grow(pos2(50.0, 200.0), vec2(864.0, 700.0), vec2(864.0, 3000.0));
        assert_eq!((size, place), (vec2(864.0, 993.0), pos2(50.0, 0.0)));
    }

    #[test]
    fn a_window_that_opens_is_moved_to_where_it_fits() {
        let size = vec2(440.0, 760.0);
        assert_eq!(grow(pos2(1700.0, 900.0), Vec2::ZERO, size), (size, pos2(1464.0, 233.0)));
    }

    #[test]
    fn a_window_that_does_not_grow_is_left_where_it_was_put() {
        let half_off = pos2(1700.0, 900.0);
        let size = vec2(440.0, 760.0);
        assert_eq!(grow(half_off, size, size), (size, half_off));
        assert_eq!(grow(half_off, size, vec2(440.0, 700.0)).1, half_off);
    }

    #[test]
    fn a_screen_to_the_left_has_its_own_edges() {
        let free = Rect { min: pos2(-1280.0, 200.0), max: pos2(0.0, 900.0) };
        let outer = Rect::from_min_size(pos2(-500.0, 250.0), vec2(456.0, 500.0));
        let (size, place) = fit(outer, vec2(440.0, 461.0), vec2(864.0, 800.0), free);
        assert_eq!((size, place), (vec2(864.0, 661.0), pos2(-880.0, 200.0)));
    }
}
