# dmgbuild's settings for the app's .dmg (package.sh): the window dmg_art.py draws, its items where
# the background expects them. dmgbuild writes the window's layout (Finder's .DS_Store), background
# and the disk's icon itself, without Finder, so it works on CI's Macs with no screen.
import os

stage = defines["stage"]
app = defines["app"]  # the bundle's name: "HudKata Next.app"
files = [os.path.join(stage, n) for n in (app, "Fix Mac won't open.txt", "LICENSE.txt")]
symlinks = {"Applications": "/Applications"}
icon = defines["icns"]
background = defines["background"]
format = "UDZO"
filesystem = "HFS+"
# the background is 640 x 492 (dmg_art.py: the design's 440 and room for Finder's bars); the window
# is that and its title bar
window_rect = ((200, 120), (640, 522))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
icon_size = 112
text_size = 13
# the item centers dmg_art.py's background is drawn around
icon_locations = {
    app: (160, 160),
    "Applications": (480, 160),
    "Fix Mac won't open.txt": (250, 322),
    "LICENSE.txt": (390, 322),
}
