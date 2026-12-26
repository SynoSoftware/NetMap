//! The moving dots. The time places them, so nothing has to remember each one.

use crate::map::DotSpeed;
use std::time::Duration;

/// The wait between two frames. Windows fires a timer only at its next step of
/// about 16 ms, so the dots move about 30 times a second.
pub(super) const FRAME: Duration = Duration::from_millis(20);
/// Degrees of the globe. A shorter line has no room for a dot between its ends.
pub(super) const SHORTEST: f64 = 3.0;
/// Degrees that a fast dot travels in a second, and the least and most seconds
/// of its whole trip.
const SPEED: f64 = 12.0;
const TRIP: (f64, f64) = (2.0, 10.0);
/// Degrees between two dots on the quietest line, and how many times the busiest
/// line halves them.
const GAP: f64 = 60.0;
const HALVINGS: f64 = 3.0;
/// Seconds in which a dot appears and disappears at the ends of its line.
const FADE: f64 = 0.4;
/// The strength below which all dots of a line become fainter.
const FAINT: f32 = 0.1;
/// How much strength a line's dots gain or lose in a second.
const EASE: f32 = 0.5;

/// The strength that a line's dots show after `passed`, on their way from
/// `shown` to `traffic`. It is negative for received data, so dots that turn
/// around disappear first, and traffic that pauses for a sample leaves them.
pub(super) fn eased(shown: f32, traffic: f32, passed: Duration) -> f32 {
    toward(shown, traffic, EASE * passed.as_secs_f32())
}

/// The value one step on its way from `shown` to `target`.
pub(super) fn toward(shown: f32, target: f32, step: f32) -> f32 {
    shown + (target - shown).clamp(-step, step)
}

/// The seconds that a dot needs for a line `length` degrees long.
pub(super) fn trip(length: f64, speed: DotSpeed) -> f64 {
    let slower = match speed {
        DotSpeed::Slow => 4.0,
        DotSpeed::Medium => 2.0,
        DotSpeed::Fast => 1.0,
    };
    slower * (length / SPEED).clamp(TRIP.0, TRIP.1)
}

/// The dots of a line `length` degrees long that each need `trip` seconds: how
/// much of its way each has made, from 0 to 1, and how clearly it shows.
pub(super) fn flying(
    length: f64,
    trip: f64,
    strength: f32,
    now: Duration,
) -> impl Iterator<Item = (f64, f32)> {
    // Each level puts one more dot in the middle of every gap. The highest one
    // shows as faintly as it is new, so no dot jumps when the traffic changes.
    let levels = ((length / GAP).log2() + HALVINGS * f64::from(strength)).max(0.0);
    let highest = levels.ceil() as u32;
    let count = 1_u32 << highest;
    let trips = now.as_secs_f64() / trip;
    let present = f64::from((strength / FAINT).min(1.0));
    (0..count).map(move |index| {
        let progress = (trips + f64::from(index) / f64::from(count)).fract();
        let level = if index == 0 {
            0
        } else {
            highest - index.trailing_zeros()
        };
        let shown = (levels - f64::from(level) + 1.0).clamp(0.0, 1.0);
        let end = progress.min(1.0 - progress) * trip;
        (progress, (present * shown * (end / FADE).min(1.0)) as f32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clear(strength: f32, now: f64) -> Vec<f64> {
        let trip = trip(90.0, DotSpeed::Fast);
        let mut dots: Vec<_> = flying(90.0, trip, strength, Duration::from_secs_f64(now))
            .filter(|(_, shown)| *shown > 0.99)
            .map(|(progress, _)| progress)
            .collect();
        dots.sort_by(f64::total_cmp);
        dots
    }

    #[test]
    fn dots_travel_forward_and_busier_lines_add_some_without_moving_the_others() {
        let before = clear(0.2, 1000.0);
        let after = clear(0.2, 1000.1);
        let way = 0.1 / (90.0 / SPEED);
        assert!(!before.is_empty() && before.len() == after.len());
        for (before, after) in before.iter().zip(&after) {
            assert!((after - before - way).abs() < 1e-9);
        }
        let busy = clear(1.0, 1000.0);
        assert!(busy.len() > 2 * before.len());
        for dot in before {
            assert!(busy.iter().any(|other| (other - dot).abs() < 1e-9));
        }
    }

    #[test]
    fn a_new_dot_starts_faint() {
        let faintest = |strength| {
            flying(120.0, 10.0, strength, Duration::from_secs(1000))
                .filter(|(progress, _)| (0.2..0.8).contains(progress))
                .map(|(_, shown)| shown)
                .fold(1.0, f32::min)
        };
        // The next level begins at a third of the full strength.
        assert!(faintest(0.32) > 0.9);
        assert!(faintest(0.34) < 0.1);
    }

    #[test]
    fn dots_fade_when_traffic_stops_or_turns_around() {
        let frame = Duration::from_millis(30);
        let clearest = |strength| {
            flying(90.0, 7.5, strength, Duration::from_secs(1000))
                .map(|(_, shown)| shown)
                .fold(0.0, f32::max)
        };
        let mut shown: f32 = 0.4;
        let mut turned = 1.0;
        while shown > -0.4 {
            let next = eased(shown, -0.4, frame);
            assert!(shown - next < 0.02);
            if shown > 0.0 && next <= 0.0 {
                turned = clearest(next.abs());
            }
            shown = next;
        }
        assert!(turned < 0.2);
        assert_eq!(eased(0.4, 0.0, Duration::from_mins(1)), 0.0);
    }
}
