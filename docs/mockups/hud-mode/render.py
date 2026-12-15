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
TAB_W, TAB_H = 64, 96


def hud_window(img, active):
    """HudKata's own mark on a tab flush with the display's corner; active, orange and 20% larger."""
    k = 1.2 if active else 1.0
    w, h = TAB_W * k, TAB_H * k
    x0, y0 = W - w, H - h
    layer = Image.new("RGBA", img.size)
    d = ImageDraw.Draw(layer)
    # shadow
    sh = Image.new("RGBA", img.size)
    ImageDraw.Draw(sh).rounded_rectangle([(x0 - 6) * S, (y0 - 4) * S, W * S, H * S], radius=18 * S, fill=(0, 0, 0, 120))
    img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(10 * S)))
    fill = (255, 140, 26, 255) if active else (26, 27, 33, 235)
    edge = (255, 196, 120, 255) if active else (255, 255, 255, 46)
    # rounded on its left only: a rect with all corners, then square off the right and bottom
    d.rounded_rectangle([x0 * S, y0 * S, (W + 30) * S, (H + 30) * S], radius=16 * S, fill=fill, outline=edge, width=S)
    img.alpha_composite(layer)
    mark(img, x0 + w / 2, y0 + h / 2 - 4 * k, 21 * k, active)
    return (x0 + w / 2, y0 + h / 2 - 4 * k)


def mark(img, cx, cy, r, active):
    """HudKata's mark: a visor, an arc over a window docked to its edge, and a chevron."""
    d = ImageDraw.Draw(img)
    ink = (255, 255, 255) if active else (255, 156, 40)
    lw = max(2, int(r / 6))
    d.arc([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], start=200, end=340, fill=ink, width=lw * S)
    d.rounded_rectangle([(cx - r * 0.62) * S, (cy - r * 0.42) * S, (cx + r * 0.62) * S, (cy + r * 0.38) * S],
                        radius=3 * S, outline=ink, width=lw * S)
    d.line([((cx - r * 0.62) * S, (cy - r * 0.16) * S), ((cx + r * 0.62) * S, (cy - r * 0.16) * S)], fill=ink, width=lw * S)
    d.line([((cx - r * 0.3) * S, (cy + r * 0.78) * S), (cx * S, (cy + r * 0.55) * S), ((cx + r * 0.3) * S, (cy + r * 0.78) * S)],
           fill=ink, width=lw * S, joint="curve")


PALETTE = [(48, 125, 246), (52, 199, 89), (175, 82, 222), (255, 59, 48), (0, 186, 199), (255, 204, 0),
           (88, 86, 214), (255, 45, 85), (162, 132, 94), (100, 210, 255), (191, 90, 242), (48, 209, 88)]
APPS = ["T", "S", "N", "M", "C", "X", "F", "P", "K", "V", "R", "Z"]


def outer_radius(r1, half, size, reach):
    """The outer arc's radius: the smallest at which a drop there, `half` (radians) from the inner drops
    either side, keeps its round end 4 points and its taper 2 points clear of them. As HudWindow's."""
    rim = size + 2
    alpha = math.acos(size / reach)
    neighbors = [(r1 * math.cos(half), r1 * math.sin(half)), (r1 * math.cos(half), -r1 * math.sin(half))]
    r2 = r1 + rim
    while r2 < r1 + 400:
        tip = (r2 - reach, 0)
        clear = all(math.hypot(nx - r2, ny) >= rim * 2 + 4 for nx, ny in neighbors)
        for side in (1, -1):
            if not clear:
                break
            touch = (r2 - size * math.cos(alpha), side * size * math.sin(alpha))
            for k in range(25):
                t = k / 24
                px, py = tip[0] + (touch[0] - tip[0]) * t, tip[1] + (touch[1] - tip[1]) * t
                if any(math.hypot(nx - px, ny - py) < rim + 4 for nx, ny in neighbors):
                    clear = False
                    break
        if clear:
            return r2
        r2 += 1
    return r2


def layout(n, size, dock_top=None):
    """Where the drops go round the HUD window (angle, radius), as HudWindow.layout: up to 4 on one arc,
    12 to 9 o'clock; 5 to 9, 4 inner and the rest outer, each outer tip in a gap of the inner arc."""
    reach, rim = size * 2.35, size + 2
    lo = math.radians(92)
    clear_of_window = reach + 76 + 4

    def inner(step):
        return max(clear_of_window, (rim * 2 + 4) / (2 * math.sin(step / 2)) if step > 0 else 0)

    def spots(hi):
        if n <= 4:
            step = (hi - lo) / (n - 1) if n > 1 else 0
            r = inner(step)
            return [(lo + step * i if n > 1 else (lo + hi) / 2, r) for i in range(n)]
        part = (hi - lo) / 4
        r1 = inner(part)
        r2 = outer_radius(r1, part / 2, size, reach)
        m = n - 4
        slots = [2] if m == 1 else [round(i * 4 / (m - 1)) for i in range(m)]
        return [(lo + part * (i + 0.5), r1) for i in range(4)] + [(lo + part * k, r2) for k in slots]

    hi = math.radians(178)
    placed = spots(hi)
    if dock_top is not None:
        lowest = dock_top + size + 8
        while hi > lo + math.radians(20) and min(r * math.sin(a) for a, r in placed) < lowest:
            hi -= math.radians(1)
            placed = spots(hi)
    return placed


def drops(img, center, n):
    """The HUDs as teardrops round the HUD window, 12 to 9 o'clock (the owner, Dec 14): up to 4 on one
    arc; 5 to 9, 4 on an inner arc and the rest outer, their tips in its gaps; close to the HUD window,
    and above the Dock, which draws over them."""
    cx, cy = center
    size = 28
    dock_x1 = (W + 760) // 2  # the Dock's right end (desktop())
    dock_top = cy - (H - DOCK_H - 6)  # its top, in points above the HUD window's center
    placed = layout(n, size)
    if cx - max(r for _, r in placed) - size < dock_x1:  # the drops reach over the Dock
        placed = layout(n, size, dock_top)
    for i, (a, r) in enumerate(placed):
        px, py = cx + r * math.cos(a), cy - r * math.sin(a)
        teardrop(img, (px, py), (cx, cy), size, PALETTE[i % len(PALETTE)], i + 1, APPS[i % len(APPS)])


def drop_outline(px, py, phi, size, reach):
    """A teardrop's outline: a circle of `size` round (px, py), drawn out to a point `reach` away toward
    `phi`, the sides tangent to the circle, so the curve runs smooth into the point."""
    tip = (px + math.cos(phi) * reach, py + math.sin(phi) * reach)
    alpha = math.acos(size / reach)  # where the tangents from the tip touch the circle
    pts = [tip]
    steps = 240
    for i in range(steps + 1):
        t = phi + alpha + (2 * math.pi - 2 * alpha) * i / steps
        pts.append((px + math.cos(t) * size, py + math.sin(t) * size))
    return [(x * S, y * S) for x, y in pts]


def muted(c):
    """The color, darkened toward the night background."""
    return tuple(int(v * 0.38 + b * 0.62) for v, b in zip(c, (22, 24, 40))) + (240,)


def teardrop(img, at, toward, size, color, number, app, scale=1.0):
    """A HUD's teardrop (the owner, Dec 14): its number in the tapered end, toward the HUD window; its
    app's icon, larger, filling the round end."""
    px, py = at
    tx, ty = toward
    phi = math.atan2(ty - py, tx - px)  # direction to the HUD window
    size *= scale
    reach, border = size * 2.35, 4 * scale  # a longer taper, to hold the number
    layer = Image.new("RGBA", img.size)
    ImageDraw.Draw(layer).polygon(drop_outline(px, py, phi, size, reach), fill=(0, 0, 0, 120))
    img.alpha_composite(layer.filter(ImageFilter.GaussianBlur(6 * S * scale)), (0, int(3 * S * scale)))
    d = ImageDraw.Draw(img)
    # a thick bright border: the bright drop, and the muted one inside it
    d.polygon(drop_outline(px, py, phi, size, reach), fill=color + (255,))
    inner = size - border
    d.polygon(drop_outline(px, py, phi, inner, reach - border * reach / size * 1.15), fill=muted(color))
    # the number, in the bright color, upright, in the taper
    nx, ny = px + math.cos(phi) * size * 1.29, py + math.sin(phi) * size * 1.29
    d.text((nx * S, ny * S), str(number), font=font(int(16 * scale), "Bold"), fill=color, anchor="mm")
    # the app's icon, large, filling the round end (the letters stand in for icons)
    isz = size * 1.15
    ix, iy = px - isz / 2, py - isz / 2
    d.rounded_rectangle([ix * S, iy * S, (ix + isz) * S, (iy + isz) * S], radius=isz * 0.22 * S, fill=(255, 255, 255, 240))
    d.text((px * S, py * S), app, font=font(int(20 * scale), "Bold"), fill=color, anchor="mm")


def teardrop_before(img, at, toward, size, color, number, app, scale=1.0):
    """The teardrop as built until now (Dec 13's mockup): the number above a small icon, both in the
    round end."""
    px, py = at
    tx, ty = toward
    phi = math.atan2(ty - py, tx - px)
    size *= scale
    reach, border = size * 1.8, 4 * scale
    layer = Image.new("RGBA", img.size)
    ImageDraw.Draw(layer).polygon(drop_outline(px, py, phi, size, reach), fill=(0, 0, 0, 120))
    img.alpha_composite(layer.filter(ImageFilter.GaussianBlur(6 * S * scale)), (0, int(3 * S * scale)))
    d = ImageDraw.Draw(img)
    d.polygon(drop_outline(px, py, phi, size, reach), fill=color + (255,))
    inner = size - border
    d.polygon(drop_outline(px, py, phi, inner, reach - border * reach / size * 1.15), fill=muted(color))
    d.text((px * S, (py - 8 * scale) * S), str(number), font=font(int(18 * scale), "Bold"), fill=color, anchor="mm")
    isz = 18 * scale
    ix, iy = px - 9 * scale, py + 3 * scale
    d.rounded_rectangle([ix * S, iy * S, (ix + isz) * S, (iy + isz) * S], radius=5 * scale * S, fill=(255, 255, 255, 240))
    d.text(((ix + isz / 2) * S, (iy + isz / 2) * S), app, font=font(int(11 * scale), "Bold"), fill=color, anchor="mm")


def compare():
    """Before and after, one HUD's teardrop at three times its size, at three angles of the fan."""
    w, h = 1200, 640
    img = Image.new("RGBA", (w * S, h * S), (34, 40, 72, 255))
    d = ImageDraw.Draw(img)
    d.text((40 * S, 30 * S), "Before", font=font(26, "Bold"), fill=(255, 255, 255))
    d.text((40 * S, 330 * S), "After: the number in the taper, a larger icon in the round end", font=font(26, "Bold"),
           fill=(255, 255, 255))
    for row, draw in enumerate([teardrop_before, teardrop]):
        for k, deg in enumerate([100, 135, 170]):  # the fan's angles: up, diagonal, left of the HUD window
            a = math.radians(deg)
            cx, cy = 260 + k * 340, 160 + row * 300
            hub = (cx - math.cos(a) * 400, cy + math.sin(a) * 400)
            draw(img, (cx, cy), hub, 28, PALETTE[k], k + 1, APPS[k], scale=2.4)
    return img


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
    orange, pad, lw = (255, 140, 26), 3, 3
    # the frame on the three sides away from the display's edge: one rounded outline, cut at that edge
    layer = Image.new("RGBA", img.size)
    ImageDraw.Draw(layer).rounded_rectangle([(x - pad) * S, (y - 40) * S, (x + w + pad) * S, (y + h + pad) * S],
                                            radius=14 * S, outline=orange, width=lw * S)
    img.alpha_composite(layer.crop((0, y * S, W * S, H * S)), (0, y * S))
    d = ImageDraw.Draw(img)
    # the resize tab: half height, hanging from the bottom right, with the HUD's number
    tw, th = 46, 20
    tx0, ty0 = x + w + pad - tw, y + h + pad - lw / 2
    d.rounded_rectangle([tx0 * S, ty0 * S, (tx0 + tw) * S, (ty0 + th) * S], radius=8 * S, fill=orange)
    d.rectangle([tx0 * S, ty0 * S, (tx0 + tw) * S, (ty0 + 8) * S], fill=orange)
    d.text(((tx0 + tw / 2 - 5) * S, (ty0 + th / 2 + 1) * S), "1", font=font(13, "Bold"), fill=(255, 255, 255), anchor="mm")
    for i in range(3):  # grip lines: it resizes
        gx = tx0 + tw - 14 + i * 3.5
        d.line([(gx * S, (ty0 + th - 6) * S), ((gx + 4) * S, (ty0 + 5) * S)], fill=(255, 225, 190), width=S)
    caption(img, "4. A HUD slid in: framed on its three free sides; the tab at the bottom right, its number, resizes it", low=True)
    return img



def round_tab(img, corner, out, color, number, window_box, r=19):
    """The frame's tab as a teardrop's round end (the owner, Dec 14): a circle, a bold border in the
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
    d.text((gap * S, 20 * S), "The frame's tab as a teardrop's round end, 45 degrees out from its corner",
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


img = desktop()
hud_window(img, False)
caption(img, "1. Idle: the HUD window, HudKata's mark, in the right-most display's corner")
save(img, "1-idle.png")

img = desktop()
c = hud_window(img, True)
drops(img, c, 4)
caption(img, "2. Cmd, Cmd: orange, 20% larger; four HUDs pop out as teardrops (number and app)")
save(img, "2-active-4.png")

img = desktop()
c = hud_window(img, True)
drops(img, c, 9)
caption(img, "3. Nine HUDs, the most there can be: four inner, five outer with their tips in the gaps")
save(img, "3-active-9.png")

save(framed_hud(), "4-framed.png")
compare().resize((1200, 640), Image.LANCZOS).convert("RGB").save(OUT / "5-teardrop-before-after.png")
print("wrote", sorted(p.name for p in OUT.glob("*.png")))
frame_tabs().resize(((560 * 2 + 28 * 3), (64 + (360 + 54) * 2 + 28)), Image.LANCZOS).convert("RGB").save(OUT / "6-frame-tab.png")
tab_closeup().convert("RGB").save(OUT / "6-frame-tab-closeup.png")
