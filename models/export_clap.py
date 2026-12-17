"""Exports the audio half of CLAP to ONNX, from raw 48 kHz samples to a 512 vector.

The mel spectrogram is built into the graph, so the app only has to decode the
file, resample to 48 kHz and repeat-pad to 10 s (see core/src/clap.rs).

    python models/export_clap.py --model laion/larger_clap_music --out build/clap_audio.onnx

--model random builds an untrained model with the same shape, to test the
export without downloading the weights.
"""

import argparse
import json
import math
import time
from pathlib import Path

import numpy as np
import torch
from torch import nn
from transformers import ClapConfig, ClapFeatureExtractor, ClapModel

SAMPLE_RATE = 48_000
CLIP_SAMPLES = 480_000


class MelFrontEnd(nn.Module):
    """Same numbers as ClapFeatureExtractor._np_extract_fbank_features with the
    Slaney filters (truncation "rand_trunc"): centered STFT with reflect padding,
    periodic Hann window, power spectrum, mel, then 10*log10 with a 1e-10 floor."""

    def __init__(self, fe: ClapFeatureExtractor):
        super().__init__()
        n_fft = fe.fft_window_size
        self.hop = fe.hop_length
        self.pad = n_fft // 2
        n = torch.arange(n_fft, dtype=torch.float64)
        window = 0.5 - 0.5 * torch.cos(2 * math.pi * n / n_fft)
        k = torch.arange(n_fft // 2 + 1, dtype=torch.float64)[:, None]
        angle = 2 * math.pi * k * n[None, :] / n_fft
        real = (window * torch.cos(angle)).float()[:, None, :]
        imag = (-window * torch.sin(angle)).float()[:, None, :]
        self.register_buffer("dft", torch.cat([real, imag], dim=0))  # (2*bins, 1, n_fft)
        self.bins = n_fft // 2 + 1
        mel = torch.from_numpy(np.asarray(fe.mel_filters_slaney, dtype=np.float32))  # (bins, n_mels)
        self.register_buffer("mel", mel)

    def forward(self, waveform: torch.Tensor) -> torch.Tensor:
        x = waveform[:, None, :]
        x = nn.functional.pad(x, (self.pad, self.pad), mode="reflect")
        spec = nn.functional.conv1d(x, self.dft, stride=self.hop)  # (B, 2*bins, frames)
        re, im = spec[:, : self.bins], spec[:, self.bins :]
        power = re * re + im * im
        mel = torch.matmul(power.transpose(1, 2), self.mel)  # (B, frames, n_mels)
        db = 10.0 * torch.log10(torch.clamp(mel, min=1e-10))
        return db[:, None, :, :]  # (B, 1, frames, n_mels)


class ClapAudioEmbed(nn.Module):
    def __init__(self, model: ClapModel, fe: ClapFeatureExtractor):
        super().__init__()
        self.front = MelFrontEnd(fe)
        self.audio_model = model.audio_model
        self.audio_projection = model.audio_projection

    def forward(self, waveform: torch.Tensor) -> torch.Tensor:
        features = self.front(waveform)
        pooled = self.audio_model(input_features=features).pooler_output
        emb = self.audio_projection(pooled)
        return nn.functional.normalize(emb, dim=-1)


def random_model() -> tuple[ClapModel, ClapFeatureExtractor]:
    """Untrained model shaped like laion/larger_clap_music. The text side keeps
    ClapTextConfig's defaults, the RoBERTa-base shape the real model uses."""
    config = ClapConfig(
        audio_config=dict(
            hidden_size=1024,
            depths=[2, 2, 12, 2],
            patch_embeds_hidden_size=128,
            enable_fusion=False,
        ),
        text_config=dict(),
        projection_dim=512,
    )
    torch.manual_seed(0)
    model = ClapModel(config).eval()
    fe = ClapFeatureExtractor(
        feature_size=64,
        sampling_rate=SAMPLE_RATE,
        hop_length=480,
        max_length_s=10,
        fft_window_size=1024,
        padding_value=0.0,
        frequency_min=50,
        frequency_max=14_000,
        truncation="rand_trunc",
        padding="repeatpad",
    )
    return model, fe


def load(name: str) -> tuple[ClapModel, ClapFeatureExtractor]:
    if name == "random":
        return random_model()
    model = ClapModel.from_pretrained(name).eval()
    fe = ClapFeatureExtractor.from_pretrained(name)
    return model, fe


def hf_reference(model: ClapModel, fe: ClapFeatureExtractor, clips: np.ndarray) -> np.ndarray:
    """The plain Hugging Face way: feature extractor, then get_audio_features."""
    inputs = fe(list(clips.astype(np.float64)), sampling_rate=SAMPLE_RATE, return_tensors="pt")
    with torch.inference_mode():
        out = model.get_audio_features(input_features=inputs["input_features"], is_longer=inputs.get("is_longer"))
    emb = out.pooler_output if hasattr(out, "pooler_output") else out
    return emb.numpy()


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", default="laion/larger_clap_music")
    ap.add_argument("--out", type=Path, default=Path("build/clap_audio.onnx"))
    args = ap.parse_args()

    t0 = time.perf_counter()
    model, fe = load(args.model)
    assert fe.truncation == "rand_trunc", f"export assumes rand_trunc, got {fe.truncation}"
    assert fe.feature_size == 64 and fe.hop_length == 480 and fe.fft_window_size == 1024
    wrapper = ClapAudioEmbed(model, fe).eval()
    load_s = time.perf_counter() - t0

    # The front end must give the same mel as the feature extractor.
    rng = np.random.default_rng(1)
    probe = (rng.standard_normal((2, CLIP_SAMPLES)) * 0.1).astype(np.float32)
    ref_mel = fe(list(probe.astype(np.float64)), sampling_rate=SAMPLE_RATE, return_tensors="pt")["input_features"]
    with torch.inference_mode():
        our_mel = wrapper.front(torch.from_numpy(probe))
    mel_err = float((ref_mel.float() - our_mel).abs().max())
    print(f"mel front end max abs diff vs feature extractor: {mel_err:.5f} dB")
    assert our_mel.shape == ref_mel.shape, (our_mel.shape, ref_mel.shape)
    assert mel_err < 0.05, mel_err

    args.out.parent.mkdir(parents=True, exist_ok=True)
    t0 = time.perf_counter()
    torch.onnx.export(
        wrapper,
        (torch.from_numpy(probe),),
        str(args.out),
        input_names=["waveform"],
        output_names=["embedding"],
        dynamic_axes={"waveform": {0: "batch"}, "embedding": {0: "batch"}},
        opset_version=17,
        dynamo=False,
    )
    export_s = time.perf_counter() - t0

    import onnxruntime as ort

    sess = ort.InferenceSession(str(args.out), providers=["CPUExecutionProvider"])
    onnx_emb = sess.run(["embedding"], {"waveform": probe})[0]
    torch_emb = hf_reference(model, fe, probe)
    cos = (onnx_emb * torch_emb).sum(axis=1)
    print(f"onnxruntime vs transformers cosine: {cos.round(6).tolist()}")
    assert cos.min() > 0.999, cos

    size_mb = sum(p.stat().st_size for p in args.out.parent.glob(args.out.name + "*")) / 1e6
    report = {
        "model": args.model,
        "onnx": str(args.out),
        "onnx_mb": round(size_mb, 1),
        "load_s": round(load_s, 2),
        "export_s": round(export_s, 2),
        "mel_max_abs_db": round(mel_err, 5),
        "onnx_vs_torch_cosine_min": round(float(cos.min()), 6),
    }
    print(json.dumps(report, indent=2))
    args.out.with_suffix(".export.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
