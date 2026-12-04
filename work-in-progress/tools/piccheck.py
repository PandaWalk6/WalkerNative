#!/usr/bin/env python3
"""piccheck - automatic picture-regression checks for VIctory capture folders.

  python piccheck.py --auto <captures-B> [--html]        THE ONE COMMAND: B against the reference pool that
                                                          picrefs.json names for B's save/profile, + self checks
  python piccheck.py <captures-A> <captures-B> [--html]  B (run under test) against reference run(s) A
                                                          (A may be a comma list of runs: a pool)
  python piccheck.py --self <captures> [--html]          single-run checks, no reference
  python piccheck.py --calibrate [--dump F.npz]          re-learn thresholds from the good pools (piccalib.json)
  python piccheck.py --audit --json F [--md F] [--html]  every captures-* folder against its reference pool
  options: --frames 2750,3450   -v (per-frame detail)   --json OUT   -k N (candidates per frame, default 8)

A bare label (r33-base1-prison) means <runs>\\captures-<label>. Exit code: 0 all OK, 1 at least one LOOK,
2 at least one BAD, 3 usage / input error.

How it scores (each test frame):
 1. candidates: the K reference frames, from any run of the pool and any frame number within +-1500 of the
    test frame's, whose 64x36 thumbnails look most alike (timing drift: the same frame number is not the
    same moment in two runs).
 2. coarse (16x9 tiles of 60x60 px): every tile is block-matched (+-48 px) in each candidate, both ways
    (test->ref finds things EXTRA in the test, ref->test things MISSING from it), and scored by structure
    (1-SSIM contrast*structure), gradient-orientation histograms and local brightness. Per tile the candidate
    that explains it best counts. Catches big breakage: exploding meshes, flying quads, holes, garbage.
 3. local (48x27 cells of 20x20 px): each cell is re-matched +-6 px and its RMS residual is compared with its
    neighbourhood's (5x5 cells) in the candidate whose neighbourhood agrees best (same large-scale layout):
    a blemish inside a matching area (a missing head, a glowing eye) stands out, a character that merely
    moved does not.
 4. single-frame defects, counted beyond what the candidates show: flat black / white / saturated-colour /
    magenta tiles, firefly pixels, long straight high-contrast lines no candidate has; frozen duplicates.
 Scores are divided by thresholds learned per save/profile, frame number and screen position from the
 leave-one-out spread of known-good runs (piccalib.json): 1.0 = the worst seen between good runs there.
 OK < 1.0 <= LOOK < 1.6 <= BAD (hard single-frame defects are BAD directly).

Reads only image files and run metadata; writes only piccalib.json / picrefs.json next to this script, the
optional HTML page next to (never inside) the tested captures folder, and files named with --json/--md/--dump.
Single-threaded on purpose (cv2.setNumThreads(1)): other engineers time game runs on this PC.
"""
import argparse
import base64
import datetime
import html as htmlmod
import json
import math
import os
import re
import sys
import time
from collections import OrderedDict

import numpy as np
import cv2

cv2.setNumThreads(1)

RUNS = r'E:\crash\victory-scarlett-5080-runs'
TOOLS = os.path.dirname(os.path.abspath(__file__))
REFS_JSON = os.path.join(TOOLS, 'picrefs.json')
CALIB_JSON = os.path.join(TOOLS, 'piccalib.json')

W, H = 960, 540          # working resolution (Series X 1920x1080 captures are halved)
W2, H2 = 480, 270        # alignment resolution
GX, GY = 16, 9           # tile grid: 60x60 px tiles at 960x540 (30x30 at 480x270)
T2 = 30                  # tile size at 480x270
SR = 24                  # tile search radius at 480x270 (= 48 px at 960x540)
CELL = 20                # local-mode cells at 960x540
CX, CY = W // CELL, H // CELL     # 48 x 27 cells
FSR = int(os.environ.get('PICCHECK_FSR', '6'))   # cell search radius at 960x540
C1 = (0.01 * 255) ** 2
C2 = (0.02 * 255) ** 2   # a little below the textbook 0.03 so dark interiors keep some sensitivity
TINY = 5000              # PNGs below this size are flat loading frames
DRIFT = 1500             # candidate reference frames: frame numbers within +-DRIFT
K_DEFAULT = 8            # candidate reference frames per test frame
LOOK, BAD = 1.0, 1.6     # normalized score levels
MIN_RMS = 22.0           # a local anomaly must also be visible: cell RMS residual >= this (0-255 luminance)
# local mode: a candidate counts as "same layout here" when its neighbourhood residual is within
# ELIG_MUL x the best candidate's + ELIG_ADD. Tested on the headless guard: 1.0/0 lets a guard whose head merely
# moved score like a missing head; 2.0/5 lets an empty doorway explain the missing head; 1.4/2-1.6/3 separate.
ELIG_MUL = float(os.environ.get('PICCHECK_ELIG_MUL', '1.5'))
ELIG_ADD = float(os.environ.get('PICCHECK_ELIG_ADD', '2.5'))


# ============================================================================ run metadata

def resolve_dir(arg):
    if os.path.isdir(arg):
        return os.path.abspath(arg)
    for cand in (os.path.join(RUNS, arg), os.path.join(RUNS, 'captures-' + arg)):
        if os.path.isdir(cand):
            return cand
    raise SystemExit('piccheck: no captures folder %r' % arg)


def label_of(capdir):
    b = os.path.basename(os.path.normpath(capdir))
    return b[len('captures-'):] if b.startswith('captures-') else b


def _read_json(p):
    for enc in ('utf-8-sig', 'utf-16', 'latin-1'):
        try:
            with open(p, encoding=enc) as f:
                return json.load(f)
        except Exception:
            continue
    return None


_NOISE_KEYS = ('VICTORY_CAPTURE', 'VICTORY_CACHE_DIR', 'VICTORY_PRESENT_TRACE_DIR', 'VICTORY_GAME_DIR')


def run_meta(capdir):
    """save / profile / switches of a run, from its bench-<label> folder (result.json, the copied save in
    data\\, stdout.log), falling back to the label, the capture size and the date."""
    label = label_of(capdir)
    parent = os.path.dirname(os.path.normpath(capdir))
    bench = os.path.join(parent, 'bench-' + label)
    m = {'label': label, 'captures': capdir, 'bench': bench if os.path.isdir(bench) else None,
         'date': datetime.datetime.fromtimestamp(os.path.getmtime(capdir)).strftime('%Y-%m-%d %H:%M'),
         'save': None, 'save_from': None, 'profile': None, 'profile_from': None, 'switches': []}
    rj = _read_json(os.path.join(bench, 'result.json')) if m['bench'] else None
    if rj:
        m['profile'] = rj.get('console'); m['profile_from'] = 'result.json'
        m['exe'] = os.path.basename(os.path.dirname(rj.get('executable') or ''))
        m['fps'] = rj.get('fps'); m['complete'] = rj.get('complete')
        st = rj.get('settings') or ''
        m['switches'] = [x for x in st.split(';') if x and x.split('=')[0] not in _NOISE_KEYS]
        if rj.get('scene_at'):
            m['scene_at'] = rj.get('scene_at')
    if m['bench'] and not m['profile']:
        try:
            with open(os.path.join(bench, 'stdout.log'), encoding='utf-8', errors='replace') as f:
                for line in f:
                    mm = re.match(r'console\s+Xbox Series ([SX])', line)
                    if mm:
                        m['profile'] = 'series-' + mm.group(1).lower(); m['profile_from'] = 'stdout.log'
                        break
        except OSError:
            pass
    if m['bench'] and not m['switches']:
        try:
            with open(os.path.join(bench, 'env.txt'), encoding='utf-8', errors='replace') as f:
                m['switches'] = [l.strip() for l in f if l.startswith('VICTORY_') and l.split('=')[0] not in _NOISE_KEYS]
        except OSError:
            pass
    # the save: which SARC slots the bench copied (bench-saves: SARC0015 only; bench-saves-mandy: SARC0000+)
    saves = os.path.join(bench, 'data', '7952987A', 'saves') if m['bench'] else None
    names = set()
    if saves and os.path.isdir(saves):
        for user in os.listdir(saves):
            up = os.path.join(saves, user)
            for t in (os.listdir(up) if os.path.isdir(up) else []):
                tp = os.path.join(up, t)
                for x in (os.listdir(tp) if os.path.isdir(tp) else []):
                    if x.startswith('SARC'):
                        names.add(x.split('~')[0])
    if 'SARC0000' in names or 'SARC0001' in names:
        m['save'], m['save_from'] = 'mandy', 'data (SARC0000: bench-saves-mandy)'
    elif 'SARC0015' in names:
        m['save'], m['save_from'] = 'prison', 'data (SARC0015: bench-saves)'
    elif 'mandy' in label:
        m['save'], m['save_from'] = 'mandy', 'label'
    elif 'prison' in label:
        m['save'], m['save_from'] = 'prison', 'label'
    elif m['date'] < '2026-11-28 23:16':
        m['save'], m['save_from'] = 'prison', 'date (before bench-saves-mandy existed)'
    if not m['profile']:
        ff = frame_files(capdir)
        big = [p for p in ff.values() if os.path.getsize(p) > TINY]
        if big:
            im = cv2.imread(big[0], cv2.IMREAD_REDUCED_COLOR_8)
            if im is not None:
                m['profile'] = 'series-x' if im.shape[1] * 8 >= 1900 else 'series-s'
                m['profile_from'] = 'capture size'
    return m


def key_of(meta):
    return '%s/%s' % (meta.get('save') or '?', meta.get('profile') or '?')


# ============================================================================ frames

def frame_files(d):
    """{frame_number: path} for frame-<n>.png in a captures folder."""
    out = {}
    for f in os.listdir(d):
        mm = re.match(r'frame-(\d+)\.png$', f)
        if mm:
            out[int(mm.group(1))] = os.path.join(d, f)
    return dict(sorted(out.items()))


class Frame:
    """one capture, reduced to what the comparisons need (about 1.5 MB)."""
    __slots__ = ('path', 'n', 'lum', 'lum2', 'lab2', 'thumb', 'tiny', 'native', 'defects', 'lines', 'stats', 'cache')

    def __init__(self, path, n=None):
        self.path = path
        self.n = n
        self.cache = {}
        bgr = cv2.imread(path, cv2.IMREAD_COLOR)
        if bgr is None:
            raise IOError('cannot read ' + path)
        self.native = (bgr.shape[1], bgr.shape[0])
        if bgr.shape[1] != W or bgr.shape[0] != H:
            bgr = cv2.resize(bgr, (W, H), interpolation=cv2.INTER_AREA)
        f = bgr.astype(np.float32)
        lum = 0.0722 * f[..., 0] + 0.7152 * f[..., 1] + 0.2126 * f[..., 2]
        self.lum = np.clip(lum + 0.5, 0, 255).astype(np.uint8)        # 8-bit: half the memory, same matches
        self.lum2 = cv2.resize(lum, (W2, H2), interpolation=cv2.INTER_AREA)
        self.lab2 = cv2.resize(cv2.cvtColor(bgr, cv2.COLOR_BGR2LAB), (W2, H2), interpolation=cv2.INTER_AREA)
        self.thumb = cv2.resize(self.lum2, (64, 36), interpolation=cv2.INTER_AREA)
        self.tiny = os.path.getsize(path) < TINY or float(lum.std()) < 1.0
        self.defects, self.lines, self.stats = single_frame(bgr, lum)


class FrameCache:
    def __init__(self, cap=200):
        self.cap = cap
        self.d = OrderedDict()

    def get(self, path, n=None):
        fr = self.d.get(path)
        if fr is None:
            fr = Frame(path, n)
            self.d[path] = fr
            if len(self.d) > self.cap:
                self.d.popitem(last=False)
        else:
            self.d.move_to_end(path)
        return fr


CACHE = FrameCache()


class RunIndex:
    """a run's frame list plus small per-frame summaries kept for the whole session (thumbs, tiny flags)."""
    _all = {}

    def __init__(self, capdir):
        self.dir = capdir
        self.label = label_of(capdir)
        self.files = frame_files(capdir)
        self.thumbs = {}
        self.tiny = {}

    @classmethod
    def of(cls, capdir):
        r = cls._all.get(capdir)
        if r is None:
            r = cls._all[capdir] = RunIndex(capdir)
        return r

    def thumb(self, n):
        if n not in self.thumbs:
            fr = CACHE.get(self.files[n], n)
            self.thumbs[n] = fr.thumb
            self.tiny[n] = fr.tiny
        return self.thumbs[n]

    def frame(self, n):
        return CACHE.get(self.files[n], n)

    def is_tiny(self, n):
        if n not in self.tiny:
            self.thumb(n)
        return self.tiny[n]


# ============================================================================ single-frame checks

_tid960 = None


def _tile_ids960():
    global _tid960
    if _tid960 is None:
        _tid960 = (np.arange(H)[:, None] // 60) * GX + (np.arange(W)[None, :] // 60)
    return _tid960


def single_frame(bgr, lum):
    """flat-colour blocks, firefly pixels, long straight lines and global statistics of one frame."""
    b = bgr[..., 0].astype(np.int16); g = bgr[..., 1].astype(np.int16); r = bgr[..., 2].astype(np.int16)
    mx = np.maximum(np.maximum(r, g), b); mn = np.minimum(np.minimum(r, g), b)
    black = mx <= 3
    white = mn >= 251
    sat = ((mx - mn) * 100 >= 85 * mx) & (mx >= 120)
    magenta = (r >= 170) & (b >= 170) & (g <= 70)
    rowblack = black.mean(1) >= 0.98
    top = int(np.argmin(rowblack)) if not rowblack.all() else H
    bot = int(np.argmin(rowblack[::-1])) if not rowblack.all() else H
    content = np.zeros(H, bool); content[top:H - bot] = True          # rows outside the letterbox bars
    w = np.broadcast_to(content[:, None], (H, W)).astype(np.float32)

    def tmean(a):   # per-tile mean (16x9), fast
        return cv2.resize(a.astype(np.float32), (GX, GY), interpolation=cv2.INTER_AREA).ravel()
    nt = tmean(w) * 3600.0
    has = nt >= 1800                                                     # tile at least half inside content

    def frac(mask):
        return tmean(mask * w) * 3600.0 / np.maximum(nt, 1)
    lw = lum * w
    lstd = np.sqrt(np.maximum(tmean(lw * lum) * 3600.0 / np.maximum(nt, 1) - (tmean(lw) * 3600.0 / np.maximum(nt, 1)) ** 2, 0))
    d = {
        'black': (has & (frac(black) >= 0.95)).reshape(GY, GX),
        'white': (has & (frac(white) >= 0.90)).reshape(GY, GX),
        'satflat': (has & (frac(sat) >= 0.80) & (lstd < 8)).reshape(GY, GX),
        'magenta': (has & (frac(magenta) >= 0.25)).reshape(GY, GX),
    }
    l8 = np.clip(lum, 0, 255).astype(np.uint8)
    med = cv2.medianBlur(l8, 5).astype(np.int16)
    li = l8.astype(np.int16)
    ff = (li > med + 90) & (li > 180)
    holes = (li < med - 90) & (mx <= 8)
    d['firefly'] = int(ff.sum()) + int(holes.sum())
    d['firefly_xy'] = _blob_centre(ff | holes)
    # UI text (subtitles bottom centre, hint boxes top left, HUD top right): thin bright glyph strokes; per cell
    # the share of glyph pixels (dilated), so differences that are only text appearing/disappearing can be set aside
    glyph = (lum >= 185) & ((lum - cv2.GaussianBlur(lum, (0, 0), 3.0)) >= 35)
    zone = np.zeros((H, W), bool)
    zone[430:, 100:860] = True; zone[:270, :380] = True; zone[:90, 780:] = True
    glyph = cv2.dilate((glyph & zone).astype(np.uint8), np.ones((5, 5), np.uint8))
    d['text'] = cv2.resize(glyph.astype(np.float32), (CX, CY), interpolation=cv2.INTER_AREA).astype(np.float16)
    d['bars'] = (top if top < H else 0, bot if bot < H else 0)
    # screen edges: share of black pixels in the outer 3 px (inside the letterbox bars), top/bottom/left/right
    c0, c1 = top, H - bot
    if c1 - c0 > 20:
        d['edges'] = [float(black[c0:c0 + 3].mean()), float(black[c1 - 3:c1].mean()),
                      float(black[c0:c1, :3].mean()), float(black[c0:c1, -3:].mean())]
    else:
        d['edges'] = [0.0, 0.0, 0.0, 0.0]
    edges = cv2.Canny(l8, 80, 200)
    lines = cv2.HoughLinesP(edges, 1, np.pi / 180, threshold=80, minLineLength=150, maxLineGap=3)
    lines = np.zeros((0, 4), np.int32) if lines is None else lines.reshape(-1, 4)
    hsv_s = (mx - mn) / np.maximum(mx, 1).astype(np.float32)
    st = {'mean': float(lum.mean()), 'std': float(lum.std()), 'sat': float(hsv_s.mean()),
          'edges': float((edges > 0).mean()), 'black': float(black.mean()), 'white': float(white.mean()),
          'letterbox': top + bot}
    return d, lines, st


def _blob_centre(mask):
    if not mask.any():
        return None
    cnt = cv2.boxFilter(mask.astype(np.float32), -1, (41, 41), normalize=False)
    y, x = np.unravel_index(int(np.argmax(cnt)), cnt.shape)
    return int(x), int(y)


def new_lines(test_lines, ref_lines_list, shift=(0, 0)):
    """long straight lines of the test frame that no candidate has near the same place and angle."""
    if len(test_lines) == 0:
        return []
    refs = [r for r in ref_lines_list if len(r)]
    out = []
    for (x1, y1, x2, y2) in test_lines:
        a = math.atan2(y2 - y1, x2 - x1) % math.pi
        pts = np.array([(x1 + (x2 - x1) * t, y1 + (y2 - y1) * t) for t in (0.1, 0.3, 0.5, 0.7, 0.9)], np.float32)
        ok = False
        for rl in refs:
            ra = np.mod(np.arctan2(rl[:, 3] - rl[:, 1], rl[:, 2] - rl[:, 0]), np.pi)
            da = np.minimum(np.abs(ra - a), np.pi - np.abs(ra - a))
            sel = rl[da < math.radians(5)]
            if not len(sel):
                continue
            p = sel[:, :2].astype(np.float32); q = sel[:, 2:].astype(np.float32)
            v = q - p; L2 = np.maximum((v * v).sum(1), 1)
            near = np.zeros(len(pts), bool)
            for i, pt in enumerate(pts):
                t = np.clip(((pt - p) * v).sum(1) / L2, 0, 1)
                dist = np.hypot(*(p + t[:, None] * v - pt).T)
                near[i] = dist.min() < 14
            if near.sum() >= 3:
                ok = True
                break
        if not ok:
            out.append((int(x1), int(y1), int(x2), int(y2)))
    return out


# ============================================================================ alignment and comparison

def global_shift(a, b):
    """translation of b relative to a (480x270 luminance), by phase correlation."""
    win = cv2.createHanningWindow((W2, H2), cv2.CV_32F)
    # copies: OpenCV 5.0's phaseCorrelate multiplies its inputs by the window IN PLACE
    (dx, dy), resp = cv2.phaseCorrelate(a.copy(), b.copy(), win)
    if resp < 0.05 or abs(dx) > SR or abs(dy) > SR:
        return 0, 0
    return int(round(dx)), int(round(dy))


_PEN = {}


def match_tiles(X, Y, g):
    """For each 30x30 tile of X (480x270), the best position in Y within +-SR of the global shift g.
    Returns offsets (GY,GX,2) as (dx,dy) and the score of the match."""
    off = np.zeros((GY, GX, 2), np.int32)
    ncc = np.zeros((GY, GX), np.float32)
    for ty in range(GY):
        for tx in range(GX):
            x0, y0 = tx * T2, ty * T2
            tile = X[y0:y0 + T2, x0:x0 + T2]
            sx0 = max(0, x0 + g[0] - SR); sy0 = max(0, y0 + g[1] - SR)
            sx1 = min(W2, x0 + g[0] + T2 + SR); sy1 = min(H2, y0 + g[1] + T2 + SR)
            reg = Y[sy0:sy1, sx0:sx1]
            if reg.shape[0] < T2 or reg.shape[1] < T2:
                continue
            if tile.std() < 2.0:
                r = -cv2.matchTemplate(reg, tile, cv2.TM_SQDIFF) / (T2 * T2 * 100.0)
            else:
                r = cv2.matchTemplate(reg, tile, cv2.TM_CCOEFF_NORMED)
            pk = (r.shape, sx0 - x0, sy0 - y0)
            pen = _PEN.get(pk)
            if pen is None:
                yy, xx = np.ogrid[0:r.shape[0], 0:r.shape[1]]
                pen = _PEN[pk] = (0.04 * np.sqrt((xx + sx0 - x0) ** 2 + (yy + sy0 - y0) ** 2) / SR).astype(np.float32)
            iy, ix = np.unravel_index(int(np.argmax(r - pen)), r.shape)
            off[ty, tx] = (ix + sx0 - x0, iy + sy0 - y0)
            ncc[ty, tx] = r[iy, ix]
    return off, ncc


def warp_tiles(img, off, scale=1):
    """assemble an image from img's patches at the given per-tile offsets (tile grid in X's frame)."""
    t = T2 * scale
    out = np.empty((GY * t, GX * t) + img.shape[2:], img.dtype)
    hh, ww = img.shape[:2]
    for ty in range(GY):
        for tx in range(GX):
            dx, dy = off[ty, tx] * scale
            x0 = min(max(tx * t + dx, 0), ww - t); y0 = min(max(ty * t + dy, 0), hh - t)
            out[ty * t:(ty + 1) * t, tx * t:(tx + 1) * t] = img[y0:y0 + t, x0:x0 + t]
    return out


_BIG = OrderedDict()


def frame_cache(X):
    """per-frame values every comparison of X re-uses: small ones kept on the frame, big ones (blurred
    moments, float luminance; ~4 MB) for the 16 most recent frames only."""
    c = X.cache
    if not c:
        msk = tile_mask()
        c['oh'] = orient_hist(X.lum2)
        lab = X.lab2.astype(np.float32)
        c['a'] = per_tile_wmean(lab[..., 1], msk); c['b'] = per_tile_wmean(lab[..., 2], msk)
    big = _BIG.get(X.path)
    if big is None:
        x = X.lum2
        m = cv2.GaussianBlur(x, (0, 0), 1.5)
        big = {'m': m, 's': cv2.GaussianBlur(x * x, (0, 0), 1.5) - m * m, 'm3': cv2.GaussianBlur(x, (0, 0), 3.0),
               'lumf': X.lum.astype(np.float32)}
        _BIG[X.path] = big
        if len(_BIG) > 16:
            _BIG.popitem(last=False)
    else:
        _BIG.move_to_end(X.path)
    out = dict(c)
    out.update(big)
    return out


_mask2 = None
_tid2 = None


def tile_mask():
    global _mask2, _tid2
    if _mask2 is None:
        m = np.zeros((T2, T2), np.float32)
        m[2:-2, 2:-2] = 1
        _mask2 = np.tile(m, (GY, GX))
        _tid2 = (np.arange(H2)[:, None] // T2) * GX + (np.arange(W2)[None, :] // T2)
    return _mask2


def per_tile_wmean(m, w):
    s = (m * w).reshape(GY, T2, GX, T2).sum(axis=(1, 3))
    return s / np.maximum(w.reshape(GY, T2, GX, T2).sum(axis=(1, 3)), 1e-6)


def ssim_cs(x, y, sigma=1.5):
    mx = cv2.GaussianBlur(x, (0, 0), sigma); my = cv2.GaussianBlur(y, (0, 0), sigma)
    sxx = cv2.GaussianBlur(x * x, (0, 0), sigma) - mx * mx
    syy = cv2.GaussianBlur(y * y, (0, 0), sigma) - my * my
    sxy = cv2.GaussianBlur(x * y, (0, 0), sigma) - mx * my
    return (2 * sxy + C2) / (np.maximum(sxx, 0) + np.maximum(syy, 0) + C2)


def orient_hist(lum):
    msk = tile_mask()
    gx = cv2.Sobel(lum, cv2.CV_32F, 1, 0, ksize=3)
    gy = cv2.Sobel(lum, cv2.CV_32F, 0, 1, ksize=3)
    mag = np.hypot(gx, gy) * msk
    ang = np.mod(np.arctan2(gy, gx), np.pi)
    b = np.minimum((ang / np.pi * 8).astype(np.int32), 7)
    h = np.bincount((_tid2 * 8 + b).ravel(), weights=mag.ravel(), minlength=GX * GY * 8)
    return h.reshape(GY, GX, 8)


def direction(X, Y, g):
    """X's tiles against their best matches in Y (all at 480x270). Returns dict of (GY,GX) arrays."""
    cx_ = frame_cache(X)
    off, ncc = match_tiles(X.lum2, Y.lum2, g)
    yl = warp_tiles(Y.lum2, off)
    ylab = warp_tiles(Y.lab2, off).astype(np.float32)
    msk = tile_mask()
    # SSIM contrast*structure term, X's moments cached
    my = cv2.GaussianBlur(yl, (0, 0), 1.5)
    syy = cv2.GaussianBlur(yl * yl, (0, 0), 1.5) - my * my
    sxy = cv2.GaussianBlur(X.lum2 * yl, (0, 0), 1.5) - cx_['m'] * my
    cs = (2 * sxy + C2) / (np.maximum(cx_['s'], 0) + np.maximum(syy, 0) + C2)
    d_struct = 1 - per_tile_wmean(cs, msk)
    my3 = cv2.GaussianBlur(yl, (0, 0), 3.0)
    d_lum = per_tile_wmean(np.abs(cx_['m3'] - my3) / (cx_['m3'] + my3 + 40.0), msk)
    d_chroma = np.hypot(cx_['a'] - per_tile_wmean(ylab[..., 1], msk), cx_['b'] - per_tile_wmean(ylab[..., 2], msk))
    hx = cx_['oh']; hy = orient_hist(yl)
    d_edge = np.abs(hx - hy).sum(-1) / (hx.sum(-1) + hy.sum(-1) + 2000.0)   # 0..1; the constant mutes flat tiles
    return dict(off=off, ncc=ncc, struct=d_struct, lum=d_lum, chroma=d_chroma, edge=d_edge)


FINE_SKIP = 8.0   # cells whose residual at the tile's own offset is already below this need no search


def fine_cells(X, Y, off):
    """every 20x20 cell of X (960x540) searched in Y within +-FSR px of its tile's coarse offset; the cell's
    RMS luminance residual at the best position (CY,CX). Content that exists nearby in Y scores low whatever
    the drift; content missing from Y scores high."""
    xl, yl = X.lum, Y.lum
    yw = warp_tiles(frame_cache(Y)['lumf'], off, 2)
    d = frame_cache(X)['lumf'] - yw
    out = np.sqrt((d * d).reshape(CY, CELL, CX, CELL).mean(axis=(1, 3))).astype(np.float32)
    n = float(CELL * CELL)
    ys, xs = np.nonzero(out > FINE_SKIP)
    for cy, cx in zip(ys.tolist(), xs.tolist()):
        ty = min(cy * CELL // 60, GY - 1)
        tx = min(cx * CELL // 60, GX - 1)
        dx, dy = off[ty, tx] * 2
        x0 = cx * CELL; y0 = cy * CELL
        sx0 = max(0, x0 + dx - FSR); sy0 = max(0, y0 + dy - FSR)
        sx1 = min(W, x0 + dx + CELL + FSR); sy1 = min(H, y0 + dy + CELL + FSR)
        if sy1 - sy0 < CELL or sx1 - sx0 < CELL:
            continue
        r = cv2.matchTemplate(yl[sy0:sy1, sx0:sx1], xl[y0:y0 + CELL, x0:x0 + CELL], cv2.TM_SQDIFF)
        out[cy, cx] = min(out[cy, cx], math.sqrt(max(float(r.min()), 0.0) / n))
    return out


def compare_frames(R, T, local=True):
    """bidirectional comparison of reference frame R and test frame T."""
    g = global_shift(R.lum2, T.lum2)
    a = direction(R, T, g)                 # reference tiles found in test? (catches things MISSING in T)
    b = direction(T, R, (-g[0], -g[1]))    # test tiles found in reference? (catches things EXTRA in T)
    res = {'g': g}
    for k in ('struct', 'lum', 'chroma', 'edge'):
        res[k] = np.maximum(a[k], b[k])
    res['struct_dir'] = np.where(np.maximum(a['struct'], a['edge']) >= np.maximum(b['struct'], b['edge']), 0, 1)
    if local:
        ca = fine_cells(R, T, a['off'])
        cb = fine_cells(T, R, b['off'])
        res['cells'] = np.maximum(ca, cb)
        res['cells_dir'] = np.where(ca >= cb, 0, 1)
    return res


def ring_mean(cells, k=5):
    """mean of the k x k neighbourhood of each cell, the cell itself left out."""
    s = cv2.boxFilter(cells.astype(np.float32), -1, (k, k), normalize=False, borderType=cv2.BORDER_REPLICATE)
    return (s - cells) / (k * k - 1)


def combine(results):
    """merge the comparisons of one test frame against several candidate reference frames.
    coarse: per tile, the candidate that explains the tile best (lowest combined coarse score).
    local:  per cell, the candidate whose NEIGHBOURHOOD agrees best (lowest ring-mean residual: the same
            large-scale layout there); that candidate's residual at the cell, relative to the neighbourhood's,
            is the local anomaly. A cell cannot be 'explained' by a reference whose surroundings disagree."""
    out = {}
    coarse = np.stack([np.maximum.reduce([r['struct'], r['edge'], r['lum']]) for r in results])
    k = coarse.argmin(0)
    out['coarse'] = np.take_along_axis(coarse, k[None], 0)[0]
    out['coarse_k'] = k
    for key in ('struct', 'edge', 'lum', 'chroma', 'struct_dir'):
        out[key] = np.take_along_axis(np.stack([r[key] for r in results]), k[None], 0)[0]
    if 'cells' in results[0]:
        cells = np.stack([r['cells'] for r in results])
        rings = np.stack([ring_mean(c) for c in cells])
        best = rings.min(0)
        elig = rings <= best[None] * ELIG_MUL + ELIG_ADD
        j = np.where(elig, cells, np.inf).argmin(0)
        c = np.take_along_axis(cells, j[None], 0)[0]
        ctx = np.take_along_axis(rings, j[None], 0)[0]
        out['cells'] = c
        out['ctx'] = ctx
        out['cells_k'] = j
        out['cells_dir'] = np.take_along_axis(np.stack([r['cells_dir'] for r in results]), j[None], 0)[0]
        out['anom'] = (c - ctx) / (ctx + 8.0)
    return out


def layout_distance(a_thumb, b_thumb):
    """cheap whole-frame dissimilarity (64x36 thumbnails) used to pick candidate reference frames."""
    a = a_thumb - a_thumb.mean(); b = b_thumb - b_thumb.mean()
    ncc = float((a * b).sum() / (np.sqrt((a * a).sum() * (b * b).sum()) + 1e-6))
    return 1 - ncc + abs(float(a_thumb.mean() - b_thumb.mean())) / 128.0


# ============================================================================ one test frame

def candidates(T, n, pool, k):
    """the k pool frames (any run, frame number within +-DRIFT) whose thumbnails look most like T."""
    c = []
    for run in pool:
        for m in run.files:
            if abs(m - n) > DRIFT or run.is_tiny(m):
                continue
            c.append((layout_distance(run.thumb(m), T.thumb), abs(m - n), run, m))
    c.sort(key=lambda x: (x[0], x[1]))
    return c[:k]


def analyze_frame(T, n, pool, k=K_DEFAULT):
    """raw (un-normalized) measurements of test frame T (number n) against the reference pool."""
    r = {'n': n, 'tiny': T.tiny, 'stats': T.stats, 'native': T.native}
    if T.tiny:
        return r
    cands = candidates(T, n, pool, k)
    if not cands:
        r['nocand'] = True
        return r
    res = []
    refs = []
    for d, _, run, m in cands:
        Rf = run.frame(m)
        res.append(compare_frames(Rf, T))
        refs.append(Rf)
    comb = combine(res)
    r['cands'] = [(run.label, m, round(d, 3)) for d, _, run, m in cands]
    r['layout'] = cands[0][0]
    r['coarse'] = comb['coarse']; r['struct_dir'] = comb['struct_dir']; r['coarse_k'] = comb['coarse_k']
    r['chroma'] = comb['chroma']
    r['anom'] = comb['anom']; r['cells'] = comb['cells']; r['cells_k'] = comb['cells_k']
    r['cells_dir'] = comb['cells_dir']
    # set aside differences that are only UI text (subtitle / hint / HUD glyphs in the test or a candidate) or
    # letterbox bars (a cutscene's bars start and end at slightly different moments in different runs)
    text = np.max(np.stack([T.defects['text']] + [Rf.defects['text'] for Rf in refs]).astype(np.float32), 0)
    ui = text >= 0.08
    top = max([T.defects['bars'][0]] + [Rf.defects['bars'][0] for Rf in refs])
    bot = max([T.defects['bars'][1]] + [Rf.defects['bars'][1] for Rf in refs])
    yc = np.arange(CY) * CELL + CELL // 2
    barrow = (yc < top + 12) | (yc > H - bot - 12) if (top or bot) else np.zeros(CY, bool)
    sup = ui | barrow[:, None]
    r['anom'] = np.where(sup, 0, r['anom'])
    tt = cv2.resize(text, (GX, GY), interpolation=cv2.INTER_AREA)
    ty = np.arange(GY) * 60
    tbar = ((np.minimum(ty + 60, top) - ty).clip(0) + (ty + 60 - np.maximum(ty, H - bot)).clip(0)) > 30 if (top or bot) else np.zeros(GY, bool)
    r['coarse'] = np.where((tt >= 0.03) | tbar[:, None], 0, r['coarse'])
    r['suppressed'] = int(sup.sum())
    # single-frame defects beyond what the candidates show (the least-affected candidate counts)
    ex = {}
    for key in ('black', 'white', 'satflat', 'magenta'):
        tmask = T.defects[key]
        best = None
        for Rf in refs:
            extra = tmask & ~_dilate(Rf.defects[key])
            if best is None or extra.sum() < best.sum():
                best = extra
        ex[key] = best
    ex['firefly'] = max(0, T.defects['firefly'] - min(Rf.defects['firefly'] for Rf in refs))
    ex['firefly_xy'] = T.defects['firefly_xy']
    ex['lines'] = new_lines(T.lines, [Rf.lines for Rf in refs])
    ex['edges'] = [max(0.0, T.defects['edges'][i] - min(Rf.defects['edges'][i] for Rf in refs)) for i in range(4)]
    r['defects'] = ex
    return r


def _dilate(m):
    return cv2.dilate(m.astype(np.uint8), np.ones((3, 3), np.uint8)) > 0


# ============================================================================ thresholds and verdicts

class Calib:
    """thresholds per key (save/profile) and frame number, learned by --calibrate."""

    def __init__(self, path=CALIB_JSON):
        self.d = {}
        if os.path.exists(path):
            with open(path, encoding='utf-8') as f:
                self.d = json.load(f)

    def get(self, key, n):
        e = self.d.get('keys', {}).get(key)
        if not e:
            e = self.d.get('keys', {}).get(self.d.get('fallback', {}).get(key, ''), None)
        if not e:
            return None
        fr = e['frames']
        if str(n) in fr:
            return e, fr[str(n)]
        # nearest calibrated frame number
        near = min(fr, key=lambda s: abs(int(s) - n))
        if abs(int(near) - n) <= 600:
            return e, fr[near]
        return e, None


DEFAULT_THR = {'coarse': 0.55, 'anom': 3.0, 'layout': 0.45, 'firefly': 400, 'lines': 2,
               'black': 0, 'white': 0, 'satflat': 0, 'magenta': 0}


def _unpack(v, shape):
    a = np.array(v, np.float32)
    return a.reshape(shape) if a.size == shape[0] * shape[1] else np.full(shape, float(a.ravel()[0]))


def score_frame(r, calib, key):
    """normalized scores and the verdict of one analyzed frame."""
    s = {'n': r['n'], 'verdict': 'OK', 'why': [], 'spots': []}
    if r.get('tiny'):
        s['verdict'] = 'OK'; s['why'].append('flat frame (loading)')
        return s
    if r.get('nocand'):
        s['unjudged'] = True
        s['why'].append('not compared: no reference frame within +-%d frames (self checks only)' % DRIFT)
        return s
    got = calib.get(key, r['n']) if calib else None
    g, fthr = (got if got else ({}, None))
    gl = (g or {}).get('global', DEFAULT_THR)
    if fthr:
        cthr = np.maximum(_unpack(fthr['coarse'], (GY, GX)), gl.get('coarse_floor', 0.25))
        athr = np.maximum(_unpack(fthr['anom'], (CY, CX)), gl.get('anom_floor', 1.5))
    else:
        cthr = np.full((GY, GX), gl.get('coarse', DEFAULT_THR['coarse']))
        athr = np.full((CY, CX), gl.get('anom', DEFAULT_THR['anom']))
    cn = r['coarse'] / cthr
    an = np.where(r['cells'] >= MIN_RMS, r['anom'] / athr, 0)
    s['coarse'] = float(cn.max()); s['local'] = float(an.max())
    ci, ai = int(np.argmax(cn)), int(np.argmax(an))
    s['top_tile'] = ((ci % GX) * 60 + 30, (ci // GX) * 60 + 30)
    s['top_cell'] = ((ai % CX) * CELL + CELL // 2, (ai // CX) * CELL + CELL // 2)
    s['an_norm'] = an                      # kept in memory for the run-level persistence check (not written)
    s['layout'] = float(r['layout'])
    s['ref'] = '%s@%d' % (r['cands'][0][0], r['cands'][0][1])
    worst = 0.0
    # coarse
    for i in np.argsort(-cn.ravel())[:3]:
        v = float(cn.ravel()[i])
        if v < LOOK:
            break
        ty, tx = divmod(int(i), GX)
        kind = 'missing in test' if r['struct_dir'][ty, tx] == 0 else 'extra in test'
        s['spots'].append({'kind': 'tile', 'x': tx * 60, 'y': ty * 60, 'w': 60, 'h': 60, 'score': round(v, 2),
                           'what': 'structure differs (%s)' % kind,
                           'ref': '%s@%d' % tuple(r['cands'][int(r['coarse_k'][ty, tx])][:2])})
        worst = max(worst, v)
    for i in np.argsort(-an.ravel())[:3]:
        v = float(an.ravel()[i])
        if v < LOOK:
            break
        cy, cx = divmod(int(i), CX)
        kind = 'missing in test' if r['cells_dir'][cy, cx] == 0 else 'extra in test'
        s['spots'].append({'kind': 'cell', 'x': cx * CELL, 'y': cy * CELL, 'w': CELL, 'h': CELL, 'score': round(v, 2),
                           'what': 'local blemish (%s, rms %.0f)' % (kind, r['cells'][cy, cx]),
                           'ref': '%s@%d' % tuple(r['cands'][int(r['cells_k'][cy, cx])][:2])})
        worst = max(worst, v)
    if s['coarse'] >= LOOK:
        s['why'].append('coarse %.2f' % s['coarse'])
    if s['local'] >= LOOK:
        s['why'].append('local %.2f' % s['local'])
    lay_thr = (fthr or {}).get('layout', gl.get('layout', DEFAULT_THR['layout']))
    if r['layout'] > lay_thr:
        v = r['layout'] / lay_thr
        s['why'].append('scene unlike every reference frame (layout %.2f, thr %.2f)' % (r['layout'], lay_thr))
        worst = max(worst, min(v, BAD - 0.01))   # drift or breakage: a human decides
    hard = False
    ex = r['defects']
    for key2, what in (('black', 'flat black'), ('white', 'flat white'), ('satflat', 'flat saturated colour'),
                       ('magenta', 'magenta (NaN-like)')):
        nb = int(ex[key2].sum())
        lim = gl.get(key2, DEFAULT_THR[key2])
        if nb > lim:
            ys, xs = np.nonzero(ex[key2])
            s['spots'].append({'kind': 'tile', 'x': int(xs[0]) * 60, 'y': int(ys[0]) * 60, 'w': 60, 'h': 60,
                               'score': nb, 'what': '%d %s tile(s) no reference has' % (nb, what), 'ref': ''})
            s['why'].append('%d %s tiles' % (nb, what))
            if nb >= lim + 3 or key2 == 'magenta':
                hard = True
            worst = max(worst, LOOK)
    ff_thr = (fthr or {}).get('firefly', gl.get('firefly', DEFAULT_THR['firefly']))
    if ex['firefly'] > ff_thr:
        s['why'].append('%d firefly/hole pixels beyond the references (thr %d)' % (ex['firefly'], ff_thr))
        if ex['firefly_xy']:
            x, y = ex['firefly_xy']
            s['spots'].append({'kind': 'cell', 'x': max(0, x - 20), 'y': max(0, y - 20), 'w': 40, 'h': 40,
                               'score': ex['firefly'], 'what': 'firefly / hole pixels', 'ref': ''})
        worst = max(worst, LOOK if ex['firefly'] < 2 * ff_thr else BAD)
    for i, side in enumerate(('top', 'bottom', 'left', 'right')):
        if ex.get('edges', [0, 0, 0, 0])[i] > 0.5:
            s['why'].append('black line along the %s screen edge (%.0f%% of it) no reference has' % (side, 100 * ex['edges'][i]))
            x, y, w_, h_ = {'top': (0, 0, W, 6), 'bottom': (0, H - 6, W, 6), 'left': (0, 0, 6, H), 'right': (W - 6, 0, 6, H)}[side]
            s['spots'].append({'kind': 'tile', 'x': x, 'y': y, 'w': w_, 'h': h_, 'score': round(ex['edges'][i], 2),
                               'what': 'black %s edge' % side, 'ref': ''})
            worst = max(worst, LOOK)
    ln_thr = gl.get('lines', DEFAULT_THR['lines'])
    if len(ex['lines']) > ln_thr:
        s['why'].append('%d long straight lines no reference has' % len(ex['lines']))
        for (x1, y1, x2, y2) in ex['lines'][:3]:
            s['spots'].append({'kind': 'line', 'x1': x1, 'y1': y1, 'x2': x2, 'y2': y2, 'score': len(ex['lines']),
                               'what': 'new straight line', 'ref': ''})
        worst = max(worst, LOOK)
    s['score'] = round(worst, 2)
    s['verdict'] = 'BAD' if hard or worst >= BAD else ('LOOK' if worst >= LOOK else 'OK')
    return s


def frozen_pairs(run, frames):
    """consecutive non-flat captures that are pixel-identical (a frozen presentation)."""
    out = []
    prev = None
    for n in frames:
        fr = run.frame(n)
        if fr.tiny:
            prev = None
            continue
        if prev is not None:
            d = float(np.abs(fr.lum2 - prev[1]).mean())
            if d < 0.05:
                out.append((prev[0], n, d))
        prev = (n, fr.lum2.copy())
    return out


# ============================================================================ runs

def load_refs():
    if os.path.exists(REFS_JSON):
        with open(REFS_JSON, encoding='utf-8') as f:
            return json.load(f)
    return {'refs': {}}


def pool_for(key, exclude=None):
    refs = load_refs().get('refs', {})
    e = refs.get(key)
    if not e:
        return None, []
    labels = [e['reference']] + [x for x in e.get('pool', []) if x != e['reference']]
    labels = [l for l in labels if l != exclude]
    dirs = [os.path.join(RUNS, 'captures-' + l) for l in labels]
    return e, [RunIndex.of(d) for d in dirs if os.path.isdir(d)]


def analyze_run(test_dir, pool, k=K_DEFAULT, frames=None, log=None):
    run = RunIndex.of(test_dir)
    fl = [n for n in run.files if frames is None or n in frames]
    out = []
    for n in fl:
        T = run.frame(n)
        t0 = time.time()
        out.append(analyze_frame(T, n, pool, k))
        if log:
            log('  frame %d %.1fs' % (n, time.time() - t0))
    return run, out


def self_check(run, calib, key, frames=None, stats=True):
    """single-run checks: flat frames where the save's usual is not flat, frozen duplicates, flat
    black/white/saturated/magenta blocks, statistics far from the save's usual at that frame number."""
    res = []
    fl = [n for n in run.files if frames is None or n in frames]
    for n in fl:
        fr = run.frame(n)
        s = {'n': n, 'verdict': 'OK', 'why': [], 'spots': []}
        got = calib.get(key, n) if calib else None
        fthr = got[1] if got else None
        if fr.tiny:
            if n >= 1250 and fthr and fthr.get('stats', {}).get('flat_share', 1.0) == 0:
                s['verdict'] = 'LOOK'; s['why'].append('flat (uniform) frame where every good run shows a picture')
            res.append(s)
            continue
        for key2, what in (('black', 'flat black'), ('white', 'flat white'), ('satflat', 'flat saturated colour'),
                           ('magenta', 'magenta (NaN-like)')):
            nb = int(fr.defects[key2].sum())
            usual = (fthr or {}).get('stats', {}).get(key2 + '_max', 0)
            if nb > usual + (0 if key2 == 'magenta' else 1):
                ys, xs = np.nonzero(fr.defects[key2])
                s['why'].append('%d %s tiles (good runs: up to %d)' % (nb, what, usual))
                s['spots'].append({'kind': 'tile', 'x': int(xs[0]) * 60, 'y': int(ys[0]) * 60, 'w': 60, 'h': 60,
                                   'score': nb, 'what': what, 'ref': ''})
                s['verdict'] = 'BAD' if (key2 == 'magenta' or nb > usual + 4) else max(s['verdict'], 'LOOK', key=_vrank)
        st = (fthr or {}).get('stats') if stats else None
        if st:
            for k2 in ('mean', 'std', 'sat', 'edges'):
                med, mad = st.get(k2 + '_med'), st.get(k2 + '_mad')
                if med is None:
                    continue
                z = (fr.stats[k2] - med) / max(mad * 1.4826, st.get(k2 + '_floor', 1e-3))
                if abs(z) > 6:
                    s['why'].append('%s %.3g far from the save\'s usual %.3g (z %.0f)' % (k2, fr.stats[k2], med, z))
                    s['verdict'] = max(s['verdict'], 'LOOK', key=_vrank)
        res.append(s)
    for a, b, d in frozen_pairs(run, fl):
        for s in res:
            if s['n'] == b:
                s['why'].append('identical to frame %d (frozen picture?)' % a)
                s['verdict'] = max(s['verdict'], 'LOOK', key=_vrank)
    return res


def _vrank(v):
    return {'OK': 0, 'COLD': 0.5, 'LOOK': 1, 'BAD': 2}.get(v, 0)


def merge_verdicts(a, b):
    """merge per-frame reference scores (a) and self checks (b)."""
    by = {s['n']: s for s in a}
    for s in b:
        t = by.get(s['n'])
        if t is None:
            by[s['n']] = s
            continue
        if s['why']:
            t['why'] += ['self: ' + w for w in s['why'] if w not in t['why']]
            t['spots'] += s['spots']
        t['verdict'] = max(t['verdict'], s['verdict'], key=_vrank)
    return [by[n] for n in sorted(by)]


def run_verdict(scores):
    v = max((s['verdict'] for s in scores), key=_vrank, default='OK')
    flagged = [s for s in scores if s['verdict'] != 'OK']
    worst = max(scores, key=lambda s: (_vrank(s['verdict']), s.get('score', 0)), default=None)
    return v, flagged, worst


# ============================================================================ reporting

def fmt_frame(s):
    head = '  %-6d %-4s' % (s['n'], s['verdict'])
    if 'ref' in s:
        head += ' ~%-30s coarse %4.2f local %4.2f' % (s['ref'], s.get('coarse', 0), s.get('local', 0))
    lines = [head + ('  ' + '; '.join(s['why']) if s['why'] else '')]
    if s['verdict'] != 'OK':
        for sp in s['spots'][:4]:
            if sp['kind'] == 'line':
                lines.append('           line (%d,%d)-(%d,%d): %s' % (sp['x1'], sp['y1'], sp['x2'], sp['y2'], sp['what']))
            else:
                lines.append('           at x=%d..%d y=%d..%d (of 960x540): %s, score %s%s' % (
                    sp['x'], sp['x'] + sp['w'], sp['y'], sp['y'] + sp['h'], sp['what'], sp['score'],
                    (' vs ' + sp['ref']) if sp.get('ref') else ''))
    return '\n'.join(lines)


def _b64jpg(img, q=80):
    ok, buf = cv2.imencode('.jpg', img, [cv2.IMWRITE_JPEG_QUALITY, q])
    return 'data:image/jpeg;base64,' + base64.b64encode(buf.tobytes()).decode()


def _load_bgr(path):
    im = cv2.imread(path, cv2.IMREAD_COLOR)
    if im is not None and (im.shape[1] != W or im.shape[0] != H):
        im = cv2.resize(im, (W, H), interpolation=cv2.INTER_AREA)
    return im


def _draw_spots(img, spots, scale):
    for sp in spots:
        col = (0, 0, 255) if sp.get('score', 0) and isinstance(sp['score'], float) and sp['score'] >= BAD else (0, 165, 255)
        if sp['kind'] == 'line':
            cv2.line(img, (int(sp['x1'] * scale), int(sp['y1'] * scale)), (int(sp['x2'] * scale), int(sp['y2'] * scale)), (255, 0, 255), 2)
        else:
            x0, y0 = int(sp['x'] * scale), int(sp['y'] * scale)
            cv2.rectangle(img, (x0, y0), (int((sp['x'] + sp['w']) * scale), int((sp['y'] + sp['h']) * scale)), col, 2)


def write_html(path, title, meta, scores, test_run, show_all=False):
    """side-by-side thumbnails (test | best reference) with the flagged spots outlined, plus 2x crops."""
    parts = ['<!doctype html><meta charset="utf-8"><title>%s</title>' % htmlmod.escape(title),
             '<style>body{font:13px sans-serif;background:#1b1b1b;color:#ddd;margin:16px}'
             'img{max-width:100%;height:auto;border:1px solid #444}.row{display:flex;gap:6px;flex-wrap:wrap}'
             '.c{flex:1 1 300px;min-width:0}.OK{color:#7c7}.LOOK{color:#fb3}.BAD{color:#f55}h2{font-size:15px}'
             'td,th{padding:2px 8px;text-align:left}</style>',
             '<h1>%s</h1><p>%s</p>' % (htmlmod.escape(title), htmlmod.escape(json.dumps({k: meta.get(k) for k in ('label', 'date', 'save', 'profile')})))]
    parts.append('<table><tr><th>frame</th><th>verdict</th><th>reference</th><th>coarse</th><th>local</th><th>why</th></tr>')
    for s in scores:
        parts.append('<tr><td><a href="#f%d">%d</a></td><td class="%s">%s</td><td>%s</td><td>%.2f</td><td>%.2f</td><td>%s</td></tr>' % (
            s['n'], s['n'], s['verdict'], s['verdict'], htmlmod.escape(s.get('ref', '')), s.get('coarse', 0), s.get('local', 0),
            htmlmod.escape('; '.join(s['why']))))
    parts.append('</table>')
    for s in scores:
        if s['verdict'] == 'OK' and not show_all:
            continue
        tp = test_run.files.get(s['n'])
        timg = _load_bgr(tp) if tp else None
        if timg is None:
            continue
        rimg = None
        if s.get('ref'):
            lab, n = s['ref'].rsplit('@', 1)
            rp = os.path.join(RUNS, 'captures-' + lab, 'frame-%s.png' % n)
            rimg = _load_bgr(rp)
        t2 = cv2.resize(timg, (W2, H2), interpolation=cv2.INTER_AREA)
        _draw_spots(t2, s['spots'], 0.5)
        parts.append('<h2 id="f%d">frame %d <span class="%s">%s</span> %s</h2><div class="row">' % (
            s['n'], s['n'], s['verdict'], s['verdict'], htmlmod.escape('; '.join(s['why']))))
        parts.append('<div class="c">test %s<br><img src="%s"></div>' % (htmlmod.escape(label_of(test_run.dir)), _b64jpg(t2)))
        if rimg is not None:
            r2 = cv2.resize(rimg, (W2, H2), interpolation=cv2.INTER_AREA)
            _draw_spots(r2, [sp for sp in s['spots'] if sp['kind'] != 'line'], 0.5)
            parts.append('<div class="c">reference %s<br><img src="%s"></div>' % (htmlmod.escape(s['ref']), _b64jpg(r2)))
        parts.append('</div><div class="row">')
        for sp in [sp for sp in s['spots'] if sp['kind'] != 'line'][:3]:
            cx, cy = sp['x'] + sp['w'] // 2, sp['y'] + sp['h'] // 2
            x0 = int(min(max(cx - 80, 0), W - 160)); y0 = int(min(max(cy - 60, 0), H - 120))
            crops = [timg[y0:y0 + 120, x0:x0 + 160]]
            if rimg is not None:
                ref_for = sp.get('ref') or s.get('ref')
                if ref_for and ref_for != s.get('ref'):
                    lab, n = ref_for.rsplit('@', 1)
                    alt = _load_bgr(os.path.join(RUNS, 'captures-' + lab, 'frame-%s.png' % n))
                    crops.append((alt if alt is not None else rimg)[y0:y0 + 120, x0:x0 + 160])
                else:
                    crops.append(rimg[y0:y0 + 120, x0:x0 + 160])
            row = np.concatenate([cv2.resize(c, (320, 240), interpolation=cv2.INTER_NEAREST) for c in crops], 1)
            parts.append('<div class="c">x=%d y=%d: %s (test | %s)<br><img src="%s"></div>' % (
                cx, cy, htmlmod.escape(sp['what']), htmlmod.escape(sp.get('ref') or s.get('ref', '')), _b64jpg(row, 90)))
        parts.append('</div>')
    with open(path, 'w', encoding='utf-8') as f:
        f.write('\n'.join(parts))
    return path


def html_path_for(capdir, suffix):
    parent = os.path.dirname(os.path.normpath(capdir))
    return os.path.join(parent, os.path.basename(os.path.normpath(capdir)) + '.piccheck%s.html' % suffix)


# ============================================================================ calibration

def calibrate(dump=None, k=K_DEFAULT, log=print, only=None):
    """leave-one-out over each pool in picrefs.json: every good run against the rest of its pool.
    Thresholds per key, frame number and position = the 2nd-largest value seen among good runs in the
    frame's neighbourhood (this frame number and the capture slots either side), dilated by one cell/tile."""
    refs = load_refs().get('refs', {})
    out = {'made': datetime.datetime.now().strftime('%Y-%m-%d %H:%M'), 'k': k, 'keys': {},
           'fallback': load_refs().get('fallback', {})}
    raw = {}
    for key, e in refs.items():
        if only and key not in only:
            continue
        labels = [e['reference']] + [x for x in e.get('pool', []) if x != e['reference']]
        if len(labels) < 2:
            log('calibrate %s: one run only, skipped' % key)
            continue
        per_run = {}
        for lab in labels:
            t0 = time.time()
            _, pool = pool_for(key, exclude=lab)
            run, frames = analyze_run(os.path.join(RUNS, 'captures-' + lab), pool, k)
            per_run[lab] = (run, frames)
            log('calibrate %s: %s %d frames %.0fs' % (key, lab, len(frames), time.time() - t0))
        raw[key] = per_run
        out['keys'][key] = thresholds_from(per_run)
    with open(CALIB_JSON, 'w', encoding='utf-8') as f:
        json.dump(out, f)
    if dump:
        save_raw(raw, dump)
    return out, raw


def save_raw(raw, path):
    arrs = {}
    for key, per_run in raw.items():
        for lab, (run, frames) in per_run.items():
            for r in frames:
                if r.get('tiny') or r.get('nocand'):
                    continue
                p = '%s|%s|%d|' % (key, lab, r['n'])
                arrs[p + 'coarse'] = r['coarse'].astype(np.float16)
                arrs[p + 'anom'] = r['anom'].astype(np.float16)
                arrs[p + 'cells'] = r['cells'].astype(np.float16)
                arrs[p + 'misc'] = np.array([r['layout'], r['defects']['firefly'], len(r['defects']['lines']),
                                             r['defects']['black'].sum(), r['defects']['white'].sum(),
                                             r['defects']['satflat'].sum(), r['defects']['magenta'].sum()], np.float32)
    np.savez_compressed(path, **arrs)


MARGIN = 1.15            # thresholds = the worst value seen between good runs, times this
SLOTS = 2                # ... in this frame number's neighbourhood: +- this many capture slots
FLOOR_COARSE, FLOOR_ANOM, FLOOR_LAYOUT = 0.40, 2.3, 0.15


def thr_maps(rs):
    """per-position thresholds from good-run measurements rs (dicts with coarse/anom/cells/layout): the
    largest value seen at each position (tiles dilated 3x3, cells 5x5), times MARGIN, floored."""
    c = np.stack([np.asarray(r['coarse'], np.float32) for r in rs])
    a = np.stack([np.where(np.asarray(r['cells']) >= MIN_RMS, np.asarray(r['anom'], np.float32), 0).astype(np.float32) for r in rs])
    ct = np.maximum(cv2.dilate(c.max(0), np.ones((3, 3), np.uint8)) * MARGIN, FLOOR_COARSE)
    at = np.maximum(cv2.dilate(a.max(0), np.ones((5, 5), np.uint8)) * MARGIN, FLOOR_ANOM)
    lt = max(FLOOR_LAYOUT, max(float(r['layout']) for r in rs) * MARGIN)
    return ct, at, lt


def _second_max(a, axis=0):
    if a.shape[axis] < 2:
        return a.max(axis)
    return np.sort(a, axis=axis)[-2] if axis == 0 else np.sort(a, axis=axis)[..., -2]


def thresholds_from(per_run, exclude=None):
    """thresholds from leave-one-out measurements of good runs; exclude: a run left out (cross-validation)."""
    frames = {}
    allnums = sorted({r['n'] for lab, (run, fr) in per_run.items() for r in fr})
    by = {}
    for lab, (run, fr) in per_run.items():
        if lab == exclude:
            continue
        for r in fr:
            by.setdefault(r['n'], []).append((lab, r))
    glob = {'coarse_floor': FLOOR_COARSE, 'anom_floor': FLOOR_ANOM}
    ffs, lns, lays = [], [], []
    blk = {'black': [], 'white': [], 'satflat': [], 'magenta': []}
    for n in allnums:
        i = allnums.index(n)
        nb = allnums[max(0, i - SLOTS): i + SLOTS + 1]
        rs = [r for m in nb for lab, r in by.get(m, []) if not r.get('tiny') and not r.get('nocand')]
        own = [r for lab, r in by.get(n, [])]
        e = {}
        flat_share = (sum(1 for r in own if r.get('tiny')) / len(own)) if own else 1.0
        if len(rs) >= 2:
            ct, at, lt = thr_maps(rs)
            e['coarse'] = [round(float(v), 3) for v in ct.ravel()]
            e['anom'] = [round(float(v), 2) for v in at.ravel()]
            e['layout'] = round(lt, 3)
            ff = [r['defects']['firefly'] for r in rs]
            e['firefly'] = int(max(150, float(_second_max(np.array(ff, np.float32)[:, None])[0]) * 1.5))
        ownr = [r for r in own if not r.get('tiny')]
        st = {'flat_share': round(flat_share, 2)}
        if len(ownr) >= 3:
            for k2 in ('mean', 'std', 'sat', 'edges'):
                v = np.array([r['stats'][k2] for r in ownr])
                st[k2 + '_med'] = float(np.median(v)); st[k2 + '_mad'] = float(np.median(np.abs(v - np.median(v))))
                st[k2 + '_floor'] = {'mean': 4.0, 'std': 3.0, 'sat': 0.03, 'edges': 0.01}[k2]
        for k2 in blk:
            vals = [int(r['defects'][k2].sum()) for r in rs if 'defects' in r]
            st[k2 + '_max'] = max(vals) if vals else 0
        e['stats'] = st
        frames[str(n)] = e
        for r in rs:
            if r['n'] == n:
                ffs.append(r['defects']['firefly']); lns.append(len(r['defects']['lines'])); lays.append(r['layout'])
                for k2 in blk:
                    blk[k2].append(int(r['defects'][k2].sum()))
    if lns:
        glob['lines'] = int(max(2, np.sort(lns)[-2] if len(lns) > 1 else lns[0]))
        glob['firefly'] = int(max(150, (np.sort(ffs)[-2] if len(ffs) > 1 else ffs[0]) * 1.5))
        glob['layout'] = round(float(max(FLOOR_LAYOUT, max(lays) * MARGIN)), 3)
        for k2, v in blk.items():
            glob[k2] = int(np.sort(v)[-2]) if len(v) > 1 else 0
    return {'global': glob, 'frames': frames}


def load_raw(path):
    """{key: {label: {n: {'coarse','anom','cells','misc'}}}} from a --dump file."""
    z = np.load(path)
    raw = {}
    for name in z.files:
        key, lab, n, what = name.split('|')
        raw.setdefault(key, {}).setdefault(lab, {}).setdefault(int(n), {})[what] = z[name].astype(np.float32)
    return raw


def cv_scores(raw_key, labels=None):
    """cross-validated frame scores of good runs: run r scored with thresholds learned without r.
    Returns {label: {n: (coarse_norm, local_norm, layout_norm, worst_tile_xy, worst_cell_xy)}}."""
    labs = sorted(raw_key)
    nums = sorted({n for l in labs for n in raw_key[l]})
    out = {}
    for lab in (labels or labs):
        out[lab] = {}
        for i, n in enumerate(nums):
            if n not in raw_key.get(lab, {}):
                continue
            nb = nums[max(0, i - SLOTS): i + SLOTS + 1]
            rs = [dict(raw_key[o][m], layout=raw_key[o][m]['misc'][0]) for o in labs if o != lab for m in nb if m in raw_key[o]]
            if len(rs) < 2:
                continue
            ct, at, lt = thr_maps(rs)
            me = raw_key[lab][n]
            cn = me['coarse'] / ct
            an = np.where(me['cells'] >= MIN_RMS, me['anom'], 0) / at
            ci = int(np.argmax(cn)); ai = int(np.argmax(an))
            out[lab][n] = (float(cn.max()), float(an.max()), float(me['misc'][0]) / lt,
                           ((ci % GX) * 60 + 30, (ci // GX) * 60 + 30), ((ai % CX) * CELL + 10, (ai // CX) * CELL + 10))
    return out


def cv_report(path, log=print):
    raw = load_raw(path)
    for key, rk in raw.items():
        sc = cv_scores(rk)
        allv = [max(v[0], v[1], v[2]) for lab in sc for v in sc[lab].values()]
        if not allv:
            continue
        a = np.array(allv)
        log('%s: %d runs, %d frames (leave-one-run-out): score p50 %.2f p90 %.2f p99 %.2f max %.2f; LOOK %d (%.1f%%), BAD %d' % (
            key, len(sc), len(a), np.percentile(a, 50), np.percentile(a, 90), np.percentile(a, 99), a.max(),
            (a >= LOOK).sum(), 100.0 * (a >= LOOK).mean(), (a >= BAD).sum()))
        for lab in sorted(sc):
            worst = sorted(sc[lab].items(), key=lambda kv: -max(kv[1][:3]))[:2]
            log('   %-34s %s' % (lab, '  '.join('%d: c%.2f l%.2f lay%.2f tile%s cell%s' % (n, v[0], v[1], v[2], v[3], v[4]) for n, v in worst)))
    return raw


# ============================================================================ CLI

PERSIST_LO, PERSIST_HI = 1.0, 1.0


def persistence(sc):
    """a local blemish over its threshold at the same place (+-1 cell) in two CONSECUTIVE captures: rendering
    defects persist, drift rarely repeats at the same spot (leave-one-out on the good pools: 1 of 14 prison and
    1 of 12 open-world good runs). Raises both frames to BAD."""
    fr = [s for s in sc if isinstance(s.get('an_norm'), np.ndarray)]
    k3 = np.ones((3, 3), np.uint8)
    for i, a in enumerate(fr):
        A = cv2.dilate((a['an_norm'] >= PERSIST_LO).astype(np.uint8), k3) > 0
        amax = cv2.dilate(a['an_norm'].astype(np.float32), k3)
        # the next capture at least 300 frames later (dense captures 10-25 frames apart share the same drift)
        nxt = [b for b in fr[i + 1:] if b['n'] - a['n'] >= 300][:1]
        for b in nxt:
            both = A & (b['an_norm'] >= PERSIST_LO)
            if not both.any():
                continue
            ys, xs = np.nonzero(both)
            j = int(np.argmax(b['an_norm'][ys, xs] + amax[ys, xs]))
            y, x = int(ys[j]), int(xs[j])
            if max(float(b['an_norm'][y, x]), float(amax[y, x])) < PERSIST_HI:
                continue
            px, py = x * CELL, y * CELL
            for s, other in ((a, b), (b, a)):
                s['why'].append('local blemish near x=%d y=%d also in frame %d (persistent)' % (px + 10, py + 10, other['n']))
                if not any(sp['kind'] == 'cell' and abs(sp['x'] - px) <= CELL and abs(sp['y'] - py) <= CELL for sp in s['spots']):
                    s['spots'].append({'kind': 'cell', 'x': px, 'y': py, 'w': CELL, 'h': CELL,
                                       'score': round(float(s['an_norm'][y, x]), 2), 'what': 'persistent local blemish',
                                       'ref': s.get('ref', '')})
                s['verdict'] = 'BAD'
                s['score'] = max(s.get('score', 0), BAD)
    return sc


def cold_run(meta):
    """a run whose pipelines were still being compiled (first run after a shader-translator change): the
    per-frame log lines '(N being made)' stay >= 10 in at least a quarter of the run's second half. Warm runs
    show 0 there. Missing heads / absent objects in such a run are expected, not a regression."""
    if not meta.get('bench'):
        return None
    try:
        with open(os.path.join(meta['bench'], 'stderr.log'), encoding='utf-8', errors='replace') as f:
            vals = [int(m.group(1)) for line in f for m in [re.search(r'\((\d+) being made\)', line)] if m]
    except OSError:
        return None
    if len(vals) < 6:
        return None
    half = vals[len(vals) // 2:]
    share = sum(1 for v in half if v >= 10) / len(half)
    return share >= 0.25, round(share, 2), max(vals)


def making_at_frames(meta):
    """{frame: pipelines being made when that capture was written}: the log's last '(N being made)' line (UTC
    timestamp) before each capture file's write time. A frame captured while >= 10 were still being made may
    lack objects (heads, props) for that reason alone."""
    if not meta.get('bench'):
        return {}
    pts = []
    try:
        with open(os.path.join(meta['bench'], 'stderr.log'), encoding='utf-8', errors='replace') as f:
            for line in f:
                m = re.search(r'\((\d+) being made\)', line)
                if m:
                    t = re.match(r'(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)', line)
                    if t:
                        ts = datetime.datetime.strptime(t.group(1), '%Y-%m-%dT%H:%M:%S').replace(tzinfo=datetime.timezone.utc).timestamp()
                        pts.append((ts, int(m.group(1))))
    except OSError:
        return {}
    if not pts:
        return {}
    out = {}
    for n, p in frame_files(meta['captures']).items():
        tf = os.path.getmtime(p)
        before = [v for t, v in pts if t <= tf]
        out[n] = before[-1] if before else pts[0][1]
    return out


def cold_label(meta, sc):
    """mark frames captured while pipelines were still being made; a run still making them at a capture from
    2048 on (warm prison runs reach 0 by 1650-2048) is COLD, typically the first run after a shader-translator
    change. Its later frames, captured with 0 being made, are still judged."""
    mk = making_at_frames(meta)
    late = 0
    for s in sc:
        v = mk.get(s['n'], 0)
        if v >= 10 and s['verdict'] != 'OK':
            s['why'].insert(0, 'captured while %d pipelines were still being made (not judged as a defect)' % v)
            s['cold'] = True
            s['verdict'] = 'COLD'
        if v >= 10 and s['n'] >= 2048:
            late += 1
    return late >= 1, late


def check_run(test_dir, pool, calib, key, k, frames=None, verbose=False, log=None):
    run, res = analyze_run(test_dir, pool, k, frames, log)
    sc = [score_frame(r, calib, key) for r in res]
    sc = persistence(sc)
    for s in sc:
        s.pop('an_norm', None)
    sc = merge_verdicts(sc, self_check(run, calib, key, frames, stats=False))   # drift makes per-frame statistics noisy beside a reference
    return run, sc, res


def print_report(title, sc, verbose):
    v, flagged, worst = run_verdict(sc)
    print('%s: %s  (%d frames, %d flagged%s)' % (title, v, len(sc), len(flagged),
          (', worst frame %d' % worst['n']) if worst and worst['verdict'] != 'OK' else ''))
    for s in sc:
        if verbose or s['verdict'] != 'OK':
            print(fmt_frame(s))
    return v


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0], formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('dirs', nargs='*')
    ap.add_argument('--auto', action='store_true')
    ap.add_argument('--self', dest='selfmode', action='store_true')
    ap.add_argument('--calibrate', action='store_true')
    ap.add_argument('--audit', action='store_true')
    ap.add_argument('--html', action='store_true')
    ap.add_argument('--all-frames', action='store_true', help='HTML: show OK frames too')
    ap.add_argument('--json')
    ap.add_argument('--md')
    ap.add_argument('--dump')
    ap.add_argument('--cv', help='print the cross-validated spread of good runs from a --dump file')
    ap.add_argument('--frames')
    ap.add_argument('--only', help='calibrate/audit: comma list of keys or labels')
    ap.add_argument('-k', type=int, default=K_DEFAULT)
    ap.add_argument('-v', action='store_true')
    a = ap.parse_args(argv)
    frames = set(int(x) for x in a.frames.split(',')) if a.frames else None
    log = (lambda m: print(m, file=sys.stderr)) if a.v else None
    try:
        if a.cv:
            cv_report(a.cv)
            return 0
        if a.calibrate:
            calibrate(a.dump, a.k, log=lambda m: print(m, file=sys.stderr), only=a.only.split(',') if a.only else None)
            print('wrote', CALIB_JSON)
            if a.dump:
                cv_report(a.dump)
            return 0
        calib = Calib()
        if a.audit:
            from_audit = audit(calib, a.k, a.json, a.md, a.html, only=a.only.split(',') if a.only else None)
            return from_audit
        if a.selfmode:
            if len(a.dirs) != 1:
                ap.error('--self takes one captures folder')
            d = resolve_dir(a.dirs[0]); meta = run_meta(d); key = key_of(meta)
            run = RunIndex.of(d)
            sc = self_check(run, calib, key, frames)
            v = print_report('%s (self, %s)' % (meta['label'], key), sc, a.v)
            if a.html:
                print('html:', write_html(html_path_for(d, '-self'), 'piccheck self ' + meta['label'], meta, sc, run, a.all_frames))
            return {'OK': 0, 'LOOK': 1, 'COLD': 1, 'BAD': 2}[v]
        if a.auto:
            if len(a.dirs) != 1:
                ap.error('--auto takes one captures folder')
            d = resolve_dir(a.dirs[0]); meta = run_meta(d); key = key_of(meta)
            e, pool = pool_for(key, exclude=meta['label'])
            if not pool:
                print('no reference pool for %s in %s' % (key, REFS_JSON)); return 3
            print('%s: save %s (%s), profile %s; references: %s' % (meta['label'], meta['save'], meta['save_from'],
                  meta['profile'], ', '.join(r.label for r in pool)))
        else:
            if len(a.dirs) != 2:
                ap.error('give a reference and a test captures folder (or --auto / --self)')
            refs = [resolve_dir(x) for x in a.dirs[0].split(',')]
            d = resolve_dir(a.dirs[1]); meta = run_meta(d); key = key_of(meta)
            pool = [RunIndex.of(x) for x in refs if os.path.normpath(x) != os.path.normpath(d)]
        run, sc, res = check_run(d, pool, calib, key, a.k, frames, a.v, log)
        is_cold, late = cold_label(meta, sc)
        v = print_report('%s vs %s [%s]' % (meta['label'], '+'.join(r.label for r in pool) if len(pool) <= 3 else '%d reference runs' % len(pool), key), sc, a.v)
        if is_cold:
            print('COLD RUN: %d captures from frame 2048 on were taken while >=10 pipelines were still being made: '
                  'missing heads/objects are expected; rerun it warm before judging the picture.' % late)
            v = 'LOOK' if v != 'BAD' else v
        elif v == 'COLD':
            v = 'OK'
        if a.html:
            print('html:', write_html(html_path_for(d, ''), 'piccheck ' + meta['label'], meta, sc, run, a.all_frames))
        if a.json:
            with open(a.json, 'w', encoding='utf-8') as f:
                json.dump({'meta': meta, 'verdict': v, 'frames': sc}, f, indent=1, default=str)
        return {'OK': 0, 'LOOK': 1, 'COLD': 1, 'BAD': 2}[v]
    except SystemExit:
        raise
    except Exception as ex:
        import traceback
        traceback.print_exc()
        return 3


def audit(calib, k, json_out, md_out, html, only=None):
    """every captures-* folder against its key's pool (leave itself out); one line per run."""
    caps = sorted((d for d in os.listdir(RUNS) if d.startswith('captures-') and os.path.isdir(os.path.join(RUNS, d))),
                  key=lambda d: -os.path.getmtime(os.path.join(RUNS, d)))      # newest first
    results = []
    if json_out and os.path.exists(json_out):
        with open(json_out, encoding='utf-8') as f:
            results = json.load(f)
    done = {r['label'] for r in results}
    worst_code = 0
    for c in caps:
        d = os.path.join(RUNS, c)
        meta = run_meta(d)
        if only and meta['label'] not in only and key_of(meta) not in only:
            continue
        if meta['label'] in done:
            continue
        if meta['bench'] and not os.path.exists(os.path.join(meta['bench'], 'result.json')) and \
                time.time() - os.path.getmtime(d) < 1800:
            print('%-48s skipped: run still in progress (no result.json yet)' % meta['label'], flush=True)
            continue
        key = key_of(meta)
        t0 = time.time()
        e, pool = pool_for(key, exclude=meta['label'])
        note = ''
        if not pool:
            fb = load_refs().get('fallback', {}).get(key)
            if fb:
                e, pool = pool_for(fb, exclude=meta['label'])
                note = 'no %s references: compared with %s' % (key, fb)
        if pool:
            run, sc, res = check_run(d, pool, calib, key if not note else load_refs()['fallback'][key], k)
        else:
            run = RunIndex.of(d)
            sc = self_check(run, calib, key)
            note = 'no references: self checks only'
        is_cold, late = cold_label(meta, sc)
        v, flagged, worst = run_verdict(sc)
        if is_cold:
            note = ('COLD run: %d captures from 2048 on were taken while >=10 pipelines were still being made; '
                    'missing objects expected, rerun warm. ' % late) + note
            v = 'COLD' if v != 'BAD' else 'BAD'
        elif v == 'COLD':
            v = 'OK'      # only frames taken while pipelines were being made were flagged
        entry = {'label': meta['label'], 'date': meta['date'], 'save': meta['save'], 'save_from': meta['save_from'],
                 'profile': meta['profile'], 'key': key, 'verdict': v, 'note': note,
                 'worst': worst['n'] if worst and worst['verdict'] != 'OK' else None,
                 'worst_score': worst.get('score') if worst else None,
                 'flagged': [{'n': s['n'], 'verdict': s['verdict'], 'why': s['why'], 'ref': s.get('ref'),
                              'coarse': s.get('coarse'), 'local': s.get('local'), 'score': s.get('score'),
                              'spots': s['spots'][:4]} for s in flagged],
                 'frames': len(sc), 'unjudged': sum(1 for s in sc if s.get('unjudged')),
                 'pool': [r.label for r in pool], 'secs': round(time.time() - t0)}
        if html and v != 'OK':
            entry['html'] = write_html(html_path_for(d, ''), 'piccheck ' + meta['label'], meta, sc, run)
        results.append(entry)
        print('%-48s %-15s %-4s worst %-6s %3d flagged %4ds %s' % (meta['label'], key, v, entry['worst'], len(flagged),
              entry['secs'], note), flush=True)
        worst_code = max(worst_code, {'OK': 0, 'LOOK': 1, 'COLD': 1, 'BAD': 2}[v])
        if json_out:
            with open(json_out, 'w', encoding='utf-8') as f:
                json.dump(results, f, indent=1, default=str)
    if md_out:
        with open(md_out, 'w', encoding='utf-8') as f:
            f.write('| run | date | save | profile | verdict | worst frame | flagged |\n|---|---|---|---|---|---|---|\n')
            for r in sorted(results, key=lambda r: r['date']):
                f.write('| %s | %s | %s | %s | %s | %s | %d |\n' % (r['label'], r['date'], r['save'], r['profile'],
                        r['verdict'], r['worst'] or '-', len(r['flagged'])))
    return worst_code


if __name__ == '__main__':
    sys.exit(main())
