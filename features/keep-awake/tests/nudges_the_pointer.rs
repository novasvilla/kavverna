use keep_awake::{Activity, Keystroke, MouseJiggle, Screen};
use std::time::Duration;

/// Moves the real pointer once.
#[test]
#[ignore = "needs KWin"]
fn a_nudge_reaches_kwin() {
    assert!(MouseJiggle::is_available(), "KWin offered no fake input");

    let mut jiggle = MouseJiggle::between(Duration::from_secs(60), Duration::from_secs(120));
    jiggle.set_screen(Some(Screen { width: 1920, height: 1080 }));
    jiggle.set_activity(Activity::Pointer, Keystroke::Shift);
    assert!(jiggle.nudge_now(), "the nudge reached nothing");
    assert_eq!(jiggle.nudges(), 1);
}
