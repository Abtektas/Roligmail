//! Gets Ollama itself, for a user who does not have it and asks for it: a
//! fixed version from the releases of Ollama on GitHub, into a folder of
//! Roligmail. It needs no administrator, and deleting the folder removes it.
//!
//! The SHA-256 of each file is part of Roligmail, so nothing else is unpacked,
//! whoever answers the download. The models come from Ollama's own library,
//! which [`crate::local_model::Server::pull`] asks it for.

use crate::lock::private_dir;
use crate::translate::Cancel;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;
use tokio::io::AsyncWriteExt;

pub const VERSION: &str = "0.33.3";

/// Raise the version and the sums together, from `sha256sum.txt` of the release.
const PROGRAM: Option<Program> = if !cfg!(target_os = "linux") {
    None
} else if cfg!(target_arch = "x86_64") {
    Some(Program {
        file: "ollama-linux-amd64.tar.zst",
        sha256: "c13cea8f3389db4145f8a6cb88d1747242a48639d7c13e3bda7c1ebdc6eebb2f",
        bytes: 1_433_825_108,
    })
} else if cfg!(target_arch = "aarch64") {
    Some(Program {
        file: "ollama-linux-arm64.tar.zst",
        sha256: "4425a112af999ae6572c1ce211fbabeaca7bab23ed5860972acdfc0cc2358420",
        bytes: 1_554_076_220,
    })
} else {
    None
};

/// The folders with the libraries for graphics cards of NVIDIA: 2 GB.
const NVIDIA: &str = "cuda_";
/// What the unpacked program needs without them, and with them.
const UNPACKED: u64 = 150_000_000;
const UNPACKED_NVIDIA: u64 = 2_400_000_000;

struct Program {
    file: &'static str,
    sha256: &'static str,
    bytes: u64,
}

/// A model that Roligmail offers. They were tried: docs/f6-local-llm.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offered {
    /// Its name in Ollama's library.
    pub name: &'static str,
    /// Of the download.
    pub bytes: u64,
}

/// The first is the recommended one.
pub const MODELS: [Offered; 2] = [
    Offered {
        name: "gemma4:e2b",
        bytes: 4_600_000_000,
    },
    Offered {
        name: "gemma4:e4b",
        bytes: 6_600_000_000,
    },
];

/// The texts are for the user.
#[derive(Debug, Error)]
pub enum InstallError {
    #[error("the connection was lost; what is downloaded already is kept for the next try")]
    Network,
    #[error("the server answered with an error ({0})")]
    Status(u16),
    #[error("the download is damaged")]
    Damaged,
    #[error("there is no Ollama for this computer")]
    NoProgram,
    #[error("Ollama could not get the model")]
    Model,
    #[error("Ollama does not start on this computer")]
    NotStarted,
    #[error("there is not enough free space")]
    Space,
    #[error("a file could not be saved: {0}")]
    Io(#[from] io::Error),
    #[error("it was cancelled")]
    Cancelled,
}

type Result<T> = std::result::Result<T, InstallError>;

/// Bytes of the program that [`download`] gets; `None` when there is none for
/// this computer.
pub fn program_bytes() -> Option<u64> {
    PROGRAM.map(|p| p.bytes)
}

/// Bytes on the disk.
#[derive(Debug, Clone, Copy)]
pub struct Space {
    /// With the archive, which is deleted at the end.
    pub while_installing: u64,
    pub stays: u64,
}

/// What the program needs.
pub fn program_space(nvidia: bool) -> Space {
    let stays = if nvidia { UNPACKED_NVIDIA } else { UNPACKED };
    Space {
        while_installing: program_bytes().unwrap_or(0) + stays,
        stays,
    }
}

/// The program in `dir`, of this version or of an older one.
pub fn installed(dir: &Path) -> Option<PathBuf> {
    let program = |folder: PathBuf| Some(folder.join("bin/ollama")).filter(|p| p.is_file());
    program(dir.join(VERSION)).or_else(|| {
        let folders = std::fs::read_dir(dir).ok()?.flatten();
        folders
            .filter(|e| e.file_name() != UNPACKING)
            .find_map(|e| program(e.path()))
    })
}

/// Whether `dir` has the program in the version that Roligmail knows.
pub fn is_current(dir: &Path) -> bool {
    dir.join(VERSION).join("bin/ollama").is_file()
}

const UNPACKING: &str = "unpacking";

/// Puts the program into `dir`. `nvidia`: with the libraries for such a card.
/// `progress` gets the bytes that are there. After an error or a cancel the
/// next call goes on where this one stopped.
///
/// Blocks: call it from a worker thread.
pub fn install(dir: &Path, nvidia: bool, cancel: &Cancel, progress: impl Fn(u64)) -> Result<()> {
    let program = PROGRAM.ok_or(InstallError::NoProgram)?;
    let url = format!(
        "https://github.com/ollama/ollama/releases/download/v{VERSION}/{}",
        program.file
    );
    install_from(&url, &program, dir, nvidia, cancel, progress)
}

fn install_from(
    url: &str,
    program: &Program,
    dir: &Path,
    nvidia: bool,
    cancel: &Cancel,
    progress: impl Fn(u64),
) -> Result<()> {
    private_dir(dir)?;
    let archive = dir.join(format!("{VERSION}.part"));
    let got = crate::local_model::block_on(crate::local_model::until(
        cancel,
        download(url, program, &archive, progress),
    ));
    match got {
        Some(Some(Ok(()))) => {}
        Some(Some(Err(e))) => {
            if matches!(e, InstallError::Damaged) {
                let _ = std::fs::remove_file(&archive);
            }
            return Err(e);
        }
        Some(None) => return Err(InstallError::Cancelled),
        None => return Err(io::Error::other("no runtime").into()),
    }
    // Only a whole program gets its place.
    let unpacking = dir.join(UNPACKING);
    remove(&unpacking)?;
    private_dir(&unpacking)?;
    unpack(File::open(&archive)?, &unpacking, nvidia, cancel)?;
    if !unpacking.join("bin/ollama").is_file() {
        return Err(InstallError::Damaged);
    }
    let place = dir.join(VERSION);
    remove(&place)?;
    std::fs::rename(&unpacking, &place)?;
    std::fs::remove_file(&archive)?;
    Ok(())
}

/// Deletes the versions of the program that [`installed`] does not use.
pub fn clean_up(dir: &Path) {
    if !is_current(dir) {
        return;
    }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let other = entry.file_name() != VERSION && entry.path().join("bin/ollama").is_file();
        if other && std::fs::remove_dir_all(entry.path()).is_err() {
            tracing::warn!("an old Ollama is not deleted");
        }
    }
}

fn remove(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Saves the file at `url` as `to`, from where an earlier try stopped.
async fn download(url: &str, program: &Program, to: &Path, progress: impl Fn(u64)) -> Result<()> {
    let (mut hash, mut got) = read_so_far(to)?;
    if got < program.bytes {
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
            if got > program.bytes {
                return Err(InstallError::Damaged);
            }
            hash.update(&chunk);
            file.write_all(&chunk).await?;
            // Else a cancel would lose what the runtime still holds.
            file.flush().await?;
            progress(got);
        }
        file.sync_all().await?;
        if got < program.bytes {
            return Err(InstallError::Network);
        }
    }
    let hash: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if hash != program.sha256 {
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

fn unpack(archive: impl Read, to: &Path, nvidia: bool, cancel: &Cancel) -> Result<()> {
    let mut archive = tar::Archive::new(zstd::stream::read::Decoder::new(archive)?);
    for entry in archive.entries()? {
        if cancel.is_cancelled() {
            return Err(InstallError::Cancelled);
        }
        let mut entry = entry?;
        let for_nvidia = entry
            .path()?
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with(NVIDIA));
        // `false`: the entry would leave the folder.
        if (nvidia || !for_nvidia) && !entry.unpack_in(to)? {
            return Err(InstallError::Damaged);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use wiremock::matchers::{header, method};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn archive() -> Vec<u8> {
        let mut tar = tar::Builder::new(Vec::new());
        let mut add = |path: &str, mode| {
            let text = b"#!/bin/sh\n";
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(mode);
            tar.append_data(&mut header, path, &text[..]).unwrap();
        };
        add("bin/ollama", 0o755);
        add("lib/ollama/libggml.so", 0o644);
        add("lib/ollama/cuda_v13/libcublas.so", 0o644);
        zstd::encode_all(&tar.into_inner().unwrap()[..], 1).unwrap()
    }

    fn sum(bytes: &[u8]) -> &'static str {
        let sum: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        sum.leak()
    }

    fn program(bytes: &[u8]) -> Program {
        Program {
            file: "x",
            sha256: sum(bytes),
            bytes: bytes.len() as u64,
        }
    }

    async fn run(url: String, program: Program, dir: &Path, cancel: Cancel) -> (Result<()>, u64) {
        let dir = dir.to_owned();
        tokio::task::spawn_blocking(move || {
            let last = AtomicU64::new(0);
            let done = install_from(&url, &program, &dir, false, &cancel, |n| {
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
        let dir = tmp.path().join("ollama");
        let old = dir.join("0.1.0/bin");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("ollama"), "").unwrap();
        assert_eq!(installed(&dir), Some(old.join("ollama")));
        assert!(!is_current(&dir));

        // Another file than the one Roligmail knows.
        let mut other = program(&bytes);
        other.sha256 = sum(b"other");
        let (done, _) = run(server.uri(), other, &dir, Cancel::new()).await;
        assert!(matches!(done, Err(InstallError::Damaged)));
        assert!(!is_current(&dir) && !dir.join(format!("{VERSION}.part")).exists());

        let (done, last) = run(server.uri(), program(&bytes), &dir, Cancel::new()).await;
        done.unwrap();
        assert_eq!(last, bytes.len() as u64);
        clean_up(&dir);
        let here = dir.join(VERSION);
        assert_eq!(installed(&dir), Some(here.join("bin/ollama")));
        let mode = |p: &str| here.join(p).metadata().unwrap().permissions().mode();
        assert_eq!(mode("bin/ollama") & 0o111, 0o111);
        assert!(here.join("lib/ollama/libggml.so").exists());
        // No such card.
        assert!(!here.join("lib/ollama/cuda_v13").exists());
        // Neither the old one nor the archive stays.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn a_broken_download_goes_on_where_it_stopped() {
        let bytes = archive();
        let half = bytes.len() / 2;
        let tmp = tempfile::tempdir().unwrap();
        let part = tmp.path().join(format!("{VERSION}.part"));
        std::fs::write(&part, &bytes[..half]).unwrap();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(header("range", format!("bytes={half}-").as_str()))
            .respond_with(ResponseTemplate::new(206).set_body_bytes(&bytes[half..]))
            .expect(1)
            .mount(&server)
            .await;
        let (done, _) = run(server.uri(), program(&bytes), tmp.path(), Cancel::new()).await;
        done.unwrap();
        assert!(is_current(tmp.path()));

        // One that cannot go on starts again.
        std::fs::write(&part, b"rubbish").unwrap();
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.clone()))
            .mount(&server)
            .await;
        let (done, _) = run(server.uri(), program(&bytes), tmp.path(), Cancel::new()).await;
        done.unwrap();

        // What came is kept when the rest does not.
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(&bytes[..half]))
            .mount(&server)
            .await;
        let (done, _) = run(server.uri(), program(&bytes), tmp.path(), Cancel::new()).await;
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
        let (done, _) = run(server.uri(), program(b"x"), tmp.path(), cancel).await;
        assert!(matches!(done, Err(InstallError::Cancelled)));
        assert_eq!(installed(tmp.path()), None);
    }
}
