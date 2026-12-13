//! Paces host-to-unit HID reports.
//!
//! The unit stalls the status stage of every SET_REPORT but keeps the data (C, USB probe
//! 2026-10-22). The tested host took about 24 KiB/s through that stall. On Windows a stalled
//! write returns at once (`ERROR_GEN_FAILURE`), so nothing held the host back: a stock USB
//! bootstrap went out at about 103 KiB/s and the stock updater refused the package (C, a unit
//! on CorOS 4.1.1, 2026-12-10). At one report per [`REPORT_INTERVAL`] the same bootstrap
//! completed (C). The unit's own input limit is inferred from these runs, not measured (I).

use std::time::{Duration, Instant};

/// The least time between two 128-byte reports: about 21 KiB/s, just below the measured
/// 24 KiB/s (O).
pub const REPORT_INTERVAL: Duration = Duration::from_millis(6);

/// Holds reports at least one interval apart, however fast the host's writes return.
#[derive(Debug)]
pub struct Pacer {
    interval: Duration,
    next: Option<Instant>,
}

impl Pacer {
    pub const fn new(interval: Duration) -> Self {
        Self {
            interval,
            next: None,
        }
    }

    /// How long to wait at `now` before the next report. Zero for the first report.
    pub fn delay(&self, now: Instant) -> Duration {
        self.next
            .map_or(Duration::ZERO, |next| next.saturating_duration_since(now))
    }

    /// Records a report sent at `now`. The next one may go one interval later: a late report
    /// does not let the following ones catch up in a burst.
    pub fn sent(&mut self, now: Instant) {
        self.next = Some(now + self.interval);
    }

    /// Sleeps until the next report may go, then records it as sent.
    pub fn wait(&mut self) {
        let delay = self.delay(Instant::now());
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
        self.sent(Instant::now());
    }
}

impl Default for Pacer {
    fn default() -> Self {
        Self::new(REPORT_INTERVAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_report_goes_at_once() {
        let pacer = Pacer::default();
        assert_eq!(pacer.delay(Instant::now()), Duration::ZERO);
    }

    #[test]
    fn next_report_waits_one_interval() {
        let mut pacer = Pacer::default();
        let start = Instant::now();
        pacer.sent(start);
        assert_eq!(pacer.delay(start), REPORT_INTERVAL);
        assert_eq!(
            pacer.delay(start + Duration::from_millis(4)),
            Duration::from_millis(2)
        );
        assert_eq!(pacer.delay(start + REPORT_INTERVAL), Duration::ZERO);
    }

    #[test]
    fn a_late_report_does_not_allow_a_burst() {
        let mut pacer = Pacer::default();
        let start = Instant::now();
        pacer.sent(start);
        // The host was busy for ten intervals; the next report still waits a full interval.
        let late = start + REPORT_INTERVAL * 10;
        pacer.sent(late);
        assert_eq!(pacer.delay(late), REPORT_INTERVAL);
    }

    #[test]
    fn wait_spaces_reports() {
        let mut pacer = Pacer::new(Duration::from_millis(5));
        let start = Instant::now();
        for _ in 0..4 {
            pacer.wait();
        }
        // Three gaps after the first report.
        assert!(start.elapsed() >= Duration::from_millis(15));
    }
}
