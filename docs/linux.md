# Linux

What the Linux edition does differently, and why. Everything else follows the shared rules in [Design](design.md) and the [guide](guide.md). A difference that is not listed here is a defect.

## Shared rules for Linux

Glint and Glissade both follow this section, word for word the same. It adds to the shared rules in `design.md` and never repeats them.

### Reading the shared rules

- Where they say Windows, the desktop is meant: its language, its animations, its default programs, its dialogs.
- Nothing visible names Windows. A button that opens the settings of Windows does the thing itself, or is not there.
- Shapes, sizes, colors, words, keys and the order of settings are the same. The desktop's own theme changes nothing.

### Different on purpose

| Shared rule | On Linux | Why |
| --- | --- | --- |
| Segoe UI and Microsoft JhengHei UI, neither packaged | Inter, which is packaged, and Noto Sans CJK TC, which is not. The same two on a picture | Linux has neither, and the fonts of Windows may not be given away |
| Segoe MDL2 Assets | A font of its own with the same icons, under the same name | The same |
| The system chooses for characters that are missing | Noto Sans CJK TC is asked first, where it is installed, and then the system chooses | An English desktop would take the Japanese ones |

### Technique

- What the desktop is asked may take its time, so it is asked on a thread and the window never waits.
- The place of the window can only be kept under X11. Under Wayland itself, only its size and whether it is maximized.
- Settings are in `$XDG_CONFIG_HOME`, or `~/.config` without it, and everything is installed for one user, without root.
- A missing service of the desktop never stops the program. Only what was asked for says that it failed, and why.

## Only in Glissade

- It is an X11 program. Wayland desktops run it through Xwayland.
- The fonts to choose for subtitles are 黑體, 明體, 楷體 and Noto Sans. Those of Windows are not there.
- 預設播放器 has 設為預設 in place of 開啟 Windows 設定, and says 已設為預設 afterwards.
- Two presses on the title bar within 0.4 seconds maximize the window, whatever the desktop is set to.

## Not done yet

These should follow the shared rules and do not. Each one leaves this list when it does.

| Shared rule | What happens |
| --- | --- |
| A newer version is downloaded and installed | Its page opens in the browser. Installing comes with the first packages |
| No animations when the system has them off | Only the setting of GNOME is asked |
| An error says what happened and why | 設為預設 and the page of a newer version fail without a word |
| Opening is not delayed | No picture before OpenGL is ready |

## When main is merged

1. Merge `main` into `feat/linux-port`, never the other way round before Linux is released.
2. Go through what changed in the shared rules, and update the tables above. The shared rules for Linux change in both programs.
3. Run the unit tests, `desktop_test.py` and `drag_test.py`. The window tests of `build.cmd gui-test` run on Windows only so far.
