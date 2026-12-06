use kde_bridge::windows::active_window;

fn on_kwin<T>(work: impl AsyncFnOnce(&zbus::Connection) -> T) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        let connection = zbus::Connection::session().await.expect("a session bus");
        work(&connection).await
    })
}

async fn none_of_ours_loaded(connection: &zbus::Connection) {
    let name = format!("kavverna-{}-0", std::process::id());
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

#[test]
#[ignore = "needs KWin"]
fn the_focused_window_is_found() {
    on_kwin(async |connection| {
        let window = active_window(connection).await.unwrap().expect("a window has focus");
        assert!(!window.id.is_empty());
        assert!(!window.output.is_empty());
        none_of_ours_loaded(connection).await;
    });
}
