use std::path::{Path, PathBuf};

// Split so this file never matches itself if it is ever moved under `src`.
const MARKER: &str = concat!("#[cxx_qt", "::bridge");

/// Every Rust file under `root` that declares a bridge, sorted so two builds of the same tree
/// generate the same code.
pub fn bridge_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect(root, &mut found);
    found.sort();
    found
}

fn collect(directory: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        panic!("{} is missing, so there is no shell to build", directory.display());
    };
    for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        if path.is_dir() {
            collect(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && std::fs::read_to_string(&path)
                .is_ok_and(|text| text.lines().any(|line| line.trim_start().starts_with(MARKER)))
        {
            found.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bridge_file_is_found() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let found: Vec<String> = bridge_files(&src)
            .iter()
            .map(|path| path.strip_prefix(&src).unwrap().display().to_string())
            .collect();

        assert_eq!(
            found,
            [
                "agent_usage_view.rs",
                "awake_view.rs",
                "clipboard_view.rs",
                "dictation_view.rs",
                "features_view.rs",
                "guide_view.rs",
                "jiggle_view.rs",
                "mixer_view.rs",
                "panel.rs",
                "process_view.rs",
                "quick_toggles_view.rs",
                "shelf_view.rs",
                "theme_view.rs",
                "updates_view.rs",
                "vitals_view.rs",
            ]
        );
    }

    #[test]
    fn no_two_bridge_files_share_a_name() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stems: Vec<_> =
            bridge_files(&src).iter().map(|path| path.file_stem().unwrap().to_owned()).collect();
        let count = stems.len();
        stems.sort();
        stems.dedup();
        assert_eq!(stems.len(), count);
    }
}
