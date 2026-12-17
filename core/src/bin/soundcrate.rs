//! Command line for the phase 0 tests.
//!
//!   soundcrate embed --model clap_audio.onnx [--dump DIR] [--out FILE] FILES...
//!   soundcrate similar --model clap_audio.onnx FILES...
//!
//! `embed` writes a JSON list of {file, decode_ms, embed_ms, embedding}. With
//! --dump it also writes each prepared 10 s clip as raw little-endian f32, so the
//! Python reference can embed exactly the same input.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use soundcrate_core::clap::{self, ClapAudio};

#[derive(Serialize)]
struct Row {
    file: String,
    decode_ms: f64,
    embed_ms: f64,
    embedding: Vec<f32>,
}

fn usage() -> ! {
    eprintln!(
        "usage:\n  soundcrate embed --model FILE [--dump DIR] [--out FILE] AUDIO...\n  soundcrate similar --model FILE AUDIO..."
    );
    std::process::exit(2)
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| usage());
    let mut model: Option<PathBuf> = None;
    let mut dump: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut files: Vec<PathBuf> = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--model" => model = args.next().map(PathBuf::from),
            "--dump" => dump = args.next().map(PathBuf::from),
            "--out" => out = args.next().map(PathBuf::from),
            "-h" | "--help" => usage(),
            _ => files.push(PathBuf::from(a)),
        }
    }
    let Some(model) = model else { usage() };
    if files.is_empty() {
        bail!("no audio files given");
    }
    let t = Instant::now();
    let mut clap = ClapAudio::load(&model)?;
    let load_ms = t.elapsed().as_secs_f64() * 1e3;
    eprintln!("model loaded in {load_ms:.0} ms");

    let (rows, clips) = embed_all(&mut clap, &files, dump.as_deref())?;
    summary(&mut clap, &rows, &clips, load_ms)?;
    match cmd.as_str() {
        "embed" => {
            let json = serde_json::to_string_pretty(&rows)?;
            match out {
                Some(p) => {
                    std::fs::write(&p, json).with_context(|| format!("writing {}", p.display()))?
                }
                None => println!("{json}"),
            }
        }
        "similar" => {
            for a in &rows {
                let mut near: Vec<(f32, &str)> = rows
                    .iter()
                    .filter(|b| b.file != a.file)
                    .map(|b| (clap::cosine(&a.embedding, &b.embedding), b.file.as_str()))
                    .collect();
                near.sort_by(|x, y| y.0.total_cmp(&x.0));
                let top: Vec<String> = near
                    .iter()
                    .take(3)
                    .map(|(s, f)| format!("{} ({s:.3})", name(f)))
                    .collect();
                println!("{}: {}", name(&a.file), top.join(", "));
            }
        }
        _ => usage(),
    }
    Ok(())
}

fn name(f: &str) -> &str {
    Path::new(f)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(f)
}

fn embed_all(
    clap: &mut ClapAudio,
    files: &[PathBuf],
    dump: Option<&Path>,
) -> Result<(Vec<Row>, Vec<Vec<f32>>)> {
    if let Some(d) = dump {
        std::fs::create_dir_all(d)?;
    }
    let mut rows = Vec::new();
    let mut clips = Vec::new();
    for f in files {
        let t = Instant::now();
        let clip = clap::clip_for_file(f)?;
        let decode_ms = t.elapsed().as_secs_f64() * 1e3;
        if let Some(d) = dump {
            let bytes: Vec<u8> = clip.iter().flat_map(|x| x.to_le_bytes()).collect();
            let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("clip");
            std::fs::write(d.join(format!("{stem}.f32")), bytes)?;
        }
        let t = Instant::now();
        let embedding = clap.embed_clips(std::slice::from_ref(&clip))?.remove(0);
        clips.push(clip);
        let embed_ms = t.elapsed().as_secs_f64() * 1e3;
        eprintln!(
            "{}: decode {decode_ms:.0} ms, embed {embed_ms:.0} ms",
            name(&f.to_string_lossy())
        );
        rows.push(Row {
            file: f.to_string_lossy().into_owned(),
            decode_ms,
            embed_ms,
            embedding,
        });
    }
    Ok((rows, clips))
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() { 0.0 } else { v[v.len() / 2] }
}

/// One line with the numbers phase 0 is after, and a check that running
/// several clips at once gives the same vectors as one at a time.
fn summary(clap: &mut ClapAudio, rows: &[Row], clips: &[Vec<f32>], load_ms: f64) -> Result<()> {
    let batch = clips.len().min(8);
    let t = Instant::now();
    let batched = clap.embed_clips(&clips[..batch])?;
    let batch_ms = t.elapsed().as_secs_f64() * 1e3 / batch.max(1) as f64;
    let same = batched
        .iter()
        .zip(rows)
        .map(|(b, r)| clap::cosine(b, &r.embedding))
        .fold(1.0f32, f32::min);
    eprintln!(
        "summary: {} files, model load {load_ms:.0} ms, decode {:.1} ms, embed {:.0} ms one at a time, {batch_ms:.0} ms each in a batch of {batch} (batch vs single cosine {same:.6})",
        rows.len(),
        median(rows.iter().map(|r| r.decode_ms).collect()),
        median(rows.iter().map(|r| r.embed_ms).collect()),
    );
    Ok(())
}
