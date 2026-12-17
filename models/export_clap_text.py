"""Exports the text half of CLAP to ONNX, from token ids to a 512 vector.

The vector lives in the same space as the audio vectors from export_clap.py, so
a typed phrase like "dark dry kick" can be compared with sounds by cosine.

    python models/export_clap_text.py --model laion/larger_clap_music --out build/clap_text.onnx

Writes, next to the ONNX file, the tokenizer as `tokenizer.json` with the
padding and truncation the Python side uses baked in, so the app only has to
load it (see ClapText in core/src/clap.rs).

The ONNX graph takes `input_ids` and `attention_mask` (int64, [batch, seq]) and
returns `embedding` (float32, [batch, 512], unit length).

--model random builds an untrained model with the same shape and a tiny
byte-level BPE tokenizer shaped like RoBERTa's, to test the export without
downloading the weights.
"""

import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np
import torch
from torch import nn

sys.path.insert(0, str(Path(__file__).parent))
from export_clap import load  # noqa: E402

# Phrases used for the parity checks, here and in reference_text.py.
PHRASES = [
    "dark dry kick",
    "bright open hi hat",
    "808 bass with long tail",
    "vocal chop",
    "lofi piano loop",
]


class ClapTextEmbed(nn.Module):
    """get_text_features: RoBERTa, first-token pooler, projection, L2 norm."""

    def __init__(self, model):
        super().__init__()
        self.text_model = model.text_model
        self.text_projection = model.text_projection

    def forward(self, input_ids: torch.Tensor, attention_mask: torch.Tensor) -> torch.Tensor:
        pooled = self.text_model(input_ids=input_ids, attention_mask=attention_mask).pooler_output
        return nn.functional.normalize(self.text_projection(pooled), dim=-1)


def random_tokenizer():
    """A small byte-level BPE with RoBERTa's special tokens and post-processing.
    Only for --model random: the ids mean nothing, but the pipeline (byte-level
    pre-tokenizer, <s> ... </s>, padding) is the one the real model uses."""
    from tokenizers import Tokenizer, decoders, models, pre_tokenizers, processors, trainers
    from transformers import PreTrainedTokenizerFast

    special = ["<s>", "<pad>", "</s>", "<unk>", "<mask>"]
    tk = Tokenizer(models.BPE())
    tk.pre_tokenizer = pre_tokenizers.ByteLevel(add_prefix_space=False)
    tk.decoder = decoders.ByteLevel()
    words = (
        "dark dry wet bright open closed kick snare hat hi clap 808 bass sub long short tail "
        "vocal chop lofi piano loop synth pad lead pluck chord drum one shot warm cold punchy "
        "soft hard noise tape vinyl reverb delay distorted clean acoustic electric guitar"
    ).split()
    corpus = [" ".join(words[i : i + 4]) for i in range(len(words))] * 20
    trainer = trainers.BpeTrainer(
        vocab_size=600,
        special_tokens=special,
        initial_alphabet=pre_tokenizers.ByteLevel.alphabet(),
        show_progress=False,
    )
    tk.train_from_iterator(corpus, trainer)
    tk.post_processor = processors.RobertaProcessing(("</s>", 2), ("<s>", 0), trim_offsets=True, add_prefix_space=False)
    return PreTrainedTokenizerFast(
        tokenizer_object=tk,
        bos_token="<s>",
        eos_token="</s>",
        pad_token="<pad>",
        unk_token="<unk>",
        mask_token="<mask>",
        model_max_length=512,
    )


def load_tokenizer(name: str):
    if name == "random":
        return random_tokenizer()
    from transformers import AutoTokenizer

    return AutoTokenizer.from_pretrained(name)


def max_length(model, tok) -> int:
    """Longest input the text model takes. RoBERTa's positions start after the
    padding index, so 514 position embeddings hold 512 tokens."""
    cfg = model.config.text_config
    return int(min(tok.model_max_length, cfg.max_position_embeddings - cfg.pad_token_id - 1))


def tokenize(tok, texts: list[str], max_len: int) -> dict:
    """The same call as ClapProcessor(text=...) plus the padding=True the
    Hugging Face examples use, and truncation so long text can't overflow."""
    return tok(texts, padding=True, truncation=True, max_length=max_len, return_tensors="pt")


def hf_text_reference(model, tok, texts: list[str], max_len: int) -> np.ndarray:
    """The plain Hugging Face way: tokenizer, then get_text_features."""
    inputs = tokenize(tok, texts, max_len)
    with torch.inference_mode():
        out = model.get_text_features(input_ids=inputs["input_ids"], attention_mask=inputs["attention_mask"])
    emb = out.pooler_output if hasattr(out, "pooler_output") else out
    return emb.numpy()


def save_tokenizer(tok, max_len: int, path: Path) -> None:
    """Writes the fast tokenizer's tokenizer.json with right padding to the
    longest text in the batch and truncation at max_len, like tokenize()."""
    from tokenizers import Tokenizer

    backend = Tokenizer.from_str(tok.backend_tokenizer.to_str())
    backend.enable_truncation(max_length=max_len)
    backend.enable_padding(direction="right", pad_id=tok.pad_token_id, pad_token=tok.pad_token)
    backend.save(str(path))


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", default="laion/larger_clap_music")
    ap.add_argument("--out", type=Path, default=Path("build/clap_text.onnx"))
    args = ap.parse_args()

    t0 = time.perf_counter()
    model, _ = load(args.model)
    tok = load_tokenizer(args.model)
    max_len = max_length(model, tok)
    assert tok.pad_token_id == model.config.text_config.pad_token_id, (tok.pad_token_id, model.config.text_config.pad_token_id)
    wrapper = ClapTextEmbed(model).eval()
    load_s = time.perf_counter() - t0

    args.out.parent.mkdir(parents=True, exist_ok=True)
    tok_path = args.out.parent / "tokenizer.json"
    save_tokenizer(tok, max_len, tok_path)

    # Trace with a padded batch, so the attention mask can't be folded away.
    probe = tokenize(tok, ["a", "a long phrase about a dark dry kick drum"], max_len)
    assert int(probe["attention_mask"].min()) == 0
    t0 = time.perf_counter()
    torch.onnx.export(
        wrapper,
        (probe["input_ids"], probe["attention_mask"]),
        str(args.out),
        input_names=["input_ids", "attention_mask"],
        output_names=["embedding"],
        dynamic_axes={
            "input_ids": {0: "batch", 1: "sequence"},
            "attention_mask": {0: "batch", 1: "sequence"},
            "embedding": {0: "batch"},
        },
        opset_version=17,
        dynamo=False,
    )
    export_s = time.perf_counter() - t0

    import onnxruntime as ort
    from tokenizers import Tokenizer

    sess = ort.InferenceSession(str(args.out), providers=["CPUExecutionProvider"])
    saved = Tokenizer.from_file(str(tok_path))

    def run_onnx(texts: list[str]) -> np.ndarray:
        enc = saved.encode_batch(texts)
        ids = np.array([e.ids for e in enc], dtype=np.int64)
        mask = np.array([e.attention_mask for e in enc], dtype=np.int64)
        return sess.run(["embedding"], {"input_ids": ids, "attention_mask": mask})[0]

    # The saved tokenizer must give the same ids as the Hugging Face one.
    long_text = " ".join(["warm"] * 1000)
    for texts in (PHRASES, [long_text, "kick"]):
        ref = tokenize(tok, texts, max_len)
        enc = saved.encode_batch(texts)
        assert [e.ids for e in enc] == ref["input_ids"].tolist(), texts
        assert [e.attention_mask for e in enc] == ref["attention_mask"].tolist(), texts

    # Batched (padded) and one at a time (no padding) must both match torch.
    torch_emb = hf_text_reference(model, tok, PHRASES, max_len)
    batch_emb = run_onnx(PHRASES)
    single_emb = np.concatenate([run_onnx([p]) for p in PHRASES])
    cos_batch = (batch_emb * torch_emb).sum(axis=1)
    cos_single = (single_emb * torch_emb).sum(axis=1)
    print(f"onnxruntime vs transformers cosine, batched: {cos_batch.round(6).tolist()}")
    print(f"onnxruntime vs transformers cosine, one at a time: {cos_single.round(6).tolist()}")
    assert min(cos_batch.min(), cos_single.min()) > 0.999, (cos_batch, cos_single)
    longest = run_onnx([long_text])
    assert longest.shape == (1, 512) and np.isfinite(longest).all()

    size_mb = sum(p.stat().st_size for p in args.out.parent.glob(args.out.name + "*")) / 1e6
    report = {
        "model": args.model,
        "onnx": str(args.out),
        "tokenizer": str(tok_path),
        "onnx_mb": round(size_mb, 1),
        "max_tokens": max_len,
        "load_s": round(load_s, 2),
        "export_s": round(export_s, 2),
        "onnx_vs_torch_cosine_min": round(float(min(cos_batch.min(), cos_single.min())), 6),
    }
    print(json.dumps(report, indent=2))
    args.out.with_suffix(".export.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
