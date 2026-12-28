"""A mockup of HudKata's rolodex (R10.7): the prefix, then TAB, shows every HUD as a card, turned in 3D
and stacked in depth, six at a time, as Windows' 3D Alt+Tab does, over a darkened backdrop.

Its geometry is the core's own (crates/core/src/rolodex.rs: the box, the eye, the slots, the turn, the
id's tab, round as a HUD's own), drawn here with Pillow's perspective transform. Draws at 2x and
scales down for smooth edges. Writes rolodex.png (HUD 1 selected; and a closeup of its card, rolodex-closeup.png) and
rolodex-rolled.png (rolled on to HUD 2, an icon's card) beside this script, or into the folder given.
"""
import math
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent
S = 2  # supersampling
W, H = 1440, 900  # a 14-inch MacBook's display, in points
MENU = 30
FONT = "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf"

# The core's numbers (crates/core/src/rolodex.rs)
SHOWN = 6
TURN = math.radians(28)  # the right side away
BACKDROP = 0.55
ASPECT = 0.625
WIDE, TALL = 0.40, 0.45
EYE = 2.2
FRONT = (0.30, 0.20, 0.0)
STEP = (-0.28, -0.13, 0.55)
TAB, TAB_GAP = 0.12, 0.025
# A HUD's own tab (crates/core/src/frame.rs, R4.9): 38 across, its circle inset 2, its border 4, the id
# 16 bold; the rolodex's is the same, larger
TAB_ACROSS, TAB_INSET, TAB_BORDER, TAB_TEXT = 38.0, 2.0, 4.0, 16.0
PINNED = {"1"}  # HUD 1 is pinned: its tab's colors flipped

# HUD colors (R2.2) and the HUD look
PALETTE = [(0x5F, 0x94, 0xD5), (0xE2, 0xB1, 0x49), (0x8E, 0xB4, 0xC8), (0x65, 0x80, 0x9E), (0xBC, 0x6D, 0x68),
           (0x71, 0x8D, 0xA8)]
NAVY = (0x19, 0x21, 0x37)
ORANGE = (255, 140, 26)


def font(size, weight="Bold"):
    f = ImageFont.truetype(FONT, int(size * S))
    try:
        f.set_variation_by_name(weight)
    except Exception:
        pass
    return f


class Stage:
    """The core's Stage: the box's width, and the center the world is seen from."""

    def __init__(self, frame):
        x, y, w, h = frame
        self.width = min(w * WIDE, h * TALL / ASPECT)
        mid = (x + w / 2, y + h / 2)
        self.center = mid
        bx, by, bw, bh = self.bounds()
        self.center = (mid[0] - (bx + bw / 2 - mid[0]), mid[1] - (by + bh / 2 - mid[1]))

    def height(self):
        return self.width * ASPECT

    def eye(self):
        return EYE * self.width

    def pose(self, slot):
        return tuple((FRONT[i] + STEP[i] * slot) * self.width for i in range(3))

    def fitted(self, size):
        bw, bh = self.width, self.height()
        if size:
            k = min(bw / size[0], bh / size[1])
            w, h = size[0] * k, size[1] * k
        else:
            w, h = bw, bh
        return (-w / 2, bh / 2 - h, w, h)

    def project(self, pose, u, v):
        x = pose[0] + u * math.cos(TURN)
        y = pose[1] + v
        z = pose[2] + u * math.sin(TURN)
        k = self.eye() / (self.eye() + z)
        return (self.center[0] + x * k, self.center[1] + y * k)

    def quad(self, pose, r):
        x, y, w, h = r
        return [self.project(pose, x, y), self.project(pose, x + w, y), self.project(pose, x + w, y + h),
                self.project(pose, x, y + h)]

    def label(self, pose, r):
        x, y = self.project(pose, r[0], r[1] + r[3])
        side = TAB * self.width
        return (x - TAB_GAP * self.width - side, y - side, side, side)

    def bounds(self):
        full = self.fitted(None)
        pts = []
        for slot in (0, SHOWN - 1):
            pts += self.quad(self.pose(slot), full)
        lx, ly, _, _ = self.label(self.pose(0), full)
        pts.append((lx, ly))
        xs, ys = [p[0] for p in pts], [p[1] for p in pts]
        return (min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys))


def solve(a, b):
    """Gaussian elimination: x with a x = b."""
    n = len(b)
    m = [row[:] + [b[i]] for i, row in enumerate(a)]
    for c in range(n):
        p = max(range(c, n), key=lambda r: abs(m[r][c]))
        m[c], m[p] = m[p], m[c]
        for r in range(n):
            if r != c:
                f = m[r][c] / m[c][c]
                m[r] = [m[r][k] - f * m[c][k] for k in range(n + 1)]
    return [m[i][n] / m[i][i] for i in range(n)]


def perspective(dst, src):
    """Pillow's PERSPECTIVE coefficients: each output point in dst to its source point in src."""
    a, b = [], []
    for (x, y), (u, v) in zip(dst, src):
        a.append([x, y, 1, 0, 0, 0, -u * x, -u * y]); b.append(u)
        a.append([0, 0, 0, x, y, 1, -v * x, -v * y]); b.append(v)
    return solve(a, b)


def desktop():
    img = Image.new("RGBA", (W * S, H * S))
    d = ImageDraw.Draw(img)
    for y in range(H * S):  # a dusk wallpaper
        t = y / (H * S)
        d.line([(0, y), (W * S, y)], fill=(int(28 + 40 * t), int(34 + 30 * t), int(64 + 40 * t), 255))
    d.rectangle([0, 0, W * S, MENU * S], fill=(236, 236, 240, 235))
    d.text((18 * S, 6 * S), "  Finder   File   Edit   View   Go   Window   Help", font=font(13, "Medium"), fill=(30, 30, 30))
    d.text(((W - 150) * S, 6 * S), "Mon Dec 22  6:30 PM", font=font(13, "Medium"), fill=(30, 30, 30))
    # the windows of the desktop, under the backdrop
    for (x, y, w, h) in [(90, 120, 520, 360), (840, 180, 500, 400)]:
        d.rounded_rectangle([x * S, y * S, (x + w) * S, (y + h) * S], radius=11 * S, fill=(150, 154, 168))
        d.rounded_rectangle([x * S, y * S, (x + w) * S, (y + 30) * S], radius=11 * S, fill=(176, 178, 188))
    return img


def window(title, w, h, body, draw_body):
    """A sample window's picture, w by h points: a title bar and its content."""
    img = Image.new("RGBA", (w * S, h * S))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, w * S - 1, h * S - 1], radius=10 * S, fill=body)
    d.rounded_rectangle([0, 0, w * S - 1, 30 * S], radius=10 * S, fill=(232, 232, 236))
    d.rectangle([0, 18 * S, w * S - 1, 30 * S], fill=(232, 232, 236))
    for i, c in enumerate([(255, 95, 87), (254, 188, 46), (40, 200, 64)]):
        cx, cy = 16 + i * 20, 15
        d.ellipse([(cx - 6) * S, (cy - 6) * S, (cx + 6) * S, (cy + 6) * S], fill=c)
    d.text((w / 2 * S, 15 * S), title, font=font(13, "Medium"), fill=(60, 60, 60), anchor="mm")
    draw_body(d, w, h)
    return img


def terminal(d, w, h):
    lines = ["$ cargo test --workspace", "   Compiling hudkata-core v0.0.0", "    Finished test [unoptimized]",
             "     Running unittests src/lib.rs", "test result: ok. 163 passed; 0 failed", "$ git status",
             "On branch rolodex", "nothing to commit, working tree clean", "$ _"]
    for i, t in enumerate(lines):
        d.text((16 * S, (44 + i * 22) * S), t, font=font(14, "Medium"), fill=(120, 230, 120) if t.startswith("$") else (210, 210, 210))


def notes(d, w, h):
    d.text((24 * S, 48 * S), "Ideas", font=font(22, "Bold"), fill=(40, 40, 40))
    for i in range(9):
        d.rounded_rectangle([24 * S, (90 + i * 26) * S, (w - 40 - (i % 3) * 80) * S, (100 + i * 26) * S], radius=4 * S, fill=(210, 210, 216))


def browser(d, w, h):
    d.rectangle([0, 30 * S, w * S, 64 * S], fill=(244, 244, 246))
    d.rounded_rectangle([90 * S, 38 * S, (w - 90) * S, 56 * S], radius=9 * S, fill=(255, 255, 255), outline=(200, 200, 205))
    d.text((104 * S, 47 * S), "github.com/MojoKata/HudKata", font=font(11, "Medium"), fill=(90, 90, 90), anchor="lm")
    d.rectangle([0, 64 * S, w * S, 140 * S], fill=(36, 41, 47))
    d.text((24 * S, 102 * S), "HudKata", font=font(26, "Bold"), fill=(255, 255, 255), anchor="lm")
    for i in range(7):
        d.rounded_rectangle([24 * S, (164 + i * 30) * S, (w - 60 - (i % 2) * 120) * S, (176 + i * 30) * S], radius=4 * S, fill=(220, 222, 228))


def mail(d, w, h):
    d.rectangle([0, 30 * S, 170 * S, h * S], fill=(236, 238, 244))
    for i in range(8):
        y = 40 + i * 44
        d.rectangle([170 * S, y * S, w * S, (y + 43) * S], fill=(255, 255, 255) if i else (210, 226, 252))
        d.text((184 * S, (y + 12) * S), ["Don", "CI", "Mojo", "Ops", "Kata", "Don", "CI", "Mojo"][i], font=font(12, "Bold"), fill=(40, 40, 40), anchor="lm")
        d.rounded_rectangle([184 * S, (y + 24) * S, (w - 40) * S, (y + 32) * S], radius=3 * S, fill=(214, 214, 220))
    for i in range(6):
        d.rounded_rectangle([20 * S, (52 + i * 28) * S, 140 * S, (62 + i * 28) * S], radius=3 * S, fill=(200, 204, 214))


def calendar(d, w, h):
    for r in range(5):
        for c in range(7):
            x, y = 14 + c * (w - 28) / 7, 50 + r * (h - 64) / 5
            d.rectangle([x * S, y * S, (x + (w - 28) / 7 - 4) * S, (y + (h - 64) / 5 - 4) * S], fill=(246, 246, 250))
            d.text(((x + 6) * S, (y + 4) * S), str(r * 7 + c + 1), font=font(11, "Medium"), fill=(110, 110, 120))
    for (c, r, col) in [(1, 1, (95, 148, 213)), (3, 2, (226, 177, 73)), (5, 3, (188, 109, 104))]:
        x, y = 14 + c * (w - 28) / 7, 50 + r * (h - 64) / 5
        d.rounded_rectangle([(x + 4) * S, (y + 24) * S, (x + (w - 28) / 7 - 8) * S, (y + 40) * S], radius=4 * S, fill=col)


def icon_card(size, color, hud):
    """A HUD whose window has gone: its app's icon, large, on a navy card bordered in the HUD's color."""
    w, h = size
    img = Image.new("RGBA", (int(w * S), int(h * S)))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, w * S - 1, h * S - 1], radius=12 * S, fill=NAVY + (255,),
                        outline=PALETTE[IDS.index(hud) % 6], width=3 * S)
    side = min(w, h) * 0.5
    x, y = (w - side) / 2, (h - side) / 2
    d.rounded_rectangle([x * S, y * S, (x + side) * S, (y + side) * S], radius=side * 0.22 * S, fill=color)
    # a note, white: its head, its stem and its flag
    cx, cy, k = x + side * 0.44, y + side * 0.68, side / 100
    d.ellipse([(cx - 13 * k) * S, (cy - 10 * k) * S, (cx + 13 * k) * S, (cy + 10 * k) * S], fill=(255, 255, 255))
    d.rectangle([(cx + 9 * k) * S, (cy - 48 * k) * S, (cx + 14 * k) * S, cy * S], fill=(255, 255, 255))
    d.polygon([((cx + 14 * k) * S, (cy - 48 * k) * S), ((cx + 34 * k) * S, (cy - 34 * k) * S),
               ((cx + 34 * k) * S, (cy - 24 * k) * S), ((cx + 14 * k) * S, (cy - 36 * k) * S)], fill=(255, 255, 255))
    return img


def draw_card(img, stage, slot, card, alpha=1.0):
    picture, size = card
    r = stage.fitted(size)
    pose = stage.pose(slot)
    q = stage.quad(pose, r)
    pw, ph = picture.size
    dst = [(x * S, y * S) for x, y in q]
    coeffs = perspective(dst, [(0, 0), (pw, 0), (pw, ph), (0, ph)])
    warped = picture.transform(img.size, Image.PERSPECTIVE, coeffs, Image.BICUBIC)
    if alpha < 1:
        warped.putalpha(warped.getchannel("A").point(lambda a: int(a * alpha)))
    img.alpha_composite(warped)
    return pose, r


def muted(c):
    """A HUD's color darkened toward the night: its tab's fill (crates/linux/src/draw.rs)."""
    return tuple(int(v * 0.38 + b * 0.62) for v, b in zip(c, (22, 24, 40))) + (240,)


def id_tab(img, stage, pose, r, hud):
    """The selected card's HUD id, left of its picture, on its bottom: the HUD's own tab (R4.9), larger:
    a circle in its muted color, bordered in its bright one, the id bright; flipped while pinned."""
    x, y, w, _ = stage.label(pose, r)
    k = w / TAB_ACROSS
    bright = PALETTE[(IDS.index(hud)) % 6]
    fill, ink = (bright, muted(bright)) if hud in PINNED else (muted(bright), bright)
    # The border centered on the circle: the ellipse's box out by half of it, its outline all of it.
    inset, border = TAB_INSET * k, TAB_BORDER * k
    out = inset - border / 2
    tab = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(tab)
    d.ellipse([(x + out) * S, (y + out) * S, (x + w - out) * S, (y + w - out) * S], fill=fill,
              outline=bright, width=round(border * S))
    d.text(((x + w / 2) * S, (y + w / 2) * S), hud, font=font(TAB_TEXT * k, "Bold"), fill=ink, anchor="mm")
    img.alpha_composite(tab)


IDS = "1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZ"


def rolodex(selected, text):
    """The rolodex over the desktop, card `selected` in front, a caption saying what it shows."""
    img = desktop()
    shade = Image.new("RGBA", img.size, (0, 0, 0, int(255 * BACKDROP)))
    img.alpha_composite(shade)
    stage = Stage((0, 0, W, H))
    cards = [
        ("1", (window("Terminal — zsh", 720, 460, (24, 24, 28), terminal), (720, 460))),
        ("2", (icon_card((stage.width, stage.height()), (250, 60, 90), "2"), None)),
        ("3", (window("Notes — Ideas", 520, 420, (252, 252, 250), notes), (520, 420))),
        ("4", (window("HudKata — GitHub", 900, 560, (255, 255, 255), browser), (900, 560))),
        ("5", (window("Mail — Inbox", 760, 400, (255, 255, 255), mail), (760, 400))),
        ("6", (window("Calendar — December", 640, 480, (255, 255, 255), calendar), (640, 480))),
    ]
    front = None
    for slot in reversed(range(SHOWN)):
        hud, card = cards[(selected + slot) % len(cards)]
        pose, r = draw_card(img, stage, slot, card)
        if slot == 0:
            front = (pose, r, hud)
    id_tab(img, stage, *front)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([20 * S, (MENU + 16) * S, (20 + 12 + len(text) * 7.4) * S, (MENU + 46) * S], radius=8 * S, fill=(0, 0, 0, 150))
    d.text((32 * S, (MENU + 31) * S), text, font=font(14, "Medium"), fill=(255, 255, 255), anchor="lm")
    return img, stage, front


img, stage, (pose, r, hud) = rolodex(0, "1. Ctrl, Ctrl, then TAB: every HUD a card, in id order, six at a time; HUD 1, pinned, selected, in front")
img.resize((W, H), Image.LANCZOS).convert("RGB").save(OUT / "rolodex.png")
x, y, w, h = stage.label(pose, r)
q = stage.quad(pose, r)
box = (int((x - 30) * S), int((min(p[1] for p in q) - 30) * S), int((max(p[0] for p in q) + 30) * S), int((y + h + 40) * S))
img.crop(box).convert("RGB").save(OUT / "rolodex-closeup.png")
img, _, _ = rolodex(1, "2. Down (or TAB) rolls on: HUD 2, its window gone, shows its app's icon; Enter slides in the one in front")
img.resize((W, H), Image.LANCZOS).convert("RGB").save(OUT / "rolodex-rolled.png")
print("wrote", sorted(p.name for p in OUT.glob("*.png")))
