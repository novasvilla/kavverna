use kde_bridge::shortcuts::{ALT, CONTROL, SHIFT, Shortcut, ShortcutEvent, serve};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use synthetic_input::{Key, SyntheticInput};

const QT_KEY_F12: i32 = 0x0100_003b;
const CHORD: i32 = CONTROL | ALT | SHIFT | QT_KEY_F12;
const ACTION: &str = "hold";

fn assigned_to(bus: &zbus::blocking::Connection, keys: i32) -> Vec<String> {
    bus.call_method(
        Some("org.kde.kglobalaccel"),
        "/kglobalaccel",
        Some("org.kde.KGlobalAccel"),
        "action",
        &(keys,),
    )
    .and_then(|reply| reply.body().deserialize::<Vec<String>>())
    .unwrap_or_default()
}

fn forget(bus: &zbus::blocking::Connection, component: &str) {
    let removed = bus.call_method(
        Some("org.kde.kglobalaccel"),
        "/kglobalaccel",
        Some("org.kde.KGlobalAccel"),
        "unregister",
        &(component, ACTION),
    );
    if let Err(err) = removed {
        eprintln!("could not unregister {component}: {err}");
    }
}

#[test]
#[ignore = "needs a Plasma session and KWin"]
fn a_held_shortcut_reports_its_release() {
    let bus = zbus::blocking::Connection::session().expect("a session bus");
    assert!(
        assigned_to(&bus, CHORD).is_empty(),
        "Ctrl+Alt+Shift+F12 already belongs to something else"
    );

    let component: &'static str = format!("kavverna-test-{}", std::process::id()).leak();
    let (events, received) = mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let shortcuts = [Shortcut { action: ACTION, friendly: "Hold test", keys: CHORD }];
        runtime.block_on(serve(component, "Kavverna test", &shortcuts, events))
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    while assigned_to(&bus, CHORD).first().map(String::as_str) != Some(component) {
        if Instant::now() > deadline {
            forget(&bus, component);
            panic!("the test chord was never assigned to {component}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // serve subscribes right after registering; give it a moment to reach the bus.
    std::thread::sleep(Duration::from_millis(300));

    let held = SyntheticInput::connect().and_then(|input| {
        input.hold(
            &[Key::LeftCtrl, Key::LeftAlt, Key::LeftShift, Key::F12],
            Duration::from_millis(500),
        )
    });

    let mut seen = Vec::new();
    let quiet = Instant::now() + Duration::from_millis(800);
    while let Some(left) = quiet.checked_duration_since(Instant::now()) {
        match received.recv_timeout(left) {
            Ok(event) => seen.push(event),
            Err(_) => break,
        }
    }

    forget(&bus, component);
    held.expect("the chord was sent");
    assert_eq!(
        seen,
        vec![ShortcutEvent::Pressed(ACTION.into()), ShortcutEvent::Released(ACTION.into())]
    );
}
