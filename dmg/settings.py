# Window layout for dmgbuild. Positions match dmg/background.swift.
stage = defines["stage"]
files = [stage + "/Backlight.app", stage + "/Read me first.txt"]
symlinks = {"Applications": "/Applications"}
icon = "app/Resources/AppIcon.icns"
background = stage + "/background.png"
format = "ULMO"
# The 480 point picture plus the title bar.
window_rect = ((240, 200), (660, 512))
default_view = "icon-view"
show_toolbar = show_sidebar = show_status_bar = show_pathbar = show_tab_view = False
icon_size = 96
text_size = 13
icon_locations = {
    "Backlight.app": (180, 142),
    "Applications": (480, 142),
    "Read me first.txt": (112, 320),
}
# Not the app: the tag this adds breaks its signature.
hide_extensions = ["Read me first.txt"]
