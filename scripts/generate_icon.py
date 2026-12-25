#!/usr/bin/env python3
"""Génère l'icône de NEON CHOMP RT (PNG 512 px + ICO Windows) avec Pillow."""
import math
import os
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets")
S = 1024  # travail en 1024 puis réduction 512


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))


def rounded_mask(size, radius):
    m = Image.new("L", (size, size), 0)
    ImageDraw.Draw(m).rounded_rectangle([0, 0, size - 1, size - 1], radius=radius, fill=255)
    return m


def draw_ghost(dst, cx, cy, w, h, top_col, bot_col, alpha=255):
    """Fantôme stylisé : dôme + jupe ondulée + yeux."""
    layer = Image.new("RGBA", dst.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    r = w / 2.0
    # dôme
    d.ellipse([cx - r, cy - h * 0.52, cx + r, cy - h * 0.52 + w], fill=top_col + (alpha,))
    # corps
    d.rectangle([cx - r, cy - h * 0.02, cx + r, cy + h * 0.32], fill=bot_col + (alpha,))
    # pieds ondulés
    feet = 4
    fw = w / feet
    for i in range(feet):
        x0 = cx - r + i * fw
        if i % 2 == 0:
            d.pieslice([x0, cy + h * 0.20, x0 + fw, cy + h * 0.20 + fw * 0.55], 0, 180, fill=bot_col + (alpha,))
        else:
            d.pieslice([x0, cy + h * 0.20 - fw * 0.55, x0 + fw, cy + h * 0.20], 180, 360, fill=bot_col + (alpha,))
    # masque pour un dégradé vertical
    mask = Image.new("L", dst.size, 0)
    md = ImageDraw.Draw(mask)
    md.ellipse([cx - r, cy - h * 0.52, cx + r, cy - h * 0.52 + w], fill=255)
    md.rectangle([cx - r, cy - h * 0.02, cx + r, cy + h * 0.34], fill=255)
    for i in range(feet):
        x0 = cx - r + i * fw
        if i % 2 == 0:
            md.pieslice([x0, cy + h * 0.20, x0 + fw, cy + h * 0.20 + fw * 0.55], 0, 180, fill=255)
        else:
            md.pieslice([x0, cy + h * 0.20 - fw * 0.55, x0 + fw, cy + h * 0.20], 180, 360, fill=255)
    grad = Image.new("RGBA", dst.size, (0, 0, 0, 0))
    gp = grad.load()
    y0 = int(cy - h * 0.55)
    y1 = int(cy + h * 0.42)
    for y in range(max(0, y0), min(S, y1 + 1)):
        t = (y - y0) / max(1, y1 - y0)
        c = lerp(top_col, bot_col, t)
        for x in range(int(cx - r - 2), int(cx + r + 2)):
            gp[x, y] = (c[0], c[1], c[2], alpha)
    layer = Image.composite(grad, Image.new("RGBA", dst.size, (0, 0, 0, 0)), mask)
    # contour lumineux
    edge = Image.new("RGBA", dst.size, (0, 0, 0, 0))
    ed = ImageDraw.Draw(edge)
    ed.arc([cx - r, cy - h * 0.52, cx + r, cy - h * 0.52 + w], 180, 360, fill=(255, 255, 255, 160), width=8)
    # yeux
    for sx in (-1, 1):
        ex = cx + sx * r * 0.38
        ey = cy - h * 0.16
        d2 = ImageDraw.Draw(layer)
        d2.ellipse([ex - 31, ey - 41, ex + 31, ey + 41], fill=(245, 250, 255, 255))
        d2.ellipse([ex - 16 + sx * 4, ey - 20, ex + 16 + sx * 4, ey + 26], fill=(30, 90, 255, 255))
        d2.ellipse([ex - 8 + sx * 4, ey - 12, ex + 2 + sx * 4, ey - 2], fill=(255, 255, 255, 230))
    dst.alpha_composite(edge)
    dst.alpha_composite(layer)


def make_icon():
    bg = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    # fond dégradé
    grad = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gp = grad.load()
    for y in range(S):
        for x in range(S):
            t = y / (S - 1)
            c = lerp((7, 9, 26), (30, 12, 64), t)
            # halo central
            r = math.hypot((x - S * 0.42) / S, (y - S * 0.45) / S)
            glow = max(0.0, 1.0 - r * 2.2)
            c = (min(255, int(c[0] + 10 * glow)), min(255, int(c[1] + 30 * glow)), min(255, int(c[2] + 70 * glow)))
            gp[x, y] = (c[0], c[1], c[2], 255)
    mask = rounded_mask(S, 190)
    bg = Image.composite(grad, Image.new("RGBA", (S, S), (0, 0, 0, 0)), mask)
    d = ImageDraw.Draw(bg)

    # grille synthwave discrète
    grid = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gd = ImageDraw.Draw(grid)
    for k in range(1, 8):
        p = int(S * k / 8)
        gd.line([(p, 0), (p, S)], fill=(80, 150, 255, 22), width=2)
        gd.line([(0, p), (S, p)], fill=(80, 150, 255, 22), width=2)
    bg.alpha_composite(Image.composite(grid, Image.new("RGBA", (S, S), (0, 0, 0, 0)), mask))

    # bordure néon bicolore
    border = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    bd = ImageDraw.Draw(border)
    bd.rounded_rectangle([10, 10, S - 11, S - 11], radius=182, outline=(40, 220, 255, 255), width=12)
    # moitié droite en magenta
    mag = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(mag).rounded_rectangle([10, 10, S - 11, S - 11], radius=182, outline=(255, 70, 190, 255), width=12)
    mag = Image.composite(mag, Image.new("RGBA", (S, S), (0, 0, 0, 0)), Image.new("L", (S, S), 0))
    mm = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mm).rectangle([S // 2, 0, S, S], fill=255)
    border = Image.composite(mag, border, mm)
    bg.alpha_composite(border.filter(ImageFilter.GaussianBlur(14)))
    bg.alpha_composite(border)

    # traînée lumineuse de gommes
    trail = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    td = ImageDraw.Draw(trail)
    for i, (px, py, rad) in enumerate([(300, 238, 18), (352, 300, 16), (300, 366, 18), (392, 392, 14)]):
        td.ellipse([px - rad, py - rad, px + rad, py + rad], fill=(255, 238, 180, 220))
    bg.alpha_composite(trail.filter(ImageFilter.GaussianBlur(3)))

    # fantôme à droite (magenta/rose)
    draw_ghost(bg, 725, 560, 250, 330, (255, 90, 200), (150, 60, 235))

    # Pac-Man (jaune) à gauche, bouche ouverte vers la droite
    pac = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    cx, cy, R = 440, 520, 258
    pd = ImageDraw.Draw(pac)
    # dégradé jaune
    pg = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    pp = pg.load()
    for y in range(cy - R, cy + R + 1):
        for x in range(cx - R, cx + R + 1):
            dx, dy = x - cx, y - cy
            if dx * dx + dy * dy <= R * R:
                t = (dy + R) / (2 * R)
                c = lerp((255, 236, 96), (255, 150, 16), t)
                # reflet en haut à gauche
                hl = max(0.0, 1.0 - math.hypot(dx + R * 0.35, dy + R * 0.42) / (R * 0.55))
                c = (min(255, int(c[0] + 40 * hl)), min(255, int(c[1] + 30 * hl)), int(c[2] + 70 * hl))
                pp[x, y] = (c[0], c[1], c[2], 255)
    pac.alpha_composite(pg)
    # bouche : coin retiré vers +X
    mouth = math.radians(38)
    cut = Image.new("L", (S, S), 255)
    cd = ImageDraw.Draw(cut)
    poly = [(cx, cy)]
    for k in range(0, 33):
        a = -mouth + (2 * mouth) * k / 32.0
        poly.append((cx + R * 1.3 * math.cos(a), cy + R * 1.3 * math.sin(a)))
    cd.polygon(poly, fill=0)
    pac.putalpha(Image.composite(pac.getchannel("A"), Image.new("L", (S, S), 0), cut))
    # contour lumineux
    outline = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    od = ImageDraw.Draw(outline)
    od.arc([cx - R, cy - R, cx + R, cy + R], math.degrees(mouth), 360 - math.degrees(mouth), fill=(255, 245, 170, 190), width=9)
    glowp = pac.filter(ImageFilter.GaussianBlur(28))
    bg.alpha_composite(glowp)
    bg.alpha_composite(pac)
    bg.alpha_composite(outline)

    # badge RT
    try:
        font = ImageFont.truetype(os.path.join(OUT, "fonts", "Audiowide-Regular.ttf"), 104)
        badge = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        bd2 = ImageDraw.Draw(badge)
        bd2.rounded_rectangle([656, 800, 950, 940], radius=36, fill=(24, 6, 34, 235), outline=(255, 70, 190, 255), width=8)
        bd2.text((803, 868), "RT", font=font, fill=(255, 95, 205, 255), anchor="mm")
        bg.alpha_composite(badge)
    except Exception as e:
        print("badge RT ignoré:", e)

    # réduction 512 avec alpha
    icon = bg.resize((512, 512), Image.Resampling.LANCZOS)
    icon.save(os.path.join(OUT, "icon.png"))
    icon.save(os.path.join(OUT, "icon.ico"), sizes=[(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (16, 16)])
    print("icônes écrites :", os.path.join(OUT, "icon.png"), os.path.join(OUT, "icon.ico"))


if __name__ == "__main__":
    make_icon()
