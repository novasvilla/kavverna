use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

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

/// Where other Whisper applications keep the same published files, relative to the home folder.
pub const ELSEWHERE: &[&str] = &[
    ".local/share/whisper",
    ".local/share/com.pais.handy/models",
    ".cache/hyperframes/whisper/models",
    ".cache/whisper",
    ".local/share/pywhispercpp/models",
];

/// `ELSEWHERE` under the user's home folder.
pub fn elsewhere() -> Vec<PathBuf> {
    directories::BaseDirs::new().map(|dirs| elsewhere_in(dirs.home_dir())).unwrap_or_default()
}

pub fn elsewhere_in(home: &Path) -> Vec<PathBuf> {
    ELSEWHERE.iter().map(|folder| home.join(folder)).collect()
}

const TURBO_MEMORY: u64 = 4 << 30;
const COMPRESSED_TURBO_MEMORY: u64 = 2 << 30;

/// The model to offer first. The turbo models need a discrete card: the compressed one took 8 s
/// a take on the processor, while on a card it matches turbo's error rate in a third the memory.
pub fn recommend(memory_bytes: Option<u64>, discrete: bool, _language: &str) -> &'static Model {
    // Every catalogue entry is multilingual, so the language never narrows the choice.
    let id = match memory_bytes {
        Some(memory) if discrete && memory >= TURBO_MEMORY => "turbo",
        Some(memory) if discrete && memory >= COMPRESSED_TURBO_MEMORY => "turbo-q5",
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

    /// Files in `roots` at the exact size of a model this store lacks, voice detection
    /// included. Only the size is compared here; `adopt` checks the hash.
    pub fn found_elsewhere(&self, roots: &[PathBuf]) -> Vec<(&'static Model, PathBuf)> {
        let wanted: Vec<&'static Model> =
            CATALOGUE.iter().chain([&VAD]).filter(|model| !self.holds(model)).collect();
        let mut found = Vec::new();
        for root in roots.iter().filter(|root| root.as_path() != self.0) {
            let Ok(entries) = fs::read_dir(root) else {
                continue;
            };
            let mut files: Vec<(PathBuf, u64)> = entries
                .flatten()
                .filter_map(|entry| {
                    let path = entry.path();
                    let meta = fs::metadata(&path).ok()?;
                    meta.is_file().then_some((path, meta.len()))
                })
                .collect();
            files.sort();
            for (path, bytes) in files {
                if let Some(model) = wanted.iter().find(|model| model.bytes == bytes) {
                    found.push((*model, path));
                }
            }
        }
        found
    }

    /// Places a model found elsewhere in this store once its SHA-256 matches, by what `placer`
    /// shares (a clone of the blocks, then a hard link), then by a copy if it allows one.
    /// `from` is only ever read. `progress` gets bytes checked and bytes expected.
    pub fn adopt(
        &self,
        model: &Model,
        from: &Path,
        placer: Placer,
        mut progress: impl FnMut(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<Placement, AdoptError> {
        fs::create_dir_all(&self.0)?;
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700))?;
        // A hard link to a symlink links the symlink itself, which dangles once its target goes.
        let from = &fs::canonicalize(from)?;
        if fs::metadata(from)?.len() != model.bytes {
            return Err(AdoptError::Checksum);
        }
        let part = self.part(model);
        // A stale partial download would make the clone and the link fail on an existing name.
        match fs::remove_file(&part) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        let mut report = |checked| progress(checked, model.bytes);
        // What is hashed is what this store now holds, not what the source held a moment ago.
        let (placement, checked) = match (placer.share)(from, &part) {
            Some(placement) => (placement, digest(&part, &mut report, cancel)),
            None if placer.copy => (Placement::Copy, copy_hashing(from, &part, report, cancel)),
            None => return Err(AdoptError::WouldCopy),
        };
        let verified = match checked {
            Ok(Some(sha256)) if sha256 == model.sha256 => Ok(()),
            Ok(Some(_)) => Err(AdoptError::Checksum),
            Ok(None) => Err(AdoptError::Cancelled),
            Err(err) => Err(err.into()),
        };
        if let Err(err) = verified {
            match fs::remove_file(&part) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => return Err(err),
            }
        }
        fs::rename(&part, self.path(model))?;
        File::open(&self.0)?.sync_all()?;
        Ok(placement)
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

/// How an adopted model reached the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Clone,
    Link,
    Copy,
}

#[derive(Debug, thiserror::Error)]
pub enum AdoptError {
    #[error("the file does not match its published checksum")]
    Checksum,
    #[error("the check was cancelled")]
    Cancelled,
    #[error("only a full copy could place the model")]
    WouldCopy,
    #[error("could not place the model: {0}")]
    Disk(#[from] io::Error),
}

/// How `ModelStore::adopt` may place a model. A copy costs the model's full size on disk, so
/// it is only allowed when somebody asked for the model.
#[derive(Clone, Copy)]
pub struct Placer {
    pub share: fn(&Path, &Path) -> Option<Placement>,
    pub copy: bool,
}

impl Placer {
    pub const SHARED: Self = Self { share, copy: false };
    pub const COPYING: Self = Self { share, copy: true };
}

/// A clone of the blocks, else a hard link, which fails across filesystems.
pub fn share(from: &Path, to: &Path) -> Option<Placement> {
    if reflink_copy::reflink(from, to).is_ok() {
        return Some(Placement::Clone);
    }
    fs::hard_link(from, to).is_ok().then_some(Placement::Link)
}

/// Copies and hashes in one pass, so a copy reads the source once.
fn copy_hashing(
    from: &Path,
    to: &Path,
    mut progress: impl FnMut(u64),
    cancel: &AtomicBool,
) -> io::Result<Option<String>> {
    let mut source = File::open(from)?;
    let mut target = File::options().write(true).create_new(true).open(to)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    let mut copied = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let read = source.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        target.write_all(&buffer[..read])?;
        copied += read as u64;
        progress(copied);
    }
    target.sync_all()?;
    Ok(Some(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()))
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
    if digest(&part, |_| {}, &AtomicBool::new(false))?.as_deref() != Some(model.sha256) {
        fs::remove_file(&part)?;
        return Err(DownloadError::Checksum);
    }
    fs::rename(&part, store.path(model))?;
    File::open(&store.0)?.sync_all()?;
    Ok(())
}

/// `None` when cancelled. `progress` gets the bytes hashed so far.
fn digest(
    path: &Path,
    mut progress: impl FnMut(u64),
    cancel: &AtomicBool,
) -> io::Result<Option<String>> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    let mut hashed = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        hashed += read as u64;
        progress(hashed);
    }
    Ok(Some(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()))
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
    fn a_discrete_card_of_exactly_four_gib_gets_turbo() {
        assert_eq!(recommend(Some(4 * GIB), true, "es").id, "turbo");
    }

    #[test]
    fn a_discrete_card_between_two_and_four_gib_gets_the_compressed_turbo() {
        assert_eq!(recommend(Some(2 * GIB), true, "es").id, "turbo-q5");
        assert_eq!(recommend(Some(3 * GIB), true, "es").id, "turbo-q5");
        assert_eq!(recommend(Some(4 * GIB - 1), true, "es").id, "turbo-q5");
    }

    #[test]
    fn a_discrete_card_under_two_gib_gets_small() {
        assert_eq!(recommend(Some(2 * GIB - 1), true, "es").id, "small");
        assert_eq!(recommend(Some(GIB), true, "es").id, "small");
    }

    #[test]
    fn a_discrete_card_of_unknown_memory_gets_small() {
        assert_eq!(recommend(None, true, "es").id, "small");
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

    fn catalogued(id: &str) -> &'static Model {
        CATALOGUE.iter().find(|model| model.id == id).unwrap()
    }

    /// Sparse, so a gigabyte-sized model costs nothing on disk or in a tmpfs.
    fn sized(path: &Path, bytes: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(path).unwrap().set_len(bytes).unwrap();
    }

    fn home_and_store() -> (tempfile::TempDir, ModelStore) {
        let home = tempfile::tempdir().unwrap();
        let store = ModelStore::at(home.path().join(".local/share/kavverna/models"));
        (home, store)
    }

    #[test]
    fn a_file_at_a_models_size_is_found_whatever_its_name() {
        let (home, store) = home_and_store();
        let (small, base) = (catalogued("small"), catalogued("base"));
        let handy = home.path().join(".local/share/com.pais.handy/models/ggml-small.bin");
        let renamed = home.path().join(".cache/whisper/base.bin");
        sized(&handy, small.bytes);
        sized(&renamed, base.bytes);

        let found = store.found_elsewhere(&elsewhere_in(home.path()));

        assert_eq!(found, [(small, handy), (base, renamed)]);
    }

    #[test]
    fn a_file_of_the_wrong_size_is_ignored() {
        let (home, store) = home_and_store();
        let small = catalogued("small");
        sized(&home.path().join(".local/share/whisper/ggml-small.bin"), small.bytes - 1);
        sized(&home.path().join(".local/share/whisper/whisper-medium-q4_1.bin"), 491_852_915);

        assert!(store.found_elsewhere(&elsewhere_in(home.path())).is_empty());
    }

    #[test]
    fn a_model_already_installed_is_not_offered() {
        let (home, store) = home_and_store();
        let small = catalogued("small");
        sized(&store.path(small), small.bytes);
        sized(&home.path().join(".local/share/whisper/ggml-small.bin"), small.bytes);

        assert!(store.found_elsewhere(&elsewhere_in(home.path())).is_empty());
        assert!(store.found_elsewhere(&[store.root().to_owned()]).is_empty());
    }

    #[test]
    fn voice_detection_is_found_too() {
        let (home, store) = home_and_store();
        let vad = home.path().join(".local/share/whisper").join(VAD.file);
        sized(&vad, VAD.bytes);

        assert_eq!(store.found_elsewhere(&elsewhere_in(home.path())), [(&VAD, vad)]);
    }

    fn source_holding(home: &Path, body: &[u8]) -> PathBuf {
        let path = home.join(".local/share/whisper/ggml-fake.bin");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        path
    }

    #[test]
    fn an_adopted_model_is_verified_and_its_source_left_as_it_was() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let (home, store) = home_and_store();
        let source = source_holding(home.path(), &body);
        let mut hashed = 0;

        store
            .adopt(model, &source, Placer::SHARED, |held, _| hashed = held, &AtomicBool::new(false))
            .unwrap();

        assert_eq!(fs::read(store.path(model)).unwrap(), body);
        assert!(!store.part(model).exists());
        assert_eq!(hashed, model.bytes);
        assert_eq!(fs::read(&source).unwrap(), body);
        let mode = fs::metadata(&source).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
    }

    #[test]
    fn a_model_reached_through_a_symlink_is_adopted_as_the_file_itself() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let (home, store) = home_and_store();
        let real = home.path().join("elsewhere/ggml-fake.bin");
        fs::create_dir_all(real.parent().unwrap()).unwrap();
        fs::write(&real, &body).unwrap();
        let root = home.path().join(".local/share/whisper");
        fs::create_dir_all(&root).unwrap();
        let link = root.join("ggml-fake.bin");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        store.adopt(model, &link, Placer::SHARED, |_, _| {}, &AtomicBool::new(false)).unwrap();
        fs::remove_file(&real).unwrap();
        fs::write(&real, b"replaced by the other app").unwrap();

        let adopted = fs::symlink_metadata(store.path(model)).unwrap();
        assert!(adopted.file_type().is_file());
        assert_eq!(fs::read(store.path(model)).unwrap(), body);
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    }

    #[test]
    fn a_file_that_fails_the_checksum_is_not_adopted_and_stays_put() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let mut other = body.clone();
        other[1000] ^= 0xff;
        let (home, store) = home_and_store();
        let source = source_holding(home.path(), &other);

        let result =
            store.adopt(model, &source, Placer::SHARED, |_, _| {}, &AtomicBool::new(false));

        assert!(matches!(result, Err(AdoptError::Checksum)), "{result:?}");
        assert!(!store.path(model).exists());
        assert!(!store.part(model).exists());
        assert_eq!(fs::read(&source).unwrap(), other);
    }

    #[test]
    fn a_cancelled_check_leaves_nothing_behind() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let (home, store) = home_and_store();
        let source = source_holding(home.path(), &body);

        let result = store.adopt(model, &source, Placer::SHARED, |_, _| {}, &AtomicBool::new(true));

        assert!(matches!(result, Err(AdoptError::Cancelled)), "{result:?}");
        assert!(!store.path(model).exists());
        assert!(!store.part(model).exists());
        assert_eq!(fs::read(&source).unwrap(), body);
    }

    /// Another filesystem, where neither a clone nor a hard link can share the blocks.
    const UNSHARED: fn(&Path, &Path) -> Option<Placement> = |_, _| None;

    #[test]
    fn a_model_that_only_a_copy_could_place_is_left_where_it_is() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let (home, store) = home_and_store();
        let source = source_holding(home.path(), &body);
        let placer = Placer { share: UNSHARED, copy: false };

        let result = store.adopt(model, &source, placer, |_, _| {}, &AtomicBool::new(false));

        assert!(matches!(result, Err(AdoptError::WouldCopy)), "{result:?}");
        assert!(!store.path(model).exists());
        assert!(!store.part(model).exists());
    }

    #[test]
    fn a_copy_when_asked_is_a_verified_file_of_its_own() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let (home, store) = home_and_store();
        let source = source_holding(home.path(), &body);
        let placer = Placer { share: UNSHARED, copy: true };
        let mut copied = 0;

        let placement = store
            .adopt(model, &source, placer, |held, _| copied = held, &AtomicBool::new(false))
            .unwrap();
        fs::write(&source, b"changed").unwrap();

        assert_eq!(placement, Placement::Copy);
        assert_eq!(copied, model.bytes);
        assert_eq!(fs::read(store.path(model)).unwrap(), body);
        assert!(!store.part(model).exists());
    }

    #[test]
    fn a_copy_that_fails_the_checksum_leaves_nothing() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let mut other = body.clone();
        other[0] ^= 0xff;
        let (home, store) = home_and_store();
        let source = source_holding(home.path(), &other);
        let placer = Placer { share: UNSHARED, copy: true };

        let result = store.adopt(model, &source, placer, |_, _| {}, &AtomicBool::new(false));

        assert!(matches!(result, Err(AdoptError::Checksum)), "{result:?}");
        assert!(!store.path(model).exists());
        assert!(!store.part(model).exists());
        assert_eq!(fs::read(&source).unwrap(), other);
    }
}
