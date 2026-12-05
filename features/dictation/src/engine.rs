use std::time::{Duration, Instant};

use crate::{DictationError, Recognizer};

type Loader = Box<dyn Fn() -> Result<Box<dyn Recognizer>, DictationError> + Send>;

/// Holds the recognizer between dictations and lets it go once nobody has used it for a while,
/// so a model of several gigabytes does not sit on the card all day.
pub struct Engine {
    loader: Loader,
    idle: Duration,
    held: Option<(Box<dyn Recognizer>, Instant)>,
}

impl Engine {
    pub const IDLE: Duration = Duration::from_secs(5 * 60);

    pub fn new(
        loader: impl Fn() -> Result<Box<dyn Recognizer>, DictationError> + Send + 'static,
        idle: Duration,
    ) -> Engine {
        Engine { loader: Box::new(loader), idle, held: None }
    }

    pub fn take(&mut self) -> Result<Box<dyn Recognizer>, DictationError> {
        match self.held.take() {
            Some((recognizer, _)) => Ok(recognizer),
            None => (self.loader)(),
        }
    }

    pub fn give_back(&mut self, recognizer: Box<dyn Recognizer>, now: Instant) {
        self.held = Some((recognizer, now));
    }

    pub fn unload_if_idle(&mut self, now: Instant) -> bool {
        let idle =
            matches!(&self.held, Some((_, since)) if now.duration_since(*since) >= self.idle);
        if idle {
            self.held = None;
        }
        idle
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::Segment;

    struct Silent;

    impl Recognizer for Silent {
        fn transcribe(&mut self, _: &[f32], _: &str) -> Result<Vec<Segment>, DictationError> {
            Ok(Vec::new())
        }
    }

    fn counting() -> (Engine, Arc<AtomicUsize>) {
        let loads = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&loads);
        let engine = Engine::new(
            move || {
                counter.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(Silent) as Box<dyn Recognizer>)
            },
            Engine::IDLE,
        );
        (engine, loads)
    }

    #[test]
    fn a_recognizer_given_back_is_not_loaded_again() {
        let (mut engine, loads) = counting();
        let recognizer = engine.take().unwrap();
        engine.give_back(recognizer, Instant::now());
        engine.take().unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_idle_recognizer_is_unloaded_and_loaded_on_the_next_take() {
        let (mut engine, loads) = counting();
        let returned = Instant::now();
        let recognizer = engine.take().unwrap();
        engine.give_back(recognizer, returned);
        assert!(engine.unload_if_idle(returned + Engine::IDLE));
        engine.take().unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_recently_used_recognizer_is_kept() {
        let (mut engine, loads) = counting();
        let returned = Instant::now();
        let recognizer = engine.take().unwrap();
        engine.give_back(recognizer, returned);
        assert!(!engine.unload_if_idle(returned + Engine::IDLE - Duration::from_secs(1)));
        engine.take().unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
    }
}
