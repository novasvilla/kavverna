use kde_bridge::windows::{WindowRef, activate, active_window};

fn on_kwin<T>(work: impl AsyncFnOnce(&zbus::Connection) -> T) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        let connection = zbus::Connection::session().await.expect("a session bus");
        work(&connection).await
    })
}

/// Both tests share one process, so between them they use the first four script names.
async fn none_of_ours_loaded(connection: &zbus::Connection) {
    for serial in 0..4 {
        let name = format!("kavverna-{}-{serial}", std::process::id());
        let reply = connection
            .call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "isScriptLoaded",
                &(name.as_str(),),
            )
            .await
            .expect("KWin answers");
        assert!(!reply.body().deserialize::<bool>().unwrap(), "{name} stayed loaded");
    }
}

#[test]
#[ignore = "needs KWin, and refocuses the window that already has focus"]
fn the_focused_window_is_found_and_refocused() {
    on_kwin(async |connection| {
        let window = active_window(connection).await.unwrap().expect("a window has focus");
        assert!(!window.id.is_empty());
        assert!(!window.output.is_empty());
        assert!(activate(connection, &window).await.unwrap());
        none_of_ours_loaded(connection).await;
    });
}

#[test]
#[ignore = "needs KWin"]
fn a_window_that_does_not_exist_is_not_refocused() {
    on_kwin(async |connection| {
        let gone = WindowRef {
            id: "{00000000-0000-0000-0000-000000000000}".into(),
            output: String::new(),
        };
        assert!(!activate(connection, &gone).await.unwrap());
        none_of_ours_loaded(connection).await;
    });
}
