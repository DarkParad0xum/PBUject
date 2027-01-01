"""Baut die Symbole der Kanäle und zeichnet die eigenen: Programmsymbol, Ordnersymbol und Schilder.

    python werkzeuge/symbole.py <Ordner von symbole-holen.ps1> [muster.png]

Die Kanäle tragen das Symbol des Herstellers. Wo es der normalen Fassung gleicht, kommt ein Schild dazu,
siehe LABELS. Eigenes entsteht aus Formen und der beiliegenden Schrift Jost (OFL), aus fremden Sammlungen kommt nichts.
"""
import io
import math
import struct
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
FONT = ROOT / "vendor/frameject/assets/jost/Jost-Bold.ttf"
N = 1024  # Zeichenfläche, danach verkleinert
SIZES = (16, 24, 32, 48, 64, 128, 256)
CHANNELS = ["brave-beta", "brave-nightly", "chrome-beta", "chrome-dev", "chrome-canary", "edge-beta", "edge-dev", "edge-canary", "opera-gx", "opera-developer",
            "firefox-beta", "firefox-devedition", "firefox-nightly", "firefox-esr", "thunderbird-beta", "thunderbird-daily", "thunderbird-esr", "iron", "librewolf",
            "vivaldi", "vivaldi-snapshot", "waterfox", "zen", "zen-twilight", "floorp", "floorp-daylight"]
ESR = ("ESR", (64, 78, 100), "white")
LABELS = {"firefox-beta": ("BETA", (60, 220, 205), (12, 40, 60)), "firefox-esr": ESR, "thunderbird-esr": ESR}


def canvas():
    im = Image.new("RGBA", (N, N))
    return im, ImageDraw.Draw(im)


def gradient(a, b):
    im = Image.linear_gradient("L").resize((N, N))
    return Image.composite(Image.new("RGBA", (N, N), b + (255,)), Image.new("RGBA", (N, N), a + (255,)), im)


def letters(d, text, box, fill):
    x0, y0, x1, y1 = box
    font = ImageFont.truetype(str(FONT), 100)
    l, t, r, b = font.getbbox(text)
    size = min((x1 - x0) / (r - l), (y1 - y0) / (b - t)) * 100
    font = ImageFont.truetype(str(FONT), int(size))
    l, t, r, b = font.getbbox(text)
    d.text(((x0 + x1 - l - r) / 2, (y0 + y1 - t - b) / 2), text, font=font, fill=fill)


def label(base, size, text, color, ink):
    """Schild unten rechts wie bei Thunderbird Beta. Klein geht es über die ganze Breite, sonst wäre es nicht zu lesen."""
    im = base.resize((N, N), Image.LANCZOS)
    x, y = (0, 560) if size <= 24 else (330, 640) if size <= 48 else (430, 690)
    ring = N // (22 if size <= 24 else 40)
    # Rand ausgestanzt statt weiß, das passt auf hell und dunkel
    hole = Image.new("L", (N, N), 255)
    ImageDraw.Draw(hole).rounded_rectangle((x - ring, y - ring, N + ring, N + ring), radius=90 + ring, fill=0)
    im.putalpha(ImageChops.multiply(im.getchannel("A"), hole))
    top, d = canvas()
    d.rounded_rectangle((x, y, N - 1, N - 1), radius=90, fill=color)
    px, py = (N - x) * (0.07 if size <= 24 else 0.13), (N - y) * (0.17 if size <= 24 else 0.24)
    letters(d, text, (x + px, y + py, N - px, N - py), ink)
    return Image.alpha_composite(im, top).resize((size, size), Image.LANCZOS)


def arc_arrow(d, c, r, width, start, end, fill):
    """Bogen im Uhrzeigersinn mit Pfeilspitze am Ende, Winkel in Grad."""
    d.arc((c - r - width / 2, c - r - width / 2, c + r + width / 2, c + r + width / 2), start, end, fill=fill, width=int(width))
    a = math.radians(end)
    px, py = c + r * math.cos(a), c + r * math.sin(a)
    tx, ty = -math.sin(a), math.cos(a)
    nx, ny = math.cos(a), math.sin(a)
    h = width * 1.15
    d.polygon([(px + nx * h, py + ny * h), (px - nx * h, py - ny * h), (px + tx * h * 1.5, py + ty * h * 1.5)], fill=fill)


def rounded(color_a, color_b, radius=0.22):
    mask = Image.new("L", (N, N))
    ImageDraw.Draw(mask).rounded_rectangle((20, 20, N - 21, N - 21), radius=int(N * radius), fill=255)
    im = gradient(color_a, color_b)
    im.putalpha(mask)
    return im


def app_window(small):
    """Programmsymbol A: Browserfenster, darin ein Kreispfeil."""
    im = rounded((44, 126, 222), (20, 66, 140))
    d = ImageDraw.Draw(im)
    m = 120 if small else 160
    d.rounded_rectangle((m, m + 20, N - m, N - m - 20), radius=70, fill="white")
    bar = 150 if small else 130
    d.rounded_rectangle((m, m + 20, N - m, m + 20 + bar + 70), radius=70, fill=(170, 205, 245))
    d.rectangle((m, m + 20 + bar, N - m, m + 20 + bar + 72), fill="white")
    if not small:
        for i in range(3):
            x = m + 60 + i * 76
            d.ellipse((x, m + 62, x + 46, m + 108), fill=(28, 84, 168))
    c = im.copy()
    layer, ld = canvas()
    cy = (m + 20 + bar + N - m - 20) // 2
    size = 180 if small else 175
    arc_arrow(ld, N // 2, size, 92 if small else 70, -60, 215, (20, 140, 80))
    return Image.alpha_composite(c, ImageChops.offset(layer, 0, cy - N // 2))


def folder_tiles(small):
    """Symbol des obersten Ordners: Mappe mit vier Kacheln, eine davon frisch."""
    im, d = canvas()
    dark = (20, 66, 140)
    d.rounded_rectangle((24, 120, 470, 420), radius=80, fill=dark)
    d.rounded_rectangle((24, 200, N - 25, N - 110), radius=80, fill=dark)
    mask = Image.new("L", (N, N))
    ImageDraw.Draw(mask).rounded_rectangle((24, 290, N - 25, N - 90), radius=80, fill=255)
    front = gradient((70, 150, 240), (28, 92, 190))
    front.putalpha(mask)
    im = Image.alpha_composite(im, front)
    d = ImageDraw.Draw(im)
    size, gap = (210, 70) if small else (190, 54)
    for i, color in enumerate(("white", "white", "white", (120, 230, 160))):
        x, y = N // 2 - size - gap // 2 + i % 2 * (size + gap), 612 - size - gap // 2 + i // 2 * (size + gap)
        d.rounded_rectangle((x, y, x + size, y + size), radius=44, fill=color)
    return im


def at(draw, size):
    """`draw(klein)` in der Größe `size`."""
    return draw(size <= 24).resize((size, size), Image.LANCZOS)


def channel(source, key):
    frames = [Image.open(source / f"{key}-{s}.png").convert("RGBA") for s in SIZES]
    if key in LABELS:
        frames = [label(frames[-1], s, *LABELS[key]) for s in SIZES]
    return frames


def write_ico(path, frames):
    """Klein als BMP, 256 Pixel als PNG, so erwartet es Windows."""
    parts = []
    for im in frames:
        size, out = im.width, io.BytesIO()
        if size == 256:
            im.save(out, "PNG", optimize=True)
        else:
            rows = im.transpose(Image.FLIP_TOP_BOTTOM)
            out.write(struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0) + rows.tobytes("raw", "BGRA"))
            stride = (size + 31) // 32 * 4
            alpha = rows.getchannel("A").point(lambda a: 0 if a else 255).convert("1", dither=Image.Dither.NONE).tobytes()
            line = (size + 7) // 8
            out.write(b"".join(alpha[y * line:(y + 1) * line].ljust(stride, b"\0") for y in range(size)))
        parts.append((size, out.getvalue()))
    offset, table = 6 + 16 * len(parts), b""
    for size, data in parts:
        table += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    path.write_bytes(struct.pack("<HHH", 0, 1, len(parts)) + table + b"".join(d for _, d in parts))


def sample(target, everything):
    pitch, wide = 84, 330
    im = Image.new("RGB", (wide * 3, pitch * math.ceil(len(everything) / 3)), "white")
    d, font = ImageDraw.Draw(im), ImageFont.truetype(str(FONT), 14)
    for n, (name, frames) in enumerate(everything):
        x, y = n % 3 * wide, n // 3 * pitch
        d.text((x + 6, y + 2), name, font=font, fill="black")
        d.rectangle((x + 220, y, x + wide - 12, y + pitch), fill=(32, 34, 40))
        for at_x, size in ((6, 64), (80, 48), (138, 32), (180, 16), (228, 32), (270, 24), (300, 16)):
            i = frames[SIZES.index(size)]
            im.paste(i, (x + at_x, y + 20 + (62 - size) // 2), i)
    im.save(target)


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    icons, apps = ROOT / "icons", ROOT / "assets/apps"
    folder = Path(sys.argv[1])
    # Nur was dort liegt, der Rest bleibt, wie er ist
    everything = [(key, channel(folder, key)) for key in CHANNELS if (folder / f"{key}-16.png").exists()]
    for key, frames in everything:
        write_ico(icons / f"{key}.ico", frames)
        frames[SIZES.index(64)].save(apps / f"{key}.png", optimize=True)
    for name, path, draw in (("Portaject", icons / "updater.ico", app_window), ("Ordner", ROOT / "res/bin/portaject.ico", folder_tiles)):
        frames = [at(draw, s) for s in SIZES]
        write_ico(path, frames)
        everything.append((name, frames))
    everything[-2][1][-1].save(ROOT / "assets/portaject.png", optimize=True)
    if len(sys.argv) == 3:
        sample(Path(sys.argv[2]), everything)


if __name__ == "__main__":
    main()
