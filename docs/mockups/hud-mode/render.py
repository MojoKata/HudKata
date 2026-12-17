"""Mockups of HudKata's HUD window and HUD mode, for review in a GitHub issue.

Draws at 2x and scales down for smooth edges. Writes PNGs beside this script.
"""
import math
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent
S = 4  # supersampling: smooth curves
W, H = 1440, 900  # a 14-inch MacBook's display, in points
MENU, DOCK_H = 30, 70
FONT = "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf"


def font(size, weight="Bold"):
    f = ImageFont.truetype(FONT, size * S)
    try:
        f.set_variation_by_name(weight)
    except Exception:
        pass
    return f


def desktop():
    img = Image.new("RGBA", (W * S, H * S))
    d = ImageDraw.Draw(img)
    for y in range(H * S):  # a dusk wallpaper
        t = y / (H * S)
        d.line([(0, y), (W * S, y)], fill=(int(28 + 40 * t), int(34 + 30 * t), int(64 + 40 * t), 255))
    # menu bar
    d.rectangle([0, 0, W * S, MENU * S], fill=(236, 236, 240, 235))
    d.text((18 * S, 6 * S), "  Finder   File   Edit   View   Go   Window   Help", font=font(13, "Medium"), fill=(30, 30, 30))
    d.text(((W - 150) * S, 6 * S), "Sat Dec 13  3:30 PM", font=font(13, "Medium"), fill=(30, 30, 30))
    # a background window, an app's other window
    window(d, 140, 120, 620, 420, "Notes — Ideas", (250, 250, 250))
    # dock, centered, not reaching the corner
    dw = 760
    x0 = (W - dw) // 2
    d.rounded_rectangle([x0 * S, (H - DOCK_H - 6) * S, (x0 + dw) * S, (H - 6) * S], radius=18 * S, fill=(220, 222, 230, 200))
    colors = [(52, 120, 246), (255, 149, 0), (52, 199, 89), (175, 82, 222), (255, 59, 48), (90, 200, 250), (255, 204, 0),
              (142, 142, 147), (88, 86, 214), (255, 45, 85), (48, 176, 199)]
    for i, c in enumerate(colors):
        cx = x0 + 22 + i * 66
        d.rounded_rectangle([cx * S, (H - DOCK_H + 6) * S, (cx + 52) * S, (H - 18) * S], radius=12 * S, fill=c)
    return img


def window(d, x, y, w, h, title, body, frame=None):
    d.rounded_rectangle([x * S, y * S, (x + w) * S, (y + h) * S], radius=11 * S, fill=body, outline=(200, 200, 205), width=S)
    d.rounded_rectangle([x * S, y * S, (x + w) * S, (y + 30) * S], radius=11 * S, fill=(232, 232, 236))
    d.rectangle([x * S, (y + 18) * S, (x + w) * S, (y + 30) * S], fill=(232, 232, 236))
    for i, c in enumerate([(255, 95, 87), (254, 188, 46), (40, 200, 64)]):
        cx, cy = x + 16 + i * 20, y + 15
        d.ellipse([(cx - 6) * S, (cy - 6) * S, (cx + 6) * S, (cy + 6) * S], fill=c)
    d.text(((x + w / 2) * S, (y + 15) * S), title, font=font(13, "Medium"), fill=(60, 60, 60), anchor="mm")
    for i in range(6):
        d.rounded_rectangle([(x + 24) * S, (y + 56 + i * 26) * S, (x + w - 60 - (i % 3) * 70) * S, (y + 66 + i * 26) * S],
                            radius=4 * S, fill=(214, 214, 220))


# The HUD window: bottom-right corner of the right-most display, rising clear of the Dock.
TAB_W, TAB_H = 64, 108  # as built: a parked window's 87 points and its shadow


def hud_window(img, active):
    """The HUD window. Idle: HudKata's mark on a dark tab flush with the display's corner. In HUD mode:
    a navy quarter-disc on the corner, 108 points deep, the mark in its middle (the rings, drawn after,
    lie round it). The mark is orange in both. Returns the corner the rings go round."""
    if active:
        d = ImageDraw.Draw(img)
        d.pieslice([(W - QUARTER) * S, (H - QUARTER) * S, (W + QUARTER) * S, (H + QUARTER) * S], 180, 270, fill=NAVY)
        a = QUARTER / (1 + math.sqrt(2))  # the center of the largest circle in the quarter-disc
        mark(img, W - a, H - a + 0.11 * 24, 24, active)
        return (W, H)
    w, h = TAB_W, TAB_H
    x0, y0 = W - w, H - h
    layer = Image.new("RGBA", img.size)
    d = ImageDraw.Draw(layer)
    sh = Image.new("RGBA", img.size)
    ImageDraw.Draw(sh).rounded_rectangle([(x0 - 6) * S, (y0 - 4) * S, W * S, H * S], radius=18 * S, fill=(0, 0, 0, 120))
    img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(10 * S)))
    # rounded on its left only: a rect with all corners, then square off the right and bottom
    d.rounded_rectangle([x0 * S, y0 * S, (W + 30) * S, (H + 30) * S], radius=16 * S, fill=(26, 27, 33, 235),
                        outline=(255, 255, 255, 46), width=S)
    img.alpha_composite(layer)
    mark(img, x0 + w / 2, y0 + h / 2 + 0.11 * 18, 18, active)
    return (W, H)


def mark(img, cx, cy, r, active):
    """HudKata's mark: a visor, an arc over a window docked to its edge, and a chevron."""
    d = ImageDraw.Draw(img)
    ink = (255, 156, 40)  # orange, idle and in HUD mode alike (the owner, Dec 14)
    lw = max(2, int(r / 6))
    d.arc([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], start=200, end=340, fill=ink, width=lw * S)
    d.rounded_rectangle([(cx - r * 0.62) * S, (cy - r * 0.42) * S, (cx + r * 0.62) * S, (cy + r * 0.38) * S],
                        radius=3 * S, outline=ink, width=lw * S)
    d.line([((cx - r * 0.62) * S, (cy - r * 0.16) * S), ((cx + r * 0.62) * S, (cy - r * 0.16) * S)], fill=ink, width=lw * S)
    d.line([((cx - r * 0.3) * S, (cy + r * 0.78) * S), (cx * S, (cy + r * 0.55) * S), ((cx + r * 0.3) * S, (cy + r * 0.78) * S)],
           fill=ink, width=lw * S, joint="curve")


# HUD colors: the six of the LCARS palette the owner settled on (Dec 14), HUD n taking color (n - 1) mod 6
PALETTE = [(0x5F, 0x94, 0xD5), (0xE2, 0xB1, 0x49), (0x8E, 0xB4, 0xC8), (0x65, 0x80, 0x9E), (0xBC, 0x6D, 0x68),
           (0x71, 0x8D, 0xA8)]
NAVY = (0x19, 0x21, 0x37)  # HUD mode's HudKata window, and the sectors' names
APPS = ["T", "S", "N", "M", "C", "X", "F", "P", "K", "V", "R", "Z"]  # letters stand in for apps' icons
QUARTER, BAND, LEAST_ARC = 108, 64, 52  # as HudWindow: the quarter-disc, a ring's depth, a sector's least arc


IDS = "1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZ"  # R2.2: handed out in this order, colors following it


def label(n):
    """A HUD's id, by its place in IDS: 1 to 9, then 0, then A to Z."""
    return IDS[n - 1]


def rings(n):
    """How many HUDs each ring holds: as many as keep their sectors LEAST_ARC across at its middle."""
    out, k, left = [], 0, n
    while left > 0:
        fit = max(1, int(math.pi / 2 * (QUARTER + k * BAND + BAND / 2) / LEAST_ARC))
        out.append(min(fit, left))
        left -= out[-1]
        k += 1
    return out


def lcars(img, corner, n):
    """HUD mode's rings (the owner, Dec 14): quarter-circles from 12 to 9 o'clock round the corner,
    touching, each split evenly among its HUDs; each sector in its HUD's color, a 2-pixel black line
    between, the app's icon a little out from its middle, the name in navy on the inner edge nearest 9
    o'clock."""
    cx, cy = corner
    d = ImageDraw.Draw(img)
    counts = rings(n)
    hud = 0
    for k, count in enumerate(counts):
        r0, r1 = QUARTER + k * BAND, QUARTER + (k + 1) * BAND
        for j in range(count):
            a0 = math.pi / 2 + math.pi / 2 * j / count
            a1 = a0 + math.pi / 2 / count
            pts = [((cx + r1 * math.cos(a0 + (a1 - a0) * i / 40)) * S, (cy - r1 * math.sin(a0 + (a1 - a0) * i / 40)) * S) for i in range(41)]
            pts += [((cx + r0 * math.cos(a1 - (a1 - a0) * i / 40)) * S, (cy - r0 * math.sin(a1 - (a1 - a0) * i / 40)) * S) for i in range(41)]
            color = PALETTE[hud % len(PALETTE)]
            d.polygon(pts, fill=color, outline=(0, 0, 0), width=S // 2)
            rm, am = (r0 + r1) / 2, (a0 + a1) / 2
            # the icon's image 70% of the sector, 4 points out; macOS's icons draw the middle 824/1024 of it
            side = min(BAND * 0.7, (a1 - a0) * rm * 0.7) * 824 / 1024
            ix, iy = cx + (rm + 4) * math.cos(am), cy - (rm + 4) * math.sin(am)
            d.rounded_rectangle([(ix - side / 2) * S, (iy - side / 2) * S, (ix + side / 2) * S, (iy + side / 2) * S],
                                radius=side * 0.22 * S, fill=(255, 255, 255))
            d.text((ix * S, iy * S), APPS[hud % len(APPS)], font=font(int(side * 0.55), "Bold"), fill=NAVY, anchor="mm")
            rn = r0 + 10
            an = a1 - 9 / rn
            d.text(((cx + rn * math.cos(an)) * S, (cy - rn * math.sin(an)) * S), label(hud + 1), font=font(14, "Black"),
                   fill=NAVY, anchor="mm")
            hud += 1


def muted(c):
    """The color, darkened toward the night background."""
    return tuple(int(v * 0.38 + b * 0.62) for v, b in zip(c, (22, 24, 40))) + (240,)


def caption(img, text, low=False):
    d = ImageDraw.Draw(img)
    top = (H - DOCK_H - 60) if low else (MENU + 16)
    d.rounded_rectangle([20 * S, top * S, (20 + 12 + len(text) * 8.2) * S, (top + 30) * S], radius=8 * S,
                        fill=(0, 0, 0, 150))
    d.text((32 * S, (top + 15) * S), text, font=font(14, "Medium"), fill=(255, 255, 255), anchor="lm")


def save(img, name):
    img.resize((W, H), Image.LANCZOS).convert("RGB").save(OUT / name)
    crop = img.crop(((W - 560) * S, (H - 470) * S, W * S, H * S)).resize((560 * 2, 470 * 2), Image.LANCZOS)
    crop.convert("RGB").save(OUT / name.replace(".png", "-corner.png"))


def framed_hud():
    """A HUD slid in, docked to the top, in HudKata's frame: its edges and corners resize the window."""
    img = desktop()
    hud_window(img, False)
    x, y, w, h = 410, MENU, 620, 400
    d = ImageDraw.Draw(img)
    window(d, x, y, w, h, "Terminal — HUD 1", (24, 24, 28))
    d.text(((x + 20) * S, (y + 50) * S), "$ make check", font=font(13, "Medium"), fill=(120, 230, 120))
    color, pad, lw = PALETTE[0], 3, 3
    # the frame on the three sides away from the display's edge: one rounded outline, cut at that edge
    layer = Image.new("RGBA", img.size)
    ImageDraw.Draw(layer).rounded_rectangle([(x - pad) * S, (y - 40) * S, (x + w + pad) * S, (y + h + pad) * S],
                                            radius=14 * S, outline=color, width=lw * S)
    img.alpha_composite(layer.crop((0, y * S, W * S, H * S)), (0, y * S))
    # the round tab at the bottom right, under the window (6)
    round_tab(img, (x + w + pad - lw / 2, y + h + pad - lw / 2), (1, 1), color, 1, (x, y, x + w, y + h))
    caption(img, "4. A HUD slid in: framed on its three free sides; its round tab, its name, resizes it", low=True)
    return img



def round_tab(img, corner, out, color, number, window_box, r=19):
    """The frame's round tab (the owner, Dec 14): a circle, a bold border in the
    bright color, the muted fill, the number; 45 degrees out from the frame's corner, over the corner's
    curve so there's no gap, and behind the window: the bit of it over the window is cut away.
    `corner` is the frame line's square corner, `out` the diagonal away from the window (each part +1
    or -1), `window_box` the window (x0, y0, x1, y1), its corners rounded as window() draws them."""
    k = math.sqrt(0.5)
    radius = 14  # the frame line's corner
    cx, cy = corner[0] - out[0] * radius, corner[1] - out[1] * radius  # the corner curve's center
    mx, my = cx + out[0] * radius * k, cy + out[1] * radius * k  # the curve's midpoint
    tx, ty = mx + out[0] * r * 0.5 * k, my + out[1] * r * 0.5 * k  # the tab's center: half its radius out
    layer = Image.new("RGBA", img.size)
    d = ImageDraw.Draw(layer)
    d.ellipse([(tx - r) * S, (ty - r) * S, (tx + r) * S, (ty + r) * S], fill=color + (255,))
    inner = r - 4
    d.ellipse([(tx - inner) * S, (ty - inner) * S, (tx + inner) * S, (ty + inner) * S], fill=muted(color))
    d.text((tx * S, (ty - 1) * S), str(number), font=font(18, "Bold"), fill=color, anchor="mm")
    # the window cuts its corner out of the tab
    cut = Image.new("L", img.size, 0)
    ImageDraw.Draw(cut).rounded_rectangle([v * S for v in window_box], radius=11 * S, fill=255)
    alpha = layer.getchannel("A")
    layer.putalpha(Image.composite(Image.new("L", img.size, 0), alpha, cut))
    img.alpha_composite(layer)
    return tx, ty


def frame_tabs():
    """A HUD in its frame on each edge, the tab a round end at the far corner: top and left, bottom
    right; right, bottom left; bottom, top right."""
    pw, ph, gap, top = 560, 360, 28, 64
    w_img, h_img = pw * 2 + gap * 3, top + (ph + 54) * 2 + gap
    img = Image.new("RGBA", (w_img * S, h_img * S), (26, 30, 52, 255))
    d = ImageDraw.Draw(img)
    d.text((gap * S, 20 * S), "The frame's round tab, 45 degrees out from its corner",
           font=font(22, "Bold"), fill=(255, 255, 255))
    color, pad, lw, ww, wh = PALETTE[0], 3, 3, 300, 200
    cases = [("top", "Top: the bottom-right corner", (1, 1)), ("left", "Left: the bottom-right corner", (1, 1)),
             ("right", "Right: the bottom-left corner", (-1, 1)), ("bottom", "Bottom: the top-right corner", (1, -1))]
    for i, (edge, label, out) in enumerate(cases):
        ox, oy = gap + (i % 2) * (pw + gap), top + (i // 2) * (ph + 54 + gap)
        d = ImageDraw.Draw(img)
        d.text((ox * S, oy * S), label, font=font(16, "Medium"), fill=(220, 224, 240))
        oy += 30
        # the display: the panel; its edge the side the HUD docks to, drawn brighter
        d.rectangle([ox * S, oy * S, (ox + pw) * S, (oy + ph) * S], fill=(48, 56, 96, 255))
        edge_line = {"top": [ox, oy, ox + pw, oy + 3], "bottom": [ox, oy + ph - 3, ox + pw, oy + ph],
                     "left": [ox, oy, ox + 3, oy + ph], "right": [ox + pw - 3, oy, ox + pw, oy + ph]}[edge]
        d.rectangle([v * S for v in edge_line], fill=(150, 160, 200))
        x = ox + {"left": 0, "right": pw - ww}.get(edge, (pw - ww) / 2)
        y = oy + {"top": 0, "bottom": ph - wh}.get(edge, (ph - wh) / 2)
        window(d, x, y, ww, wh, "Terminal — HUD 1", (250, 250, 250))
        # the frame: one rounded outline `pad` out, open on the docked side (drawn past it, then cut)
        ext = {"top": (0, -40, 0, 0), "bottom": (0, 0, 0, 40), "left": (-40, 0, 0, 0), "right": (0, 0, 40, 0)}[edge]
        box = [x - pad + ext[0], y - pad + ext[1], x + ww + pad + ext[2], y + wh + pad + ext[3]]
        layer = Image.new("RGBA", img.size)
        ImageDraw.Draw(layer).rounded_rectangle([v * S for v in box], radius=14 * S, outline=color + (255,), width=lw * S)
        panel = (ox * S, oy * S, (ox + pw) * S, (oy + ph) * S)
        img.alpha_composite(layer.crop(panel), (ox * S, oy * S))
        d = ImageDraw.Draw(img)
        # the line's square corner at the tab's corner: its middle, `pad` out from the window
        corner = (x + ww + pad - lw / 2 if out[0] > 0 else x - pad + lw / 2,
                  y + wh + pad - lw / 2 if out[1] > 0 else y - pad + lw / 2)
        round_tab(img, corner, out, color, 1, (x, y, x + ww, y + wh))
    return img


def tab_closeup():
    """The tab at the top edge's corner, four times its size: the curve runs into its border, and the
    window cuts its corner out of it."""
    img = frame_tabs()
    # the top case's bottom-right corner: panel 0
    pw, gap, top, ww, wh = 560, 28, 64, 300, 200
    x = gap + (pw - ww) / 2
    y = top + 30
    cx, cy = x + ww + 3, y + wh + 3
    box = (int((cx - 60) * S), int((cy - 50) * S), int((cx + 40) * S), int((cy + 40) * S))
    return img.crop(box)


# The id picker (R10.6; the owner, Dec 17): a disc on the HUD's window, the digits in its navy core,
# the letters on two rings of 13.
CORE, DEPTH, GAP = 84, 46, 4  # the core's radius, a ring's depth, the navy between pieces
PILL, PITCH = 30, 40  # a digit's width, and from one digit's middle to the next's


def id_color(i):
    return PALETTE[IDS.index(i) % len(PALETTE)]


def id_picker(img, cx, cy, used, current):
    """The picker at (cx, cy): `used` the other HUDs' ids, dimmed; `current` the HUD's, lightened as at
    the top of its pulse."""
    def fill(i):
        c = id_color(i)
        if i == current:
            return tuple(int(v + (255 - v) * 0.45) for v in c) + (255,)
        return muted(c) if i in used else c + (255,)

    def ink(i):
        return (150, 156, 180) if i in used else NAVY

    outer = CORE + 2 * DEPTH + GAP
    sh = Image.new("RGBA", img.size)
    ImageDraw.Draw(sh).ellipse([(cx - outer - 6) * S, (cy - outer - 2) * S, (cx + outer + 6) * S, (cy + outer + 10) * S],
                               fill=(0, 0, 0, 150))
    img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(12 * S)))
    layer = Image.new("RGBA", img.size)
    d = ImageDraw.Draw(layer)
    d.ellipse([(cx - outer) * S, (cy - outer) * S, (cx + outer) * S, (cy + outer) * S], fill=NAVY + (250,))
    letters = iter(IDS[10:])
    for k in range(2):
        r0, r1 = CORE + k * DEPTH + GAP, CORE + (k + 1) * DEPTH
        span = 2 * math.pi / 13
        for j in range(13):
            ch = next(letters)
            a0 = math.pi / 2 - j * span - span / 2  # A's middle at 12 o'clock, then clockwise
            a1 = a0 + span
            ga = GAP / 2 / ((r0 + r1) / 2)
            b0, b1 = a0 + ga, a1 - ga
            pts = [((cx + r1 * math.cos(b0 + (b1 - b0) * i / 40)) * S, (cy - r1 * math.sin(b0 + (b1 - b0) * i / 40)) * S) for i in range(41)]
            pts += [((cx + r0 * math.cos(b1 - (b1 - b0) * i / 40)) * S, (cy - r0 * math.sin(b1 - (b1 - b0) * i / 40)) * S) for i in range(41)]
            d.polygon(pts, fill=fill(ch))
            am, rm = (a0 + a1) / 2, (r0 + r1) / 2
            d.text(((cx + rm * math.cos(am)) * S, (cy - rm * math.sin(am)) * S), ch, font=font(20, "Black"), fill=ink(ch), anchor="mm")
    h = 30
    for r, row in enumerate(["01", "234", "567", "89"]):
        y = cy + (r - 1.5) * (h + 4)
        for c, digit in enumerate(row):
            x = cx + (c - (len(row) - 1) / 2) * PITCH
            d.rounded_rectangle([(x - PILL / 2) * S, (y - h / 2) * S, (x + PILL / 2) * S, (y + h / 2) * S], radius=h / 2 * S,
                                fill=fill(digit))
            d.text((x * S, (y - 1) * S), digit, font=font(19, "Black"), fill=ink(digit), anchor="mm")
    img.alpha_composite(layer)


def picked_hud():
    """HUD 3 just bound to the top, its id picker open on it: 1, 2, S and T in use."""
    img = desktop()
    hud_window(img, False)
    x, y, w, h = 410, MENU, 620, 400
    d = ImageDraw.Draw(img)
    window(d, x, y, w, h, "Terminal — HUD 3", (24, 24, 28))
    d.text(((x + 20) * S, (y + 50) * S), "$ make check", font=font(13, "Medium"), fill=(120, 230, 120))
    color, pad, lw = id_color("3"), 3, 3
    layer = Image.new("RGBA", img.size)
    ImageDraw.Draw(layer).rounded_rectangle([(x - pad) * S, (y - 40) * S, (x + w + pad) * S, (y + h + pad) * S],
                                            radius=14 * S, outline=color, width=lw * S)
    img.alpha_composite(layer.crop((0, y * S, W * S, H * S)), (0, y * S))
    round_tab(img, (x + w + pad - lw / 2, y + h + pad - lw / 2), (1, 1), color, "3", (x, y, x + w, y + h))
    cx, cy = x + w / 2, y + h / 2
    id_picker(img, cx, cy, {"1", "2", "S", "T"}, "3")
    caption(img, "7. Cmd, Cmd, Up: HUD 3 bound, its id picker on it; 3 pulsing, 1, 2, S and T in use", low=True)
    r = CORE + 2 * DEPTH + 20
    closeup = img.crop([int(v * S) for v in (cx - r, cy - r, cx + r, cy + r)]).resize((r * 4, r * 4), Image.LANCZOS)
    return img, closeup


img = desktop()
hud_window(img, False)
caption(img, "1. Idle: the HUD window, HudKata's mark, in the right-most display's corner")
save(img, "1-idle.png")

img = desktop()
c = hud_window(img, True)
lcars(img, c, 4)
caption(img, "2. Cmd, Cmd: the HUD window a navy quarter-disc; four HUDs on its ring, LCARS-style")
save(img, "2-active-4.png")

img = desktop()
c = hud_window(img, True)
lcars(img, c, 12)
caption(img, "3. Twelve HUDs: 1 to 9, then 0, A, B; each ring full, the rest on the next one out")
save(img, "3-active-12.png")

save(framed_hud(), "4-framed.png")
print("wrote", sorted(p.name for p in OUT.glob("*.png")))
frame_tabs().resize(((560 * 2 + 28 * 3), (64 + (360 + 54) * 2 + 28)), Image.LANCZOS).convert("RGB").save(OUT / "6-frame-tab.png")
tab_closeup().convert("RGB").save(OUT / "6-frame-tab-closeup.png")
img, closeup = picked_hud()
img.resize((W, H), Image.LANCZOS).convert("RGB").save(OUT / "7-id-picker.png")
closeup.convert("RGB").save(OUT / "7-id-picker-closeup.png")
