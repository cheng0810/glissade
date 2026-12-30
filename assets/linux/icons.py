"""Makes glissade-icons.ttf. Windows has the icons in its own font, which Linux may not use.

Takes fonts/FluentSystemIcons-Regular.ttf and .json of github.com/microsoft/fluentui-system-icons
at commit acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331:
uv run --with fonttools icons.py FluentSystemIcons-Regular.ttf FluentSystemIcons-Regular.json glissade-icons.ttf
"""
import json, sys
from fontTools import subset
from fontTools.ttLib import TTFont

# What ui/ asks of Segoe MDL2 Assets, and the icon of Fluent UI System Icons for it.
ICONS = {
    0xE70D: "chevron_down", 0xE70E: "chevron_up", 0xE711: "dismiss", 0xE713: "settings",
    0xE718: "pin", 0xE722: "camera", 0xE73E: "checkmark", 0xE73F: "full_screen_minimize",
    0xE740: "full_screen_maximize", 0xE74F: "speaker_mute", 0xE767: "speaker_2", 0xE768: "play",
    0xE769: "pause", 0xE76C: "chevron_right", 0xE7F0: "closed_caption", 0xE7F4: "desktop",
    0xE892: "previous", 0xE893: "next", 0xE8A7: "picture_in_picture", 0xE8BB: "dismiss",
    0xE8D6: "music_note_2", 0xE8EE: "arrow_repeat_all", 0xE8FD: "text_bullet_list_ltr",
    0xEC4A: "top_speed",
}
source, names, target = sys.argv[1:]
codes = json.load(open(names))
font = TTFont(source)
glyphs = font.getBestCmap()
cmap = {code: glyphs[codes[f"ic_fluent_{name}_20_regular"]] for code, name in ICONS.items()}
options = subset.Options(layout_features=[], name_IDs=[0, 13, 14], notdef_outline=False, hinting=False)
cut = subset.Subsetter(options)
cut.populate(glyphs=set(cmap.values()))
cut.subset(font)
for table in font["cmap"].tables:
    table.cmap = dict(cmap) if table.isUnicode() else {}
name = font["name"]
for number, text in ((1, "Glissade Icons"), (2, "Regular"), (4, "Glissade Icons"), (6, "GlissadeIcons")):
    name.setName(text, number, 3, 1, 0x409)
font.save(target)
