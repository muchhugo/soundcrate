"""Writes a small set of synthetic drum and music sounds to test with.

Different sample rates, channel counts and lengths on purpose, so the test also
covers mixing to mono, resampling, repeat padding and long files.

    python models/make_test_sounds.py testdata
"""

import sys
import wave
from pathlib import Path

import numpy as np

rng = np.random.default_rng(7)


def write(path: Path, x: np.ndarray, rate: int) -> None:
    if x.ndim == 1:
        x = x[:, None]
    x = x / max(1e-9, np.abs(x).max()) * 0.8
    pcm = (x * 32767).astype("<i2")
    with wave.open(str(path), "wb") as w:
        w.setnchannels(x.shape[1])
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(pcm.tobytes())


def t(seconds: float, rate: int) -> np.ndarray:
    return np.arange(int(seconds * rate)) / rate


def lowpass(x: np.ndarray, a: float) -> np.ndarray:
    y = np.empty_like(x)
    acc = 0.0
    for i, v in enumerate(x):
        acc += a * (v - acc)
        y[i] = acc
    return y


def kick(rate: int, f0: float, f1: float, decay: float, length: float = 0.6) -> np.ndarray:
    tt = t(length, rate)
    freq = f1 + (f0 - f1) * np.exp(-tt * 30)
    phase = 2 * np.pi * np.cumsum(freq) / rate
    return np.sin(phase) * np.exp(-tt * decay)


def snare(rate: int, tone: float, length: float = 0.4) -> np.ndarray:
    tt = t(length, rate)
    noise = rng.standard_normal(tt.size) * np.exp(-tt * 18)
    body = np.sin(2 * np.pi * tone * tt) * np.exp(-tt * 25)
    return noise * 0.7 + body


def hat(rate: int, length: float) -> np.ndarray:
    tt = t(length, rate)
    noise = rng.standard_normal(tt.size)
    bright = noise - lowpass(noise, 0.3)
    return bright * np.exp(-tt * (60 / length))


def bass_loop(rate: int, bpm: float, bars: int) -> np.ndarray:
    beat = 60 / bpm
    notes = [55.0, 55.0, 65.41, 49.0] * bars
    out = []
    for f in notes:
        tt = t(beat, rate)
        saw = 2 * ((f * tt) % 1.0) - 1
        out.append(lowpass(saw, 0.05) * np.exp(-tt * 2))
    return np.concatenate(out)


def chord_loop(rate: int, seconds: float) -> np.ndarray:
    tt = t(seconds, rate)
    chords = [(261.6, 329.6, 392.0), (220.0, 261.6, 329.6)]
    out = np.zeros_like(tt)
    seg = tt.size // 4
    for i in range(4):
        notes = chords[i % 2]
        s = slice(i * seg, (i + 1) * seg)
        for f in notes:
            out[s] += np.sin(2 * np.pi * f * tt[s]) + 0.3 * np.sin(4 * np.pi * f * tt[s])
    return out


def drum_loop(rate: int, bpm: float, bars: int) -> np.ndarray:
    step = 60 / bpm / 4
    n = int(step * rate)
    k, s, h = kick(rate, 140, 50, 8), snare(rate, 190), hat(rate, 0.05)
    out = np.zeros(n * 16 * bars + rate)
    for i in range(16 * bars):
        at = i * n
        if i % 8 == 0:
            out[at : at + k.size] += k
        if i % 8 == 4:
            out[at : at + s.size] += s
        if i % 2 == 0:
            out[at : at + h.size] += h * 0.4
    return out[: n * 16 * bars]


def stereo(x: np.ndarray, spread: float = 0.2) -> np.ndarray:
    return np.stack([x * (1 - spread), x], axis=1)


def main() -> None:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "testdata")
    out.mkdir(parents=True, exist_ok=True)
    sounds = {
        "kick_808_long.wav": (kick(44_100, 120, 45, 3, 1.2), 44_100),
        "kick_punchy.wav": (stereo(kick(44_100, 160, 55, 10)), 44_100),
        "kick_short_48k.wav": (kick(48_000, 180, 60, 18, 0.3), 48_000),
        "snare_tight.wav": (stereo(snare(44_100, 200)), 44_100),
        "snare_low_96k.wav": (snare(96_000, 160, 0.5), 96_000),
        "hat_closed.wav": (hat(44_100, 0.08), 44_100),
        "hat_open_22k.wav": (stereo(hat(22_050, 0.5)), 22_050),
        "bass_loop_90bpm.wav": (bass_loop(44_100, 90, 2), 44_100),
        "chords_loop_8s.wav": (stereo(chord_loop(48_000, 8.0), 0.4), 48_000),
        "drums_loop_120bpm_14s.wav": (stereo(drum_loop(44_100, 120, 7)), 44_100),
    }
    for name, (x, rate) in sounds.items():
        write(out / name, x, rate)
        print(f"{name}: {len(x) / rate:.2f} s at {rate} Hz")


if __name__ == "__main__":
    main()
