use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Healthy,
    Exited,
    TimedOut,
}

/// Judges a freshly installed version from outside, so a process that dies before it can
/// report anything (in the dynamic linker, say) still reads as a failure. The first outcome
/// stands: a report after the process died or after the budget ran out changes nothing.
#[derive(Debug)]
pub struct Watch {
    started: Instant,
    outcome: Option<Outcome>,
}

impl Watch {
    pub const BUDGET: Duration = Duration::from_secs(60);

    pub fn new(started: Instant) -> Self {
        Self { started, outcome: None }
    }

    /// A report that arrives after the budget ran out is too late, even if no tick saw it end.
    pub fn healthy(&mut self, now: Instant) -> Option<Outcome> {
        self.tick(now);
        self.settle(Outcome::Healthy)
    }

    pub fn child_exited(&mut self) -> Option<Outcome> {
        self.settle(Outcome::Exited)
    }

    pub fn tick(&mut self, now: Instant) -> Option<Outcome> {
        if now.saturating_duration_since(self.started) >= Self::BUDGET {
            self.settle(Outcome::TimedOut);
        }
        self.outcome
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    fn settle(&mut self, outcome: Outcome) -> Option<Outcome> {
        Some(*self.outcome.get_or_insert(outcome))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn nothing_is_decided_inside_the_budget() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        assert_eq!(watch.tick(start), None);
        assert_eq!(watch.tick(start + seconds(59)), None);
        assert_eq!(watch.outcome(), None);
    }

    #[test]
    fn a_healthy_report_in_time_is_healthy() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        assert_eq!(watch.healthy(start + seconds(10)), Some(Outcome::Healthy));
        assert_eq!(watch.tick(start + seconds(120)), Some(Outcome::Healthy));
    }

    #[test]
    fn healthy_then_exit_stays_healthy() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        watch.healthy(start);
        assert_eq!(watch.child_exited(), Some(Outcome::Healthy));
    }

    #[test]
    fn an_exit_before_a_report_is_a_failure() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        assert_eq!(watch.child_exited(), Some(Outcome::Exited));
        assert_eq!(watch.healthy(start), Some(Outcome::Exited));
    }

    #[test]
    fn silence_for_the_whole_budget_times_out() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        assert_eq!(watch.tick(start + seconds(60)), Some(Outcome::TimedOut));
        assert_eq!(watch.healthy(start + seconds(61)), Some(Outcome::TimedOut));
        assert_eq!(watch.child_exited(), Some(Outcome::TimedOut));
    }

    #[test]
    fn a_report_after_the_budget_is_too_late_even_without_a_tick() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        assert_eq!(watch.healthy(start + seconds(60)), Some(Outcome::TimedOut));
    }
}
