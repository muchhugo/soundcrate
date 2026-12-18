//! Command line for the phase 0 tests.
//!
//!   soundcrate embed --model clap_audio.onnx [--dump DIR] [--out FILE] FILES...
//!   soundcrate similar --model clap_audio.onnx FILES...
//!   soundcrate text --model clap_text.onnx --tokenizer tokenizer.json [--out FILE] PHRASES...
//!   soundcrate search --model clap_audio.onnx --text-model clap_text.onnx
//!       --tokenizer tokenizer.json --query PHRASE [--query PHRASE...] FILES...
//!
//! `embed` writes a JSON list of {file, decode_ms, embed_ms, embedding}. With
//! --dump it also writes each prepared 10 s clip as raw little-endian f32, so the
//! Python reference can embed exactly the same input.
//!
//! `text` writes a JSON list of {text, ids, embedding} for the Python text
//! reference. `search` ranks the files for each typed phrase.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use soundcrate_core::clap::{self, ClapAudio, ClapText};

#[derive(Serialize)]
struct Row {
    file: String,
    decode_ms: f64,
    embed_ms: f64,
    embedding: Vec<f32>,
}

#[derive(Serialize)]
struct TextRow {
    text: String,
    ids: Vec<u32>,
    embedding: Vec<f32>,
}

fn usage() -> ! {
    eprintln!(
        "usage:\n  soundcrate embed --model FILE [--dump DIR] [--out FILE] AUDIO...\n  soundcrate similar --model FILE AUDIO...\n  soundcrate text --model FILE --tokenizer FILE [--out FILE] PHRASE...\n  soundcrate search --model FILE --text-model FILE --tokenizer FILE --query PHRASE... AUDIO..."
    );
    std::process::exit(2)
}

#[derive(Default)]
struct Args {
    model: Option<PathBuf>,
    text_model: Option<PathBuf>,
    tokenizer: Option<PathBuf>,
    dump: Option<PathBuf>,
    out: Option<PathBuf>,
    queries: Vec<String>,
    rest: Vec<String>,
}

fn main() -> Result<()> {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().unwrap_or_else(|| usage());
    let mut args = Args::default();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--model" => args.model = it.next().map(PathBuf::from),
            "--text-model" => args.text_model = it.next().map(PathBuf::from),
            "--tokenizer" => args.tokenizer = it.next().map(PathBuf::from),
            "--dump" => args.dump = it.next().map(PathBuf::from),
            "--out" => args.out = it.next().map(PathBuf::from),
            "--query" => args.queries.extend(it.next()),
            "-h" | "--help" => usage(),
            _ => args.rest.push(a),
        }
    }
    match cmd.as_str() {
        "embed" | "similar" => audio(&cmd, args),
        "text" => text(args),
        "search" => search(args),
        _ => usage(),
    }
}

fn write_json<T: Serialize>(value: &T, out: Option<&Path>) -> Result<()> {
    let json = serde_json::to_string_pretty(value)?;
    match out {
        Some(p) => std::fs::write(p, json).with_context(|| format!("writing {}", p.display())),
        None => {
            println!("{json}");
            Ok(())
        }
    }
}

fn audio(cmd: &str, args: Args) -> Result<()> {
    let Some(model) = args.model else { usage() };
    let files: Vec<PathBuf> = args.rest.iter().map(PathBuf::from).collect();
    if files.is_empty() {
        bail!("no audio files given");
    }
    let t = Instant::now();
    let mut clap = ClapAudio::load(&model)?;
    let load_ms = t.elapsed().as_secs_f64() * 1e3;
    eprintln!("model loaded in {load_ms:.0} ms");

    let (rows, clips) = embed_all(&mut clap, &files, args.dump.as_deref())?;
    summary(&mut clap, &rows, &clips, load_ms)?;
    match cmd {
        "embed" => write_json(&rows, args.out.as_deref())?,
        "similar" => {
            // The app compares vectors centered on the library's average;
            // the plain cosine comes after it, to see the difference.
            let ids: Vec<i64> = (0..rows.len() as i64).collect();
            let flat: Vec<f32> = rows.iter().flat_map(|r| r.embedding.clone()).collect();
            let index = soundcrate_core::similar::VectorIndex::new(clap::DIM, ids, flat);
            for (i, a) in rows.iter().enumerate() {
                let near = index.nearest(&a.embedding, 3, Some(i as i64));
                let top: Vec<String> = near
                    .iter()
                    .map(|(j, s)| {
                        let b = &rows[*j as usize];
                        let raw = clap::cosine(&a.embedding, &b.embedding);
                        format!("{} ({s:.3}, plain {raw:.3})", name(&b.file))
                    })
                    .collect();
                println!("{}: {}", name(&a.file), top.join(", "));
            }
        }
        _ => usage(),
    }
    Ok(())
}

fn load_text(model: Option<&Path>, tokenizer: Option<&Path>) -> Result<ClapText> {
    let (Some(model), Some(tokenizer)) = (model, tokenizer) else {
        usage()
    };
    let t = Instant::now();
    let clap = ClapText::load(model, tokenizer)?;
    eprintln!(
        "text model loaded in {:.0} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    Ok(clap)
}

/// Embeds phrases, as one batch and one at a time, and checks both agree.
fn text(args: Args) -> Result<()> {
    if args.rest.is_empty() {
        bail!("no phrases given");
    }
    let mut clap = load_text(args.model.as_deref(), args.tokenizer.as_deref())?;
    let texts: Vec<&str> = args.rest.iter().map(String::as_str).collect();
    let ids = clap.token_ids(&texts)?;
    let t = Instant::now();
    let batched = clap.embed(&texts)?;
    let batch_ms = t.elapsed().as_secs_f64() * 1e3;
    let mut single_ms = Vec::new();
    let mut same = 1.0f32;
    for (text, b) in texts.iter().zip(&batched) {
        let t = Instant::now();
        let one = clap.embed(&[text])?.remove(0);
        single_ms.push(t.elapsed().as_secs_f64() * 1e3);
        same = same.min(clap::cosine(&one, b));
    }
    eprintln!(
        "summary: {} phrases, embed {:.1} ms one at a time, {:.1} ms each in a batch (batch vs single cosine {same:.6})",
        texts.len(),
        median(single_ms),
        batch_ms / texts.len() as f64,
    );
    let rows: Vec<TextRow> = texts
        .iter()
        .zip(ids)
        .zip(batched)
        .map(|((text, ids), embedding)| TextRow {
            text: text.to_string(),
            ids,
            embedding,
        })
        .collect();
    write_json(&rows, args.out.as_deref())
}

/// Ranks audio files for each typed phrase, the way the app's search will.
fn search(args: Args) -> Result<()> {
    let Some(model) = args.model.as_deref() else {
        usage()
    };
    if args.queries.is_empty() || args.rest.is_empty() {
        usage()
    }
    let mut text_clap = load_text(args.text_model.as_deref(), args.tokenizer.as_deref())?;
    let mut audio_clap = ClapAudio::load(model)?;
    let files: Vec<PathBuf> = args.rest.iter().map(PathBuf::from).collect();
    let (rows, _) = embed_all(&mut audio_clap, &files, None)?;
    let queries: Vec<&str> = args.queries.iter().map(String::as_str).collect();
    for (q, qv) in queries.iter().zip(text_clap.embed(&queries)?) {
        let mut ranked: Vec<(f32, &str)> = rows
            .iter()
            .map(|r| (clap::cosine(&qv, &r.embedding), r.file.as_str()))
            .collect();
        ranked.sort_by(|x, y| y.0.total_cmp(&x.0));
        let top: Vec<String> = ranked
            .iter()
            .take(3)
            .map(|(s, f)| format!("{} ({s:.3})", name(f)))
            .collect();
        println!("{q}: {}", top.join(", "));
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
