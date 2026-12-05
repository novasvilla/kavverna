//! Which window has focus, and giving it back, through KWin scripts.
//!
//! KWin exposes no window list over D-Bus on Wayland. A script can read and set
//! `workspace.activeWindow`, and calls back over D-Bus with what it found.

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::oneshot;

const ANSWER: Duration = Duration::from_secs(1);
const REPORT_INTERFACE: &str = "dev.kavverna.WindowReport";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowRef {
    /// KWin's `internalId`, stable for as long as the window exists.
    pub id: String,
    /// The name of the output the window is on.
    pub output: String,
}

#[derive(Debug, thiserror::Error)]
pub enum WindowError {
    #[error("no session bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("could not write the KWin script: {0}")]
    Script(#[from] std::io::Error),
    #[error("no XDG_RUNTIME_DIR for the KWin script")]
    NoRuntimeDir,
    #[error("KWin refused the script")]
    Refused,
    #[error("KWin did not answer")]
    Silent,
}

#[zbus::proxy(
    interface = "org.kde.kwin.Scripting",
    default_service = "org.kde.KWin",
    default_path = "/Scripting"
)]
trait Scripting {
    #[zbus(name = "loadScript")]
    fn load_script(&self, file_path: &str, plugin_name: &str) -> zbus::Result<i32>;
    #[zbus(name = "unloadScript")]
    fn unload_script(&self, plugin_name: &str) -> zbus::Result<bool>;
}

struct Report {
    answer: Mutex<Option<oneshot::Sender<(String, String)>>>,
}

#[zbus::interface(name = "dev.kavverna.WindowReport")]
impl Report {
    // The macro would publish this as `Report`, and the script calls it by its own name.
    #[zbus(name = "report")]
    fn report(&self, id: String, output: String) {
        if let Some(answer) = self.answer.lock().ok().and_then(|mut held| held.take()) {
            let _ = answer.send((id, output));
        }
    }
}

/// The window with focus now, or `None` when nothing has it.
pub async fn active_window(
    connection: &zbus::Connection,
) -> Result<Option<WindowRef>, WindowError> {
    let body = "const w = workspace.activeWindow;\n\
                report(w ? String(w.internalId) : \"\", w && w.output ? w.output.name : \"\");";
    let (id, output) = ask(connection, body).await?;
    Ok((!id.is_empty()).then_some(WindowRef { id, output }))
}

/// Gives the window focus again. False when it has closed since.
pub async fn activate(
    connection: &zbus::Connection,
    window: &WindowRef,
) -> Result<bool, WindowError> {
    let body = format!(
        "const id = {};\n\
         const w = workspace.windowList().find(each => String(each.internalId) === id);\n\
         if (w) {{ workspace.activeWindow = w; }}\n\
         report(w ? id : \"\", \"\");",
        js_string(&window.id)
    );
    let (id, _) = ask(connection, &body).await?;
    Ok(!id.is_empty())
}

/// Runs a script whose body calls `report(id, output)` once, and returns what it reported.
async fn ask(connection: &zbus::Connection, body: &str) -> Result<(String, String), WindowError> {
    static ASKED: AtomicU64 = AtomicU64::new(0);
    let serial = ASKED.fetch_add(1, Ordering::Relaxed);
    let name = format!("kavverna-{}-{serial}", std::process::id());
    let path = format!("/dev/kavverna/WindowReport{}_{serial}", std::process::id());
    let service = connection.unique_name().ok_or(WindowError::Silent)?.to_string();

    let (answer, answered) = oneshot::channel();
    connection
        .object_server()
        .at(path.as_str(), Report { answer: Mutex::new(Some(answer)) })
        .await?;

    let script = format!(
        "function report(id, output) {{\n\
           callDBus({}, {}, {}, \"report\", id, output);\n\
         }}\n{body}\n",
        js_string(&service),
        js_string(&path),
        js_string(REPORT_INTERFACE),
    );
    let outcome = run(connection, &name, &script, answered).await;

    let _ = connection.object_server().remove::<Report, _>(path.as_str()).await;
    outcome
}

async fn run(
    connection: &zbus::Connection,
    name: &str,
    script: &str,
    answered: oneshot::Receiver<(String, String)>,
) -> Result<(String, String), WindowError> {
    let file = write_script(name, script)?;
    let scripting = ScriptingProxy::new(connection).await?;
    let loaded = scripting.load_script(&file.0.to_string_lossy(), name).await;
    let outcome = match loaded {
        Ok(id) if id >= 0 => {
            let started = connection
                .call_method(
                    Some("org.kde.KWin"),
                    format!("/Scripting/Script{id}").as_str(),
                    Some("org.kde.kwin.Script"),
                    "run",
                    &(),
                )
                .await;
            match started {
                Ok(_) => match tokio::time::timeout(ANSWER, answered).await {
                    Ok(Ok(answer)) => Ok(answer),
                    _ => Err(WindowError::Silent),
                },
                Err(err) => Err(err.into()),
            }
        }
        Ok(_) => Err(WindowError::Refused),
        Err(err) => Err(err.into()),
    };
    let _ = scripting.unload_script(name).await;
    outcome
}

/// Removed when dropped, whichever way the run ends.
struct ScriptFile(PathBuf);

impl Drop for ScriptFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// In the runtime directory, readable by nobody else: KWin runs whatever the file says.
fn write_script(name: &str, script: &str) -> Result<ScriptFile, WindowError> {
    let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or(WindowError::NoRuntimeDir)?)
        .join("kavverna");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let path = dir.join(format!("{name}.js"));
    let mut open = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)?;
    let file = ScriptFile(path);
    open.write_all(script.as_bytes())?;
    Ok(file)
}

/// A JavaScript string literal that no input can break out of.
fn js_string(text: &str) -> String {
    let mut literal = String::from("\"");
    for unit in text.encode_utf16() {
        match unit {
            0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a | 0x2d | 0x2e | 0x2f | 0x3a | 0x5f => {
                literal.push(char::from(unit as u8))
            }
            _ => literal.push_str(&format!("\\u{unit:04x}")),
        }
    }
    literal.push('"');
    literal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_js_string_keeps_plain_text_readable() {
        assert_eq!(js_string(":1.42"), "\":1.42\"");
        assert_eq!(js_string("/dev/kavverna/WindowReport7_0"), "\"/dev/kavverna/WindowReport7_0\"");
    }

    #[test]
    fn a_js_string_escapes_everything_that_could_end_it() {
        assert_eq!(
            js_string("\"); x(\"\n"),
            "\"\\u0022\\u0029\\u003b\\u0020x\\u0028\\u0022\\u000a\""
        );
        assert_eq!(js_string("{é}"), "\"\\u007b\\u00e9\\u007d\"");
    }
}
