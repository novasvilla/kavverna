//! A utility's thread, started when its switch goes on and stopped and joined when it goes off.

use std::thread::JoinHandle;

/// Dropping it stops the thread and waits for it. `stop` unblocks the loop, forgets what the
/// utility last read and publishes empty; it runs again once the thread has ended, since a
/// loop caught mid reading writes that reading after the first call, and must be idempotent.
pub struct Running {
    name: &'static str,
    stop: fn(),
    thread: Option<JoinHandle<()>>,
}

impl Running {
    pub fn spawn(
        name: &'static str,
        stop: fn(),
        body: impl FnOnce() + Send + 'static,
    ) -> Option<Self> {
        match std::thread::Builder::new().name(name.to_owned()).spawn(body) {
            Ok(thread) => {
                tracing::info!("{name} started");
                Some(Self { name, stop, thread: Some(thread) })
            }
            Err(err) => {
                tracing::error!(%err, "{name} could not start");
                stop();
                None
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        (self.stop)();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("{} ended in a panic", self.name);
        }
        (self.stop)();
        tracing::info!("{} stopped", self.name);
    }
}

/// What one utility is running for. `W` is what it was started with: a change to it restarts
/// the utility, `None` stops it.
pub struct Switch<W> {
    start: Box<dyn Fn(W) -> Option<Running> + Send>,
    running: Option<(W, Running)>,
}

impl<W: Copy + PartialEq> Switch<W> {
    pub fn new(start: impl Fn(W) -> Option<Running> + Send + 'static) -> Self {
        Self { start: Box::new(start), running: None }
    }

    pub fn follow(&mut self, wanted: Option<W>) {
        if self.running.as_ref().map(|(was, _)| *was) == wanted {
            return;
        }
        // Stopped before the next one starts, so the two never share the utility's statics.
        self.running = None;
        self.running =
            wanted.and_then(|wanted| (self.start)(wanted).map(|running| (wanted, running)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static STARTS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    static STOPS: AtomicUsize = AtomicUsize::new(0);

    fn start(wanted: u8) -> Option<Running> {
        STARTS.lock().unwrap().push(wanted);
        Running::spawn("kavverna-test", stop, || {})
    }

    fn stop() {
        STOPS.fetch_add(1, Ordering::SeqCst);
    }

    fn starts() -> Vec<u8> {
        STARTS.lock().unwrap().clone()
    }

    fn stops() -> usize {
        STOPS.load(Ordering::SeqCst)
    }

    #[test]
    fn a_switch_starts_once_stops_on_none_and_restarts_on_change() {
        let mut switch = Switch::new(start);

        switch.follow(Some(1));
        switch.follow(Some(1));
        assert_eq!(starts(), [1]);
        assert_eq!(stops(), 0);

        switch.follow(None);
        let stopped = stops();
        assert!(stopped > 0);
        assert!(switch.running.is_none());
        switch.follow(None);
        assert_eq!(stops(), stopped);

        switch.follow(Some(1));
        switch.follow(Some(2));
        assert_eq!(starts(), [1, 1, 2]);
        assert!(stops() > stopped);
        assert_eq!(switch.running.as_ref().map(|(wanted, _)| *wanted), Some(2));
    }
}
