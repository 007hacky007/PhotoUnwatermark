# dmgbuild settings for the PhotoUnwatermark DMG. Run through scripts/build-dmg.sh:
#   dmgbuild -s tools/dmg/settings.py -D app=<path to .app> -D background=<background.tiff> \
#       "PhotoUnwatermark" <out.dmg>
# `defines` is injected by dmgbuild. Icon positions are icon centres in background points and
# must match the empty slots drawn in background.html.
import os.path

application = defines["app"]  # noqa: F821
appname = os.path.basename(application)

format = "UDZO"
filesystem = "HFS+"

files = [application]
symlinks = {"Applications": "/Applications"}
icon = os.path.join(application, "Contents", "Resources", "icon.icns")

background = defines["background"]  # noqa: F821
# The Finder takes this as the whole window, title bar included (checked with
# CGWindowListCopyWindowInfo: 660x420 came out as a 660x420 frame), so add the title bar
# height (28 pt on macOS 12-15) to show all 420 points of the background below it.
window_rect = ((200, 120), (660, 420 + 28))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
include_icon_view_settings = True

icon_size = 128
text_size = 13
arrange_by = None
icon_locations = {
    appname: (165, 200),
    "Applications": (495, 200),
}
