use std::fs::{self, File};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;

use dictation::{CATALOGUE, DownloadError, MODEL_SOURCE, ModelStore, download};

#[test]
fn a_plain_http_source_is_refused_before_any_request() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().to_path_buf());

    let result = download(&store, &CATALOGUE[0], &base, |_, _| {}, &AtomicBool::new(false));

    assert!(matches!(result, Err(DownloadError::Insecure)), "{result:?}");
    assert!(listener.accept().is_err(), "a request reached the plain-http server");
    assert!(!store.path(&CATALOGUE[0]).exists());
}

#[test]
fn only_complete_files_are_installed() {
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().to_path_buf());
    let [base, small, medium] = [&CATALOGUE[0], &CATALOGUE[1], &CATALOGUE[2]];
    File::create(dir.path().join(format!("{}.part", base.file)))
        .unwrap()
        .set_len(base.bytes)
        .unwrap();
    File::create(store.path(small)).unwrap().set_len(small.bytes).unwrap();
    File::create(store.path(medium)).unwrap().set_len(medium.bytes - 1).unwrap();

    assert_eq!(store.installed(), vec![small]);
}

#[test]
fn deleting_removes_the_model_and_its_part() {
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().to_path_buf());
    let small = &CATALOGUE[1];
    File::create(store.path(small)).unwrap().set_len(small.bytes).unwrap();
    File::create(dir.path().join(format!("{}.part", small.file))).unwrap();

    store.delete(small).unwrap();
    store.delete(small).unwrap();

    assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
}

#[test]
#[ignore = "downloads 148 MB from huggingface.co"]
fn the_base_model_downloads_from_hugging_face() {
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().to_path_buf());
    let base = CATALOGUE.iter().find(|model| model.id == "base").unwrap();

    download(&store, base, MODEL_SOURCE, |_, _| {}, &AtomicBool::new(false)).unwrap();

    assert_eq!(store.installed(), vec![base]);
}
