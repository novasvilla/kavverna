use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use sha2::{Digest, Sha256};

/// A speech model file as published, with the size and hash a download is checked against.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    pub id: &'static str,
    pub file: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub multilingual: bool,
}

pub const MODEL_SOURCE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";
pub const VAD_SOURCE: &str = "https://huggingface.co/ggml-org/whisper-vad/resolve/main/";

pub const CATALOGUE: &[Model] = &[
    Model {
        id: "base",
        file: "ggml-base.bin",
        bytes: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
        multilingual: true,
    },
    Model {
        id: "small",
        file: "ggml-small.bin",
        bytes: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
        multilingual: true,
    },
    Model {
        id: "medium",
        file: "ggml-medium.bin",
        bytes: 1_533_763_059,
        sha256: "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
        multilingual: true,
    },
    Model {
        id: "turbo-q5",
        file: "ggml-large-v3-turbo-q5_0.bin",
        bytes: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        multilingual: true,
    },
    Model {
        id: "turbo",
        file: "ggml-large-v3-turbo.bin",
        bytes: 1_624_555_275,
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
        multilingual: true,
    },
    Model {
        id: "large-v3",
        file: "ggml-large-v3.bin",
        bytes: 3_095_033_483,
        sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2",
        multilingual: true,
    },
];

/// Voice activity detection, fetched from `VAD_SOURCE` alongside the first speech model.
pub const VAD: Model = Model {
    id: "vad",
    file: "ggml-silero-v5.1.2.bin",
    bytes: 885_098,
    sha256: "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf",
    multilingual: true,
};

const RECOMMENDED_MEMORY: u64 = 4 << 30;

/// The model to offer first: the large turbo model needs a discrete card with room for it.
pub fn recommend(memory_bytes: Option<u64>, discrete: bool, _language: &str) -> &'static Model {
    // Every catalogue entry is multilingual, so the language never narrows the choice.
    let id = match memory_bytes {
        Some(memory) if discrete && memory >= RECOMMENDED_MEMORY => "turbo",
        _ => "small",
    };
    CATALOGUE.iter().find(|model| model.id == id).expect("recommended model is catalogued")
}

/// The directory speech models live in, one file per model under its published name.
#[derive(Clone, Debug)]
pub struct ModelStore(PathBuf);

impl ModelStore {
    pub fn at(root: PathBuf) -> Self {
        Self(root)
    }

    /// `$XDG_DATA_HOME/kavverna/models`, where the shell loads models from.
    pub fn local() -> Option<Self> {
        directories::ProjectDirs::from("dev", "", "kavverna")
            .map(|dirs| Self(dirs.data_dir().join("models")))
    }

    pub fn root(&self) -> &Path {
        &self.0
    }

    pub fn path(&self, model: &Model) -> PathBuf {
        self.0.join(model.file)
    }

    fn part(&self, model: &Model) -> PathBuf {
        self.0.join(format!("{}.part", model.file))
    }

    /// Only the size is compared: hashing gigabytes on every listing is too slow, and a file only
    /// reaches its final name after its hash was checked.
    pub fn holds(&self, model: &Model) -> bool {
        fs::metadata(self.path(model)).is_ok_and(|meta| meta.is_file() && meta.len() == model.bytes)
    }

    pub fn installed(&self) -> Vec<&'static Model> {
        CATALOGUE.iter().filter(|model| self.holds(model)).collect()
    }

    /// Removes the model and any unfinished download of it.
    pub fn delete(&self, model: &Model) -> io::Result<()> {
        for path in [self.path(model), self.part(model)] {
            match fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("download failed: {0}")]
    Network(String),
    #[error("the server answered {0}")]
    Status(u16),
    #[error("the download ended early; it resumes from where it stopped")]
    Interrupted,
    #[error("the downloaded file does not match its published checksum")]
    Checksum,
    #[error("the model source is not https")]
    Insecure,
    #[error("the download was cancelled")]
    Cancelled,
    #[error("could not write the model: {0}")]
    Disk(#[from] io::Error),
}

impl From<https_download::DownloadError> for DownloadError {
    fn from(error: https_download::DownloadError) -> Self {
        use https_download::DownloadError as Transfer;
        match error {
            Transfer::Network(reason) => Self::Network(reason),
            Transfer::Status(code) => Self::Status(code),
            Transfer::Interrupted => Self::Interrupted,
            Transfer::Insecure => Self::Insecure,
            Transfer::Cancelled => Self::Cancelled,
            Transfer::Disk(error) => Self::Disk(error),
            other @ (Transfer::TooLarge(_) | Transfer::TimedOut) => {
                Self::Network(other.to_string())
            }
        }
    }
}

/// Fetches `base_url` + the model's file into the store, resuming an earlier `.part` and moving
/// it into place only once its SHA-256 matches. `progress` gets bytes held and bytes expected.
/// Only https is followed, redirects included.
pub fn download(
    store: &ModelStore,
    model: &Model,
    base_url: &str,
    progress: impl FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), DownloadError> {
    fs::create_dir_all(&store.0)?;
    fs::set_permissions(&store.0, fs::Permissions::from_mode(0o700))?;
    let url = format!("{base_url}{}", model.file);
    https_download::download(
        &url,
        &store.part(model),
        Some(model.bytes),
        Some(model.bytes),
        None,
        progress,
        cancel,
    )?;
    install(store, model)
}

/// Moves a complete `.part` to the model's name, or removes it when its hash is wrong.
fn install(store: &ModelStore, model: &Model) -> Result<(), DownloadError> {
    let part = store.part(model);
    if sha256_of(&part)? != model.sha256 {
        fs::remove_file(&part)?;
        return Err(DownloadError::Checksum);
    }
    fs::rename(&part, store.path(model))?;
    File::open(&store.0)?.sync_all()?;
    Ok(())
}

fn sha256_of(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    #[test]
    fn a_discrete_card_with_room_gets_turbo() {
        assert_eq!(recommend(Some(8 * GIB), true, "es").id, "turbo");
    }

    #[test]
    fn a_small_discrete_card_gets_small() {
        assert_eq!(recommend(Some(2 * GIB), true, "es").id, "small");
    }

    #[test]
    fn an_integrated_card_gets_small() {
        assert_eq!(recommend(None, false, "es").id, "small");
        assert_eq!(recommend(Some(46 * GIB), false, "en").id, "small");
    }

    #[test]
    fn every_model_speaks_every_language() {
        assert!(CATALOGUE.iter().all(|model| model.multilingual));
    }

    fn model_of(bytes: &[u8]) -> &'static Model {
        let sha256: String =
            Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        Box::leak(Box::new(Model {
            id: "fake",
            file: "ggml-fake.bin",
            bytes: bytes.len() as u64,
            sha256: Box::leak(sha256.into_boxed_str()),
            multilingual: true,
        }))
    }

    fn store_holding(part: &[u8]) -> (tempfile::TempDir, ModelStore) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("ggml-fake.bin.part"), part).unwrap();
        let store = ModelStore::at(dir.path().to_path_buf());
        (dir, store)
    }

    #[test]
    fn a_verified_part_is_moved_into_place() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let (_dir, store) = store_holding(&body);

        install(&store, model).unwrap();

        assert_eq!(fs::read(store.path(model)).unwrap(), body);
        assert!(!store.part(model).exists());
    }

    #[test]
    fn wrong_bytes_fail_the_checksum_and_leave_nothing() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let mut wrong = body.clone();
        wrong[1000] ^= 0xff;
        let (_dir, store) = store_holding(&wrong);

        let result = install(&store, model);

        assert!(matches!(result, Err(DownloadError::Checksum)), "{result:?}");
        assert!(!store.path(model).exists());
        assert!(!store.part(model).exists());
    }

    #[test]
    fn a_complete_part_installs_without_reaching_the_network() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::at(dir.path().join("models"));
        fs::create_dir(store.root()).unwrap();
        fs::write(store.part(model), &body).unwrap();

        download(&store, model, "https://127.0.0.1:9/", |_, _| {}, &AtomicBool::new(false))
            .unwrap();

        assert_eq!(fs::read(store.path(model)).unwrap(), body);
        let mode = fs::metadata(store.root()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}
