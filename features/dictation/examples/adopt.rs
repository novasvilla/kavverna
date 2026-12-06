//! Adopts the models other Whisper applications downloaded into Kavverna's own folder, the way
//! the shell does when the model list is first needed, and prints how each one was placed.
//!
//! cargo run -p dictation --example adopt

use dictation::{ModelStore, Placer, elsewhere};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

fn main() -> ExitCode {
    let Some(store) = ModelStore::local() else {
        eprintln!("no home folder");
        return ExitCode::FAILURE;
    };
    let never = AtomicBool::new(false);
    for (model, path) in store.found_elsewhere(&elsewhere()) {
        if store.holds(model) {
            continue;
        }
        let result = store.adopt(model, &path, Placer::SHARED, |_, _| {}, &never);
        match result {
            Ok(placement) => println!("{:<9} {placement:?} from {}", model.id, path.display()),
            Err(err) => println!("{:<9} not adopted from {}: {err}", model.id, path.display()),
        }
    }
    ExitCode::SUCCESS
}
