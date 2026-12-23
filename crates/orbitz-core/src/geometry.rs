use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point2D {
    pub x: f32,
    pub y: f32,
}

impl Point2D {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn distance_to(self, other: Self) -> f32 {
        let dx = other.x - self.x;
        let dy = other.y - self.y;
        (dx * dx + dy * dy).sqrt()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale_factor_x100: u32,
}

impl MonitorRect {
    pub fn scale_factor(self) -> f32 {
        (self.scale_factor_x100 as f32 / 100.0).max(1.0)
    }

    pub fn center(self) -> Point2D {
        Point2D::new(
            self.x as f32 + self.width as f32 * 0.5,
            self.y as f32 + self.height as f32 * 0.5,
        )
    }
}

impl Default for MonitorRect {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale_factor_x100: 100,
        }
    }
}

/// Computes `(distance, angle_rad)` relative to `center`, where `0.0` rad points
/// straight UP (12 o'clock) and increases clockwise in `[0, TAU)`.
pub fn polar_from_center(center: Point2D, cursor: Point2D) -> (f32, f32) {
    let dx = cursor.x - center.x;
    let dy = cursor.y - center.y;
    let dist = (dx * dx + dy * dy).sqrt();
    // Standard atan2(dy, dx) has 0 at 3 o'clock; adding PI/2 shifts 0 to 12 o'clock.
    let mut angle = dy.atan2(dx) + FRAC_PI_2;
    if angle < 0.0 {
        angle += TAU;
    }
    (dist, angle % TAU)
}

/// Maps a clockwise 12-o'clock-based angle `[0, TAU)` to sector index `0..count`.
/// Sector 0 is centered directly at 12 o'clock (0 deg).
pub fn sector_index(angle_clockwise_from_top: f32, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let slice_span = TAU / count as f32;
    let shifted = (angle_clockwise_from_top + slice_span * 0.5) % TAU;
    let idx = (shifted / slice_span).floor() as usize % count;
    Some(idx)
}

/// Returns `(start_rad, end_rad)` in standard canvas radians (0 = 3 o'clock, CW)
/// for sector `idx` out of `count`, where sector 0 is centered at 12 o'clock (`-PI/2`).
pub fn sector_arc_bounds_canvas(idx: usize, count: usize, gap_deg: f32) -> (f32, f32) {
    let span = TAU / count.max(1) as f32;
    let half_gap = gap_deg.to_radians() * 0.5;
    let center = -FRAC_PI_2 + idx as f32 * span;
    let start = center - span * 0.5 + half_gap;
    let end = center + span * 0.5 - half_gap;
    (start, end)
}

/// Clamps the radial wheel's visual center inside the monitor rect so it is never
/// clipped near screen edges or corners.
pub fn clamp_wheel_center(origin: Point2D, monitor: MonitorRect, half_extent: f32) -> Point2D {
    let min_x = monitor.x as f32 + half_extent;
    let max_x = (monitor.x + monitor.width) as f32 - half_extent;
    let min_y = monitor.y as f32 + half_extent;
    let max_y = (monitor.y + monitor.height) as f32 - half_extent;

    let x = if min_x <= max_x {
        origin.x.clamp(min_x, max_x)
    } else {
        monitor.center().x
    };
    let y = if min_y <= max_y {
        origin.y.clamp(min_y, max_y)
    } else {
        monitor.center().y
    };
    Point2D::new(x, y)
}

/// Returns the signed shortest angular delta `[-PI, PI]` from `from` to `to` (radians).
/// Prevents discontinuous 360° -> 0° spin-back on continuous orbital rings.
pub fn shortest_angle_diff(from: f32, to: f32) -> f32 {
    let mut diff = (to - from) % TAU;
    if diff > std::f32::consts::PI {
        diff -= TAU;
    } else if diff < -std::f32::consts::PI {
        diff += TAU;
    }
    diff
}

/// Snaps a stroke coordinate to integer or half-integer physical pixels depending
/// on stroke thickness parity, eliminating blurry anti-aliased crosshair lines.
pub fn snap_pixel_for_thickness(coord: f32, thickness: f32) -> f32 {
    let odd = (thickness.round() as i32).abs() % 2 == 1;
    if odd {
        coord.floor() + 0.5
    } else {
        coord.round()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polar_cardinal_directions() {
        let c = Point2D::new(100.0, 100.0);
        // Up -> 0 deg -> sector 0
        let (d, a) = polar_from_center(c, Point2D::new(100.0, 50.0));
        assert!((d - 50.0).abs() < 0.01);
        assert!(a.abs() < 0.01);
        assert_eq!(sector_index(a, 4), Some(0));

        // Right -> 90 deg -> sector 1
        let (_, a) = polar_from_center(c, Point2D::new(150.0, 100.0));
        assert_eq!(sector_index(a, 4), Some(1));

        // Down -> 180 deg -> sector 2
        let (_, a) = polar_from_center(c, Point2D::new(100.0, 150.0));
        assert_eq!(sector_index(a, 4), Some(2));

        // Left -> 270 deg -> sector 3
        let (_, a) = polar_from_center(c, Point2D::new(50.0, 100.0));
        assert_eq!(sector_index(a, 4), Some(3));
    }

    #[test]
    fn clamp_top_left_corner() {
        let mon = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale_factor_x100: 100,
        };
        let clamped = clamp_wheel_center(Point2D::new(10.0, 15.0), mon, 220.0);
        assert_eq!(clamped, Point2D::new(220.0, 220.0));
    }
}
