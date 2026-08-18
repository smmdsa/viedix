//! Time on the timeline.
//!
//! Every position and every duration is a [`Ticks`], an `i64` in base
//! [`TICKS_PER_SECOND`]. Frame rates are [`Rational`], never a float.
//!
//! # Why the base is 90000
//!
//! 90000 divides exactly by 24, 25, 30, 50, and 60. It also holds 29.97 exactly:
//! one frame of 30000/1001 is 3003 ticks with no remainder. The base comes from
//! MPEG, and it earns its place for the same reason there.
//!
//! **It does not hold every rate.** One frame of 23.976 is 3753.75 ticks. The
//! constructors round to the nearest tick, and the round trip still returns the
//! frame you asked for, because the error stays under half a tick against a
//! frame of 3753 ticks. `ticks_round_trip_at_23_976` measures that over 100000
//! frames.
//!
//! # Why not a float
//!
//! A float position drifts. The drift stays invisible for an hour, and then a
//! cut lands on the wrong frame and nobody can say when it moved. The only exit
//! from the exact world is [`Ticks::to_seconds_f64`], and the name says so at
//! every call site.

use serde::{Deserialize, Serialize};

/// Ticks in one second. See the module documentation for the choice.
pub const TICKS_PER_SECOND: i64 = 90_000;

/// A position or a duration on the timeline.
///
/// The range at 90000 ticks per second covers about 3.25 million years in each
/// direction. A value past that saturates.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ticks(
    /// The raw count of ticks.
    pub i64,
);

/// An exact ratio. It carries a frame rate, a sample rate, or a duration.
///
/// The denominator is always positive, and the sign lives in the numerator.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Rational {
    /// The numerator. It carries the sign.
    pub num: i64,
    /// The denominator. It is always positive.
    pub den: i64,
}

impl Rational {
    /// 24 frames per second. Film.
    pub const FPS_24: Self = Self::of(24, 1);
    /// 25 frames per second. PAL.
    pub const FPS_25: Self = Self::of(25, 1);
    /// 30 frames per second.
    pub const FPS_30: Self = Self::of(30, 1);
    /// 50 frames per second. PAL, doubled.
    pub const FPS_50: Self = Self::of(50, 1);
    /// 60 frames per second.
    pub const FPS_60: Self = Self::of(60, 1);
    /// 23.976 frames per second. One frame is 3753.75 ticks, and it rounds.
    pub const FPS_23_976: Self = Self::of(24_000, 1001);
    /// 29.97 frames per second. One frame is exactly 3003 ticks.
    pub const FPS_29_97: Self = Self::of(30_000, 1001);
    /// 59.94 frames per second.
    pub const FPS_59_94: Self = Self::of(60_000, 1001);

    /// The rates a project timebase can take.
    ///
    /// 🔑 **Every one of these divides 90000 with no remainder.** A frame at 60
    /// is 1500 ticks and at 24 it is 3750, so a cut lands on a tick and stays
    /// on it when the grid changes.
    ///
    /// 🔴 **This is the one list.** The export offers the same five rates, and
    /// `vedit-render` reads them from here. Two lists drift apart on the day one
    /// of them gains a rate.
    pub const STANDARD_RATES: [Self; 5] = [
        Self::FPS_24,
        Self::FPS_25,
        Self::FPS_30,
        Self::FPS_50,
        Self::FPS_60,
    ];

    /// The fastest rate a real camera writes.
    ///
    /// 🔴 **A container above this lies, it is not fast.** Measured on
    /// 2026-08-17 against `media/video-4.mp4`, a phone capture: it declares
    /// 90000 frames a second. `vedit-media` refuses the same number from the
    /// other side, by a frame step under 90 ticks. One threshold, said twice.
    pub const MAX_PLAUSIBLE_FPS: i64 = 1000;

    /// Build a ratio at compile time.
    ///
    /// # Panics
    ///
    /// The build fails when `den` is zero or negative. The check runs at compile
    /// time for a constant, so no program can carry a broken ratio.
    #[must_use]
    pub const fn of(num: i64, den: i64) -> Self {
        assert!(den > 0, "the denominator of a Rational must be positive");
        Self { num, den }
    }

    /// Build a ratio from values that a file or a user gave you.
    ///
    /// Returns `None` when `den` is zero. A negative denominator moves its sign
    /// to the numerator.
    #[must_use]
    pub fn new(num: i64, den: i64) -> Option<Self> {
        match den {
            0 => None,
            d if d < 0 => Some(Self { num: -num, den: -d }),
            d => Some(Self { num, den: d }),
        }
    }

    /// The ratio upside down. Returns `None` when the numerator is zero.
    #[must_use]
    pub fn inverse(self) -> Option<Self> {
        Self::new(self.den, self.num)
    }

    /// Whether this ratio can be a frame rate.
    ///
    /// A rate of zero is not a slow rate: it is no rate.
    #[must_use]
    pub const fn is_a_rate(self) -> bool {
        self.num > 0 && self.den > 0
    }

    /// Whether a camera can write this rate.
    ///
    /// It refuses zero, a negative, and anything above
    /// [`Rational::MAX_PLAUSIBLE_FPS`].
    #[must_use]
    pub const fn is_plausible_rate(self) -> bool {
        self.is_a_rate() && self.num <= Self::MAX_PLAUSIBLE_FPS.saturating_mul(self.den)
    }

    /// Whether this rate runs faster than another.
    ///
    /// It cross multiplies in `i128` and builds no float. Two rates that carry
    /// one value in different terms compare equal, so `60/2` is not faster than
    /// `30/1`.
    #[must_use]
    pub fn faster_than(self, other: Self) -> bool {
        if !self.is_a_rate() || !other.is_a_rate() {
            return false;
        }
        i128::from(self.num) * i128::from(other.den) > i128::from(other.num) * i128::from(self.den)
    }

    /// The standard rate closest to this one.
    ///
    /// 🔴 **This is what keeps 90000 out of a project.** Every candidate carries
    /// a denominator of one, so the distance is `|num - candidate * den|` over a
    /// denominator both sides share. The comparison drops that denominator and
    /// runs in `i128`, so no float takes part.
    ///
    /// A rate exactly between two candidates takes the slower one, because the
    /// list is read in order. A ratio that is not a rate answers 30.
    #[must_use]
    pub fn nearest_standard(self) -> Self {
        if !self.is_a_rate() {
            return Self::FPS_30;
        }
        Self::STANDARD_RATES
            .into_iter()
            .min_by_key(|candidate| {
                (i128::from(self.num) - i128::from(candidate.num) * i128::from(self.den)).abs()
            })
            .unwrap_or(Self::FPS_30)
    }
}

impl core::fmt::Display for Rational {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// Divide and round to the nearest integer, away from zero on a tie.
///
/// `b` must be positive. The caller keeps that true; every `Rational` does.
const fn div_round(a: i128, b: i128) -> i128 {
    if a >= 0 {
        (a + b / 2) / b
    } else {
        -((-a + b / 2) / b)
    }
}

/// Clamp a wide value into the tick range instead of wrapping it.
///
/// A wrapped timeline position is a silent jump to the other end of history. A
/// clamped one is wrong at a boundary that no real project reaches.
const fn saturate(v: i128) -> Ticks {
    if v > i64::MAX as i128 {
        Ticks(i64::MAX)
    } else if v < i64::MIN as i128 {
        Ticks(i64::MIN)
    } else {
        Ticks(v as i64)
    }
}

impl Ticks {
    /// The start of the timeline.
    pub const ZERO: Self = Self(0);
    /// One second.
    pub const SECOND: Self = Self(TICKS_PER_SECOND);

    /// The position of a frame at a frame rate.
    ///
    /// The result rounds to the nearest tick when the rate does not divide the
    /// base. `to_frame` returns the same frame number for every value that this
    /// method produces.
    #[must_use]
    pub const fn from_frame(frame: i64, fps: Rational) -> Self {
        let numerator = frame as i128 * TICKS_PER_SECOND as i128 * fps.den as i128;
        saturate(div_round(numerator, fps.num as i128))
    }

    /// A duration in seconds, given as a ratio.
    #[must_use]
    pub const fn from_seconds(seconds: Rational) -> Self {
        let numerator = seconds.num as i128 * TICKS_PER_SECOND as i128;
        saturate(div_round(numerator, seconds.den as i128))
    }

    /// A duration in seconds, given as two integers.
    ///
    /// Returns `None` when `den` is zero.
    #[must_use]
    pub fn from_seconds_rational(num: i64, den: i64) -> Option<Self> {
        Rational::new(num, den).map(Self::from_seconds)
    }

    /// A whole number of seconds.
    #[must_use]
    pub const fn from_secs(seconds: i64) -> Self {
        saturate(seconds as i128 * TICKS_PER_SECOND as i128)
    }

    /// The frame that holds this position, at a frame rate.
    #[must_use]
    pub const fn to_frame(self, fps: Rational) -> i64 {
        let numerator = self.0 as i128 * fps.num as i128;
        let denominator = TICKS_PER_SECOND as i128 * fps.den as i128;
        saturate(div_round(numerator, denominator)).0
    }

    /// Seconds as a float.
    ///
    /// 🔴 **This leaves the exact world.** Use it to draw a label or to fill a
    /// field of an external API. Never store the result, and never compute a
    /// timeline position from it. The name is long on purpose: every call site
    /// shows the exit.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        reason = "the caller asked to leave the exact world"
    )]
    pub fn to_seconds_f64(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }

    /// The distance from zero.
    #[must_use]
    pub const fn abs(self) -> Self {
        Self(self.0.saturating_abs())
    }
}

impl core::fmt::Debug for Ticks {
    /// Print the tick count and the seconds it stands for.
    ///
    /// A raw `Ticks(300300000)` in a failed assertion tells you nothing.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // The sign must come from the value, not from the whole part. A position
        // of -45000 has a whole part of 0, and "0.45000s" reads as the wrong side
        // of the start.
        let sign = if self.0 < 0 { "-" } else { "" };
        let whole = (self.0 / TICKS_PER_SECOND).saturating_abs();
        let rest = (self.0 % TICKS_PER_SECOND).saturating_abs();
        write!(f, "Ticks({} = {sign}{whole}.{rest:05}s)", self.0)
    }
}

impl core::ops::Add for Ticks {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

impl core::ops::Sub for Ticks {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }
}

impl core::ops::Neg for Ticks {
    type Output = Self;
    fn neg(self) -> Self {
        Self(self.0.saturating_neg())
    }
}

impl core::ops::AddAssign for Ticks {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl core::ops::SubAssign for Ticks {
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
    }
}

impl core::iter::Sum for Ticks {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |a, b| a + b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 🔴 The rate that this project meets most often, and it is exact.
    #[test]
    fn one_frame_at_29_97_is_exactly_3003_ticks() {
        assert_eq!(Ticks::from_frame(1, Rational::FPS_29_97), Ticks(3003));
        assert_eq!(Ticks::from_frame(0, Rational::FPS_29_97), Ticks::ZERO);
    }

    /// The `Done when` of TASK-0103: 100000 frames, and no drift.
    #[test]
    fn ticks_round_trip_at_29_97_over_100000_frames() {
        let fps = Rational::FPS_29_97;
        for frame in 0..100_000 {
            let t = Ticks::from_frame(frame, fps);
            assert_eq!(t.to_frame(fps), frame, "frame {frame} moved");
            assert_eq!(t.0, frame * 3003, "the rate is exact and must not round");
        }
    }

    /// The rate that base 90000 does NOT hold exactly. The round trip still
    /// holds, and this test is the proof that the rounding is safe.
    #[test]
    fn ticks_round_trip_at_23_976_over_100000_frames() {
        let fps = Rational::FPS_23_976;
        for frame in 0..100_000 {
            let t = Ticks::from_frame(frame, fps);
            assert_eq!(t.to_frame(fps), frame, "frame {frame} moved");
        }
        // One frame is 3753.75 ticks. Four frames are exactly 15015.
        assert_eq!(Ticks::from_frame(4, fps), Ticks(15_015));
    }

    #[test]
    fn ticks_round_trip_at_every_common_rate() {
        for fps in [
            Rational::FPS_24,
            Rational::FPS_25,
            Rational::FPS_30,
            Rational::FPS_60,
            Rational::FPS_23_976,
            Rational::FPS_29_97,
            Rational::FPS_59_94,
        ] {
            for frame in [0, 1, 2, 999, 10_007, 250_000] {
                let t = Ticks::from_frame(frame, fps);
                assert_eq!(t.to_frame(fps), frame, "frame {frame} moved at {fps}");
            }
        }
    }

    #[test]
    fn a_negative_tick_sorts_before_zero() {
        let before = Ticks(-1);
        assert!(before < Ticks::ZERO);
        assert!(Ticks::from_frame(-10, Rational::FPS_25) < Ticks::ZERO);

        let mut positions = [Ticks(5), Ticks(-90_000), Ticks::ZERO, Ticks(-1)];
        positions.sort_unstable();
        assert_eq!(
            positions,
            [Ticks(-90_000), Ticks(-1), Ticks::ZERO, Ticks(5)]
        );
    }

    #[test]
    fn negative_frames_round_the_same_distance_as_positive_frames() {
        let fps = Rational::FPS_23_976;
        for frame in 1..1_000 {
            let forward = Ticks::from_frame(frame, fps);
            let backward = Ticks::from_frame(-frame, fps);
            assert_eq!(forward.0, -backward.0, "rounding is not symmetric");
        }
    }

    #[test]
    fn seconds_convert_from_a_ratio() {
        assert_eq!(Ticks::from_secs(2), Ticks(180_000));
        assert_eq!(Ticks::from_seconds(Rational::of(1, 2)), Ticks(45_000));
        assert_eq!(Ticks::from_seconds_rational(1, 3), Some(Ticks(30_000)));
        assert_eq!(Ticks::from_seconds_rational(1, 0), None);
        assert_eq!(Rational::new(3, -4), Some(Rational { num: -3, den: 4 }));
    }

    #[test]
    fn arithmetic_saturates_instead_of_wrapping() {
        assert_eq!(Ticks(i64::MAX) + Ticks(1), Ticks(i64::MAX));
        assert_eq!(Ticks(i64::MIN) - Ticks(1), Ticks(i64::MIN));
        // 3 million years of frames still fits; past the range it clamps.
        assert_eq!(
            Ticks::from_frame(i64::MAX, Rational::FPS_25),
            Ticks(i64::MAX)
        );
    }

    #[test]
    fn ticks_serialize_as_a_plain_number() {
        let json = serde_json::to_string(&Ticks(3003)).expect("Ticks must serialize");
        assert_eq!(json, "3003");
        let back: Ticks = serde_json::from_str("3003").expect("Ticks must deserialize");
        assert_eq!(back, Ticks(3003));
    }

    #[test]
    fn debug_shows_the_seconds_and_not_only_the_count() {
        assert_eq!(format!("{:?}", Ticks(90_000)), "Ticks(90000 = 1.00000s)");
        // A position before zero must read as before zero, whole part or not.
        assert_eq!(format!("{:?}", Ticks(-45_000)), "Ticks(-45000 = -0.45000s)");
    }

    /// The one exit from the exact world, and the only place `f64` appears.
    #[test]
    fn to_seconds_f64_reports_the_position_for_a_label() {
        let one_and_a_half = Ticks(135_000).to_seconds_f64();
        assert!((one_and_a_half - 1.5).abs() < 1e-9);
        assert!(Ticks(-90_000).to_seconds_f64() < 0.0);
    }
}
