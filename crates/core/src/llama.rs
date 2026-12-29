//! Gets what runs a model on this computer, for a user who asks for it: the
//! server of llama.cpp in a fixed version, from its releases on GitHub, and
//! the file of the model. Both go into a folder of Roligmail. That needs no
//! administrator, and deleting the folder removes it.
//!
//! The SHA-256 of each file is part of Roligmail, so nothing else is unpacked
//! or run, whoever answers the download. The model comes from Ollama's library,
//! where a file is asked for by its SHA-256.

use crate::lock::private_dir;
use crate::translate::Cancel;
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use thiserror::Error;
use tokio::io::AsyncWriteExt;

pub const VERSION: &str = "b13805";

/// With Vulkan, for graphics cards of any maker; without one, or without its
/// driver, the program uses the processor. Raise the version, the sums and the
/// sizes together, and measure again: docs/f6-local-llm.md.
const PROGRAM: Option<Program> = if !cfg!(target_os = "linux") {
    None
} else if cfg!(target_arch = "x86_64") {
    Some(Program {
        system: "ubuntu-vulkan-x64",
        file: Known {
            sha256: "8122a82201d9d6e543b0ab4e7e43754e73900172c7ebc9a38a6e78dddaec67d3",
            bytes: 33_069_590,
        },
    })
} else if cfg!(target_arch = "aarch64") {
    Some(Program {
        system: "ubuntu-vulkan-arm64",
        file: Known {
            sha256: "525bde7e100da0aad868b21db72b9d2c9be58f7f016595c65a372f58493788da",
            bytes: 28_481_009,
        },
    })
} else {
    None
};
/// More than the archive and what it holds.
const UNPACKED: u64 = 150_000_000;
/// The one file of it that is started.
const SERVER: &str = "llama-server";

struct Program {
    system: &'static str,
    file: Known,
}

/// A file as Roligmail knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Known {
    sha256: &'static str,
    bytes: u64,
}

/// A model that Roligmail offers. They were tried: docs/f6-local-llm.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offered {
    /// Its name in Ollama's library.
    pub name: &'static str,
    /// Of the download when an Ollama of the user gets it: also what the model
    /// needs for pictures and sound.
    pub ollama_bytes: u64,
    file: Known,
}

/// The first is the recommended one.
pub const MODELS: [Offered; 2] = [
    Offered {
        name: "gemma4:e2b",
        ollama_bytes: 4_600_000_000,
        file: Known {
            sha256: "6dd7ac24fe13a238898e16e253ebc7a72fa27fb83f2658c2f6c241df3af5937d",
            bytes: 3_502_493_472,
        },
    },
    Offered {
        name: "gemma4:e4b",
        ollama_bytes: 6_600_000_000,
        file: Known {
            sha256: "370c2879f17648d337b0ab4e208fdce348e24d1060064e93d7645daafd56d39c",
            bytes: 5_493_439_296,
        },
    },
];

impl Offered {
    /// Of the file that [`install_model`] gets.
    pub fn bytes(&self) -> u64 {
        self.file.bytes
    }

    fn url(&self) -> String {
        format!(
            "https://registry.ollama.ai/v2/library/gemma4/blobs/sha256:{}",
            self.file.sha256
        )
    }
}

/// The texts are for the user.
#[derive(Debug, Error)]
pub enum InstallError {
    #[error("the connection was lost; what is downloaded already is kept for the next try")]
    Network,
    #[error("the server answered with an error ({0})")]
    Status(u16),
    #[error("the download is damaged")]
    Damaged,
    #[error("there is no program for this computer")]
    NoProgram,
    #[error("Ollama could not get the model")]
    Model,
    #[error("the model does not start on this computer")]
    NotStarted,
    #[error("there is not enough free space")]
    Space,
    #[error("a file could not be saved: {0}")]
    Io(#[from] io::Error),
    #[error("it was cancelled")]
    Cancelled,
}

type Result<T> = std::result::Result<T, InstallError>;

/// Bytes of the program that [`install`] gets; `None` when there is none for
/// this computer.
pub fn program_bytes() -> Option<u64> {
    PROGRAM.map(|p| p.file.bytes)
}

/// The program in `dir`, of this version or of an older one.
pub fn installed(dir: &Path) -> Option<PathBuf> {
    let program = |folder: PathBuf| Some(folder.join(SERVER)).filter(|p| p.is_file());
    program(dir.join(VERSION)).or_else(|| {
        let folders = std::fs::read_dir(dir).ok()?.flatten();
        folders
            .filter(|e| e.file_name() != UNPACKING)
            .find_map(|e| program(e.path()))
    })
}

/// Whether `dir` has the program in the version that Roligmail knows.
pub fn is_current(dir: &Path) -> bool {
    dir.join(VERSION).join(SERVER).is_file()
}

/// Where the file of the model `name` is in `dir`, or will be. `None`: it is
/// not one of [`MODELS`].
pub fn model_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let model = MODELS.iter().find(|m| m.name == name)?;
    Some(dir.join(format!("{}.gguf", model.name.replace(':', "-"))))
}

/// Bytes that program and `model` still need in `dir`.
pub fn missing(dir: &Path, model: &Offered) -> u64 {
    let program = if is_current(dir) { 0 } else { UNPACKED };
    let size = |file: PathBuf| file.metadata().map_or(0, |m| m.len());
    let there = model_file(dir, model.name).map_or(0, |file| size(part(&file)).max(size(file)));
    program + model.file.bytes.saturating_sub(there)
}

const UNPACKING: &str = "unpacking";

/// A file that is not complete yet.
fn part(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

/// Puts the program into `dir`. `progress` gets the bytes that are there.
/// After an error or a cancel the next call goes on where this one stopped.
///
/// Blocks, as [`install_model`] does: call it from a worker thread.
pub fn install(dir: &Path, cancel: &Cancel, progress: impl Fn(u64)) -> Result<()> {
    let program = PROGRAM.ok_or(InstallError::NoProgram)?;
    let url = format!(
        "https://github.com/ggml-org/llama.cpp/releases/download/{VERSION}/\
         llama-{VERSION}-bin-{}.tar.gz",
        program.system
    );
    install_from(&url, program.file, dir, cancel, progress)
}

fn install_from(
    url: &str,
    file: Known,
    dir: &Path,
    cancel: &Cancel,
    progress: impl Fn(u64),
) -> Result<()> {
    let archive = dir.join(format!("{VERSION}.tar.gz"));
    fetch(url, file, &archive, cancel, progress)?;
    // Only a whole program gets its place.
    let unpacking = dir.join(UNPACKING);
    remove(&unpacking)?;
    private_dir(&unpacking)?;
    unpack(File::open(&archive)?, &unpacking)?;
    if !unpacking.join(SERVER).is_file() {
        return Err(InstallError::Damaged);
    }
    let place = dir.join(VERSION);
    remove(&place)?;
    std::fs::rename(&unpacking, &place)?;
    std::fs::remove_file(&archive)?;
    Ok(())
}

/// Puts the file of `model` into `dir`, unless it is there.
pub fn install_model(
    dir: &Path,
    model: &Offered,
    cancel: &Cancel,
    progress: impl Fn(u64),
) -> Result<()> {
    let to = model_file(dir, model.name).ok_or(InstallError::NoProgram)?;
    if to.is_file() {
        return Ok(());
    }
    fetch(&model.url(), model.file, &to, cancel, progress)
}

/// Deletes the versions of the program that [`installed`] does not use.
pub fn clean_up(dir: &Path) {
    if !is_current(dir) {
        return;
    }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let other = entry.file_name() != VERSION && entry.path().join(SERVER).is_file();
        if other && std::fs::remove_dir_all(entry.path()).is_err() {
            tracing::warn!("an old llama.cpp is not deleted");
        }
    }
}

fn remove(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Downloads `file` from `url` as `to`, which exists only when it is whole.
fn fetch(url: &str, file: Known, to: &Path, cancel: &Cancel, progress: impl Fn(u64)) -> Result<()> {
    if let Some(dir) = to.parent() {
        private_dir(dir)?;
    }
    let unfinished = part(to);
    let got = crate::local_model::block_on(crate::local_model::until(
        cancel,
        download(url, file, &unfinished, progress),
    ));
    match got {
        Some(Some(Ok(()))) => Ok(std::fs::rename(&unfinished, to)?),
        Some(Some(Err(e))) => {
            if matches!(e, InstallError::Damaged) {
                let _ = std::fs::remove_file(&unfinished);
            }
            Err(e)
        }
        Some(None) => Err(InstallError::Cancelled),
        None => Err(io::Error::other("no runtime").into()),
    }
}

/// Saves the file at `url` as `to`, from where an earlier try stopped.
async fn download(url: &str, known: Known, to: &Path, progress: impl Fn(u64)) -> Result<()> {
    let (mut hash, mut got) = read_so_far(to)?;
    if got < known.bytes {
        let http = reqwest::Client::builder()
            .https_only(url.starts_with("https:"))
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .build()
            .map_err(|_| InstallError::Network)?;
        let mut asked = http.get(url);
        if got > 0 {
            asked = asked.header("range", format!("bytes={got}-"));
        }
        let mut answer = asked.send().await.map_err(|_| InstallError::Network)?;
        let status = answer.status().as_u16();
        if !answer.status().is_success() {
            return Err(InstallError::Status(status));
        }
        if status != 206 {
            (hash, got) = (Sha256::new(), 0);
        }
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(to)
            .await?;
        file.set_len(got).await?;
        tokio::io::AsyncSeekExt::seek(&mut file, io::SeekFrom::Start(got)).await?;
        while let Some(chunk) = answer.chunk().await.map_err(|_| InstallError::Network)? {
            got += chunk.len() as u64;
            if got > known.bytes {
                return Err(InstallError::Damaged);
            }
            hash.update(&chunk);
            file.write_all(&chunk).await?;
            // Else a cancel would lose what the runtime still holds.
            file.flush().await?;
            progress(got);
        }
        file.sync_all().await?;
        if got < known.bytes {
            return Err(InstallError::Network);
        }
    }
    let hash: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if hash != known.sha256 {
        return Err(InstallError::Damaged);
    }
    Ok(())
}

fn read_so_far(file: &Path) -> io::Result<(Sha256, u64)> {
    let mut hash = Sha256::new();
    let mut file = match File::open(file) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((hash, 0)),
        Err(e) => return Err(e),
    };
    let mut got = 0;
    let mut part = vec![0; 1 << 20];
    loop {
        match file.read(&mut part)? {
            0 => return Ok((hash, got)),
            n => {
                hash.update(&part[..n]);
                got += n as u64;
            }
        }
    }
}

/// The files of the server; the archive has other programs too.
fn unpack(archive: impl Read, to: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(archive));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        // All are in one folder with the name of the version.
        let mut parts = path.components().skip(1);
        let (Some(Component::Normal(name)), None) = (parts.next(), parts.next()) else {
            continue;
        };
        if !is_needed(name) {
            continue;
        }
        // The sum of the archive is known, so its links stay in the folder.
        entry.unpack(to.join(name))?;
    }
    Ok(())
}

fn is_needed(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    name == SERVER
        || name.starts_with("LICENSE")
        || (name.starts_with("lib") && name.contains(".so"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use wiremock::matchers::{header, method};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn archive() -> Vec<u8> {
        let mut tar = tar::Builder::new(Vec::new());
        for (path, mode) in [
            ("llama-server", 0o755),
            ("llama-connect", 0o755),
            ("libggml.so.1", 0o755),
        ] {
            let text = b"#!/bin/sh\n";
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(mode);
            let path = format!("llama-{VERSION}/{path}");
            tar.append_data(&mut header, path, &text[..]).unwrap();
        }
        let mut link = tar::Header::new_gnu();
        link.set_entry_type(tar::EntryType::Symlink);
        link.set_size(0);
        let path = format!("llama-{VERSION}/libggml.so");
        tar.append_link(&mut link, path, "libggml.so.1").unwrap();
        let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        io::Write::write_all(&mut zip, &tar.into_inner().unwrap()).unwrap();
        zip.finish().unwrap()
    }

    fn sum(bytes: &[u8]) -> &'static str {
        let sum: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        sum.leak()
    }

    fn known(bytes: &[u8]) -> Known {
        Known {
            sha256: sum(bytes),
            bytes: bytes.len() as u64,
        }
    }

    async fn run(url: String, file: Known, dir: &Path, cancel: Cancel) -> (Result<()>, u64) {
        let dir = dir.to_owned();
        tokio::task::spawn_blocking(move || {
            let last = AtomicU64::new(0);
            let done = install_from(&url, file, &dir, &cancel, |n| {
                last.store(n, Ordering::Relaxed);
            });
            (done, last.into_inner())
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn the_program_is_checked_and_unpacked() {
        use std::os::unix::fs::PermissionsExt;
        let bytes = archive();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.clone()))
            .mount(&server)
            .await;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("llama");
        let old = dir.join("b1");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(SERVER), "").unwrap();
        assert_eq!(installed(&dir), Some(old.join(SERVER)));
        assert!(!is_current(&dir));

        // Another file than the one Roligmail knows.
        let mut other = known(&bytes);
        other.sha256 = sum(b"other");
        let (done, _) = run(server.uri(), other, &dir, Cancel::new()).await;
        assert!(matches!(done, Err(InstallError::Damaged)));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        let (done, last) = run(server.uri(), known(&bytes), &dir, Cancel::new()).await;
        done.unwrap();
        assert_eq!(last, bytes.len() as u64);
        clean_up(&dir);
        let here = dir.join(VERSION);
        assert_eq!(installed(&dir), Some(here.join(SERVER)));
        let mode = here.join(SERVER).metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
        assert!(here.join("libggml.so").exists());
        // Not needed.
        assert!(!here.join("llama-connect").exists());
        // Neither the old one nor the archive stays.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn a_broken_download_goes_on_where_it_stopped() {
        let bytes = archive();
        let half = bytes.len() / 2;
        let tmp = tempfile::tempdir().unwrap();
        let part = part(&tmp.path().join(format!("{VERSION}.tar.gz")));
        std::fs::write(&part, &bytes[..half]).unwrap();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(header("range", format!("bytes={half}-").as_str()))
            .respond_with(ResponseTemplate::new(206).set_body_bytes(&bytes[half..]))
            .expect(1)
            .mount(&server)
            .await;
        let (done, _) = run(server.uri(), known(&bytes), tmp.path(), Cancel::new()).await;
        done.unwrap();
        assert!(is_current(tmp.path()));

        // One that cannot go on starts again.
        std::fs::write(&part, b"rubbish").unwrap();
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.clone()))
            .mount(&server)
            .await;
        let (done, _) = run(server.uri(), known(&bytes), tmp.path(), Cancel::new()).await;
        done.unwrap();

        // What came is kept when the rest does not.
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(&bytes[..half]))
            .mount(&server)
            .await;
        let (done, _) = run(server.uri(), known(&bytes), tmp.path(), Cancel::new()).await;
        assert!(matches!(done, Err(InstallError::Network)));
        assert_eq!(std::fs::read(&part).unwrap(), &bytes[..half]);
    }

    #[tokio::test]
    async fn a_cancel_ends_the_download() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(60)))
            .mount(&server)
            .await;
        let tmp = tempfile::tempdir().unwrap();
        let cancel = Cancel::new();
        cancel.cancel();
        let (done, _) = run(server.uri(), known(b"x"), tmp.path(), cancel).await;
        assert!(matches!(done, Err(InstallError::Cancelled)));
        assert_eq!(installed(tmp.path()), None);
    }

    #[test]
    fn what_is_there_needs_no_space() {
        let tmp = tempfile::tempdir().unwrap();
        let [model, _] = &MODELS;
        assert_eq!(missing(tmp.path(), model), UNPACKED + model.bytes());
        std::fs::create_dir(tmp.path().join(VERSION)).unwrap();
        std::fs::write(tmp.path().join(VERSION).join(SERVER), "").unwrap();
        let file = model_file(tmp.path(), model.name).unwrap();
        let grow = |file: &Path, len| File::create(file).unwrap().set_len(len).unwrap();
        grow(&part(&file), 1000);
        assert_eq!(missing(tmp.path(), model), model.bytes() - 1000);
        grow(&file, model.bytes());
        assert_eq!(missing(tmp.path(), model), 0);
        assert_eq!(model_file(tmp.path(), "../else"), None);
    }
}
