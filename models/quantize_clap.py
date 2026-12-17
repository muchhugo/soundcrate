"""Makes int8 copies of the CLAP ONNX models and measures what they lose.

Dynamic quantization: weights of MatMul/Gemm (and the text model's token
embedding table) are stored as int8, activations stay float. The audio model's
mel front end is left in float, since the log of a power spectrum is sensitive
to small errors.

    python models/quantize_clap.py --audio build/clap_audio.onnx --text build/clap_text.onnx \\
        --tokenizer build/tokenizer.json --clips build/prepared

Writes clap_audio_int8.onnx and clap_text_int8.onnx next to the float models,
and prints sizes and the cosine between float and int8 vectors. --clips is a
directory of prepared 10 s clips (`soundcrate embed --dump DIR`); without it,
noise and tones are used. int8 is only worth it if the cosine stays near 1.
"""

import argparse
import json
import os
import sys
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
from onnxruntime.quantization import QuantType, quantize_dynamic

sys.path.insert(0, str(Path(__file__).parent))
from export_clap import CLIP_SAMPLES, SAMPLE_RATE  # noqa: E402
from export_clap_text import PHRASES  # noqa: E402

MIN_COSINE = 0.98


def int8_path(path: Path) -> Path:
    return path.with_name(path.stem + "_int8" + path.suffix)


def size_mb(path: Path) -> float:
    return sum(p.stat().st_size for p in path.parent.glob(path.name + "*")) / 1e6


def quantize(src: Path, exclude_prefix: str | None, ops: list[str]) -> Path:
    dst = int8_path(src)
    model = onnx.load(str(src), load_external_data=False)
    exclude = [n.name for n in model.graph.node if exclude_prefix and n.name.startswith(exclude_prefix)]
    quantize_dynamic(
        str(src),
        str(dst),
        weight_type=QuantType.QInt8,
        op_types_to_quantize=ops,
        nodes_to_exclude=exclude,
        per_channel=True,
    )
    return dst


def session(path: Path) -> ort.InferenceSession:
    return ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])


def cosine(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    return (a * b).sum(axis=1) / (np.linalg.norm(a, axis=1) * np.linalg.norm(b, axis=1))


def compare(fp32: np.ndarray, int8: np.ndarray) -> dict:
    """Plain cosine, plus the cosine after taking away the float vectors' mean:
    an untrained model maps every input to nearly the same vector, and then
    only the centred numbers show what int8 loses."""
    cos = cosine(fp32, int8)
    mean = fp32.mean(axis=0, keepdims=True)
    centred = cosine(fp32 - mean, int8 - mean)
    return {
        "cosine_min": round(float(cos.min()), 5),
        "cosine_mean": round(float(cos.mean()), 5),
        "centred_cosine_min": round(float(centred.min()), 5),
        "inputs": len(fp32),
    }


def test_clips(clips_dir: Path | None) -> np.ndarray:
    if clips_dir:
        files = sorted(clips_dir.glob("*.f32"))
        assert files, f"no .f32 clips in {clips_dir}"
        return np.stack([np.fromfile(f, dtype="<f4") for f in files])
    rng = np.random.default_rng(3)
    t = np.arange(CLIP_SAMPLES) / SAMPLE_RATE
    return np.stack(
        [
            (rng.standard_normal(CLIP_SAMPLES) * 0.1).astype(np.float32),
            (0.5 * np.sin(2 * np.pi * 55 * t) * np.exp(-3 * (t % 1.0))).astype(np.float32),
            (0.3 * np.sign(np.sin(2 * np.pi * 220 * t))).astype(np.float32),
        ]
    )


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--audio", type=Path, required=True)
    ap.add_argument("--text", type=Path, required=True)
    ap.add_argument("--tokenizer", type=Path, required=True)
    ap.add_argument("--clips", type=Path)
    args = ap.parse_args()

    report = {}

    audio_q = quantize(args.audio, "/front/", ["MatMul", "Gemm"])
    clips = test_clips(args.clips)
    fp32, int8 = session(args.audio), session(audio_q)
    a32 = np.concatenate([fp32.run(None, {"waveform": c[None]})[0] for c in clips])
    a8 = np.concatenate([int8.run(None, {"waveform": c[None]})[0] for c in clips])
    report["audio"] = {
        "fp32_mb": round(size_mb(args.audio), 1),
        "int8_mb": round(size_mb(audio_q), 1),
        **compare(a32, a8),
    }

    from tokenizers import Tokenizer

    text_q = quantize(args.text, None, ["MatMul", "Gemm", "Gather"])
    tok = Tokenizer.from_file(str(args.tokenizer))
    enc = tok.encode_batch(PHRASES)
    feed = {
        "input_ids": np.array([e.ids for e in enc], dtype=np.int64),
        "attention_mask": np.array([e.attention_mask for e in enc], dtype=np.int64),
    }
    report["text"] = {
        "fp32_mb": round(size_mb(args.text), 1),
        "int8_mb": round(size_mb(text_q), 1),
        **compare(session(args.text).run(None, feed)[0], session(text_q).run(None, feed)[0]),
    }

    for name, r in report.items():
        r["recommend_int8"] = r["cosine_min"] >= MIN_COSINE
    text = json.dumps(report, indent=2)
    print(text)
    args.audio.parent.joinpath("clap_int8.report.json").write_text(text)
    if os.environ.get("GITHUB_ACTIONS"):
        for name, r in report.items():
            print(
                f"::notice title=CLAP int8 {name}::{r['fp32_mb']} MB -> {r['int8_mb']} MB, "
                f"cosine vs float min {r['cosine_min']} mean {r['cosine_mean']} (centred min {r['centred_cosine_min']})"
            )


if __name__ == "__main__":
    main()
