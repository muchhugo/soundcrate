"""Checks that the Rust CLAP text model gives the same vectors as Python.

Reads the JSON written by `soundcrate text --out FILE PHRASES...`, embeds the
same phrases with Hugging Face transformers, and compares token ids and
vectors. With --audio (the JSON from `soundcrate embed`) it also ranks the test
sounds for each phrase with the Rust vectors, as a sanity check that text search
means something.

    phrases=(); while IFS= read -r p; do phrases+=("$p"); done < <(python models/reference_text.py --list)
    soundcrate text --model build/clap_text.onnx --tokenizer build/tokenizer.json \\
        --out build/rust_text.json "${phrases[@]}"
    python models/reference_text.py --model laion/larger_clap_music \\
        --rust build/rust_text.json --audio build/rust.json
"""

import argparse
import json
import os
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).parent))
from export_clap import load  # noqa: E402
from export_clap_text import PHRASES, hf_text_reference, load_tokenizer, max_length, tokenize  # noqa: E402

# One description per kind of test sound from make_test_sounds.py; a sound's
# file name starts with its kind.
LABELS = {
    "kick": "a kick drum one shot",
    "snare": "a snare drum one shot",
    "hat": "a hi-hat cymbal one shot",
    "bass": "a bass line loop",
    "chords": "a loop of synth chords",
    "drums": "a drum loop",
}


def notice(msg: str, level: str = "notice") -> None:
    print(msg)
    if os.environ.get("GITHUB_ACTIONS"):
        print(f"::{level} title=CLAP text::{msg}")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--list", action="store_true", help="print the phrases to embed, one per line, and exit")
    ap.add_argument("--model", default="laion/larger_clap_music")
    ap.add_argument("--tokenizer", type=Path, help="tokenizer.json to use instead of the model's (needed for --model random)")
    ap.add_argument("--rust", type=Path)
    ap.add_argument("--audio", type=Path, help="JSON from `soundcrate embed`, for the retrieval check")
    ap.add_argument("--min-cosine", type=float, default=0.999)
    args = ap.parse_args()

    if args.list:
        print("\n".join(PHRASES + list(LABELS.values())))
        return
    if args.rust is None:
        ap.error("--rust is required")

    rows = json.loads(args.rust.read_text())
    texts = [r["text"] for r in rows]
    rust = np.array([r["embedding"] for r in rows], dtype=np.float32)

    model, _ = load(args.model)
    if args.tokenizer:
        from transformers import PreTrainedTokenizerFast

        tok = PreTrainedTokenizerFast(tokenizer_file=str(args.tokenizer), pad_token="<pad>", model_max_length=512)
    else:
        tok = load_tokenizer(args.model)
    max_len = max_length(model, tok)

    # Token ids, without padding, must be exactly the same.
    enc = tokenize(tok, texts, max_len)
    py_ids = [[i for i, m in zip(ids, mask) if m] for ids, mask in zip(enc["input_ids"].tolist(), enc["attention_mask"].tolist())]
    id_mismatch = [t for t, r, p in zip(texts, rows, py_ids) if r["ids"] != p]

    py = hf_text_reference(model, tok, texts, max_len)
    cos = (rust * py).sum(axis=1) / (np.linalg.norm(rust, axis=1) * np.linalg.norm(py, axis=1))
    err = np.linalg.norm(rust - py, axis=1)
    # How far apart two different phrases are: the error must be small next to
    # that, or a high cosine says nothing (an untrained model maps every phrase
    # to nearly the same vector).
    dist = np.linalg.norm(py[:, None] - py[None], axis=2)
    np.fill_diagonal(dist, np.inf)
    spread = float(dist.min())

    lines = ["| phrase | ids match | cosine Rust vs Python | distance |", "|---|---|---|---|"]
    for t, c, e in zip(texts, cos, err):
        lines.append(f"| {t} | {'yes' if t not in id_mismatch else 'NO'} | {c:.6f} | {e:.2e} |")

    if args.audio:
        audio_rows = json.loads(args.audio.read_text())
        names = [Path(r["file"]).stem for r in audio_rows]
        audio = np.array([r["embedding"] for r in audio_rows], dtype=np.float32)
        sim = rust @ audio.T
        lines += ["", "| phrase | closest sounds (Rust text vs Rust audio) |", "|---|---|"]
        for t, s in zip(texts, sim):
            top = np.argsort(-s)[:3]
            lines.append(f"| {t} | {', '.join(f'{names[j]} ({s[j]:.3f})' for j in top)} |")
        # For each kind of sound, is its description closest to a sound of that kind?
        by_text = dict(zip(texts, sim))
        hits = [kind for kind, desc in LABELS.items() if desc in by_text and names[int(by_text[desc].argmax())].startswith(kind)]
        # And for each sound, is the closest description its own kind?
        kinds = [k for k in LABELS if LABELS[k] in by_text]
        label_sim = np.stack([by_text[LABELS[k]] for k in kinds])
        guess = [kinds[i] for i in label_sim.argmax(axis=0)]
        right = sum(n.startswith(g) for n, g in zip(names, guess))
        notice(
            f"Text search on the test sounds: {len(hits)} of {len(kinds)} descriptions find their kind first; "
            f"{right} of {len(names)} sounds get their own kind as closest description."
        )

    summary = (
        f"Rust vs Python text cosine: min {cos.min():.6f} over {len(rows)} phrases; "
        f"largest distance {err.max():.2e} (closest two phrases are {spread:.2e} apart); "
        f"token ids {'all match' if not id_mismatch else 'differ for ' + ', '.join(id_mismatch)}."
    )
    print("\n".join(lines))
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as f:
            f.write(f"## CLAP text: {args.model}\n\n{summary}\n\n" + "\n".join(lines) + "\n")

    if id_mismatch or cos.min() < args.min_cosine or err.max() > 0.1 * spread:
        notice(summary + f" Needs cosine >= {args.min_cosine}, same ids, distance < 10% of the spread.", "error")
        sys.exit(1)
    notice(summary)


if __name__ == "__main__":
    main()
