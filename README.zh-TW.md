<p align="right">
    <a href="README.md">EN</a> | <strong>繁</strong>
</p>

<div align="center">
    <img src="assets/icons/app-512.png" width="120" height="120" alt="Glissade 圖示">
    <h1>Glissade 流光</h1>
</div>

<p align="center">
    <em>開得快、不擋畫面的 Windows 影片播放器。</em>
</p>

<p align="center">
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=e5e9f0" alt="Windows 10 x64"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/mpv-%E5%85%A7%E5%BB%BA-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/mpv-%E5%85%A7%E5%BB%BA-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="內建 mpv"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Rust-Slint-4c566a?style=flat&amp;labelColor=3b4252&amp;logo=rust&amp;logoColor=eceff4"><img src="https://img.shields.io/badge/Rust-Slint-d8dee9?style=flat&amp;labelColor=e5e9f0&amp;logo=rust&amp;logoColor=2e3440" alt="使用 Rust 與 Slint 開發"></picture>
    <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/%E6%8E%88%E6%AC%8A-GPL--3.0-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/%E6%8E%88%E6%AC%8A-GPL--3.0-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="授權：GPL-3.0-only"></picture></a>
</p>

<p align="center">
    <strong>內部測試中，尚未推出可下載的版本。</strong>
</p>

<p align="center">
    <img src="assets/readme/player.zh.webp" alt="Glissade 正在播放夕陽下的山間湖泊，時間軸上方顯示後面章節的預覽圖">
</p>

<table align="center">
    <tr>
        <td align="center" width="33%"><h3>0.35 秒</h3>看到第一個畫面<br><sub><a href="docs/development.md#launch-time">1080p 影片，從啟動程式算起</a></sub></td>
        <td align="center" width="33%"><h3>玻璃</h3>質感的控制列<br><sub>不用時收起，字幕自動讓位</sub></td>
        <td align="center" width="33%"><h3>0</h3>廣告、帳號與追蹤<br><sub>免費且開放原始碼</sub></td>
    </tr>
</table>

Glissade 是一款開源的 Windows 影片播放器，以啟動速度和沉靜的玻璃質感為設計重點，由 mpv 負責播放。它與相片瀏覽器 [Glint 微光](https://github.com/cheng0810/glint)屬於同一系列。

## 功能

- **快速啟動**：播放器還在載入時，就先顯示影片的第一個畫面。
- **畫面不受遮擋**：視窗模式下，控制列位於影片下方。全螢幕時，控制列從底部以玻璃質感浮現，閒置 1.2 秒後收起，字幕也會自動上移讓位。
- **格式支援**：MKV、MP4、WebM、MOV、AVI、WMV 等格式，無須另外安裝解碼器；mpv 支援時會使用硬體解碼。
- **繼續看**：開始畫面列出最近兩部未看完的影片，每部影片都從上次停下的地方繼續。
- **時間軸與章節**：游標所在位置會顯示預覽圖、時間與章節，另有附圖的章節清單。
- **字幕**：自動載入影片旁或 `Subs` 資料夾裡的字幕，也可拖進視窗或從選單選擇。大小、延遲、字型與顏色都能調整，也能同時顯示兩種語言。
- **重複一段**：先重複現在這句台詞，沒有字幕時為 10 秒。兩端可在控制列或時間軸上調整。
- **逐格播放**：從右鍵選單打開，用來找出準確的瞬間。
- **播放清單**：顯示同資料夾的影片，播完自動接下一部。可拖曳調整順序，或加入其他影片。
- **迷你視窗**：依影片比例縮成小視窗，保持在所有視窗的最上層。
- **畫面與聲音**：比例、縮放與旋轉會依影片分別記住，另有播放速度、截圖與聲音的夜間模式。
- **Windows 整合**：支援多媒體鍵，播放時螢幕不會關閉。所有影片共用一個視窗，並記住視窗位置與音量。
- **隱私**：沒有廣告、帳號或追蹤。只有檢查新版本時會連線，可在設定中關閉。
- **語言**：繁體中文、英文。

## 畫面

**全螢幕的控制列與字幕**

![控制列從畫面底部以玻璃質感浮現，字幕同時上移](assets/readme/controls.zh.webp)

玻璃後方就是模糊後的影片畫面，畫質設為「省電」時則不使用玻璃效果。此處的動態經過放慢。

**章節**

![海岸岩石的畫面，右側玻璃面板列出六個章節與各自的圖片](assets/readme/chapters.zh.webp)

**播放清單**

![薰衣草田的畫面，右側玻璃面板列出五部影片與各自的觀看進度](assets/readme/playlist.zh.webp)

**開始畫面**

![黃昏天空上的玻璃卡片，可開啟影片，或繼續看兩部未看完的影片](assets/readme/start.zh.webp)

## 安裝

> [!NOTE]
> 目前尚未推出任何版本。在那之前，請[從原始碼建置](#從原始碼建置)。

系統需求：Windows 10 x64。正式推出時會提供兩種套件：

| 套件 | 使用方式 |
| --- | --- |
| **安裝版** `setup.exe` | 執行安裝程式，不需要系統管理員權限。不會變更預設的影片播放器，可從 Glissade 設定的「一般」前往 Windows 設定指定。 |
| **免安裝版** `portable.zip` | 完整解壓縮後執行 `glissade.exe`，並保留旁邊的 `mpv` 資料夾。 |

安裝版可直接更新，免安裝版則會開啟下載頁面。套件沒有數位簽章，Windows 可能會顯示警告。本文件對應 0.3.1 版。0.2.9 版以前的名稱為 Glide。

## 鍵盤快速鍵

| 按鍵 | 功能 |
| --- | --- |
| `Space` | 播放或暫停 |
| `←` `→` | 倒退或快轉 10 秒；按住 `→` 以兩倍速播放 |
| `↑` `↓`、滑鼠滾輪 | 音量 |
| `M` | 靜音 |
| `,` `.` | 上一格、下一格 |
| `Page Up` `Page Down` | 上一部、下一部 |
| `F` `F11`、按兩下畫面 | 全螢幕；按 `Esc` 離開 |
| `P` | 切換迷你視窗 |
| `L` | 播放清單 |
| `R` | 重複一段，再按結束 |
| `S` | 截圖 |
| `T` | 視窗置頂 |
| `Tab`、`Enter` | 移到下一個按鈕、按下按鈕 |
| `Ctrl+O` | 開啟檔案 |
| `Ctrl+,` | 設定 |

播放、音量、全螢幕、截圖與視窗的按鍵可在設定中變更。其他功能可從右鍵選單開啟。

## 目前限制

- HDR 影片以 SDR 顯示。
- 時間軸的預覽圖取自最近的關鍵影格，可能相差幾秒。
- 已燒錄在畫面中的字幕，以及 ASS 字幕中指定位置的文字，不會上移。

## 從原始碼建置

Glissade 使用 Rust 與 Slint 開發。完成[開發環境設定](docs/development.md)後，執行：

```powershell
.\fetch-mpv.ps1
.\build.cmd
.\target\release\glissade.exe "C:\Videos\film.mkv"
```

另請參閱[設計](docs/design.md)與[打包](docs/packaging.md)。

## 授權

Copyright (C) 2026 cheng0810。Glissade 採用 [GNU 通用公共授權條款第 3 版（僅限此版本）](LICENSE)（`GPL-3.0-only`），mpv 與其他相依套件保留各自的授權。截圖中的風景[由 AI 產生](assets/readme/README.md)。
