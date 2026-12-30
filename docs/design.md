# Design

How Glissade looks, and why. Read this before changing anything in `ui/`.

## Shared rules

Glint, a photo viewer, and Glissade, a video player, are one series and both follow this section. A pull request only needs to change one of the two repositories. The maintainer keeps the other in step.

### Principles

- Both programs are translucent glass around one photo or film. Glint is the light of morning, Glissade the light of dusk.
- Shapes, sizes and behavior are shared. Colors come from the icon of each program.
- Let the layout explain. Add no secondary labels or descriptions that the layout already makes clear.
- Nothing may make the photo or film smaller, delay opening it, or need an extra click for something that took one before.

### What color means

| Look | Meaning | Where |
| --- | --- | --- |
| Gray (`hover`, `pressed`) | The pointer is here | Everything that can be clicked |
| One soft color (`selected`) | This is chosen | Strips, tabs, sorting, tools, toggled buttons |
| One clear color (`value`) | This was set to a value, or has the keyboard | Sliders, keyboard outline |
| Gradient | The light of the icon | The switch, the main button and the timeline of Glissade, nothing else |

### States

- **Normal:** a button on glass shows only its icon or words, without background, border or shadow.
- **Pointer over it:** `hover`. **Held down:** `pressed`. Both fade within 120 ms.
- **Selected:** `selected` with `selected-text`. Under the pointer it deepens to `selected-hover` and never loses its color.
- **Disabled:** 36% opacity, with no reaction to the pointer.
- **Keyboard:** a 2 px ring in `value` with a 2 px gap around the control, on buttons and sliders only after Tab, and on a text field whenever it is typed in.

### Shapes

| Element | Shape |
| --- | --- |
| Bars, strips, switches, messages, tooltips, buttons | Capsule: the radius is half the height |
| Panels and dialogs | 24 to 26 px radius |
| Menus | 22 px radius, rows 12 px |

### Components

- **Toolbar:** one glass capsule. Bars in the same row have the same height.
- **Strip:** for two or three choices, and for tabs. A `track` capsule in which the chosen part has the `selected` color.
- **Switch:** for on and off, 46 × 24 px. The bead moves from x 6 to x 27 px and grows from 10 to 14 px in 180 ms, ease-out, and the light fades in with it. Each program draws its own light.
- **Slider:** a 4 px track and a white 16 px knob. The `value` color runs from the zero point to the knob, so a slider at zero has no color. A zero in the middle has a small mark. Beside it are a rounded number field that can be typed in and, once it was changed, a reset icon without background.
- **Main button:** at most one in a view, for the most likely action. Its gradient runs towards gold on the right, with dark words. When the pointer arrives, its colors flow from left to right through one mirrored cycle and end as they began, in about 2.5 s. It does not repeat while the pointer stays, and it does not move when animations are off in Windows.
- **Other buttons of a dialog:** a `quiet` background without border or shadow. Words that discard something are in `danger`.
- **Menu:** every row has an icon, its words, and its shortcut in `text-faint` on the right.
- **Settings:** a panel in the upper right corner that does not dim what is behind it. Every change applies at once. A cross, `Esc` or `Ctrl+,` closes it. There is no Done button.
- **Dialog:** in the middle over a dimmed window, only when an answer is needed before going on.
- **Message:** a 44 px capsule with its words on the left and at most one action on the right in `action`. It leaves by itself.
- **Tooltip:** a 28 px capsule after the pointer rests for 0.4 s, with the shortcut behind the words in `text-faint`. Above the control where there is room, otherwise below. Every button without visible words has one.

### Do not

- Use white, or a color of its own, for something that is selected.
- Let the pointer look like a selection.
- Give buttons on glass their own background, border or shadow, or put a circle inside a circle.
- Add a gradient or glow anywhere else.
- Move anything by itself. Movement answers the pointer or a change.
- Put words on a color with less than 4.5:1 contrast.

## Glissade

### Colors

| Name | Value |
| --- | --- |
| Glass | `DarkGlass`, blurred video under a dark tint |
| `text` | `#eef3fb` |
| `text-faint` | `#aeb9cc` |
| `hover` | `#ffffff1a` |
| `pressed` | `#ffffff33` |
| `selected` | `#a98bdc68` |
| `selected-hover` | `#a98bdc88` |
| `selected-text` | `#ffffff` |
| `value` | `#b79be8` |
| `action` | `#ffc08a` |
| `news` | `#ffcf86`, only for a newer version |
| `track` | `#ffffff14` |
| Main button | `105deg, #b583ec 0%, #ff9482 50%, #ffcf86 100%`, words `#2a1b3e` |

**Switch:** a trail of light, `90deg, #a25cf0 0%, #ff8a70 50%, #ffcf86 100%`, that widens towards the bead, `#ffe59a` with a `#ffb46ecc` glow. This is the existing switch.

### Fonts

Latin letters and digits are in Segoe UI, Chinese is in Microsoft JhengHei UI. Windows chooses for what neither has, and for Chinese where JhengHei is not installed. Icons are from Segoe MDL2 Assets. Linux has none of them: Latin is in Inter, which comes with Glissade, and Chinese in Noto Sans CJK TC. Subtitles there use the same two at first.

### Sizes

Buttons in the control bar are 44 px high. Menu rows are 36 px high, and lower where the window has no room.

### Only in Glissade

- **Timeline:** keeps its own light, from purple over coral to gold, and its glow. It is not a normal slider.
- **Start screen:** a card with the main button and one line about the other ways to open a video. What could not be opened is said above the button.
- **Continue watching:** the thin bar below each unfinished film keeps its gradient, `90deg, #ff8a70 0%, #ffe59a 100%`. Like the timeline, it shows how far the film was seen. It is the one exception to the shared rule on gradients. Under the pointer, or with the keyboard, a button to take the film out shows in place of the time.
- **Total time:** a press shows the time left in its place, with a minus sign. Its width stays, so nothing beside it moves. Under the pointer it is a capsule of 28 px, lower than the buttons.
- **Previous and next video:** unfold beside the play button under the pointer. While a part repeats and the bar has no room for that, they unfold over the time, so that the marks A and B stay.
- **Play and pause:** the large symbol stays in the middle of the video. The shared rules for messages do not apply to it.
- **Messages** and the small cards for volume and seeking are at the upper right, because subtitles are at the bottom.
- **A newer version:** its message comes once for every version, never over a full-screen film, stays for 10 seconds and has a small cross. Until it is installed a 7 px dot in `news` stays at the upper right of the gear, which comes and goes with the bar. The first entry of the right-click menu and the first row of the settings, above the tabs, carry the same dot and lead to the update.
- **Playlist:** a panel on the right, 360 px wide. Its button is in the bar while the list has more than one film. It comes and goes only when the pointer is off the row, so that no button moves away under it.
- **Mini window:** no title bar and no bar. At rest a 3 px line in the colors of the timeline is all that lies on the video. Its buttons are on dark discs, `#0b1220a6`.
- **Chapters:** the current chapter uses `selected`, and its picture has a `value` border.
