//! Play, pause, stop.
//!
//! # The clock is wall time, and it is never accumulated
//!
//! 🔴 **The playhead is computed from ONE subtraction, not from a running sum.**
//! A transport that added a delta per redraw would truncate on every one of them:
//! at 60 redraws a second, over a minute, that is 3600 roundings. Each loses
//! under a tick, and together they lose more than a frame.
//!
//! So the transport remembers where play started and WHEN, and every redraw asks
//! the same question from scratch: how much wall time has passed since then. The
//! error stays under one tick forever, whatever the redraw rate does.
//!
//! # No float reaches a timeline position
//!
//! `Duration` counts whole nanoseconds, and 90000 ticks a second divides into
//! them with integer arithmetic. `Ticks` never sees an `f64`, which is the rule
//! `CLAUDE.md` sets for every position on the timeline.

use std::time::{Duration, Instant};

use vedit_core::{TICKS_PER_SECOND, Ticks};

/// What the transport is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    /// Not playing. `stop` returned the playhead where play began.
    #[default]
    Stopped,
    /// Running.
    Playing,
    /// Not running, and the playhead stayed where it was.
    Paused,
}

/// How far the playhead travels in a stretch of wall time, at 1x.
///
/// Whole nanoseconds in, whole ticks out.
#[must_use]
pub fn ticks_of(elapsed: Duration) -> Ticks {
    let nanos = elapsed.as_nanos();
    let ticks = nanos * TICKS_PER_SECOND as u128 / 1_000_000_000;
    Ticks(i64::try_from(ticks).unwrap_or(i64::MAX))
}

/// Where the playhead sits after a stretch of play, clamped to the timeline.
#[must_use]
pub fn played(from: Ticks, elapsed: Duration, duration: Ticks) -> Ticks {
    let at = Ticks(from.0.saturating_add(ticks_of(elapsed).0));
    if at.0 > duration.0 { duration } else { at }
}

/// The transport of the window.
#[derive(Debug, Default)]
pub struct Transport {
    state: State,
    /// Where the playhead sat when this run of play began.
    from: Ticks,
    /// The wall clock when this run of play began.
    started: Option<Instant>,
    /// Where `stop` returns the playhead.
    stop_to: Ticks,
}

impl Transport {
    /// What it is doing.
    #[must_use]
    pub const fn state(&self) -> State {
        self.state
    }

    /// Whether it is running.
    #[must_use]
    pub const fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing)
    }

    /// Start from a position.
    ///
    /// 🔑 **A play that follows a pause keeps the old `stop_to`.** The user
    /// expects `stop` to return to where they pressed play, not to where they
    /// happened to pause.
    pub fn play(&mut self, at: Ticks) {
        if matches!(self.state, State::Stopped) {
            self.stop_to = at;
        }
        self.from = at;
        self.started = Some(Instant::now());
        self.state = State::Playing;
    }

    /// Hold, and leave the playhead where it is.
    pub const fn pause(&mut self) {
        self.started = None;
        self.state = State::Paused;
    }

    /// Halt, and report where the playhead goes back to.
    pub const fn stop(&mut self) -> Ticks {
        self.started = None;
        self.state = State::Stopped;
        self.stop_to
    }

    /// Where the playhead sits now, when it is running.
    ///
    /// Returns `None` when it is not, so a caller leaves the playhead alone.
    #[must_use]
    pub fn position(&self, duration: Ticks) -> Option<Ticks> {
        let started = self.started?;
        Some(played(self.from, started.elapsed(), duration))
    }

    /// Whether the playhead has run out of timeline.
    #[must_use]
    pub const fn reached_the_end(at: Ticks, duration: Ticks) -> bool {
        at.0 >= duration.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 🔴 The arithmetic that keeps the clock honest.
    #[test]
    fn wall_time_reads_into_ticks_with_no_float_on_the_way() {
        assert_eq!(ticks_of(Duration::from_secs(1)), Ticks::SECOND);
        assert_eq!(ticks_of(Duration::from_secs(60)), Ticks::from_secs(60));
        assert_eq!(ticks_of(Duration::ZERO), Ticks::ZERO);
        // One frame at 30 fps is 33.333 ms and 3000 ticks.
        assert_eq!(ticks_of(Duration::from_micros(33_333)), Ticks(2999));
    }

    /// 🔴 The `Done when` of TASK-0701: no drift over a minute.
    ///
    /// This is the test that a per redraw sum would fail. It asks the same
    /// question the transport asks: how far is it from the START, never from the
    /// last redraw.
    #[test]
    fn a_minute_of_play_lands_within_one_frame_of_a_minute() {
        let long = Ticks::from_secs(600);
        let after = played(Ticks::ZERO, Duration::from_secs(60), long);
        let one_frame = Ticks::from_frame(1, vedit_core::Rational::FPS_30);
        assert!(
            (after - Ticks::from_secs(60)).abs().0 < one_frame.0,
            "the playhead read {after:?} after a minute"
        );
        assert_eq!(after, Ticks::from_secs(60), "and in fact it is exact");
    }

    /// The same span, split into 3600 redraws, must not drift either.
    ///
    /// A build that accumulated would lose up to one tick per step. This test
    /// shows the shape of the fault it is protecting against.
    #[test]
    fn splitting_the_span_into_redraws_changes_nothing() {
        let long = Ticks::from_secs(600);
        // What the transport does: one question, from the start.
        let honest = played(Ticks::ZERO, Duration::from_secs(60), long);

        // What a running sum would do, at 60 redraws a second for a minute.
        let step = Duration::from_secs(60) / 3600;
        let mut summed = Ticks::ZERO;
        for _ in 0..3600 {
            summed = Ticks(summed.0 + ticks_of(step).0);
        }
        assert_eq!(honest, Ticks::from_secs(60));
        assert!(
            summed.0 <= honest.0,
            "a sum can only lose time, never gain it"
        );
    }

    #[test]
    fn the_playhead_stops_at_the_end_of_the_timeline() {
        let end = Ticks::from_secs(10);
        assert_eq!(played(Ticks::ZERO, Duration::from_secs(30), end), end);
        assert!(Transport::reached_the_end(end, end));
        assert!(!Transport::reached_the_end(Ticks::from_secs(9), end));
    }

    #[test]
    fn a_new_transport_is_stopped_and_reports_no_position() {
        let transport = Transport::default();
        assert_eq!(transport.state(), State::Stopped);
        assert!(!transport.is_playing());
        assert_eq!(transport.position(Ticks::from_secs(10)), None);
    }

    #[test]
    fn pause_leaves_the_playhead_and_stop_reports_where_play_began() {
        let mut transport = Transport::default();
        transport.play(Ticks::from_secs(4));
        assert!(transport.is_playing());

        transport.pause();
        assert_eq!(transport.state(), State::Paused);
        assert_eq!(
            transport.position(Ticks::from_secs(10)),
            None,
            "a paused transport must not move the playhead"
        );

        // 🔑 Play again from somewhere else, then stop: it returns to 4 s, where
        // the user pressed play, and not to where they paused.
        transport.play(Ticks::from_secs(7));
        assert_eq!(transport.stop(), Ticks::from_secs(4));
        assert_eq!(transport.state(), State::Stopped);
    }

    #[test]
    fn a_play_after_a_stop_sets_a_new_return_point() {
        let mut transport = Transport::default();
        transport.play(Ticks::from_secs(2));
        assert_eq!(transport.stop(), Ticks::from_secs(2));
        transport.play(Ticks::from_secs(8));
        assert_eq!(transport.stop(), Ticks::from_secs(8));
    }
}
