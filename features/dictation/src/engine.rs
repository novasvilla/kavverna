use std::time::{Duration, Instant};

use crate::{DictationError, Pace, Recognizer};

type Loader = Box<dyn Fn() -> Result<Box<dyn Recognizer>, DictationError> + Send>;

/// Holds the recognizer between dictations and lets it go once nobody has used it for a while,
/// so a model of several gigabytes does not sit on the card all day.
pub struct Engine {
    loader: Loader,
    idle: Duration,
    held: Option<(Box<dyn Recognizer>, Instant)>,
    /// A second model loaded while the first is out would hold two on the card.
    lent: bool,
    /// Belongs to the recognizer held or lent, and starts afresh with every load.
    pace: Pace,
}

impl Engine {
    pub const IDLE: Duration = Duration::from_secs(5 * 60);

    pub fn new(
        loader: impl Fn() -> Result<Box<dyn Recognizer>, DictationError> + Send + 'static,
        idle: Duration,
    ) -> Engine {
        Engine { loader: Box::new(loader), idle, held: None, lent: false, pace: Pace::default() }
    }

    /// `Busy` while the recognizer taken last has not been given back.
    pub fn take(&mut self) -> Result<Box<dyn Recognizer>, DictationError> {
        if self.lent {
            return Err(DictationError::Busy);
        }
        let recognizer = match self.held.take() {
            Some((recognizer, _)) => recognizer,
            None => {
                let recognizer = (self.loader)()?;
                self.pace = Pace::default();
                recognizer
            }
        };
        self.lent = true;
        Ok(recognizer)
    }

    /// Takes what `Dictation::finish` or `cancel` returned; `None`, a lost recognizer, means the
    /// next `take` loads a new one.
    pub fn give_back(&mut self, recognizer: Option<Box<dyn Recognizer>>, now: Instant) {
        self.lent = false;
        self.held = recognizer.map(|recognizer| (recognizer, now));
    }

    pub fn pace(&self) -> Pace {
        self.pace.clone()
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
        engine.give_back(Some(recognizer), Instant::now());
        engine.take().unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_idle_recognizer_is_unloaded_and_loaded_on_the_next_take() {
        let (mut engine, loads) = counting();
        let returned = Instant::now();
        let recognizer = engine.take().unwrap();
        engine.give_back(Some(recognizer), returned);
        assert!(engine.unload_if_idle(returned + Engine::IDLE));
        engine.take().unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_slow_pace_lasts_until_the_recognizer_is_loaded_again() {
        let (mut engine, _) = counting();
        let returned = Instant::now();
        let recognizer = engine.take().unwrap();
        engine.pace().set_slow();
        engine.give_back(Some(recognizer), returned);
        let recognizer = engine.take().unwrap();
        assert!(engine.pace().slow());
        engine.give_back(Some(recognizer), returned);
        assert!(engine.unload_if_idle(returned + Engine::IDLE));
        engine.take().unwrap();
        assert!(!engine.pace().slow());
    }

    #[test]
    fn a_second_take_while_the_first_is_out_is_refused() {
        let (mut engine, loads) = counting();
        let recognizer = engine.take().unwrap();
        assert!(matches!(engine.take(), Err(DictationError::Busy)));
        assert_eq!(loads.load(Ordering::SeqCst), 1);
        engine.give_back(Some(recognizer), Instant::now());
        engine.take().unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_lost_recognizer_is_loaded_again() {
        let (mut engine, loads) = counting();
        engine.take().unwrap();
        engine.give_back(None, Instant::now());
        engine.take().unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_failed_load_does_not_leave_the_engine_busy() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&attempts);
        let mut engine = Engine::new(
            move || match counter.fetch_add(1, Ordering::SeqCst) {
                0 => Err(DictationError::Recognizer("no model".into())),
                _ => Ok(Box::new(Silent) as Box<dyn Recognizer>),
            },
            Engine::IDLE,
        );
        assert!(matches!(engine.take(), Err(DictationError::Recognizer(_))));
        engine.take().unwrap();
    }

    #[test]
    fn a_recently_used_recognizer_is_kept() {
        let (mut engine, loads) = counting();
        let returned = Instant::now();
        let recognizer = engine.take().unwrap();
        engine.give_back(Some(recognizer), returned);
        assert!(!engine.unload_if_idle(returned + Engine::IDLE - Duration::from_secs(1)));
        engine.take().unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
    }
}
