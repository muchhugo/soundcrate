"""Checks that the Rust CLAP gives the same vectors as the original in Python.

Reads the JSON written by `soundcrate embed --dump DIR --out FILE`, embeds the
very same prepared clips with Hugging Face transformers, and compares them.

    python models/reference.py --model laion/larger_clap_music \
        --rust build/rust.json --dump build/prepared
"""

import argparse
import json
import os
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).parent))
from export_clap import SAMPLE_RATE, CLIP_SAMPLES, hf_reference, load  # noqa: E402


def notice(msg: str, level: str = "notice") -> None:
    print(msg)
    if os.environ.get("GITHUB_ACTIONS"):
        print(f"::{level} title=CLAP::{msg}")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", default="laion/larger_clap_music")
    ap.add_argument("--rust", type=Path, required=True)
    ap.add_argument("--dump", type=Path, required=True)
    ap.add_argument("--min-cosine", type=float, default=0.999)
    args = ap.parse_args()

    rows = json.loads(args.rust.read_text())
    names = [Path(r["file"]).stem for r in rows]
    rust = np.array([r["embedding"] for r in rows], dtype=np.float32)
    clips = np.stack([np.fromfile(args.dump / f"{n}.f32", dtype="<f4") for n in names])
    assert clips.shape[1] == CLIP_SAMPLES, clips.shape

    model, fe = load(args.model)
    assert fe.sampling_rate == SAMPLE_RATE
    py = np.concatenate([hf_reference(model, fe, clips[i : i + 4]) for i in range(0, len(clips), 4)])

    cos = (rust * py).sum(axis=1) / (np.linalg.norm(rust, axis=1) * np.linalg.norm(py, axis=1))
    lines = ["| file | cosine Rust vs Python | decode ms | embed ms |", "|---|---|---|---|"]
    for r, n, c in zip(rows, names, cos):
        lines.append(f"| {n} | {c:.6f} | {r['decode_ms']:.1f} | {r['embed_ms']:.1f} |")

    # Which sound is closest to each one, by the Rust vectors.
    sim = rust @ rust.T
    np.fill_diagonal(sim, -2)
    lines += ["", "| sound | closest | cosine |", "|---|---|---|"]
    for i, n in enumerate(names):
        j = int(sim[i].argmax())
        lines.append(f"| {n} | {names[j]} | {sim[i, j]:.3f} |")

    # Zero-shot labels from text, the way the app will tag sounds: the closest
    # description wins. Only a sanity check that the vectors mean something.
    if args.model != "random":
        from transformers import AutoTokenizer
        import torch

        labels = {
            "kick": "a kick drum one shot",
            "snare": "a snare drum one shot",
            "hat": "a hi-hat cymbal one shot",
            "bass": "a bass line loop",
            "chords": "a loop of synth chords",
            "drums": "a drum loop",
        }
        tok = AutoTokenizer.from_pretrained(args.model)
        with torch.inference_mode():
            t = model.get_text_features(**tok(list(labels.values()), padding=True, return_tensors="pt"))
        t = (t.pooler_output if hasattr(t, "pooler_output") else t).numpy()
        t /= np.linalg.norm(t, axis=1, keepdims=True)
        guess = [list(labels)[i] for i in (rust @ t.T).argmax(axis=1)]
        right = sum(n.startswith(g) for n, g in zip(names, guess))
        lines += ["", "| sound | text label | ", "|---|---|"]
        lines += [f"| {n} | {g} |" for n, g in zip(names, guess)]
        notice(f"Zero-shot labels from text: {right} of {len(names)} right ({', '.join(f'{n}={g}' for n, g in zip(names, guess))})")

    embed_ms = np.array([r["embed_ms"] for r in rows])
    decode_ms = np.array([r["decode_ms"] for r in rows])
    summary = (
        f"Rust vs Python cosine: min {cos.min():.6f}, mean {cos.mean():.6f} over {len(rows)} files. "
        f"Per file: decode {np.median(decode_ms):.1f} ms, embed {np.median(embed_ms):.0f} ms (median)."
    )
    print("\n".join(lines))
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as f:
            f.write(f"## CLAP: {args.model}\n\n{summary}\n\n" + "\n".join(lines) + "\n")

    if cos.min() < args.min_cosine:
        notice(summary + f" Below {args.min_cosine}.", "error")
        sys.exit(1)
    notice(summary)


if __name__ == "__main__":
    main()
