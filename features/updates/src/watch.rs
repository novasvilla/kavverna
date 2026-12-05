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

    pub fn healthy(&mut self) -> Option<Outcome> {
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
        watch.tick(start + seconds(10));
        assert_eq!(watch.healthy(), Some(Outcome::Healthy));
        assert_eq!(watch.tick(start + seconds(120)), Some(Outcome::Healthy));
    }

    #[test]
    fn healthy_then_exit_stays_healthy() {
        let mut watch = Watch::new(Instant::now());
        watch.healthy();
        assert_eq!(watch.child_exited(), Some(Outcome::Healthy));
    }

    #[test]
    fn an_exit_before_a_report_is_a_failure() {
        let mut watch = Watch::new(Instant::now());
        assert_eq!(watch.child_exited(), Some(Outcome::Exited));
        assert_eq!(watch.healthy(), Some(Outcome::Exited));
    }

    #[test]
    fn silence_for_the_whole_budget_times_out() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        assert_eq!(watch.tick(start + seconds(60)), Some(Outcome::TimedOut));
        assert_eq!(watch.healthy(), Some(Outcome::TimedOut));
        assert_eq!(watch.child_exited(), Some(Outcome::TimedOut));
    }
}
