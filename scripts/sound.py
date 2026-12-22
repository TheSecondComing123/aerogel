# /// script
# dependencies = ["numpy", "scipy"]
# ///
"""Makes the sound of someone coming in, web/src/lib/assets/join.m4a: `uv run scripts/sound.py`.

Two glass bowls tapped with felt, a fifth apart, with a breath of air under them, in a small room."""
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, fftconvolve, sosfilt

RATE = 48_000


def noise(seconds, low, high, seed):
    """Hiss between two pitches. Seeded, so the same sound comes out every time."""
    white = np.random.default_rng(seed).standard_normal(int(seconds * RATE))
    return sosfilt(butter(2, [low, high], "bandpass", fs=RATE, output="sos"), white)


def struck(pitch, modes, tap, seconds=1.6, seed=1):
    """Something hit: each mode is (times the pitch, loudness, seconds to die away). `tap` is how
    loud the felt is."""
    t = np.arange(int(seconds * RATE)) / RATE
    # Felt gives way, so it starts over a few milliseconds, the high modes no faster than the low.
    rise = 1 - np.exp(-t / 0.004)
    out = np.zeros_like(t)
    for i, (ratio, loud, dies) in enumerate(modes):
        # Nothing real is perfectly round: each mode is two that beat slowly. One is much quieter,
        # or they would cancel out and the sound would come back after it had gone.
        for share, off in ((0.85, 0), (0.15, 0.0025)):
            f = pitch * ratio * (1 + off)
            out += share * loud * np.sin(2 * np.pi * f * t + i) * np.exp(-t / dies)
    felt = noise(seconds, 250, 1600, seed) * np.exp(-t / 0.009)
    return rise * (out + tap * felt)


def breath(seconds, low, high, peak, seed):
    """Air that swells until `peak` and is gone by the end."""
    t = np.arange(int(seconds * RATE)) / RATE
    swell = np.where(t < peak, np.sin(np.pi / 2 * t / peak) ** 2, np.cos(np.pi / 2 * (t - peak) / (seconds - peak)) ** 2)
    return noise(seconds, low, high, seed) * swell


def mix(*parts, seconds=2.0):
    """Each part is (sound, when, loudness, left to right from -1 to 1)."""
    out = np.zeros((int(seconds * RATE), 2))
    for sound, when, loud, side in parts:
        at = int(when * RATE)
        sound = sound[: len(out) - at] * loud
        angle = (side + 1) * np.pi / 4
        out[at : at + len(sound)] += np.outer(sound, [np.cos(angle), np.sin(angle)])
    return out


def room(dry, wet, size=0.28):
    """A small soft room, whose echoes lose their highs."""
    t = np.arange(int(size * 4 * RATE)) / RATE
    out = dry.copy()
    for side in (0, 1):
        echo = noise(size * 4, 200, 5200, 40 + side) * np.exp(-t / size)
        echo += noise(size * 4, 200, 1400, 50 + side) * np.exp(-t / (size * 1.4))
        # The first echo is a moment behind.
        echo = np.concatenate([np.zeros(int(0.011 * RATE)), echo])
        echo /= np.sqrt(np.sum(echo**2))
        out[:, side] += wet * fftconvolve(dry[:, side], echo)[: len(dry)]
    return out


def finish(sound, peak=-15):
    """Quiet, without rumble, and silent at both ends."""
    sound = sosfilt(butter(2, 140, "highpass", fs=RATE, output="sos"), sound, axis=0)
    sound = sosfilt(butter(2, 9000, "lowpass", fs=RATE, output="sos"), sound, axis=0)
    fade = np.minimum(1, np.arange(len(sound))[::-1] / (0.25 * RATE))
    sound = sound * (fade**2)[:, None]
    return sound / np.abs(sound).max() * 10 ** (peak / 20)


def glass():
    # The modes of a bowl, the high ones much quieter and shorter: felt, not metal.
    bowl = [(1, 1, 0.42), (2.71, 0.2, 0.19), (5.12, 0.055, 0.08), (8.2, 0.015, 0.035)]
    low, high = struck(587.33, bowl, 0.5, seed=1), struck(880, bowl, 0.35, seed=2)
    air = breath(0.7, 1400, 5200, 0.16, 3)
    return finish(room(mix((air, 0, 0.05, 0), (low, 0.05, 0.75, -0.25), (high, 0.165, 0.6, 0.25)), 0.32))


def save(sound, path):
    with tempfile.NamedTemporaryFile(suffix=".wav") as wav:
        wavfile.write(wav.name, RATE, np.round(sound * 32767).astype(np.int16))
        subprocess.run(["afconvert", "-f", "m4af", "-d", "aac", "-b", "128000", wav.name, str(path)], check=True)


if __name__ == "__main__":
    here = Path(__file__).parent.parent / "web/src/lib/assets/join.m4a"
    save(glass(), sys.argv[1] if len(sys.argv) > 1 else here)
