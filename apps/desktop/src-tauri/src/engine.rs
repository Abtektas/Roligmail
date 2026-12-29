//! Runs the Ollama that Roligmail installed (`roligmail_core::ollama`), for as
//! long as Roligmail runs. It listens on a free port of this computer, not on
//! the usual one, so it is in nobody's way.
//!
//! Without a mail to work on it holds no model in memory.

use roligmail_core::local_model::Server;
use roligmail_core::ollama;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Most time from the start to the first answer.
const START: Duration = Duration::from_secs(30);
/// For an orderly end; its models stop with it.
const END: Duration = Duration::from_secs(5);
/// How often to look whether it still runs, and the pause after it did not.
const LOOK: Duration = Duration::from_secs(5);
const SOON: Duration = Duration::from_millis(100);

/// Where the engine answers now.
static RUNNING: Mutex<Option<Server>> = Mutex::new(None);

/// `None` while it does not run.
pub fn server() -> Option<Server> {
    *RUNNING.lock().unwrap()
}

/// The thread that looks after the process. It ends when the sender is dropped.
struct Keeper {
    stop: Sender<()>,
    thread: JoinHandle<()>,
}

#[derive(Default)]
pub struct Engine(Mutex<Option<Keeper>>);

impl Engine {
    /// Starts the program that is installed in `dir`, unless it runs.
    pub fn start(&self, dir: &Path) {
        let mut keeper = self.0.lock().unwrap();
        if keeper.is_none() {
            let (stop, stopped) = channel();
            let dir = dir.to_owned();
            // Its own thread: the process ends with the thread that started it.
            let thread = std::thread::spawn(move || keep(&dir, &stopped));
            *keeper = Some(Keeper { stop, thread });
        }
    }

    /// Waits until it answers.
    pub fn wait(&self) -> Option<Server> {
        let from = Instant::now();
        while from.elapsed() < START {
            if let Some(server) = server() {
                return Some(server);
            }
            std::thread::sleep(SOON);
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

/// Starts the program, again when it ends by itself, until `stopped`.
fn keep(dir: &Path, stopped: &Receiver<()>) {
    let wait = |time| !matches!(stopped.recv_timeout(time), Err(RecvTimeoutError::Timeout));
    loop {
        match start(dir) {
            Ok((mut child, server)) => {
                let from = Instant::now();
                let mut answers = false;
                let ended = loop {
                    // Asked first: a program that found its port taken is gone,
                    // and another one answers there.
                    let there = !answers && server.models().is_some();
                    if !matches!(child.try_wait(), Ok(None)) {
                        break false;
                    }
                    if there {
                        answers = true;
                        *RUNNING.lock().unwrap() = Some(server);
                        tracing::info!("Ollama runs");
                    }
                    if !answers && from.elapsed() > START {
                        break false;
                    }
                    if wait(if answers { LOOK } else { SOON }) {
                        break true;
                    }
                };
                *RUNNING.lock().unwrap() = None;
                end(&mut child);
                if ended {
                    return;
                }
                tracing::warn!("Ollama ended");
            }
            Err(e) => tracing::warn!(
                class = roligmail_core::error::io_class(&e),
                "Ollama does not start"
            ),
        }
        if wait(LOOK) {
            return;
        }
    }
}

fn start(dir: &Path) -> io::Result<(Child, Server)> {
    let program: PathBuf = ollama::installed(dir).ok_or(io::ErrorKind::NotFound)?;
    // Free until the program takes it a moment later.
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port();
    let address = format!("127.0.0.1:{port}");
    let server = Server::new(&format!("http://{address}")).ok_or(io::ErrorKind::InvalidInput)?;
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        // Settings for the user's own Ollama.
        if name.to_string_lossy().starts_with("OLLAMA_") {
            command.env_remove(name);
        }
    }
    command
        .arg("serve")
        .current_dir(dir)
        .env("OLLAMA_HOST", address)
        .env("OLLAMA_MODELS", dir.join("models"))
        .env("OLLAMA_NO_CLOUD", "1")
        // It keeps a key and settings in `.ollama` there.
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
    Ok((command.spawn()?, server))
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

    /// Answers as Ollama does, and writes what it was given to a file.
    const FAKE: &str = r#"#!/usr/bin/env python3
import http.server, os, json
open("seen", "w").write(json.dumps([dict(os.environ), os.getpid()]))
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.end_headers()
        self.wfile.write(b'{"models":[]}')
    def log_message(self, *a): pass
host, port = os.environ["OLLAMA_HOST"].split(":")
http.server.HTTPServer((host, int(port)), H).serve_forever()
"#;

    #[test]
    fn it_runs_until_it_is_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join(ollama::VERSION).join("bin/ollama");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, FAKE).unwrap();
        std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();

        let engine = Engine::default();
        assert!(server().is_none());
        engine.start(dir.path());
        engine.start(dir.path());
        assert!(engine.wait().unwrap().models().is_some());

        let seen = std::fs::read_to_string(dir.path().join("seen")).unwrap();
        let (env, pid): (std::collections::BTreeMap<String, String>, u32) =
            serde_json::from_str(&seen).unwrap();
        assert!(env["OLLAMA_HOST"].starts_with("127.0.0.1:"));
        assert_eq!(env["OLLAMA_NO_CLOUD"], "1");
        assert_eq!(env["HOME"], dir.path().to_str().unwrap());
        let alive = || Path::new(&format!("/proc/{pid}")).exists();
        assert!(alive());
        engine.stop();
        assert!(!alive() && server().is_none());
        engine.stop();
    }
}
