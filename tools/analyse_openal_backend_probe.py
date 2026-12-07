# Analyses a tools/probe_openal_backend.cpp run (capture.wav, schedule.tsv, passby_*.csv): EFX low-pass
# response per GAINHF with design fits vs the port's shelf, AL_PITCH ratio/resampler kind, and the pass-by
# pitch curve vs the game's Doppler formula and a model of the port's update logic. Pure Python.
import argparse
import cmath
import csv
import json
import math
import random
import struct
import sys
from pathlib import Path

CAP_RATE = 48000
SOURCE_RATE = 40000


# ------------------------------------------------------------------ basics
def read_wav(path):
    data = Path(path).read_bytes()
    assert data[:4] == b"RIFF" and data[8:12] == b"WAVE"
    pos, fmt, raw = 12, None, None
    while pos < len(data):
        tag, size = data[pos:pos + 4], struct.unpack_from("<I", data, pos + 4)[0]
        body = data[pos + 8:pos + 8 + size]
        if tag == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", body)
        elif tag == b"data":
            raw = body
        pos += 8 + size + (size & 1)
    code, ch, rate, _, _, bits = fmt
    assert code == 3 and bits == 32 and ch == 2 and rate == CAP_RATE, fmt
    n = len(raw) // 8
    vals = struct.unpack("<%df" % (2 * n), raw[:8 * n])
    return [0.5 * (vals[2 * i] + vals[2 * i + 1]) for i in range(n)]


_tw = {}


def fft(a):
    n = len(a)
    j = 0
    a = list(a)
    for i in range(1, n):
        bit = n >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j |= bit
        if i < j:
            a[i], a[j] = a[j], a[i]
    size = 2
    while size <= n:
        half = size // 2
        tw = _tw.get(size)
        if tw is None:
            tw = _tw[size] = [cmath.exp(-2j * math.pi * k / size) for k in range(half)]
        for start in range(0, n, size):
            for k in range(half):
                u = a[start + k]
                v = a[start + k + half] * tw[k]
                a[start + k] = u + v
                a[start + k + half] = u - v
        size *= 2
    return a


def welch(x, n=4096, rate=CAP_RATE):
    hann = [0.5 - 0.5 * math.cos(2 * math.pi * i / n) for i in range(n)]
    acc = [0.0] * (n // 2 + 1)
    frames = 0
    for start in range(0, len(x) - n + 1, n // 2):
        spec = fft([x[start + i] * hann[i] for i in range(n)])
        for k in range(n // 2 + 1):
            acc[k] += abs(spec[k]) ** 2
        frames += 1
    return [v / max(frames, 1) for v in acc], rate / n


def band_power(psd, df, lo, hi):
    return sum(p for k, p in enumerate(psd) if lo <= k * df < hi)


def db(x):
    return 10 * math.log10(x) if x > 0 else -300.0


THIRD = [1000 * 2 ** (n / 3) for n in range(-10, 14)]  # 99 Hz .. 20.2 kHz


# ------------------------------------------------------------------ segments
def load_schedule(folder):
    rows = list(csv.DictReader(open(folder / "schedule.tsv", encoding="utf-8"), delimiter="\t"))
    for r in rows:
        for k in ("param", "pitch", "gain_hf", "seconds"):
            r[k] = float(r[k])
        r["cap_play"], r["cap_stop"] = int(r["cap_play"]), int(r["cap_stop"])
    return rows


def onset(x, seg):
    a, b = seg["cap_play"], min(seg["cap_stop"] + 48000, len(x))
    blk = 240
    rms = []
    for s in range(a, b - blk, blk):
        rms.append(math.sqrt(sum(v * v for v in x[s:s + blk]) / blk))
    if not rms or max(rms) < 1e-6:
        return None, 0.0
    peak = sorted(rms)[int(len(rms) * 0.9)]
    for i, r in enumerate(rms):
        if r > 0.3 * peak:
            # refine to the first sample above a fraction of the block level
            s0 = a + i * blk
            for j in range(max(a, s0 - blk), s0 + blk):
                if abs(x[j]) > 0.2 * peak:
                    return j, peak
            return s0, peak
    return None, peak


def window(x, seg, head=0.15, tail=0.1):
    o, level = onset(x, seg)
    if o is None:
        return None, None, level
    a = o + int(head * CAP_RATE)
    b = o + int((seg["seconds"] - tail) * CAP_RATE)
    return x[a:b], o, level


# ------------------------------------------------------------------ filter designs
def mag2(b, a, f, fs):
    z = cmath.exp(-2j * math.pi * f / fs)
    num = b[0] + b[1] * z + (b[2] * z * z if len(b) > 2 else 0)
    den = a[0] + a[1] * z + (a[2] * z * z if len(a) > 2 else 0)
    return abs(num / den) ** 2


def shelf(gain, f0, slope, fs):
    """RBJ cookbook high shelf; `gain` the linear HF amplitude gain (A = sqrt(gain))."""
    A = math.sqrt(gain)
    w0 = 2 * math.pi * min(f0 / fs, 0.49)
    c, s = math.cos(w0), math.sin(w0)
    alpha = s / 2 * math.sqrt(max((A + 1 / A) * (1 / slope - 1) + 2, 0.0))
    q = 2 * math.sqrt(A) * alpha
    b = [A * ((A + 1) + (A - 1) * c + q), -2 * A * ((A - 1) + (A + 1) * c), A * ((A + 1) + (A - 1) * c - q)]
    a = [(A + 1) - (A - 1) * c + q, 2 * ((A - 1) - (A + 1) * c), (A + 1) - (A - 1) * c - q]
    return b, a


def onepole_lp(gain, fr, fs):
    """y = (1-a)x + a y[-1] with |H(fr)| = gain (gain < 1)."""
    if gain >= 0.9999:
        return [1, 0], [1, 0]
    c = math.cos(2 * math.pi * min(fr / fs, 0.49))
    g2 = gain * gain
    a = ((1 - g2 * c) - math.sqrt(max((1 - g2 * c) ** 2 - (1 - g2) ** 2, 0))) / (1 - g2)
    return [1 - a, 0], [1, -a]


def first_order_shelf(gain, fc, fs):
    K = math.tan(math.pi * min(fc / fs, 0.49))
    r = math.sqrt(gain)
    b = [r / K + 1, 1 - r / K]
    a = [1 / (r * K) + 1, 1 - 1 / (r * K)]
    # normalise so DC gain is 1: H(1) = (b0+b1)/(a0+a1) = 2/2 = 1 already
    return b, a


def design_db(kind, p, g, f, fine=False):
    """Response in dB of design `kind` with params p at GAINHF g, power-averaged over the third-octave at f."""
    fs = p["fs"]
    G = g ** p.get("k", 1.0)
    freqs = [f * 2 ** (-1 / 6 + i / 24) for i in range(9)] if fine else [f]
    tot = 0.0
    for ff in freqs:
        if ff >= fs / 2:
            ff = fs / 2 * 0.999
        if kind == "shelf2":
            if G >= 0.99999:
                m = 1.0
            else:
                b, a = shelf(G, p["f0"], p["S"], fs)
                m = mag2(b, a, ff, fs)
        elif kind in ("lp1", "lp2"):
            n = 1 if kind == "lp1" else 2
            b, a = onepole_lp(G ** (1 / n), p["f0"], fs)
            m = mag2(b, a, ff, fs) ** n
        elif kind == "shelf1":
            if G >= 0.99999:
                m = 1.0
            else:
                b, a = first_order_shelf(G, p["f0"], fs)
                m = mag2(b, a, ff, fs)
        tot += m
    return db(tot / len(freqs))


def fit_error(kind, p, meas, fine=False):
    errs = []
    for g, bands in meas:
        for f, v in bands:
            errs.append(design_db(kind, p, g, f, fine) - v)
    return math.sqrt(sum(e * e for e in errs) / len(errs)), max(abs(e) for e in errs)


def fit(kind, meas):
    best = None
    f0s = [1000 * 2 ** (i / 6) for i in range(0, 25)]  # 1 .. 16 kHz
    Ss = [0.3, 0.5, 0.7, 1.0, 1.3, 1.7] if kind == "shelf2" else [1.0]
    ks = [0.5, 0.75, 1.0, 1.5, 2.0]
    for fs in (40000, 44100):
        for f0 in f0s:
            if f0 >= fs / 2:
                continue
            for S in Ss:
                for k in ks:
                    p = {"fs": fs, "f0": f0, "S": S, "k": k}
                    e = fit_error(kind, p, meas)[0]
                    if best is None or e < best[0]:
                        best = (e, p)
    # coordinate refinement on the band-averaged response
    p = dict(best[1])
    steps = {"f0": 1.08, "S": 1.1, "k": 1.05}
    cur = fit_error(kind, p, meas, True)[0]
    for _ in range(30):
        improved = False
        for key, st in steps.items():
            if key == "S" and kind != "shelf2":
                continue
            for mult in (st, 1 / st):
                q = dict(p)
                q[key] = p[key] * mult
                if key == "f0" and q[key] >= q["fs"] / 2:
                    continue
                e = fit_error(kind, q, meas, True)[0]
                if e < cur - 1e-4:
                    p, cur, improved = q, e, True
        if not improved:
            steps = {k: v ** 0.5 for k, v in steps.items()}
            if max(steps.values()) < 1.002:
                break
    rms, mx = fit_error(kind, p, meas, True)
    return {"kind": kind, "params": {k: round(v, 4) for k, v in p.items()}, "rms_db": round(rms, 3), "max_db": round(mx, 3)}


# ------------------------------------------------------------------ pitch helpers
def crossings(x, offset=0):
    """Positive-going zero crossings (fractional sample index, absolute)."""
    out = []
    for i in range(1, len(x)):
        a, b = x[i - 1], x[i]
        if a < 0 <= b:
            out.append(offset + i - 1 + a / (a - b))
    return out


def regress_freq(cr):
    n = len(cr)
    ks = range(n)
    mk = (n - 1) / 2
    mt = sum(cr) / n
    num = sum((k - mk) * (t - mt) for k, t in zip(ks, cr))
    den = sum((k - mk) ** 2 for k in ks)
    period = num / den
    resid = [t - (mt + (k - mk) * period) for k, t in zip(ks, cr)]
    return CAP_RATE / period, math.sqrt(sum(r * r for r in resid) / n)


def peak_level(psd, df, f, w=4):
    k = int(round(f / df))
    return sum(psd[max(k - w, 0):k + w + 1])


def resample(x, step, kind):
    out = []
    pos = 0.0
    n = len(x) - 3
    while pos < n:
        i = int(pos)
        fr = pos - i
        if kind == "nearest":
            out.append(x[i])
        elif kind == "linear":
            out.append(x[i] + (x[i + 1] - x[i]) * fr)
        elif kind == "cubic":  # Catmull-Rom
            xm, x0, x1, x2 = x[i - 1] if i else x[0], x[i], x[i + 1], x[i + 2]
            out.append(x0 + 0.5 * fr * (x1 - xm + fr * (2 * xm - 5 * x0 + 4 * x1 - x2 + fr * (3 * (x0 - x1) + x2 - xm))))
        pos += step
    return out


def rolloff_curve(psd, df, freqs):
    ref = band_power(psd, df, 300, 1200) / (1200 - 300)
    out = {}
    for f in freqs:
        lo, hi = f * 2 ** (-1 / 6), f * 2 ** (1 / 6)
        out[f] = db(band_power(psd, df, lo, hi) / (hi - lo) / ref)
    return out


# ------------------------------------------------------------------ main
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("folder")
    args = ap.parse_args()
    folder = Path(args.folder)
    x = read_wav(folder / "capture.wav")
    sched = load_schedule(folder)
    log = (folder / "probe.log").read_text(encoding="utf-8", errors="replace")
    mixer_rate = 44100
    for line in log.splitlines():
        if line.startswith("alc_frequency:"):
            mixer_rate = int(line.split()[1])
    res = {"capture_frames": len(x), "mixer_rate": mixer_rate, "source_rate": SOURCE_RATE, "segments": {}}
    seg = {s["name"]: s for s in sched}

    # --- segment levels / onsets
    for s in sched:
        w, o, level = window(x, s)
        rms = math.sqrt(sum(v * v for v in w) / len(w)) if w else 0.0
        res["segments"][s["name"]] = {"onset_latency_ms": None if o is None else round((o - s["cap_play"]) / 48, 2),
                                      "rms_dbfs": round(db(rms * rms), 2) if rms else None}
    print("segments:", " ".join(f"{k}:{v['rms_dbfs']}" for k, v in res["segments"].items()))

    # --- filter
    ref_w = window(x, seg["ref"])[0]
    ref_psd, df = welch(ref_w)
    filt = {}
    meas = []
    for s in sched:
        if not s["kind"].startswith("filter") or s["name"] == "ref":
            continue
        w = window(x, s)[0]
        psd, _ = welch(w)
        g = s["gain_hf"]
        bands = []
        for f in THIRD:
            lo, hi = f * 2 ** (-1 / 6), f * 2 ** (1 / 6)
            bands.append((f, db(band_power(psd, df, lo, hi) / band_power(ref_psd, df, lo, hi))))
        points = {}
        for f in (1000, 2000, 5000, 10000, 15000):
            lo, hi = f * 2 ** (-1 / 6), f * 2 ** (1 / 6)
            points[f] = round(db(band_power(psd, df, lo, hi) / band_power(ref_psd, df, lo, hi)), 2)
        filt[s["name"]] = {"gain_hf": round(g, 6), "distance_m": s["param"] if s["kind"] == "filter_distance" else None,
                           "third_octave_db": [[round(f), round(v, 2)] for f, v in bands], "points_db": points}
        meas.append((g, [(f, v) for f, v in bands if 100 <= f <= 16500 and v > -70]))
    res["filter"] = filt
    print("filter dB at 1/2/5/10/15 kHz:")
    for name, v in filt.items():
        print(f"  {name:8s} g={v['gain_hf']:.4f}  " + " ".join(f"{v['points_db'][f]:7.2f}" for f in (1000, 2000, 5000, 10000, 15000)))

    port = {"fs": 48000, "f0": 5000, "S": 1.0, "k": 1.0}
    prms, pmax = fit_error("shelf2", port, meas, True)
    res["port_design"] = {"kind": "shelf2", "params": port, "rms_db": round(prms, 3), "max_db": round(pmax, 3)}
    port44 = {"fs": mixer_rate, "f0": 5000, "S": 1.0, "k": 1.0}
    r2, m2 = fit_error("shelf2", port44, meas, True)
    res["port_design_at_mixer_rate"] = {"kind": "shelf2", "params": port44, "rms_db": round(r2, 3), "max_db": round(m2, 3)}
    fixed = []
    for kind, p in (("shelf2", {"fs": mixer_rate, "f0": 5000, "S": 1.0, "k": 2.0}),
                    ("lp1", {"fs": mixer_rate, "f0": 5000, "k": 1.0}),
                    ("lp2", {"fs": mixer_rate, "f0": 5000, "k": 1.0}),
                    ("shelf1", {"fs": mixer_rate, "f0": 5000, "k": 1.0})):
        r, m = fit_error(kind, p, meas, True)
        fixed.append({"kind": kind, "params": p, "rms_db": round(r, 3), "max_db": round(m, 3)})
    res["fixed_candidates"] = fixed
    fits = [fit(k, meas) for k in ("shelf2", "lp1", "lp2", "shelf1")]
    res["fits"] = fits
    print(f"port shelf 5k S1 @48k: rms {prms:.2f} max {pmax:.2f} dB; @{mixer_rate}: rms {r2:.2f} max {m2:.2f}")
    for c in fixed:
        print("fixed", c)
    for f in fits:
        print("fit", f)
    best = min(fits, key=lambda f: f["rms_db"])
    res["best_fit"] = best
    # per-design residual table for the best fit and the port at the five points
    table = {}
    for name, v in filt.items():
        g = v["gain_hf"]
        table[name] = {f: {"meas": v["points_db"][f], "port": round(design_db("shelf2", port, g, f, True), 2),
                           "best": round(design_db(best["kind"], best["params"], g, f, True), 2)} for f in (1000, 2000, 5000, 10000, 15000)}
    res["filter_point_compare"] = table

    # --- pitch: steady sines
    pitch = {}
    f1 = None
    for s in sched:
        if s["kind"] != "pitch_sine":
            continue
        w, o, _ = window(x, s)
        cr = crossings(w)
        f, jit = regress_freq(cr)
        pitch[s["name"]] = {"pitch": s["pitch"], "freq_hz": f, "crossing_jitter_samples": round(jit, 4)}
        if abs(s["pitch"] - 1) < 1e-9:
            f1 = f
    for v in pitch.values():
        v["ratio"] = v["freq_hz"] / f1
        v["ratio_err_ppm"] = round((v["ratio"] / v["pitch"] - 1) * 1e6, 2)
        v["abs_err_ppm_vs_1000hz"] = round((v["freq_hz"] / (1000 * v["pitch"]) - 1) * 1e6, 2)
        v["freq_hz"] = round(v["freq_hz"], 4)
        v["ratio"] = round(v["ratio"], 7)
    res["pitch_sines"] = pitch
    print("pitch:", {k: (v["ratio_err_ppm"], v["abs_err_ppm_vs_1000hz"], v["crossing_jitter_samples"]) for k, v in pitch.items()})

    # --- resampler images: 15 kHz sine at pitch 1.0 and 1.25
    def images(p):
        out = []
        for m in (1, 2, 3):
            for sgn in (-1, 1):
                fsrc = m * SOURCE_RATE + sgn * 15000
                fo = fsrc * p
                fo = fo % mixer_rate
                fo = min(fo, mixer_rate - fo)
                out.append((fsrc, fo))
        return out
    imgs = {}
    for name in ("sine15k_p1.00", "sine15k_p1.25"):
        s = seg[name]
        w = window(x, s)[0]
        psd, d8 = welch(w, 8192)
        main_f = 15000 * s["pitch"]
        mainp = peak_level(psd, d8, main_f)
        lst = []
        for fsrc, fo in images(s["pitch"]):
            lvl = db(peak_level(psd, d8, fo) / mainp)
            lin = 20 * math.log10(abs(sinc(fsrc / SOURCE_RATE) ** 2 / sinc(15000 / SOURCE_RATE) ** 2))
            near = 20 * math.log10(abs(sinc(fsrc / SOURCE_RATE) / sinc(15000 / SOURCE_RATE)))
            lst.append({"source_image_hz": fsrc, "out_hz": round(fo, 1), "measured_dbc": round(lvl, 1),
                        "linear_theory_dbc": round(lin, 1), "nearest_theory_dbc": round(near, 1)})
        # strongest spur anywhere (excluding +-60 Hz of main and below 50 Hz)
        floor_k = [k for k in range(len(psd)) if abs(k * d8 - main_f) > 60 and k * d8 > 50]
        kmax = max(floor_k, key=lambda k: psd[k])
        lst.append({"strongest_other_hz": round(kmax * d8, 1), "dbc": round(db(peak_level(psd, d8, kmax * d8) / mainp), 1)})
        imgs[name] = lst
    res["resampler_images"] = imgs
    print("images:", json.dumps(imgs))

    # --- noise roll-off at pitch 0.8 (and others) vs resampler models
    freqs = [2000, 5000, 8000, 10000, 12500, 14000, 15000, 16000]
    ref_curve = rolloff_curve(ref_psd, df, freqs)
    random.seed(7)
    src = [random.gauss(0, 1) for _ in range(1 << 16)]
    roll = {"ref_p1.00": {f: round(v, 2) for f, v in ref_curve.items()}}
    models = {}
    for s in sched:
        if s["kind"] != "pitch_noise":
            continue
        p = s["pitch"]
        psd, _ = welch(window(x, s)[0])
        roll[s["name"]] = {f: round(v, 2) for f, v in rolloff_curve(psd, df, freqs).items()}
    for p in sorted({1.0} | {s["pitch"] for s in sched if s["kind"] == "pitch_noise"}):
        step = SOURCE_RATE * p / mixer_rate
        for kind in ("nearest", "linear", "cubic"):
            y = resample(src, step, kind)
            psd, dfm = welch(y, 4096, mixer_rate)
            models[f"{kind}_p{p:.2f}"] = {f: round(v, 2) for f, v in rolloff_curve(psd, dfm, [f for f in freqs if f < mixer_rate / 2]).items()}
        # the port's Doppler stage: linear interpolation at 48 kHz of a 48 kHz stream
        y = resample(src, p, "linear")
        psd, dfm = welch(y, 4096, 48000)
        models[f"port_linear48k_p{p:.2f}"] = {f: round(v, 2) for f, v in rolloff_curve(psd, dfm, freqs).items()}
    res["noise_rolloff_measured"] = roll
    res["noise_rolloff_models"] = models
    # model choice: rms over freqs <= 15 kHz
    choice = {}
    for name, curve in roll.items():
        p = 1.0 if name.startswith("ref") else seg[name]["pitch"]
        errs = {}
        for kind in ("nearest", "linear", "cubic"):
            mc = models[f"{kind}_p{p:.2f}"]
            e = [curve[f] - mc[f] for f in freqs if f <= 15000 and f in mc]
            errs[kind] = round(math.sqrt(sum(v * v for v in e) / len(e)), 2)
        choice[name] = errs
    res["noise_rolloff_model_rms_db"] = choice
    print("rolloff measured:", json.dumps(roll))
    print("rolloff model rms:", json.dumps(choice))

    # --- pass-by
    pb = {}
    for s in sched:
        if s["kind"] != "passby":
            continue
        rows = list(csv.DictReader(open(folder / f"{s['name']}.csv", encoding="utf-8")))
        cmds = [(int(r["cap_frame"]), float(r["pitch"]), float(r["t_actual_s"])) for r in rows]
        o, _ = onset(x, s)
        a = o + int(0.1 * CAP_RATE)
        b = o + int((s["seconds"] - 0.2) * CAP_RATE)
        cr = crossings(x[a:b], a)
        mids, fr = [], []
        for i in range(len(cr) - 2):  # two periods per estimate
            mids.append(0.5 * (cr[i] + cr[i + 2]))
            fr.append(2 * CAP_RATE / (cr[i + 2] - cr[i]))
        p0 = float(rows[0]["pitch"])
        # f at pitch 1 from the steady sine
        base = f1

        def staircase(lag, t):
            # pitch commanded at the latest command whose (cap_frame + lag) <= t
            lo, hi = 0, len(cmds) - 1
            if t < cmds[0][0] + lag:
                return p0
            while lo < hi:
                mid = (lo + hi + 1) // 2
                if cmds[mid][0] + lag <= t:
                    lo = mid
                else:
                    hi = mid - 1
            return cmds[lo][1]

        # Keep the estimates within 0.6 s of the closest approach (pitch crossing 1), where the
        # per-update steps are large; the far ends carry sub-cent steps only.
        cross = next(c[0] for c in cmds if c[1] <= 1.0)
        sel = [i for i, t in enumerate(mids) if abs(t - cross) < 0.6 * CAP_RATE]
        smids = [mids[i] for i in sel]
        sfr = [fr[i] for i in sel]

        def cents_err(fun):
            return [1200 * math.log2(f / (base * fun(t))) for t, f in zip(smids, sfr)]

        def score(fun):
            e = cents_err(fun)
            return math.sqrt(sum(v * v for v in e) / len(e)), max(abs(v) for v in e)

        best = None
        for lag_ms_i in range(0, 300):
            lag = lag_ms_i * 48
            r, m = score(lambda t: staircase(lag, t))
            if best is None or r < best[0]:
                best = (r, float(lag_ms_i), m)
        r0, lag_ms, mx = best
        for lag100 in range(int((lag_ms - 1) * 20), int((lag_ms + 1) * 20) + 1):
            lag = lag100 / 20 * 48
            r, m = score(lambda t: staircase(lag, t))
            if r < r0:
                r0, lag_ms, mx = r, lag100 / 20, m

        # Block model: the mixer takes the latest pitch at block starts every `period` (phase free).
        def block_model(lag, period, phase):
            def fun(t):
                tb = math.floor((t - phase) / period) * period + phase
                return staircase(lag, tb)
            return fun
        periods = (1000 / 60, 10.0, 20.0, 25.0, 1024 / 44.1, 512 / 44.1, 2048 / 44.1)
        bbest = None
        per_period = {}
        for period_ms_c in periods:
            pc = period_ms_c * 48
            bb = None
            for ph in range(10):
                phase = o + pc * ph / 10
                for lag_i in range(int(max(lag_ms - 30, 0)), int(lag_ms + 31), 2):
                    r, m = score(block_model(lag_i * 48, pc, phase))
                    if bb is None or r < bb[0]:
                        bb = (r, period_ms_c, ph / 10, float(lag_i), m)
            per_period[str(round(period_ms_c, 3))] = round(bb[0], 2)
            if bbest is None or bb[0] < bbest[0]:
                bbest = bb
        r, period_ms, phf, lagb, mxb = bbest
        period = period_ms * 48
        for ph2 in range(-5, 6):
            phase = o + period * (phf + ph2 / 50)
            for lag10 in range(int((lagb - 2) * 4), int((lagb + 2) * 4) + 1):
                rr, mm = score(block_model(lag10 / 4 * 48, period, phase))
                if rr < r:
                    r, lagb, mxb = rr, lag10 / 4, mm
        # step detection: times where consecutive estimates jump by > 8 cents
        steps = []
        for i in range(3, len(fr)):
            dc = 1200 * math.log2(fr[i] / fr[i - 3])
            if abs(dc) > 8 and (not steps or mids[i] - steps[-1] > 5 * 48):
                steps.append(mids[i])
        intervals = [round((b2 - a2) / 48, 1) for a2, b2 in zip(steps, steps[1:])]
        # expected (formula) curve at the lag: maximum deviation of the ideal continuous Doppler
        # curve from the staircase actually sent (for context)
        onset_ms = (o - s["cap_play"]) / 48
        pb[s["name"]] = {
            "updates": len(cmds),
            "update_interval_ms_p50": round(sorted((c2[2] - c1[2]) * 1000 for c1, c2 in zip(cmds, cmds[1:]))[len(cmds) // 2], 3),
            "update_interval_ms_max": round(max((c2[2] - c1[2]) * 1000 for c1, c2 in zip(cmds, cmds[1:])), 3),
            "pitch_range": [round(min(c[1] for c in cmds), 4), round(max(c[1] for c in cmds), 4)],
            "onset_latency_ms": round(onset_ms, 2),
            "staircase60_fit": {"lag_ms": lag_ms, "rms_cents": round(r0, 2), "max_cents": round(mx, 2)},
            "block_fit": {"period_ms": round(period_ms, 3), "lag_ms": lagb, "rms_cents": round(r, 2), "max_cents": round(mxb, 2)},
            "block_fit_rms_by_period_ms": per_period,
            "fit_window": "estimates within 0.6 s of the closest approach",
            "step_intervals_ms_hist": hist(intervals),
            "estimates": len(fr),
        }
        print(s["name"], json.dumps(pb[s["name"]]))
        # dump curve for plotting
        with open(folder / f"{s['name']}_measured.csv", "w", encoding="utf-8") as fh:
            fh.write("cap_frame,freq_hz,expected60_hz\n")
            lag = lag_ms * 48
            for t, f in zip(mids, fr):
                fh.write(f"{t:.2f},{f:.4f},{base * staircase(lag, t):.4f}\n")
    res["passby"] = pb

    # --- port model vs original model (synthetic, same command times as passby_50)
    res["port_vs_original_model"] = port_vs_original(pb)
    print("port vs original:", json.dumps(res["port_vs_original_model"]))
    (folder / "results.json").write_text(json.dumps(res, indent=1), encoding="utf-8")
    print("wrote", folder / "results.json")


def sinc(v):
    return 1.0 if v == 0 else math.sin(math.pi * v) / (math.pi * v)


def hist(vals):
    out = {}
    for v in vals:
        key = str(round(v / 2.5) * 2.5)
        out[key] = out.get(key, 0) + 1
    return dict(sorted(out.items(), key=lambda kv: float(kv[0]))[:20])


def doppler_pitch(z, speed, x=5.0):
    dist = math.hypot(x, z)
    vr = z * -speed / (dist + 0.01)
    f = 343 / (343 + vr) if vr > -343 else 0
    return min(max(f, 0.5), 2.0)


def port_vs_original(pb):
    """Ideal 60 Hz game updates for the pass-by; the port reads them at 64-frame boundaries of 48 kHz
    (stereo.rs), the original at the mixer block found by the fit (or the ALC refresh). Returns the
    pitch difference in cents and the mean lag of each against the continuous formula."""
    out = {}
    for speed in (50.0, 25.0):
        name = f"passby_{int(speed):02d}"
        period_ms = pb.get(name, pb.get("passby_50", {})).get("block_fit", {}).get("period_ms", 25.0)
        fs = 48000
        dur = 200 / speed
        n = int(dur * fs)
        upd = [doppler_pitch(100 - speed * k / 60, speed) for k in range(int(dur * 60) + 1)]
        cont_err_port, cont_err_orig, diff = [], [], []
        blk = period_ms / 1000 * fs
        for i in range(0, n, 8):
            t = i / fs
            ideal = doppler_pitch(100 - speed * t, speed)
            k_port = int((i // 64 * 64) / fs * 60)
            pp = upd[min(k_port, len(upd) - 1)]
            tb = math.floor(i / blk) * blk / fs
            po = upd[min(int(tb * 60), len(upd) - 1)]
            cont_err_port.append(1200 * math.log2(pp / ideal))
            cont_err_orig.append(1200 * math.log2(po / ideal))
            diff.append(1200 * math.log2(pp / po))

        def stats(v):
            return {"max_abs_cents": round(max(abs(a) for a in v), 2), "rms_cents": round(math.sqrt(sum(a * a for a in v) / len(v)), 2)}

        # mean lag: time shift that best aligns each staircase with the continuous curve
        def mean_lag(sample_period_s):
            # 60 Hz zero-order hold: mean lag 1/120 s; extra hold by the reader adds half its period
            return 1000 * (1 / 120 + sample_period_s / 2)
        out[name] = {"port_vs_formula": stats(cont_err_port), "original_model_vs_formula": stats(cont_err_orig),
                     "port_minus_original_model": stats(diff), "original_block_ms": period_ms,
                     "mean_hold_lag_ms_port": round(mean_lag(64 / 48000), 2),
                     "mean_hold_lag_ms_original_model": round(mean_lag(period_ms / 1000), 2)}
    return out


if __name__ == "__main__":
    sys.exit(main())
