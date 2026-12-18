# dmgbuild settings for the Soundcrate disk image: the app on the left, a link to
# Applications on the right, over the picture from scripts/make-installer-art.py.
# scripts/mac-dmg.sh passes the paths with -D app=... -D background=... -D icon=...
import os.path

app = defines["app"]  # noqa: F821 (dmgbuild provides `defines`)
background = defines["background"]  # noqa: F821
icon = defines.get("icon") or None  # noqa: F821

format = "UDZO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}

# The picture is 640 x 420; the extra height is for the Finder's title bar.
window_rect = ((200, 120), (640, 452))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
icon_size = 112
text_size = 13
# Must match the icon centres in scripts/make-installer-art.py.
icon_locations = {
    os.path.basename(app): (170, 225),
    "Applications": (470, 225),
}
