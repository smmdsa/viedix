//! The view of the timeline, and the arithmetic behind it.
//!
//! # The view is not the document
//!
//! Zoom, scroll, and the playhead live here. **None of them is a change to the
//! project**, so none of them sends a command. A user who drags the playhead and
//! then hits undo must not see the playhead move back.
//!
//! # The arithmetic stays in integers
//!
//! Every position on screen comes from `Ticks` through an integer division. No
//! `f64` time value reaches a pixel. The conversion to `f32` happens once, at the
//! last step, because `egui` draws in `f32` screen coordinates.
//!
//! A float here would drift the same way it drifts in a document, and the drift
//! would show as a cut that lands one frame off what the user saw.

use vedit_core::{TICKS_PER_SECOND, Ticks};

/// The closest zoom. One pixel covers 9 ticks, which is 10000 pixels a second.
pub const MIN_TICKS_PER_PIXEL: i64 = 9;
/// The widest zoom. One pixel covers a whole second.
pub const MAX_TICKS_PER_PIXEL: i64 = TICKS_PER_SECOND;
/// The zoom the editor opens at. 100 pixels to a second.
pub const DEFAULT_TICKS_PER_PIXEL: i64 = TICKS_PER_SECOND / 100;

/// A label must not sit closer than this to the one before it.
const MIN_LABEL_SPACING_PX: i64 = 90;

/// The steps a ruler is allowed to use, in ticks.
///
/// Every one divides the base exactly, so a label never lands between seconds.
const RULER_STEPS: [i64; 11] = [
    TICKS_PER_SECOND,        // 1 s
    TICKS_PER_SECOND * 2,    // 2 s
    TICKS_PER_SECOND * 5,    // 5 s
    TICKS_PER_SECOND * 10,   // 10 s
    TICKS_PER_SECOND * 15,   // 15 s
    TICKS_PER_SECOND * 30,   // 30 s
    TICKS_PER_SECOND * 60,   // 1 min
    TICKS_PER_SECOND * 120,  // 2 min
    TICKS_PER_SECOND * 300,  // 5 min
    TICKS_PER_SECOND * 600,  // 10 min
    TICKS_PER_SECOND * 1800, // 30 min
];

/// Where the user is looking, and where the playhead sits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TimelineView {
    ticks_per_pixel: i64,
    scroll: Ticks,
    playhead: Ticks,
}

impl Default for TimelineView {
    fn default() -> Self {
        Self {
            ticks_per_pixel: DEFAULT_TICKS_PER_PIXEL,
            scroll: Ticks::ZERO,
            playhead: Ticks::ZERO,
        }
    }
}

impl TimelineView {
    /// How many ticks one pixel covers.
    #[must_use]
    pub const fn ticks_per_pixel(self) -> i64 {
        self.ticks_per_pixel
    }

    /// The tick at the left edge of the lane.
    #[must_use]
    pub const fn scroll(self) -> Ticks {
        self.scroll
    }

    /// Where the playhead sits.
    #[must_use]
    pub const fn playhead(self) -> Ticks {
        self.playhead
    }

    /// Move the playhead. It never goes before the start of the timeline.
    pub const fn set_playhead(&mut self, at: Ticks) {
        self.playhead = if at.0 < 0 { Ticks::ZERO } else { at };
    }

    /// The pixel column of a tick, counted from the left edge of the lane.
    #[must_use]
    pub const fn x_of(self, at: Ticks) -> i64 {
        (at.0 - self.scroll.0) / self.ticks_per_pixel
    }

    /// The tick under a pixel column.
    #[must_use]
    pub const fn tick_at(self, x: i64) -> Ticks {
        Ticks(self.scroll.0 + x * self.ticks_per_pixel)
    }

    /// Zoom in or out, and keep the tick under `anchor_x` where it is.
    ///
    /// 🔑 **The anchor is what makes a zoom feel right.** Without it the picture
    /// slides away from the cursor and the user chases it.
    ///
    /// `steps` above zero zooms in. Each step changes the zoom by a quarter.
    pub fn zoom(&mut self, steps: i32, anchor_x: i64) {
        let anchor_tick = self.tick_at(anchor_x);
        let mut next = self.ticks_per_pixel;
        for _ in 0..steps.abs() {
            next = if steps > 0 {
                (next * 4 / 5).max(MIN_TICKS_PER_PIXEL)
            } else {
                (next * 5 / 4).min(MAX_TICKS_PER_PIXEL)
            };
            // Integer division can stall a small value. Push it by one tick.
            if next == self.ticks_per_pixel {
                next = if steps > 0 { next - 1 } else { next + 1 };
            }
            next = next.clamp(MIN_TICKS_PER_PIXEL, MAX_TICKS_PER_PIXEL);
        }
        self.ticks_per_pixel = next;
        // Put the anchor back where the user was pointing.
        self.scroll = Ticks(anchor_tick.0 - anchor_x * self.ticks_per_pixel);
        self.clamp_scroll();
    }

    /// Set the zoom so a whole duration fits in a width, and go to the start.
    ///
    /// 🔑 **A timeline that opens on the first eleven seconds of a two minute
    /// project reads as broken.** The first thing a user must see is the shape
    /// of the whole edit.
    pub fn fit(&mut self, duration: Ticks, width_px: i64) {
        let width = width_px.max(1);
        let span = duration.0.max(TICKS_PER_SECOND);
        // A little air on the right, so the last clip does not touch the edge.
        let wanted = (span + span / 20) / width;
        self.ticks_per_pixel = wanted.clamp(MIN_TICKS_PER_PIXEL, MAX_TICKS_PER_PIXEL);
        self.scroll = Ticks::ZERO;
    }

    /// Slide the view sideways by a number of pixels.
    pub fn pan(&mut self, pixels: i64) {
        self.scroll = Ticks(self.scroll.0 + pixels * self.ticks_per_pixel);
        self.clamp_scroll();
    }

    /// The view never scrolls before the start of the timeline.
    const fn clamp_scroll(&mut self) {
        if self.scroll.0 < 0 {
            self.scroll = Ticks::ZERO;
        }
    }

    /// The step the ruler uses at this zoom.
    ///
    /// It is the smallest step from [`RULER_STEPS`] whose labels stay at least
    /// [`MIN_LABEL_SPACING_PX`] apart. The widest step comes back when none fits,
    /// because a crowded ruler is worse than a sparse one.
    #[must_use]
    pub const fn ruler_step(self) -> i64 {
        let mut index = 0;
        while index < RULER_STEPS.len() {
            if RULER_STEPS[index] / self.ticks_per_pixel >= MIN_LABEL_SPACING_PX {
                return RULER_STEPS[index];
            }
            index += 1;
        }
        RULER_STEPS[RULER_STEPS.len() - 1]
    }

    /// The first ruler mark at or after the left edge.
    #[must_use]
    pub const fn first_mark(self) -> Ticks {
        let step = self.ruler_step();
        // Round the left edge up to the next step. `scroll` is never negative,
        // because `clamp_scroll` holds it at or above zero, so this stays exact.
        // `i64::div_ceil` is not a const fn yet, and this is the same sum.
        Ticks((self.scroll.0 + step - 1) / step * step)
    }
}

/// A ruler label, as `m:ss` or `h:mm:ss`.
///
/// The text comes from whole seconds. A ruler step is never shorter than one
/// second, so no label needs a fraction.
#[must_use]
pub fn label_of(at: Ticks) -> String {
    let total = at.0 / TICKS_PER_SECOND;
    let (sign, total) = if total < 0 {
        ("-", -total)
    } else {
        ("", total)
    };
    let (hours, minutes, seconds) = (total / 3600, (total / 60) % 60, total % 60);
    if hours > 0 {
        format!("{sign}{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{sign}{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tick_and_a_pixel_round_trip_within_one_pixel() {
        let view = TimelineView::default();
        for second in 0..120 {
            let at = Ticks::from_secs(second);
            let x = view.x_of(at);
            let back = view.tick_at(x);
            let drift = (back.0 - at.0).abs();
            assert!(
                drift < view.ticks_per_pixel(),
                "second {second} moved by {drift} ticks, which is more than one pixel"
            );
        }
    }

    #[test]
    fn the_left_edge_is_pixel_zero_at_every_zoom() {
        let mut view = TimelineView::default();
        for _ in 0..30 {
            assert_eq!(view.x_of(view.scroll()), 0);
            view.zoom(1, 0);
        }
    }

    /// 🔑 The zoom must not slide the picture away from the cursor.
    #[test]
    fn a_zoom_keeps_the_tick_under_the_cursor() {
        for anchor in [0_i64, 1, 250, 640, 1919] {
            let mut view = TimelineView::default();
            view.pan(500);
            for step in [1_i32, 1, 1, -1, -1, 1, -1, -1, -1] {
                let before = view.tick_at(anchor);
                view.zoom(step, anchor);
                let after = view.tick_at(anchor);
                let drift = (after.0 - before.0).abs();
                assert!(
                    drift <= view.ticks_per_pixel(),
                    "the view slid {drift} ticks under the cursor at x={anchor}"
                );
            }
        }
    }

    #[test]
    fn the_zoom_stops_at_both_ends() {
        let mut view = TimelineView::default();
        view.zoom(500, 0);
        assert_eq!(view.ticks_per_pixel(), MIN_TICKS_PER_PIXEL);
        view.zoom(-500, 0);
        assert_eq!(view.ticks_per_pixel(), MAX_TICKS_PER_PIXEL);
    }

    /// The `Done when` of TASK-0203: the labels stay correct at every zoom.
    #[test]
    fn ruler_labels_never_crowd_at_any_zoom_in_the_range() {
        let mut view = TimelineView::default();
        view.zoom(500, 0); // all the way in
        for _ in 0..200 {
            let step = view.ruler_step();
            let spacing = step / view.ticks_per_pixel();
            assert!(
                spacing >= MIN_LABEL_SPACING_PX || step == RULER_STEPS[RULER_STEPS.len() - 1],
                "at {} ticks per pixel the labels sit {spacing} px apart",
                view.ticks_per_pixel()
            );
            assert!(
                step % TICKS_PER_SECOND == 0,
                "a ruler step must land on a whole second"
            );
            view.zoom(-1, 0);
        }
    }

    #[test]
    fn the_ruler_reads_one_second_when_zoomed_in_and_minutes_when_zoomed_out() {
        let mut close = TimelineView::default();
        close.zoom(500, 0);
        assert_eq!(
            close.ruler_step(),
            TICKS_PER_SECOND,
            "1 s at the closest zoom"
        );

        let mut far = TimelineView::default();
        far.zoom(-500, 0);
        assert_eq!(
            far.ruler_step(),
            TICKS_PER_SECOND * 120,
            "2 min at the widest zoom"
        );
    }

    #[test]
    fn the_first_mark_lands_on_a_step_at_or_after_the_left_edge() {
        let mut view = TimelineView::default();
        view.pan(137);
        let first = view.first_mark();
        let step = view.ruler_step();
        assert!(first.0 >= view.scroll().0, "the first mark is off screen");
        assert_eq!(first.0 % step, 0, "the first mark is not on a step");
        assert!(
            first.0 - view.scroll().0 < step,
            "the ruler skipped a mark at the left edge"
        );
    }

    #[test]
    fn a_fit_shows_the_whole_project_and_starts_at_zero() {
        for (minutes, width) in [(2_i64, 1180_i64), (10, 800), (1, 1920)] {
            let duration = Ticks::from_secs(minutes * 60);
            let mut view = TimelineView::default();
            view.pan(9_000);
            view.fit(duration, width);

            assert_eq!(
                view.scroll(),
                Ticks::ZERO,
                "a fit must go back to the start"
            );
            let end_x = view.x_of(duration);
            assert!(
                end_x <= width,
                "{minutes} min does not fit: the end sits at {end_x} px of {width}"
            );
            assert!(
                end_x > width * 3 / 4,
                "{minutes} min wastes the lane: the end sits at {end_x} px of {width}"
            );
        }
    }

    #[test]
    fn a_fit_survives_an_empty_project_and_a_lane_with_no_width() {
        let mut view = TimelineView::default();
        view.fit(Ticks::ZERO, 0);
        assert!(view.ticks_per_pixel() >= MIN_TICKS_PER_PIXEL);
        assert!(view.ticks_per_pixel() <= MAX_TICKS_PER_PIXEL);
        assert_eq!(view.scroll(), Ticks::ZERO);
    }

    #[test]
    fn a_label_reads_as_a_clock() {
        assert_eq!(label_of(Ticks::ZERO), "0:00");
        assert_eq!(label_of(Ticks::from_secs(9)), "0:09");
        assert_eq!(label_of(Ticks::from_secs(75)), "1:15");
        assert_eq!(label_of(Ticks::from_secs(600)), "10:00");
        assert_eq!(label_of(Ticks::from_secs(3661)), "1:01:01");
        assert_eq!(label_of(Ticks::from_secs(-5)), "-0:05");
    }

    #[test]
    fn the_view_never_scrolls_or_seeks_before_the_start() {
        let mut view = TimelineView::default();
        view.pan(-10_000);
        assert_eq!(view.scroll(), Ticks::ZERO);
        view.set_playhead(Ticks(-42));
        assert_eq!(view.playhead(), Ticks::ZERO);
    }

    /// The playhead is view state. Nothing here may reach the document.
    #[test]
    fn the_view_carries_no_document_state() {
        let mut view = TimelineView::default();
        view.set_playhead(Ticks::from_secs(3));
        view.zoom(4, 100);
        view.pan(50);
        // The whole view is three integers. If this grows a document field, the
        // undo of a document change would fight the scroll position.
        assert_eq!(size_of::<TimelineView>(), 3 * size_of::<i64>());
    }
}
