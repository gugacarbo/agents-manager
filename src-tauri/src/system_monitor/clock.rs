//! Which clock the retention window follows at startup.
//!
//! Pruning against the wall clock alone would wipe the history when the clock is wrong at launch
//! (for example 8 days ahead). The recorder therefore saves a clock reference with each prune
//! cycle: its retention clock, the system uptime and the boot id. Uptime keeps counting through
//! app restarts and suspend, so within the same boot the reference plus the uptime elapsed since
//! gives the real time, whatever the wall clock says. After a reboot there is no such reference
//! and the wall clock is used, as before.

use std::time::Duration;

/// Retention clock saved with the uptime and boot id it was read at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockReference {
    pub clock_ms: i64,
    pub uptime_ms: i64,
    pub boot_id: String,
}

impl ClockReference {
    pub fn encode(&self) -> String {
        format!("{}|{}|{}", self.clock_ms, self.uptime_ms, self.boot_id)
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.splitn(3, '|');
        Some(Self {
            clock_ms: parts.next()?.parse().ok()?,
            uptime_ms: parts.next()?.parse().ok()?,
            boot_id: parts.next()?.to_string(),
        })
    }
}

/// The time to prune against: the reference advanced by the uptime elapsed since it was saved,
/// never past the wall clock. Without a usable reference (first run, reboot, non-Linux) the wall
/// clock is used.
pub fn trusted_clock_ms(
    reference: Option<&ClockReference>,
    wall_ms: i64,
    uptime_ms: Option<i64>,
    boot_id: Option<&str>,
) -> i64 {
    match (reference, uptime_ms, boot_id) {
        (Some(saved), Some(now_uptime), Some(boot)) if saved.boot_id == boot => {
            if now_uptime < saved.uptime_ms {
                return wall_ms;
            }
            saved
                .clock_ms
                .saturating_add(now_uptime - saved.uptime_ms)
                .min(wall_ms)
        }
        _ => wall_ms,
    }
}

/// Time since boot including suspend, which `Instant` leaves out on Linux.
pub fn uptime() -> Option<Duration> {
    let text = std::fs::read_to_string("/proc/uptime").ok()?;
    let secs: f64 = text.split_whitespace().next()?.parse().ok()?;
    Duration::try_from_secs_f64(secs).ok()
}

pub fn uptime_ms() -> Option<i64> {
    uptime().and_then(|value| i64::try_from(value.as_millis()).ok())
}

/// Kernel boot id: changes on every reboot, so uptime is only comparable within one boot.
pub fn boot_id() -> Option<String> {
    let raw = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const DAY_MS: i64 = 86_400_000;

    fn reference() -> ClockReference {
        ClockReference {
            clock_ms: 1_000 * DAY_MS,
            uptime_ms: 5_000_000,
            boot_id: "boot-a".into(),
        }
    }

    #[test]
    fn a_clock_that_jumped_forward_while_closed_does_not_move_the_retention_clock() {
        // Wall clock says 8 days later, but only one hour of uptime passed.
        let wall = reference().clock_ms + 8 * DAY_MS;
        let clock = trusted_clock_ms(
            Some(&reference()),
            wall,
            Some(5_000_000 + 3_600_000),
            Some("boot-a"),
        );
        assert_eq!(clock, reference().clock_ms + 3_600_000);
    }

    #[test]
    fn two_weeks_closed_on_the_same_boot_advances_the_clock_normally() {
        let two_weeks_ms = 14 * DAY_MS;
        let wall = reference().clock_ms + two_weeks_ms;
        let clock = trusted_clock_ms(
            Some(&reference()),
            wall,
            Some(5_000_000 + two_weeks_ms),
            Some("boot-a"),
        );
        assert_eq!(clock, wall);
    }

    #[test]
    fn a_different_boot_or_no_reference_trusts_the_wall_clock() {
        let wall = reference().clock_ms + 8 * DAY_MS;
        assert_eq!(
            trusted_clock_ms(Some(&reference()), wall, Some(10), Some("boot-b")),
            wall
        );
        assert_eq!(trusted_clock_ms(None, wall, Some(10), Some("boot-a")), wall);
        assert_eq!(
            trusted_clock_ms(Some(&reference()), wall, None, Some("boot-a")),
            wall
        );
    }

    #[test]
    fn a_backward_wall_clock_is_followed() {
        let wall = reference().clock_ms - DAY_MS;
        assert_eq!(
            trusted_clock_ms(
                Some(&reference()),
                wall,
                Some(5_000_000 + 60_000),
                Some("boot-a")
            ),
            wall
        );
    }

    #[test]
    fn a_reference_round_trips_and_rejects_garbage() {
        let encoded = reference().encode();
        assert_eq!(ClockReference::decode(&encoded), Some(reference()));
        assert_eq!(ClockReference::decode("not-a-reference"), None);
    }
}
