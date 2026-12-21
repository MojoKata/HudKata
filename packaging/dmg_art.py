#!/usr/bin/env python3
"""HudKata's app icon and its .dmg's window, drawn with Pillow; the mockup draws through this file, so it
shows what is built (docs/mockups/dmg-window).

    dmg_art.py icon DIR        HudKata's icon: DIR/HudKata.iconset (for iconutil) and DIR/icon-1024.png
    dmg_art.py window DIR      the window's background (DIR/background.png and @2x) and the small
                               icons of its text files (DIR/text-icon.png)
    dmg_art.py mockup OUT.png  the window as Finder shows it, for the mockup

The window, as the owner's neighbor projects have it: HudKata's icon, an arrow with "Drag" above it,
and Applications, in a row; under them the help file and the license, small. One light, warm grey:
Finder writes names in black over a background picture even in Dark mode, so the picture is light;
the arrow and "Drag" are HudKata's orange, darkened to 3:1 on that grey.
"""
import math
import os
import sys
from PIL import Image, ImageDraw, ImageFilter, ImageFont

# The window, in points; its items' centers (dmgbuild's icon_locations match these). Below the design,
# BARS of plain grey: room for Finder's path bar and status bar, which a Finder set to show them shows
# whatever the .dmg asks (macOS 27), and which would otherwise cover the bottom row's names (#48, 3.6).
WINDOW = (640, 440)
BARS = 52
HEIGHT = WINDOW[1] + BARS
ICON = 112
APP_AT, APPS_AT = (160, 160), (480, 160)
HELP_AT, LICENSE_AT = (250, 322), (390, 322)
GREY = (236, 234, 230)
ORANGE = (255, 140, 26)
ORANGE_DARK = (178, 84, 0)  # 3:1 and more on GREY
NIGHT_TOP, NIGHT_BOTTOM = (44, 46, 60), (20, 21, 28)


def font(size, bold=True):
    for path in ["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc",
                 "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf"]:
        if os.path.exists(path):
            f = ImageFont.truetype(path, size)
            try:
                f.set_variation_by_name("Bold" if bold else "Regular")
            except Exception:
                pass
            return f
    return ImageFont.load_default(size)


def mark(d, cx, cy, r, ink, width):
    """HudKata's mark: a visor's arc over a window docked to its edge, and a chevron (y down)."""
    d.arc([cx - r, cy - r * 0.9, cx + r, cy + r * 1.1], start=200, end=340, fill=ink, width=width)
    d.rounded_rectangle([cx - r * 0.62, cy - r * 0.38, cx + r * 0.62, cy + r * 0.42], radius=r * 0.14,
                        outline=ink, width=width)
    d.line([(cx - r * 0.62, cy - r * 0.2), (cx + r * 0.62, cy - r * 0.2)], fill=ink, width=max(1, int(width * 0.75)))
    d.line([(cx - r * 0.3, cy + r * 0.82), (cx, cy + r * 0.6), (cx + r * 0.3, cy + r * 0.82)], fill=ink,
           width=width, joint="curve")


def icon(size):
    """HudKata's app icon at `size` pixels: the mark in orange on a night squircle, as macOS icons sit
    on their grid (the body 824 of 1024, centered)."""
    s = 4  # drawn at 4x, for smooth edges
    big = size * s
    img = Image.new("RGBA", (big, big))
    inset = big * 100 / 1024
    body = [inset, inset, big - inset, big - inset]
    # shadow
    sh = Image.new("RGBA", img.size)
    ImageDraw.Draw(sh).rounded_rectangle([body[0], body[1] + big * 0.012, body[2], body[3] + big * 0.012],
                                         radius=big * 0.185, fill=(0, 0, 0, 110))
    img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(big * 0.018)))
    # the night gradient, in the squircle
    grad = Image.new("RGBA", img.size)
    gd = ImageDraw.Draw(grad)
    for y in range(big):
        t = y / big
        gd.line([(0, y), (big, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(NIGHT_TOP, NIGHT_BOTTOM)) + (255,))
    maskimg = Image.new("L", img.size)
    ImageDraw.Draw(maskimg).rounded_rectangle(body, radius=big * 0.185, fill=255)
    img.paste(grad, (0, 0), maskimg)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(body, radius=big * 0.185, outline=(255, 255, 255, 26), width=max(1, int(big * 0.003)))
    # the mark, with an orange glow
    glow = Image.new("RGBA", img.size)
    mark(ImageDraw.Draw(glow), big / 2, big * 0.5, big * 0.26, ORANGE + (190,), int(big * 0.036))
    img.alpha_composite(glow.filter(ImageFilter.GaussianBlur(big * 0.02)))
    mark(d, big / 2, big * 0.5, big * 0.26, ORANGE + (255,), int(big * 0.03))
    return img.resize((size, size), Image.LANCZOS)


def write_icon(out):
    iconset = os.path.join(out, "HudKata.iconset")
    os.makedirs(iconset, exist_ok=True)
    for pts in (16, 32, 128, 256, 512):
        icon(pts).save(os.path.join(iconset, f"icon_{pts}x{pts}.png"))
        icon(pts * 2).save(os.path.join(iconset, f"icon_{pts}x{pts}@2x.png"))
    icon(1024).save(os.path.join(out, "icon-1024.png"))


def background(scale):
    w, h = WINDOW[0] * scale, HEIGHT * scale
    img = Image.new("RGB", (w, h), GREY)
    d = ImageDraw.Draw(img)
    # the arrow, from the app to Applications, just above the icons' middle
    y = (APP_AT[1] - 6) * scale
    x0, x1 = (APP_AT[0] + ICON / 2 + 18) * scale, (APPS_AT[0] - ICON / 2 - 18) * scale
    lw = 6 * scale
    d.line([(x0, y), (x1 - 14 * scale, y)], fill=ORANGE_DARK, width=lw)
    d.polygon([(x1, y), (x1 - 24 * scale, y - 14 * scale), (x1 - 24 * scale, y + 14 * scale)], fill=ORANGE_DARK)
    d.text(((x0 + x1) / 2, y - 24 * scale), "Drag", font=font(18 * scale), fill=ORANGE_DARK, anchor="mm")
    # a line between the two rows
    d.line([(60 * scale, 250 * scale), ((WINDOW[0] - 60) * scale, 250 * scale)], fill=(214, 211, 205), width=scale)
    return img


def text_icon(size=ICON):
    """A text file's icon at the window's icon size, its page small at the foot and the rest clear:
    Finder shows a window's icons at one size, so the bottom row looks small (as the design has it)."""
    s = 4
    big = size * s
    img = Image.new("RGBA", (big, big))
    d = ImageDraw.Draw(img)
    pw, ph = big * 0.36, big * 0.46
    x0, y0 = (big - pw) / 2, big - ph - big * 0.02
    fold = pw * 0.28
    page = [(x0, y0), (x0 + pw - fold, y0), (x0 + pw, y0 + fold), (x0 + pw, y0 + ph), (x0, y0 + ph)]
    d.polygon(page, fill=(255, 255, 255, 255), outline=(170, 166, 160, 255), width=s * 2)
    d.polygon([(x0 + pw - fold, y0), (x0 + pw - fold, y0 + fold), (x0 + pw, y0 + fold)], fill=(222, 219, 214, 255))
    for i in range(4):
        yy = y0 + fold + ph * 0.12 + i * ph * 0.14
        d.line([(x0 + pw * 0.16, yy), (x0 + pw * (0.84 if i % 2 == 0 else 0.6), yy)], fill=ORANGE_DARK + (255,), width=s * 3)
    return img.resize((size, size), Image.LANCZOS)


def write_window(out):
    os.makedirs(out, exist_ok=True)
    background(1).save(os.path.join(out, "background.png"))
    background(2).save(os.path.join(out, "background@2x.png"))
    text_icon(ICON * 2).save(os.path.join(out, "text-icon.png"))


def folder(size):
    s = 4
    big = size * s
    img = Image.new("RGBA", (big, big))
    d = ImageDraw.Draw(img)
    blue, light = (64, 156, 255, 255), (118, 188, 255, 255)
    d.rounded_rectangle([big * 0.08, big * 0.2, big * 0.5, big * 0.4], radius=big * 0.05, fill=blue)
    d.rounded_rectangle([big * 0.08, big * 0.28, big * 0.92, big * 0.82], radius=big * 0.06, fill=blue)
    d.rounded_rectangle([big * 0.08, big * 0.34, big * 0.92, big * 0.82], radius=big * 0.06, fill=light)
    return img.resize((size, size), Image.LANCZOS)


def mockup(out):
    """The window as Finder shows it: its title bar, the background, the icons and their names."""
    s = 2
    w, h = WINDOW[0] * s, HEIGHT * s
    bar = 28 * s
    img = Image.new("RGBA", (w + 80 * s, h + bar + 80 * s), (180, 186, 200, 255))
    win = Image.new("RGBA", (w, h + bar), (0, 0, 0, 0))
    wd = ImageDraw.Draw(win)
    wd.rounded_rectangle([0, 0, w, h + bar], radius=11 * s, fill=(232, 232, 236, 255))
    win.paste(background(s), (0, bar))
    for i, c in enumerate([(255, 95, 87), (254, 188, 46), (40, 200, 64)]):
        cx = 16 * s + i * 20 * s
        wd.ellipse([cx - 6 * s, bar / 2 - 6 * s, cx + 6 * s, bar / 2 + 6 * s], fill=c)
    wd.text((w / 2, bar / 2), "HudKata", font=font(13 * s), fill=(60, 60, 60), anchor="mm")
    items = [("HudKata", APP_AT, icon(ICON * s)), ("Applications", APPS_AT, folder(ICON * s)),
             ("Fix Mac won't open.txt", HELP_AT, text_icon(ICON * s)), ("LICENSE.txt", LICENSE_AT, text_icon(ICON * s))]
    for name, (cx, cy), im in items:
        win.alpha_composite(im, (int(cx * s - ICON * s / 2), int(bar + cy * s - ICON * s / 2)))
        wd.text((cx * s, bar + (cy + ICON / 2 + 12) * s), name, font=font(13 * s, bold=False), fill=(0, 0, 0), anchor="mm")
    sh = Image.new("RGBA", img.size)
    ImageDraw.Draw(sh).rounded_rectangle([40 * s, 46 * s, 40 * s + w, 46 * s + h + bar], radius=11 * s, fill=(0, 0, 0, 110))
    img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(14 * s)))
    img.alpha_composite(win, (40 * s, 40 * s))
    img.convert("RGB").save(out)


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] not in ("icon", "window", "mockup"):
        print(__doc__)
        sys.exit(2)
    {"icon": write_icon, "window": write_window, "mockup": mockup}[sys.argv[1]](sys.argv[2])
