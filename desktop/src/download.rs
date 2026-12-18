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

/// Downloads every file that isn't already in `dir` with the right SHA-256.
/// `progress` gets bytes done and bytes in total, a few times a second.
pub fn download(
    url: &str,
    files: &[ModelFile],
    dir: &Path,
    mut progress: impl FnMut(u64, u64),
) -> anyhow::Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("can't create {}", dir.display()))?;
    let total = files
        .iter()
        .try_fold(0u64, |sum, f| sum.checked_add(f.size))
        .context("model file sizes are too large")?;
    let mut done = 0u64;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .build()
        .into();
    let mut last = Instant::now();
    for f in files {
        let dest = dir.join(&f.name);
        if matches_file(&dest, f) {
            done += f.size;
            progress(done, total);
            continue;
        }
        {
            let resp = agent
                .get(&format!("{url}/{}", f.name))
                .call()
                .with_context(|| format!("can't download {}", f.name))?;
            let mut body = resp.into_body().into_with_config().limit(f.size).reader();
            let mut out = tempfile::NamedTempFile::new_in(dir)?;
            let mut hasher = Sha256::new();
            let mut buf = vec![0u8; 1 << 20];
            let mut got = 0u64;
            loop {
                let n = body
                    .read(&mut buf)
                    .map_err(|_| anyhow::anyhow!("{} didn't arrive as expected", f.name))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                out.write_all(&buf[..n])?;
                got += n as u64;
                if last.elapsed() > Duration::from_millis(250) {
                    last = Instant::now();
                    progress(done + got, total);
                }
            }
            out.as_file().sync_all()?;
            if got != f.size || hex(&hasher.finalize()) != f.sha256 {
                bail!("{} didn't arrive as expected", f.name);
            }
            out.persist(&dest)
                .with_context(|| format!("saving {}", f.name))?;
        }
        done += f.size;
        progress(done, total);
    }
    Ok(())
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
        download("http://127.0.0.1:9", &files, &dir, |_, _| {}).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
