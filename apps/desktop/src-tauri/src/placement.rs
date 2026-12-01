//! Multi-monitor placement for the floating widget.
//!
//! Pure geometry in physical pixels (the virtual-desktop coordinates Windows uses across
//! monitors), so it can be unit tested without a display. The window module feeds it the
//! monitors' work areas (screen minus taskbar) from Tauri.

/// A position in physical pixels on the virtual desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// A size in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}

impl Rect {
    fn left(&self) -> i64 {
        i64::from(self.origin.x)
    }

    fn top(&self) -> i64 {
        i64::from(self.origin.y)
    }

    fn right(&self) -> i64 {
        self.left() + i64::from(self.size.width)
    }

    fn bottom(&self) -> i64 {
        self.top() + i64::from(self.size.height)
    }

    /// Area of the overlap with `other`, 0 if they do not overlap.
    fn intersection_area(&self, other: &Rect) -> i64 {
        let width = self.right().min(other.right()) - self.left().max(other.left());
        let height = self.bottom().min(other.bottom()) - self.top().max(other.top());
        if width <= 0 || height <= 0 {
            0
        } else {
            width * height
        }
    }
}

/// Decides where the widget should be shown.
///
/// - If `requested` (normally the saved position) overlaps a monitor's work area, the widget
///   stays on the monitor it overlaps most and is moved just enough to be fully visible there.
///   This also keeps an expanded widget on screen.
/// - If it overlaps no monitor (for example the monitor was disconnected) or nothing was saved,
///   the widget goes to the bottom-right corner of `primary`, inset by `margin`.
/// - Returns `None` when no monitor information is available; the caller then keeps the
///   position chosen by the OS.
pub fn resolve_widget_position(
    requested: Option<Point>,
    widget: Size,
    work_areas: &[Rect],
    primary: Option<Rect>,
    margin: u32,
) -> Option<Point> {
    let saved_area = requested.and_then(|origin| {
        let widget_rect = Rect {
            origin,
            size: widget,
        };
        work_areas
            .iter()
            .map(|area| (area, area.intersection_area(&widget_rect)))
            .filter(|(_, overlap)| *overlap > 0)
            .max_by_key(|(_, overlap)| *overlap)
            .map(|(area, _)| (origin, *area))
    });

    if let Some((origin, area)) = saved_area {
        return Some(clamp_into(origin, widget, &area));
    }

    let area = primary.or_else(|| work_areas.first().copied())?;
    let margin = i64::from(margin);
    let corner = Point {
        x: saturate(area.right() - i64::from(widget.width) - margin),
        y: saturate(area.bottom() - i64::from(widget.height) - margin),
    };
    Some(clamp_into(corner, widget, &area))
}

/// Moves `origin` so a `widget`-sized rectangle lies inside `area`. If the widget is larger
/// than the area, its top-left corner is aligned with the area's.
fn clamp_into(origin: Point, widget: Size, area: &Rect) -> Point {
    let clamp_axis = |value: i32, start: i64, end: i64, extent: u32| {
        let max_start = (end - i64::from(extent)).max(start);
        saturate(i64::from(value).clamp(start, max_start))
    };
    Point {
        x: clamp_axis(origin.x, area.left(), area.right(), widget.width),
        y: clamp_axis(origin.y, area.top(), area.bottom(), widget.height),
    }
}

fn saturate(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDGET: Size = Size {
        width: 300,
        height: 80,
    };
    const MARGIN: u32 = 20;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            origin: Point { x, y },
            size: Size { width, height },
        }
    }

    fn point(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    /// 1920x1080 primary with a 40 px taskbar, and a 2560x1440 monitor to its right.
    fn two_monitors() -> Vec<Rect> {
        vec![rect(0, 0, 1920, 1040), rect(1920, 0, 2560, 1400)]
    }

    #[test]
    fn keeps_a_saved_position_that_is_fully_visible() {
        let areas = two_monitors();
        let saved = point(100, 200);
        assert_eq!(
            resolve_widget_position(Some(saved), WIDGET, &areas, Some(areas[0]), MARGIN),
            Some(saved)
        );
    }

    #[test]
    fn keeps_a_saved_position_on_a_secondary_monitor() {
        let areas = two_monitors();
        let saved = point(3000, 900);
        assert_eq!(
            resolve_widget_position(Some(saved), WIDGET, &areas, Some(areas[0]), MARGIN),
            Some(saved)
        );
    }

    #[test]
    fn supports_monitors_left_of_and_above_the_primary() {
        // Secondary monitor at negative virtual-desktop coordinates.
        let areas = vec![rect(0, 0, 1920, 1040), rect(-1280, -200, 1280, 1024)];
        let saved = point(-1000, -100);
        assert_eq!(
            resolve_widget_position(Some(saved), WIDGET, &areas, Some(areas[0]), MARGIN),
            Some(saved)
        );
    }

    #[test]
    fn pulls_a_partially_off_screen_widget_back_onto_its_monitor() {
        let areas = two_monitors();
        // Overhangs the bottom of the primary's work area (into the taskbar).
        let saved = point(500, 1000);
        assert_eq!(
            resolve_widget_position(Some(saved), WIDGET, &areas, Some(areas[0]), MARGIN),
            Some(point(500, 1040 - 80))
        );
    }

    #[test]
    fn straddling_widget_moves_to_the_monitor_it_overlaps_most() {
        let areas = two_monitors();
        // 100 px on the primary, 200 px on the secondary.
        let saved = point(1820, 300);
        assert_eq!(
            resolve_widget_position(Some(saved), WIDGET, &areas, Some(areas[0]), MARGIN),
            Some(point(1920, 300))
        );
    }

    #[test]
    fn falls_back_to_the_primary_corner_when_the_saved_monitor_is_gone() {
        let primary = rect(0, 0, 1920, 1040);
        // Saved on a monitor that is no longer connected.
        let saved = point(3000, 900);
        assert_eq!(
            resolve_widget_position(Some(saved), WIDGET, &[primary], Some(primary), MARGIN),
            Some(point(1920 - 300 - 20, 1040 - 80 - 20))
        );
    }

    #[test]
    fn uses_the_primary_corner_without_a_saved_position() {
        let areas = two_monitors();
        assert_eq!(
            resolve_widget_position(None, WIDGET, &areas, Some(areas[1]), MARGIN),
            Some(point(1920 + 2560 - 300 - 20, 1400 - 80 - 20))
        );
    }

    #[test]
    fn uses_the_first_monitor_when_the_primary_is_unknown() {
        let areas = two_monitors();
        assert_eq!(
            resolve_widget_position(None, WIDGET, &areas, None, MARGIN),
            Some(point(1920 - 300 - 20, 1040 - 80 - 20))
        );
    }

    #[test]
    fn returns_none_without_monitor_information() {
        assert_eq!(
            resolve_widget_position(Some(point(1, 2)), WIDGET, &[], None, MARGIN),
            None
        );
    }

    #[test]
    fn widget_larger_than_the_monitor_is_aligned_to_its_top_left() {
        let tiny = rect(10, 20, 200, 50);
        assert_eq!(
            resolve_widget_position(Some(point(50, 30)), WIDGET, &[tiny], Some(tiny), MARGIN),
            Some(point(10, 20))
        );
    }

    #[test]
    fn extreme_coordinates_do_not_overflow() {
        let areas = two_monitors();
        let saved = point(i32::MAX, i32::MIN);
        assert_eq!(
            resolve_widget_position(Some(saved), WIDGET, &areas, Some(areas[0]), MARGIN),
            Some(point(1920 - 300 - 20, 1040 - 80 - 20))
        );
    }
}
