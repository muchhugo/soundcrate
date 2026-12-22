//! Downloads the AI model the first time the app opens without it.
//!
//! Only release builds know where to get it: the release workflow sets
//! `SOUNDCRATE_MODEL_URL` (the GitHub release the files are attached to) and
//! `SOUNDCRATE_MODEL_FILES` (`name:sha256:size` for each file, separated by
//! `;`) when it builds the app. Every file is checked against its SHA-256
//! before it is used, and a file that doesn't match is thrown away.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq)]
pub struct ModelFile {
    pub name: String,
    pub sha256: String,
    pub size: u64,
}

/// Where to download from and what to expect, if this build knows.
pub fn source() -> Option<(String, Vec<ModelFile>)> {
    let url = option_env!("SOUNDCRATE_MODEL_URL")?.trim_end_matches('/');
    let files = parse_files(option_env!("SOUNDCRATE_MODEL_FILES")?)?;
    Some((url.to_string(), files))
}

fn parse_files(spec: &str) -> Option<Vec<ModelFile>> {
    let mut out: Vec<ModelFile> = Vec::new();
    for part in spec.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let mut it = part.split(':');
        let (name, sha, size) = (it.next()?, it.next()?, it.next()?);
        let ok_name = matches!(
            name,
            "clap_audio.onnx" | "clap_text.onnx" | "tokenizer.json"
        );
        let sha = sha.to_ascii_lowercase();
        if !ok_name
            || it.next().is_some()
            || out.iter().any(|f| f.name == name)
            || sha.len() != 64
            || !sha.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        out.push(ModelFile {
            name: name.to_string(),
            sha256: sha,
            size: size.parse().ok()?,
        });
    }
    (!out.is_empty()).then_some(out)
}

/// Slowest connection the download still waits for, in bytes a second. The
/// time allowed for a file grows with its size, so a slow line isn't cut off
/// half way through the 500 MB text model.
const SLOWEST_RATE: u64 = 32 * 1024;
/// Times a file's download is tried before giving up. Each try goes on from
/// where the last one stopped.
const TRIES: u32 = 5;

/// Downloads every file that isn't already in `dir` with the right SHA-256.
/// `progress` gets bytes done and bytes in total, a few times a second.
///
/// A file arrives as `<name>.part` first. A broken connection, a timeout or
/// closing the app keeps what arrived, and the next try asks only for the
/// rest. The finished file replaces the real one only once its SHA-256 is
/// right.
pub fn download(
    url: &str,
    files: &[ModelFile],
    dir: &Path,
    stop: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> anyhow::Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("can't create {}", dir.display()))?;
    let total = files
        .iter()
        .try_fold(0u64, |sum, f| sum.checked_add(f.size))
        .context("model file sizes are too large")?;
    let mut done = 0u64;
    for f in files {
        let dest = dir.join(&f.name);
        if matches_file(&dest, f) {
            done += f.size;
            progress(done, total);
            continue;
        }
        let part = dir.join(format!("{}.part", f.name));
        let mut tries = 0;
        loop {
            tries += 1;
            match fetch(&format!("{url}/{}", f.name), f, &part, stop, &mut |got| {
                progress(done + got, total)
            }) {
                Ok(()) => break,
                Err(Fetch::Stopped) => return Err(Stopped.into()),
                Err(e) if tries < TRIES && !matches!(e, Fetch::Wrong) => {
                    std::thread::sleep(Duration::from_secs(u64::from(tries)));
                }
                Err(Fetch::Wrong) => {
                    let _ = fs::remove_file(&part);
                    bail!("{} didn't arrive as expected", f.name);
                }
                Err(Fetch::Failed(e)) => {
                    return Err(e).with_context(|| format!("can't download {}", f.name));
                }
            }
        }
        persist_part(&part, &dest).with_context(|| format!("saving {}", f.name))?;
        done += f.size;
        progress(done, total);
    }
    Ok(())
}

enum Fetch {
    /// The network failed; trying again may help.
    Failed(anyhow::Error),
    /// The whole file arrived and it isn't the one expected.
    Wrong,
    /// The person stopped the download. What arrived stays for later.
    Stopped,
}

/// The download was stopped on request; the next one goes on from there.
#[derive(Debug)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("download stopped")
    }
}

impl std::error::Error for Stopped {}

impl<E: Into<anyhow::Error>> From<E> for Fetch {
    fn from(e: E) -> Self {
        Fetch::Failed(e.into())
    }
}

/// One try at getting `f` into `part`, going on from what's already there.
fn fetch(
    url: &str,
    f: &ModelFile,
    part: &Path,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), Fetch> {
    if stop.load(Ordering::Relaxed) {
        return Err(Fetch::Stopped);
    }
    let mut have = fs::symlink_metadata(part)
        .ok()
        .filter(|m| m.is_file())
        .map_or(0, |m| m.len());
    if have > f.size {
        fs::remove_file(part)?;
        have = 0;
    }
    if have < f.size {
        let rest = f.size - have;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(Duration::from_secs(120 + rest / SLOWEST_RATE)))
            .build()
            .into();
        let mut req = agent.get(url);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let resp = req.call()?;
        let mut out = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(part)?;
        if have > 0 && resp.status() != 206 {
            // The server sent the whole file again: start over.
            out.set_len(0)?;
            have = 0;
        }
        let mut body = resp
            .into_body()
            .into_with_config()
            .limit(f.size - have)
            .reader();
        let mut buf = vec![0u8; 1 << 20];
        let mut last = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed) {
                out.sync_all()?;
                return Err(Fetch::Stopped);
            }
            let n = body.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            have += n as u64;
            if last.elapsed() > Duration::from_millis(250) {
                last = Instant::now();
                progress(have);
            }
        }
        out.sync_all()?;
        if have < f.size {
            return Err(Fetch::Failed(anyhow::anyhow!(
                "the connection closed early"
            )));
        }
    }
    progress(have);
    if file_sha256(part)? != f.sha256 {
        return Err(Fetch::Wrong);
    }
    Ok(())
}

/// Moves a checked `.part` file into place.
fn persist_part(part: &Path, dest: &Path) -> std::io::Result<()> {
    // Replaces an old, wrong copy on every system.
    fs::rename(part, dest)
}

/// Verifies a release-managed file before ONNX Runtime can load it.
pub(crate) fn matches_file(path: &Path, expected: &ModelFile) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == expected.size)
        && file_sha256(path).ok().as_deref() == Some(expected.sha256.as_str())
}

fn file_sha256(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn reads_the_file_list() {
        let spec = format!(
            "clap_audio.onnx:{SHA}:10; tokenizer.json:{}:3",
            SHA.to_uppercase()
        );
        let files = parse_files(&spec).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[1].name, "tokenizer.json");
        assert_eq!(files[1].sha256, SHA);
        assert_eq!(files[0].size, 10);
    }

    #[test]
    fn refuses_odd_names_and_hashes() {
        assert!(parse_files(&format!("../x:{SHA}:1")).is_none());
        assert!(parse_files(&format!("a/b:{SHA}:1")).is_none());
        assert!(parse_files("a:1234:1").is_none());
        assert!(parse_files(&format!("clap_audio.onnx:{SHA}:1:2")).is_none());
        assert!(parse_files(&format!("clap_audio.onnx:{SHA}:1;clap_audio.onnx:{SHA}:1")).is_none());
        assert!(parse_files("").is_none());
    }

    #[test]
    fn hashes_a_file() {
        let dir = std::env::temp_dir().join(format!("soundcrate-dl-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("empty");
        fs::write(&p, b"").unwrap();
        assert_eq!(file_sha256(&p).unwrap(), SHA);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn checks_cached_model_size_and_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clap_audio.onnx");
        fs::write(&path, b"sample").unwrap();
        let mut file = ModelFile {
            name: "clap_audio.onnx".into(),
            size: 6,
            sha256: SHA.into(),
        };
        assert!(!matches_file(&path, &file));
        file.sha256 = file_sha256(&path).unwrap();
        assert!(matches_file(&path, &file));
        file.size += 1;
        assert!(!matches_file(&path, &file));
    }

    #[test]
    fn keeps_files_that_already_match() {
        let dir = std::env::temp_dir().join(format!("soundcrate-dl2-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("empty"), b"").unwrap();
        let files = vec![ModelFile {
            name: "empty".into(),
            sha256: SHA.into(),
            size: 0,
        }];
        // No network needed: the file is already there and right.
        download(
            "http://127.0.0.1:9",
            &files,
            &dir,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Serves `body` to each connection. The first answer stops half way, as
    /// a dropped Wi-Fi does; later ones honour `Range`.
    fn flaky_server(body: Vec<u8>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (i, conn) in listener.incoming().enumerate() {
                let mut conn = conn.unwrap();
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut from = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(r) = lower.strip_prefix("range: bytes=") {
                        from = r.trim().trim_end_matches('-').parse().unwrap();
                    }
                }
                log.lock().unwrap().push(format!("from {from}"));
                let rest = &body[from..];
                let head = if from > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\nConnection: close\r\n\r\n",
                        rest.len(),
                        body.len() - 1,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        rest.len()
                    )
                };
                conn.write_all(head.as_bytes()).unwrap();
                let send = if i == 0 {
                    &rest[..rest.len() / 2]
                } else {
                    rest
                };
                conn.write_all(send).unwrap();
            }
        });
        (url, seen)
    }

    #[test]
    fn goes_on_after_a_dropped_connection() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let mut hasher = Sha256::new();
        hasher.update(&body);
        let files = vec![ModelFile {
            name: "clap_audio.onnx".into(),
            sha256: hex(&hasher.finalize()),
            size: body.len() as u64,
        }];
        let (url, seen) = flaky_server(body.clone());
        let dir = tempfile::tempdir().unwrap();
        download(&url, &files, dir.path(), &AtomicBool::new(false), |_, _| {}).unwrap();
        assert_eq!(fs::read(dir.path().join("clap_audio.onnx")).unwrap(), body);
        assert!(!dir.path().join("clap_audio.onnx.part").exists());
        // The second request asked only for the half that was missing.
        assert_eq!(*seen.lock().unwrap(), ["from 0", "from 150000"]);
    }

    #[test]
    fn throws_away_a_wrong_file() {
        let body = vec![1u8; 1000];
        let files = vec![ModelFile {
            name: "tokenizer.json".into(),
            sha256: SHA.into(),
            size: body.len() as u64,
        }];
        let (url, _) = flaky_server(body);
        let dir = tempfile::tempdir().unwrap();
        assert!(download(&url, &files, dir.path(), &AtomicBool::new(false), |_, _| {}).is_err());
        assert!(!dir.path().join("tokenizer.json").exists());
        assert!(!dir.path().join("tokenizer.json.part").exists());
    }

    #[test]
    fn a_stopped_download_keeps_what_arrived() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i % 249) as u8).collect();
        let mut hasher = Sha256::new();
        hasher.update(&body);
        let files = vec![ModelFile {
            name: "clap_text.onnx".into(),
            sha256: hex(&hasher.finalize()),
            size: body.len() as u64,
        }];
        let (url, seen) = flaky_server(body.clone());
        let dir = tempfile::tempdir().unwrap();
        // What arrived before the person pressed Stop.
        let part = dir.path().join("clap_text.onnx.part");
        fs::write(&part, &body[..100_000]).unwrap();
        let stop = AtomicBool::new(true);
        let err = download(&url, &files, dir.path(), &stop, |_, _| {}).unwrap_err();
        assert!(err.downcast_ref::<Stopped>().is_some(), "{err:#}");
        assert_eq!(fs::read(&part).unwrap().len(), 100_000);
        assert!(seen.lock().unwrap().is_empty());
        // Going on later asks only for the rest.
        stop.store(false, Ordering::Relaxed);
        download(&url, &files, dir.path(), &stop, |_, _| {}).unwrap();
        assert_eq!(fs::read(dir.path().join("clap_text.onnx")).unwrap(), body);
        assert_eq!(seen.lock().unwrap()[0], "from 100000");
    }
}
