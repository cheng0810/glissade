<p align="right">
    <strong>EN</strong> | <a href="comparison.zh-TW.md">繁</a>
</p>

# Performance comparison

How long five players take from starting the program until a film is on the screen, and until it moves. Lower is better. All numbers are medians, measured on 2026-12-30 with the released ZIP of Glissade 1.1.0.

- [1080p](#1080p)
- [4K](#4k)
- [What to know about the numbers](#what-to-know-about-the-numbers)
- [Test method](#test-method)

## 1080p

A 1080p60 H.264 film, eight launches each.

| Player and version | First picture | Playing | Memory | ZIP |
| --- | ---: | ---: | ---: | ---: |
| **Glissade 1.1.0** | **116 ms** | **507 ms** | 219 MB | 53.2 MB |
| Glissade 1.0.0 | 533 ms | 638 ms | 247 MB | 53.2 MB |
| [VLC](https://www.videolan.org/vlc/) 3.0.24 | 573 ms | 573 ms | 189 MB | 82.8 MB |
| Windows Media Player 11.2610.16.0 | 709 ms | 709 ms | 206 MB | Built in |
| [mpv.net](https://github.com/mpvnet-player/mpv.net) 7.1.2.0 | 789 ms | 789 ms | 291 MB | 114.2 MB |
| [MPC-HC](https://github.com/clsid2/mpc-hc) 2.8.7 | 1092 ms | 1092 ms | **120 MB** | **29.8 MB** |

The fastest and the slowest of the eight launches:

| Player | First picture | Playing |
| --- | ---: | ---: |
| Glissade 1.1.0 | 103–137 ms | 468–594 ms |
| Glissade 1.0.0 | 513–544 ms | 623–656 ms |
| VLC | 550–611 ms | 550–611 ms |
| Windows Media Player | 694–815 ms | 694–815 ms |
| mpv.net | 759–884 ms | 759–884 ms |
| MPC-HC | 975–1176 ms | 989–1176 ms |

## 4K

A 4K30 HEVC film, five launches each.

| Player | First picture | Playing | Memory |
| --- | ---: | ---: | ---: |
| **Glissade 1.1.0** | **176 ms** | 681 ms | 349 MB |
| Glissade 1.0.0 | 542 ms | 691 ms | 352 MB |
| VLC | 570 ms | **598 ms** | 350 MB |
| mpv.net | 864 ms | 864 ms | 635 MB |
| MPC-HC | 1015 ms | 1031 ms | **190 MB** |

| Fastest and slowest | First picture | Playing |
| --- | ---: | ---: |
| Glissade 1.1.0 | 169–178 ms | 660–692 ms |
| Glissade 1.0.0 | 516–591 ms | 648–716 ms |
| VLC | 553–576 ms | 579–603 ms |
| mpv.net | 835–888 ms | 835–888 ms |
| MPC-HC | 958–1076 ms | 981–1097 ms |

- **VLC** makes its window larger than the screen for this film, so the script moved it back. It was measured in turn with Glissade 1.1.0 in a run of its own, where Glissade took 164 ms and 661 ms.
- **Windows Media Player** is missing. In an earlier run it showed nothing usable, probably because the HEVC extension of Windows is not installed here.

## What to know about the numbers

- **The first picture stands still.** Glissade shows it while the player still loads. The film then moves about 0.4 seconds later at 1080p, and about 0.5 seconds later at 4K. The other players show the film when it already plays, or almost.
- **At 4K, VLC plays sooner.** Its film moved about 0.06 seconds before the one in Glissade. Glissade 1.1.0 shows the first picture much earlier than 1.0.0, but starts playing 4K at about the same time.
- **Not every film has an early picture.** It needs an SDR film and a window that was open before. A 4K film that goes on from the middle has none either.
- **Ordinary 1080p films start on the processor.** On NVIDIA cards and computers with at least six logical processors, Glissade decodes H.264 up to 1920 × 1200 and 60 frames per second without the graphics card, which starts sooner. This took about 0.25–0.45 of one processor core more here. **Start playing sooner** in the picture settings turns it off.
- **VLC has an option that helps it.** With `--no-qt-video-autoresize`, which keeps its window from changing its size, VLC took 533 ms and 548 ms at 1080p. The tables use the defaults of every player.
- **One computer was tested.** Other graphics cards, a first launch after Windows starts, other formats and playing itself were not compared.

## Test method

- **System:** Ryzen 5 5600X, 32 GB of memory, GeForce RTX 4070, NVMe SSD, Windows 10 22H2, 2560 × 1440 screen at 125% scaling and 170 Hz.
- **Films:** both have silent sound and were already in Windows' cache. Every picture carries its own number, as black and white fields between two colored ones.
- **Timing:** a script starts the player and reads a band across the middle of the real screen, over and over. The first number it finds is the first picture, and the film plays once another number than 0 shows. Players whose first number was not 0 were already playing when their picture came.
- **Launches:** all players in turn, in random order. The first launch of each is left out. None failed.
- **Quiet computer:** each launch waited until nothing was being built or tested and the processor was nearly idle.
- **Settings:** each player keeps its defaults, with folders of its own. The question about updates was turned off in MPC-HC and Glissade, whose launches did not share a window, and the one about privacy in VLC. Glissade 1.1.0, VLC, MPC-HC and mpv.net are the portable ZIPs, and Glissade 1.0.0 is the installed edition.
- **Windows Media Player** is opened through its app interface, and its window is raised so that nothing covers it.
- **Memory** is the working set of all the processes of the player after 2.6 seconds, or 3.5 seconds at 4K, in millions of bytes like the sizes of the ZIP files.
