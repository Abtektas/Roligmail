//! Runs the llama.cpp that Roligmail installed (`roligmail_core::llama`), for as
//! long as Roligmail runs. It listens at a socket that only the user can reach.
//!
//! Without a mail to work on it holds no model in memory.

use roligmail_core::llama;
use roligmail_core::local_model::{CONTEXT, Server};
use roligmail_core::translate::Cancel;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Most time from the start to the first answer: it reads some gigabytes, also
/// from a slow disk.
const START: Duration = Duration::from_secs(300);
/// For an orderly end.
const END: Duration = Duration::from_secs(5);
/// How often to look whether it still runs.
const LOOK: Duration = Duration::from_secs(5);
const SOON: Duration = Duration::from_millis(100);
/// Without a mail for so long, it frees the memory of the model.
const IDLE_SECS: u32 = 60;

#[derive(Clone)]
enum State {
    Stopped,
    Running(Server),
    /// It ended before it answered, also without the graphics card.
    Broken,
}

static STATE: Mutex<State> = Mutex::new(State::Stopped);

fn set(state: State) {
    *STATE.lock().unwrap() = state;
}

/// Where the engine answers now; `None` while it does not run.
pub fn server() -> Option<Server> {
    match &*STATE.lock().unwrap() {
        State::Running(server) => Some(server.clone()),
        _ => None,
    }
}

/// The thread that looks after the process. It ends when the sender is dropped.
struct Keeper {
    stop: Sender<()>,
    thread: JoinHandle<()>,
}

#[derive(Default)]
pub struct Engine(Mutex<Option<Keeper>>);

impl Engine {
    /// Starts the program that is installed in `dir` with `model`, unless one runs.
    pub fn start(&self, dir: &Path, model: &str) {
        let mut keeper = self.0.lock().unwrap();
        if keeper.is_none() {
            let (stop, stopped) = channel();
            let (dir, model) = (dir.to_owned(), model.to_owned());
            // Its own thread: the process ends with the thread that started it.
            let thread = std::thread::spawn(move || keep(&dir, &model, &stopped));
            *keeper = Some(Keeper { stop, thread });
        }
    }

    /// Waits until it answers, or until `cancel`. `None`: it does not run.
    pub fn wait(&self, cancel: &Cancel) -> Option<Server> {
        let from = Instant::now();
        while from.elapsed() < START && !cancel.is_cancelled() && self.0.lock().unwrap().is_some() {
            // Its own line, so that the lock is free while this sleeps.
            let state = STATE.lock().unwrap().clone();
            match state {
                State::Running(server) => return Some(server),
                State::Broken => return None,
                State::Stopped => std::thread::sleep(SOON),
            }
        }
        None
    }

    /// Ends it and waits for that.
    pub fn stop(&self) {
        if let Some(Keeper { stop, thread }) = self.0.lock().unwrap().take() {
            drop(stop);
            let _ = thread.join();
        }
    }
}

/// Starts the program, again when it ends by itself, until `stopped` or until
/// it does not start.
fn keep(dir: &Path, model: &str, stopped: &Receiver<()>) {
    // A driver of a graphics card can be broken.
    let mut graphics = true;
    let wait = |time| !matches!(stopped.recv_timeout(time), Err(RecvTimeoutError::Timeout));
    loop {
        match start(dir, model, graphics) {
            Ok((mut child, server)) => {
                let from = Instant::now();
                let mut answers = false;
                let ended = loop {
                    if !matches!(child.try_wait(), Ok(None)) {
                        break false;
                    }
                    if !answers && server.answers() {
                        answers = true;
                        set(State::Running(server.clone()));
                        tracing::info!(graphics, "llama.cpp runs");
                    }
                    if !answers && from.elapsed() > START {
                        break false;
                    }
                    if wait(if answers { LOOK } else { SOON }) {
                        break true;
                    }
                };
                set(State::Stopped);
                end(&mut child);
                let _ = std::fs::remove_file(socket(dir));
                if ended {
                    return;
                }
                tracing::warn!(graphics, answers, "llama.cpp ended");
                if !graphics && !answers {
                    break;
                }
                graphics = false;
            }
            Err(e) => {
                tracing::warn!(
                    class = roligmail_core::error::io_class(&e),
                    "llama.cpp does not start"
                );
                break;
            }
        }
        if wait(SOON) {
            return;
        }
    }
    // Trying again and again would only keep the computer busy.
    set(State::Broken);
    let _ = stopped.recv();
    set(State::Stopped);
}

/// A path for a socket may have only about 100 bytes, so it is not in the data
/// folder where the system has a better one. Both are closed to other users.
fn socket(dir: &Path) -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        Some(run) if run.is_dir() => run.join(format!("roligmail-{}.sock", std::process::id())),
        _ => dir.join("llama.sock"),
    }
}

fn start(dir: &Path, model: &str, graphics: bool) -> io::Result<(Child, Server)> {
    let program: PathBuf = llama::installed(dir).ok_or(io::ErrorKind::NotFound)?;
    let file = llama::model_file(dir, model).filter(|f| f.is_file());
    let file = file.ok_or(io::ErrorKind::NotFound)?;
    let socket = socket(dir);
    // One is left after a crash.
    match std::fs::remove_file(&socket) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        // Settings for a llama.cpp of the user.
        let name_text = name.to_string_lossy();
        if name_text.starts_with("LLAMA_") || name_text.starts_with("GGML_") {
            command.env_remove(&name);
        }
    }
    if !graphics {
        command.args(["--device", "none"]);
    }
    command
        .arg("--model")
        .arg(file)
        .args(["--alias", model])
        .arg("--host")
        .arg(&socket)
        // One mail at a time. Only the last one stays in memory, until it sleeps.
        .args(["--parallel", "1", "--ctx-size", &CONTEXT.to_string()])
        .args(["--cache-ram", "0", "--ctx-checkpoints", "0"])
        .args(["--sleep-idle-seconds", &IDLE_SECS.to_string()])
        .args(["--reasoning", "off", "--no-warmup"])
        // The window stays quick while the processor works.
        .args(["--prio", "-1"])
        .args(["--offline", "--no-ui", "--no-slots", "--log-disable"])
        .current_dir(dir)
        // An AppImage names its own libraries there.
        .env_remove("LD_LIBRARY_PATH")
        // It gives more memory back when it sleeps.
        .env("MALLOC_ARENA_MAX", "1")
        .env("MALLOC_TRIM_THRESHOLD_", "100000")
        // The driver of a graphics card keeps files there.
        .env("HOME", dir)
        .stdin(Stdio::null())
        // Its log could quote a mail.
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // With the programs it starts, so that `end` gets them all.
        .process_group(0);
    #[cfg(target_os = "linux")]
    // SAFETY: between fork and exec only `prctl` is called, which is a system
    // call that takes no lock and no memory.
    unsafe {
        command.pre_exec(|| {
            // When Roligmail crashes, it gets the signal of an orderly end.
            match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) {
                0 => Ok(()),
                _ => Err(io::Error::last_os_error()),
            }
        });
    }
    Ok((command.spawn()?, Server::llama(&socket)))
}

fn end(child: &mut Child) {
    let pid = child.id() as libc::pid_t;
    // Not when it is gone: the number could be another program's by now.
    if matches!(child.try_wait(), Ok(None)) {
        // SAFETY: a system call without pointers. The process is our child and
        // not waited for, so the number is still its own.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let from = Instant::now();
        while from.elapsed() < END && matches!(child.try_wait(), Ok(None)) {
            std::thread::sleep(SOON);
        }
        if matches!(child.try_wait(), Ok(None)) {
            // SAFETY: as above, for its whole group.
            unsafe { libc::kill(-pid, libc::SIGKILL) };
            let _ = child.wait();
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Answers as llama.cpp does, and writes what it was given to a file.
    /// Ends at once with a graphics card.
    const FAKE: &str = r#"#!/usr/bin/env python3
import http.server, os, json, socketserver, sys
if "--device" not in sys.argv: sys.exit(1)
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.end_headers()
        self.wfile.write(b'{"data":[{"id":"x"}]}')
    def address_string(self): return ""
    def log_message(self, *a): pass
server = socketserver.UnixStreamServer(sys.argv[sys.argv.index("--host") + 1], H)
open("seen", "w").write(json.dumps([dict(os.environ), sys.argv, os.getpid()]))
server.serve_forever()
"#;

    #[test]
    fn it_runs_until_it_is_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join(llama::VERSION).join("llama-server");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, FAKE).unwrap();
        std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
        let model = llama::MODELS[0].name;
        let (engine, go) = (Engine::default(), Cancel::new());
        assert!(server().is_none() && engine.wait(&go).is_none());

        // Without its model it cannot start, and nobody waits for it.
        engine.start(dir.path(), model);
        assert!(engine.wait(&go).is_none());
        engine.stop();

        let file = llama::model_file(dir.path(), model).unwrap();
        std::fs::write(&file, "").unwrap();
        engine.start(dir.path(), model);
        engine.start(dir.path(), model);
        assert!(engine.wait(&go).unwrap().answers());

        let seen = std::fs::read_to_string(dir.path().join("seen")).unwrap();
        let (env, args, pid): (std::collections::BTreeMap<String, String>, Vec<String>, u32) =
            serde_json::from_str(&seen).unwrap();
        assert_eq!(env["HOME"], dir.path().to_str().unwrap());
        let given = |name: &str| &args[args.iter().position(|a| a == name).unwrap() + 1];
        assert_eq!(given("--model"), file.to_str().unwrap());
        assert_eq!(given("--device"), "none");
        let alive = || Path::new(&format!("/proc/{pid}")).exists();
        assert!(alive());
        engine.stop();
        assert!(!alive() && server().is_none());
        assert!(!socket(dir.path()).exists());
        engine.stop();
    }
}
