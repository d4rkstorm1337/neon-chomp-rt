#!/usr/bin/env python3
"""Génère la bande-son originale de NEON CHOMP RT (synthwave + SFX arcade).
Tout est synthétisé en NumPy, sans sample externe. Exécution :
    python3 assets/audio/generate_audio.py
"""
import math
import os
import wave
import numpy as np

OUT = os.path.dirname(os.path.abspath(__file__))
SR = 44100


def write_wav(name, data, channels=2):
    data = np.asarray(data, dtype=np.float64)
    peak = max(1e-9, float(np.max(np.abs(data))))
    data = data / peak * 0.86
    pcm = np.int16(np.clip(data, -1.0, 1.0) * 32767.0)
    with wave.open(os.path.join(OUT, name), "wb") as w:
        w.setnchannels(channels)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())
    print(f"[audio] {name}: {len(data) / SR:.2f}s, {os.path.getsize(os.path.join(OUT, name)) // 1024} Ko")


def env_adsr(n, a, d, s, r, sr=SR):
    a_n, d_n, r_n = int(a * sr), int(d * sr), int(r * sr)
    e = np.empty(n)
    a_n = min(a_n, n)
    e[:a_n] = np.linspace(0.0, 1.0, a_n, endpoint=False)
    rem = n - a_n
    d_n = min(d_n, rem)
    if d_n > 0:
        e[a_n:a_n + d_n] = np.linspace(1.0, s, d_n, endpoint=False)
    rem -= d_n
    hold = max(0, n - a_n - d_n - r_n)
    e[a_n + d_n:a_n + d_n + hold] = s
    r_start = a_n + d_n + hold
    if r_start < n:
        e[r_start:] = np.linspace(e[r_start - 1] if r_start > 0 else 0.0, 0.0, n - r_start)
    return e


def osc(freq, t, wave="saw", harmonics=None, detune=0.0, sr=SR):
    """Oscillateur additif band-limité (pas d'aliasing)."""
    f = freq * (2.0 ** (detune / 1200.0))
    phase = 2.0 * np.pi * f * t
    if wave == "sine":
        return np.sin(phase)
    y = np.zeros_like(t)
    if wave == "saw":
        k_max = harmonics or max(1, min(40, int(0.45 * sr / f)))
        for k in range(1, k_max + 1):
            y += np.sin(k * phase) / k
        return y * (2.0 / np.pi)
    if wave == "soft":
        k_max = harmonics or max(1, min(12, int(0.45 * sr / f)))
        for k in range(1, k_max + 1):
            y += np.sin(k * phase) / (k ** 1.6)
        return y
    if wave == "square":
        k_max = harmonics or max(1, min(30, int(0.45 * sr / f)))
        for k in range(1, k_max + 1, 2):
            y += np.sin(k * phase) / k
        return y * (4.0 / np.pi)
    if wave == "triangle":
        k_max = harmonics or max(1, min(20, int(0.45 * sr / f)))
        for k in range(1, k_max + 1, 2):
            y += ((-1) ** ((k - 1) // 2)) * np.sin(k * phase) / (k * k)
        return y * (8.0 / np.pi ** 2)
    raise ValueError(wave)


def add_wrap(buf, start_s, sig_l, sig_r=None):
    n = len(buf)
    i0 = int(round(start_s * SR)) % n
    if sig_r is None:
        sig_r = sig_l
    idx = (i0 + np.arange(len(sig_l))) % n
    # boucle sans allocation géante : les notes sont courtes devant n
    buf[idx, 0] += sig_l
    buf[idx, 1] += sig_r


def make_music():
    bpm = 120.0
    beat = 60.0 / bpm
    bars = 8
    n = int(bars * 4 * beat * SR)  # 16 s
    buf = np.zeros((n, 2))
    arp = np.zeros((n, 2))
    t_global = np.arange(n) / SR

    # Progression : Am | F | C | G | Am | F | C | G
    chords = {
        "Am": ([220.00, 261.63, 329.63, 440.00], 55.00, [220.00, 261.63, 329.63]),
        "F": ([174.61, 220.00, 261.63, 349.23], 43.65, [174.61, 220.00, 261.63]),
        "C": ([261.63, 329.63, 392.00, 523.25], 65.41, [261.63, 329.63, 392.00]),
        "G": ([196.00, 246.94, 293.66, 392.00], 49.00, [196.00, 246.94, 293.66]),
    }
    prog = ["Am", "F", "C", "G", "Am", "F", "C", "G"]

    def note(buf_, start, dur, freq, amp, wave, pan=0.5, a=0.005, d=0.08, s=0.6, r=0.12, harm=None, detune=0.0):
        n_s = max(8, int(dur * SR))
        t = np.arange(n_s) / SR
        sig = osc(freq, t, wave, harm, detune) * env_adsr(n_s, a, d, s, r)
        gl = amp * math.cos(pan * math.pi / 2.0)
        gr = amp * math.sin(pan * math.pi / 2.0)
        idx = (int(round(start * SR)) + np.arange(n_s)) % n
        buf_[idx, 0] += sig * gl
        buf_[idx, 1] += sig * gr

    # ----- Pad (large, doux, attaque lente) -----
    for bi, name in enumerate(prog):
        tones = chords[name][2]
        start = bi * 4 * beat
        for vi, f in enumerate(tones):
            for det in (-7, 7):
                note(buf, start, 4 * beat, f, 0.085, "soft", pan=0.5 + (vi - 1) * 0.28 + det * 0.008,
                     a=0.35, d=0.2, s=0.85, r=0.35, harm=7, detune=det + (bi % 2) * 2)
        note(buf, start, 4 * beat, chords[name][1] * 2, 0.10, "soft", pan=0.5, a=0.25, d=0.2, s=0.8, r=0.3, harm=6)

    # ----- Basse synthwave (croches, pompage) -----
    for bi, name in enumerate(prog):
        f0 = chords[name][1]
        pattern = [f0, f0, f0 * 2, f0, f0, f0 * 2, f0, f0 * 1.5]
        for i, f in enumerate(pattern):
            st = bi * 4 * beat + i * (beat * 0.5)
            note(buf, st, beat * 0.44, f, 0.32, "saw", pan=0.5, a=0.004, d=0.07, s=0.55, r=0.05, harm=10)
            note(buf, st, beat * 0.44, f * 0.5, 0.18, "sine", pan=0.5, a=0.004, d=0.06, s=0.7, r=0.04)

    # ----- Arpège 16èmes avec delays circulaires -----
    arp_pat = [0, 1, 2, 3, 2, 1, 2, 3, 0, 2, 1, 3, 2, 3, 1, 2]
    for bi, name in enumerate(prog):
        tones = chords[name][0]
        for i in range(16):
            st = bi * 4 * beat + i * beat * 0.25
            f = tones[arp_pat[i]]
            octave = 2.0 if (i % 8 in (3, 6)) else 1.0
            pan = 0.32 + 0.36 * ((i * 5 + bi) % 4) / 3.0
            note(arp, st, beat * 0.22, f * octave, 0.105, "square", pan=pan, a=0.003, d=0.05, s=0.25, r=0.06, harm=9)
    # delays : croche pointée + noire (roulés modulo la boucle = raccord parfait)
    d1 = int(round(0.375 * SR))
    d2 = int(round(0.75 * SR))
    arp_d = arp + 0.34 * np.roll(arp[:, ::-1], d1, axis=0) + 0.16 * np.roll(arp[:, ::-1], d2, axis=0)
    buf += arp_d * 0.78

    # ----- Batterie -----
    def add_drum(start, sig, pan=0.5, gain=1.0):
        gl = gain * math.cos(pan * math.pi / 2)
        gr = gain * math.sin(pan * math.pi / 2)
        i0 = int(round(start * SR)) % n
        idx = (i0 + np.arange(len(sig))) % n
        buf[idx, 0] += sig * gl
        buf[idx, 1] += sig * gr

    rng = np.random.default_rng(7)
    for bi in range(bars):
        for b in range(4):
            st = bi * 4 * beat + b * beat
            # Kick : sinus descendant + clic
            nk = int(0.26 * SR)
            tk = np.arange(nk) / SR
            fk = 42.0 + 95.0 * np.exp(-tk * 34.0)
            kick = np.sin(2 * np.pi * np.cumsum(fk) / SR) * np.exp(-tk * 13.0)
            kick += 0.18 * rng.standard_normal(nk) * np.exp(-tk * 180.0)
            add_drum(st, kick, gain=0.62)
            # Sidechain simple sur pad/basse déjà ajoutés ? On applique plus bas.
            # Snare sur temps 2 et 4
            if b in (1, 3):
                ns = int(0.20 * SR)
                tn = np.arange(ns) / SR
                noise = rng.standard_normal(ns)
                noise = np.convolve(noise, [1.0, -0.85], mode="same")
                snare = noise * np.exp(-tn * 24.0) * 0.30 + np.sin(2 * np.pi * 185 * tn) * np.exp(-tn * 30.0) * 0.35
                add_drum(st, snare, gain=0.42)
            # Hats : croches
            for h in range(2):
                nh = int(0.055 * SR)
                th = np.arange(nh) / SR
                hn = rng.standard_normal(nh)
                for _ in range(2):
                    hn = np.diff(hn, prepend=0.0)
                hat = hn * np.exp(-th * (95.0 if h == 0 else 55.0))
                add_drum(st + h * beat * 0.5, hat, pan=0.64 if h == 0 else 0.38, gain=0.11 if h == 0 else 0.075)
    # Croche ouverte sur les contretemps
    for bi in range(bars):
        for off in (0.5, 1.5, 2.5, 3.5):
            st = bi * 4 * beat + off * beat
            no = int(0.16 * SR)
            to = np.arange(no) / SR
            on = rng.standard_normal(no)
            for _ in range(2):
                on = np.diff(on, prepend=0.0)
            add_drum(st, on * np.exp(-to * 22.0), pan=0.55, gain=0.055)

    # Sidechain : atténuation douce autour des kicks
    duck = np.ones(n)
    kick_times = [(bi * 4 + b) * beat for bi in range(bars) for b in range(4)]
    for kt in kick_times:
        i0 = int(kt * SR)
        nd = int(0.20 * SR)
        env = 1.0 - 0.28 * np.exp(-np.arange(nd) / (0.055 * SR))
        idx = (i0 + np.arange(nd)) % n
        duck[idx] = np.minimum(duck[idx], env)
    buf[:, 0] *= duck
    buf[:, 1] *= duck

    # Filtrage doux des aigus (moyenne mobile) pour arrondir le tout
    k = np.array([0.15, 0.7, 0.15])
    for ch in range(2):
        buf[:, ch] = np.convolve(buf[:, ch], k, mode="same")
    # raccord de boucle : fondu croisé très court aux extrémités avec roulement
    fade = int(0.01 * SR)
    ramp = np.linspace(0.0, 1.0, fade)[:, None]
    # léger fondu entrée/sortie pour éviter tout clic
    buf[:fade] *= ramp
    buf[-fade:] *= ramp[::-1]
    write_wav("music_loop.wav", buf, 2)


def mono_env(n, a=0.004, d=0.05, s=0.5, r=0.05):
    return env_adsr(n, a, d, s, r)


def sweep(f0, f1, dur, wave="triangle", amp=1.0, curve=1.0, vib=0.0):
    n = int(dur * SR)
    t = np.arange(n) / SR
    u = np.linspace(0.0, 1.0, n) ** curve
    f = f0 + (f1 - f0) * u
    if vib > 0:
        f = f * (1.0 + 0.03 * np.sin(2 * np.pi * vib * t))
    phase = 2 * np.pi * np.cumsum(f) / SR
    if wave == "sine":
        y = np.sin(phase)
    elif wave == "triangle":
        y = sum(((-1) ** ((k - 1) // 2)) * np.sin(k * phase) / (k * k) for k in range(1, 8, 2)) * 8 / np.pi ** 2
    elif wave == "square":
        y = sum(np.sin(k * phase) / k for k in range(1, 12, 2)) * 4 / np.pi
    else:
        y = sum(np.sin(k * phase) / k for k in range(1, 14)) * 2 / np.pi
    return y * env_adsr(n, 0.005, dur * 0.25, 0.7, dur * 0.35) * amp


def seq(notes, wave="square", amp=0.5, gap=0.0):
    """notes = [(freq, start, dur), ...]"""
    total = max(s + d for f, s, d in notes) + 0.05
    out = np.zeros(int(total * SR))
    for f, st, d in notes:
        n = int(d * SR)
        t = np.arange(n) / SR
        sig = osc(f, t, wave, harmonics=8) * env_adsr(n, 0.005, 0.03, 0.5, d * 0.4)
        i0 = int(st * SR)
        out[i0:i0 + n] += sig * amp
    return out


def make_sfx():
    # Waka-waka (deux variantes alternées)
    write_wav("waka_0.wav", sweep(520, 300, 0.085, "triangle", 1.0, 0.8) + 0.25 * sweep(260, 150, 0.085, "sine", 1.0), 1)
    write_wav("waka_1.wav", sweep(300, 560, 0.085, "triangle", 1.0, 0.8) + 0.25 * sweep(150, 280, 0.085, "sine", 1.0), 1)
    # Super-gomme
    n = int(0.5 * SR)
    t = np.arange(n) / SR
    pow_sig = sweep(180, 900, 0.5, "saw", 0.9, 0.7) + 0.35 * sweep(360, 1800, 0.5, "square", 0.5, 0.6)
    pow_sig += 0.15 * np.sin(2 * np.pi * (1200 + 400 * np.sin(2 * np.pi * 14 * t)) * t) * np.sin(np.pi * t / 0.5)
    write_wav("power.wav", pow_sig, 1)
    # Fantôme mangé
    write_wav("eat_ghost.wav", seq([(659.25, 0.0, 0.07), (830.61, 0.07, 0.07), (987.77, 0.14, 0.09), (1318.51, 0.23, 0.14)], "square", 0.45), 1)
    # Fruit
    write_wav("fruit.wav", seq([(1046.5, 0.0, 0.12), (1318.5, 0.10, 0.12), (1568.0, 0.20, 0.2)], "triangle", 0.8), 1)
    # Mort de Pac-Man : longue glissade descendante vibrée
    n = int(1.75 * SR)
    t = np.arange(n) / SR
    f = 760.0 * np.exp(-t * 1.45) + 55.0 + 18.0 * np.sin(2 * np.pi * 9.0 * t) * np.exp(-t * 0.5)
    ph = 2 * np.pi * np.cumsum(f) / SR
    sig = sum(np.sin(k * ph) / k for k in range(1, 9)) * 0.6
    sig *= env_adsr(n, 0.01, 0.1, 0.85, 0.45) * (0.75 + 0.25 * np.sin(2 * np.pi * 7.0 * t))
    write_wav("death.wav", sig, 1)
    # Vie bonus
    write_wav("extra_life.wav", seq([(523.25, 0.0, 0.10), (659.25, 0.09, 0.10), (783.99, 0.18, 0.10), (1046.5, 0.27, 0.10), (1318.5, 0.36, 0.22)], "triangle", 0.8), 1)
    # Niveau terminé
    write_wav("level_clear.wav", seq([(440.0, 0.0, 0.12), (523.25, 0.11, 0.12), (659.25, 0.22, 0.12), (880.0, 0.33, 0.12), (1046.5, 0.44, 0.2), (1318.5, 0.60, 0.4)], "square", 0.4), 1)
    # Début de partie
    write_wav("start.wav", seq([(329.63, 0.0, 0.12), (392.0, 0.14, 0.12), (493.88, 0.28, 0.12), (587.33, 0.42, 0.12), (659.25, 0.56, 0.12), (783.99, 0.70, 0.2), (987.77, 0.90, 0.35)], "square", 0.42), 1)
    # Game over
    write_wav("game_over.wav", seq([(440.0, 0.0, 0.2), (349.23, 0.2, 0.2), (293.66, 0.4, 0.2), (220.0, 0.6, 0.55)], "triangle", 0.8), 1)
    # UI
    write_wav("ui_move.wav", sweep(760, 980, 0.06, "sine", 0.8), 1)
    write_wav("ui_select.wav", sweep(520, 1100, 0.14, "triangle", 0.9, 0.7), 1)


if __name__ == "__main__":
    make_music()
    make_sfx()
