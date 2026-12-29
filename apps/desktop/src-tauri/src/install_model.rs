//! Installs a language model after the user agreed: the window asks once, and
//! Settings offers it later. Where an Ollama of the user answers, it gets the
//! model; else Roligmail installs one of its own first.
//!
//! Only on Linux: a Mac has a model of its own.

use crate::commands::{CmdResult, err};
use crate::engine::Engine;
use crate::preferences;
use crate::settings::{ModelChoice, SettingsFile};
use crate::state::AppState;
use crate::translation;
use roligmail_core::lock::private_dir;
use roligmail_core::ollama::{self, InstallError, MODELS, Offered};
use roligmail_core::summary::{self, Outcome};
use roligmail_core::translate::Cancel;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Emitter, Manager, State};

/// In the data folder. The program and the models; nothing of a mail.
const FOLDER: &str = "ollama";
/// Free space that stays after an installation.
const SPARE: u64 = 1_000_000_000;
/// The window hears of the progress at most this often.
const TELL: Duration = Duration::from_millis(250);

/// The installation or the test that runs.
#[derive(Default)]
pub struct Installer(Mutex<Option<Cancel>>);

/// Frees the [`Installer`] at the end.
struct Turn<'a>(&'a Installer);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap() = None;
    }
}

impl Installer {
    fn turn(&self) -> CmdResult<(Turn<'_>, Cancel)> {
        let mut running = self.0.lock().unwrap();
        if running.is_some() {
            return Err("Roligmail is busy with a model already.".into());
        }
        let cancel = Cancel::new();
        *running = Some(cancel.clone());
        Ok((Turn(self), cancel))
    }
}

pub fn folder(app: &AppHandle) -> PathBuf {
    app.state::<AppState>().data_dir().join(FOLDER)
}

/// Starts the model that Roligmail installed, if the user has one.
pub fn start(app: &AppHandle) {
    let choice = app.state::<SettingsFile>().get().local_model;
    if cfg!(target_os = "linux") && choice.own {
        app.state::<Engine>().start(&folder(app));
        // So that the first mail knows that there will be a summary.
        std::thread::spawn({
            let app = app.clone();
            move || {
                app.state::<Engine>().wait();
                app.state::<SettingsFile>().get().provider().model();
            }
        });
    }
}

/// What the user must know before they agree.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// The user has not answered yet.
    ask: bool,
    models: Vec<OfferedModel>,
    /// The program that comes with it; `None` when there is one already.
    program: Option<ProgramInfo>,
    /// The model goes into `folder`, and not to an Ollama of the user.
    own: bool,
    folder: String,
    free_bytes: u64,
    memory_bytes: u64,
    /// The installed program is older than the one Roligmail knows.
    outdated: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct OfferedModel {
    name: &'static str,
    bytes: u64,
    /// Free space that the installation needs.
    needs: u64,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct ProgramInfo {
    version: &'static str,
    bytes: u64,
}

/// Whether an Ollama of the user answers.
fn users_own(choice: &ModelChoice) -> bool {
    !choice.own && choice.server().is_some_and(|s| s.models().is_some())
}

/// Bytes that must be free for `model`; the archive of the program is deleted
/// before the model comes.
fn needs(model: Offered, program: Option<ollama::Space>) -> u64 {
    let (first, stays) = program.map_or((0, 0), |p| (p.while_installing, p.stays));
    first.max(stays + model.bytes) + SPARE
}

/// `None`: there is nothing to install on this computer.
#[tauri::command]
pub async fn model_offer(app: AppHandle) -> CmdResult<Option<Offer>> {
    spawn_blocking(move || offer(&app)).await.map_err(err)
}

fn offer(app: &AppHandle) -> Option<Offer> {
    let program = ollama::program_bytes()?;
    let settings = app.state::<SettingsFile>().get();
    let choice = &settings.local_model;
    let dir = folder(app);
    let current = ollama::is_current(&dir);
    let own = !users_own(choice);
    let wanted = own && !current;
    let space = wanted.then(|| ollama::program_space(has_nvidia()));
    Some(Offer {
        ask: !settings.model_asked && choice.name.is_none(),
        models: MODELS
            .iter()
            .map(|m| OfferedModel {
                name: m.name,
                bytes: m.bytes,
                needs: needs(*m, space),
            })
            .collect(),
        program: wanted.then_some(ProgramInfo {
            version: ollama::VERSION,
            bytes: program,
        }),
        own,
        folder: dir.display().to_string(),
        free_bytes: free_bytes(&dir).unwrap_or(u64::MAX),
        memory_bytes: memory_bytes().unwrap_or(0),
        outdated: choice.own && !current,
    })
}

fn has_nvidia() -> bool {
    Path::new("/proc/driver/nvidia/version").exists()
}

/// Of the disk that holds `dir`, or will.
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let there = dir.ancestors().find(|p| p.exists())?;
    let path = std::ffi::CString::new(there.as_os_str().as_bytes()).ok()?;
    let mut disk = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the path ends with a zero, and `disk` is read only after the
    // call has filled it.
    let disk = unsafe {
        (libc::statvfs(path.as_ptr(), disk.as_mut_ptr()) == 0).then(|| disk.assume_init())
    }?;
    #[allow(clippy::unnecessary_cast)] // 32 bits on a Mac.
    Some(disk.f_bavail as u64 * disk.f_frsize as u64)
}

fn memory_bytes() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = info.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kib * 1024)
}

/// The user said no, or closed the question. It does not come again.
#[tauri::command]
pub fn decline_model(settings: State<'_, SettingsFile>) -> CmdResult<()> {
    settings.update(|s| s.model_asked = true).map_err(err)
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum Step {
    Program,
    /// Unpacks and starts it.
    Start,
    Model,
}

/// Installs `name` and chooses it. Sends `model-progress`. `false`: the user
/// cancelled.
#[tauri::command]
pub async fn install_model(app: AppHandle, name: String) -> CmdResult<bool> {
    let model = MODELS.into_iter().find(|m| m.name == name);
    let model = model.ok_or("Roligmail does not know this model.")?;
    spawn_blocking(move || {
        let installer = app.state::<Installer>();
        let (_turn, cancel) = installer.turn()?;
        // Also when it fails: Settings has it from now on.
        let _ = decline_model(app.state());
        let before = app.state::<SettingsFile>().get().local_model;
        match install(&app, model, &before, &cancel) {
            Ok(choice) => {
                let change = preferences::Change {
                    local_model: Some(choice),
                    ..Default::default()
                };
                preferences::change(&app, change).map_err(err)?;
                tracing::info!("a language model is installed");
                Ok(true)
            }
            Err(InstallError::Cancelled) => {
                // What was there before stays, and runs.
                if !before.own {
                    remove(&app).map_err(err)?;
                }
                Ok(false)
            }
            Err(e) => {
                if !before.own {
                    app.state::<Engine>().stop();
                }
                tracing::warn!("no language model is installed");
                Err(format!("The model was not installed: {e}."))
            }
        }
    })
    .await
    .map_err(err)?
}

fn install(
    app: &AppHandle,
    model: Offered,
    before: &ModelChoice,
    cancel: &Cancel,
) -> Result<ModelChoice, InstallError> {
    let tell = |step, done: u64, total: u64| {
        let progress = serde_json::json!({ "step": step, "done": done.min(total), "total": total });
        let _ = app.emit_to("main", "model-progress", progress);
    };
    let told = |step, total| {
        let from = Instant::now();
        let last = AtomicU64::new(0);
        move |done| {
            let now = from.elapsed().as_millis() as u64;
            if now - last.load(Ordering::Relaxed) >= TELL.as_millis() as u64 || done >= total {
                last.store(now, Ordering::Relaxed);
                tell(step, done, total);
            }
        }
    };
    let dir = folder(app);
    let own = !users_own(before);
    let server = if own {
        let engine = app.state::<Engine>();
        if !ollama::is_current(&dir) {
            private_dir(&dir)?;
            let nvidia = has_nvidia();
            if free_bytes(&dir).is_some_and(|b| b < ollama::program_space(nvidia).while_installing)
            {
                return Err(InstallError::Space);
            }
            let bytes = ollama::program_bytes().ok_or(InstallError::NoProgram)?;
            let progress = told(Step::Program, bytes);
            ollama::install(&dir, nvidia, cancel, |done| {
                progress(done);
                if done >= bytes {
                    tell(Step::Start, 0, 0);
                }
            })?;
            engine.stop();
            ollama::clean_up(&dir);
        }
        tell(Step::Start, 0, 0);
        engine.start(&dir);
        engine.wait().ok_or(InstallError::NotStarted)?
    } else {
        before.server().ok_or(InstallError::NotStarted)?
    };
    let there = server.models().unwrap_or_default();
    if !there.iter().any(|m| m.name == model.name) {
        // Another Ollama can keep its models on another disk.
        if own && free_bytes(&dir).is_some_and(|b| b < model.bytes) {
            return Err(InstallError::Space);
        }
        server.pull(model, cancel, told(Step::Model, model.bytes))?;
    }
    if cancel.is_cancelled() {
        return Err(InstallError::Cancelled);
    }
    Ok(ModelChoice {
        name: Some(model.name.into()),
        own,
        ..before.clone()
    })
}

/// Ends an installation or a test.
#[tauri::command]
pub fn cancel_model(installer: State<'_, Installer>) {
    if let Some(cancel) = &*installer.0.lock().unwrap() {
        cancel.cancel();
    }
}

/// Deletes what Roligmail installed.
fn remove(app: &AppHandle) -> std::io::Result<()> {
    app.state::<Engine>().stop();
    match std::fs::remove_dir_all(folder(app)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Deletes the model that Roligmail installed, with its program.
#[tauri::command]
pub async fn remove_model(app: AppHandle) -> CmdResult<()> {
    spawn_blocking(move || {
        let installer = app.state::<Installer>();
        let _turn = installer.turn()?;
        let choice = app.state::<SettingsFile>().get().local_model;
        if choice.own {
            let change = preferences::Change {
                local_model: Some(ModelChoice {
                    name: None,
                    own: false,
                    ..choice
                }),
                ..Default::default()
            };
            preferences::change(&app, change).map_err(err)?;
        }
        remove(&app).map_err(|e| format!("The model was not deleted: {e}."))
    })
    .await
    .map_err(err)?
}

/// A made-up mail and what the model made of it, for the user to compare.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trial {
    mail: &'static str,
    summary: String,
    translation: String,
    /// The language of the translation.
    target: String,
    summary_secs: f32,
    translation_secs: f32,
}

const ENGLISH: (&str, &str) = (
    "en",
    "Hello Ola,\n\nThe boat house needs a new roof before the winter, and the board has asked \
     three firms for a price. Two of them can start in October, and the cheapest offer is 84,000 kroner. We have to answer by Friday, \
     9 January. Can you read the offers and tell me what you think?\n\nWe also need somebody who \
     helps to tidy the boat house on Saturday at ten o'clock.\n\nThe firms also want to know where they can leave their \
     materials.\n\nBest regards,\nKari",
);
const NORWEGIAN: (&str, &str) = (
    "nb",
    "Hei Ola,\n\nBåthuset trenger nytt tak før vinteren, og styret har spurt tre firmaer om pris. \
     To av dem kan begynne i oktober, og det billigste tilbudet er på 84 000 kroner. Vi må svare innen fredag 9. januar. Kan du lese \
     tilbudene og si hva du mener?\n\nVi trenger også noen som kan hjelpe til med å rydde \
     båthuset lørdag klokken ti.\n\nFirmaene vil også vite hvor de kan legge fra seg materialene. \
     Kan du finne et sted?\n\nVennlig hilsen\nKari",
);

/// Has the chosen model summarise and translate a made-up mail. `None`: the
/// user cancelled.
#[tauri::command]
pub async fn try_model(app: AppHandle) -> CmdResult<Option<Trial>> {
    spawn_blocking(move || {
        let installer = app.state::<Installer>();
        let (_turn, cancel) = installer.turn()?;
        let settings = app.state::<SettingsFile>().get();
        if settings.local_model.own {
            // It may still start.
            app.state::<Engine>().wait();
        }
        trial(
            &settings.provider(),
            &translation::target(&settings.translation),
            &cancel,
        )
    })
    .await
    .map_err(err)?
}

fn trial(
    provider: &roligmail_core::ai::Provider,
    target: &str,
    cancel: &Cancel,
) -> CmdResult<Option<Trial>> {
    let no = |_| "The model gave no usable answer.".to_owned();
    let (source, mail) = if target.starts_with("en") {
        NORWEGIAN
    } else {
        ENGLISH
    };
    let asked = summary::request("Kari Vik", "", mail, summary::Options::default());
    let asked = asked.ok_or("The made-up mail cannot be summarised.")?;
    let from = Instant::now();
    let summary = match provider.summarizer(cancel)(&asked).map_err(no)? {
        Outcome::Done(text) => text,
        Outcome::Stopped(_) => return Ok(None),
    };
    let summary_secs = from.elapsed().as_secs_f32();
    let from = Instant::now();
    // As the paragraphs of a mail are given.
    let parts: Vec<String> = mail.split("\n\n").map(str::to_owned).collect();
    let translation = match provider.translator(source, target, cancel)(&parts).map_err(no)? {
        Outcome::Done(parts) => parts.join("\n\n"),
        Outcome::Stopped(_) => return Ok(None),
    };
    Ok(Some(Trial {
        mail,
        summary,
        translation,
        target: target.to_owned(),
        summary_secs,
        translation_secs: from.elapsed().as_secs_f32(),
    }))
}

/// Call when the app quits.
pub fn stop(app: &AppHandle) {
    cancel_model(app.state());
    app.state::<Engine>().stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_at_a_time_and_it_can_be_cancelled() {
        let installer = Installer::default();
        let (turn, cancel) = installer.turn().unwrap();
        assert!(installer.turn().is_err());
        if let Some(running) = &*installer.0.lock().unwrap() {
            running.cancel();
        }
        assert!(cancel.is_cancelled());
        drop(turn);
        assert!(!installer.turn().unwrap().1.is_cancelled());
    }

    #[test]
    fn the_space_covers_the_larger_download() {
        let [model, _] = MODELS;
        assert_eq!(needs(model, None), model.bytes + SPARE);
        let program = |while_installing, stays| {
            Some(ollama::Space {
                while_installing,
                stays,
            })
        };
        assert_eq!(needs(model, program(3, 2)), model.bytes + 2 + SPARE);
        assert_eq!(needs(model, program(9 << 30, 2)), (9 << 30) + SPARE);
        // The folder does not exist yet.
        assert!(free_bytes(Path::new("/tmp/not/there")).unwrap() > 0);
    }

    #[test]
    fn the_test_mails_are_long_enough_for_a_summary() {
        for (language, mail) in [ENGLISH, NORWEGIAN] {
            if cfg!(target_os = "linux") {
                assert!(
                    summary::request("Kari Vik", "", mail, summary::Options::default()).is_some(),
                    "{language}"
                );
            }
        }
    }
}
