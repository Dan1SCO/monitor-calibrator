# PushFPS 4.5.9: ways to feed it something other than the capture card

Read-only study. Nothing was started, clicked or changed. Paths are under
`C:\Users\Will\AppData\Local\Programs\PushFPS` (call it `PF`). The UI is the QML in `PF\qml\Veyra\`; its strings are
Chinese in the source (the app shows English because of the `en` catalog, `PF\i18n\catalog.json`). I give the
Chinese label and my translation. `PushFPS.exe` has no source code, so claims taken from it are "exe string"
(found with `rg -a`) and carry no line number.

## Answer first

- Ranked by usefulness for a test box (ghosting and colour checks):
  1. **Video file** (mp4, mkv, mov, webm, png and more). Cleanest and repeatable. Same engine as capture.
  2. **Screen capture** (window or whole monitor) showing the test page in a browser (Argyll `dispread -dweb`).
     Works, but one extra copy of the picture, 8-bit SDR.
  3. **Frame Input API** (shared memory from another app). Only if an app that speaks it exists. None known.
  4. A still image opens as a source (`image` kind), but frame generation on a still is meaningless.
- PS5, PC (Sunshine) and Xbox streaming need the other device; they are not useful for test patches.
- **Automation without clicking is limited.** There is no `--open FILE` or `--source` switch that I could find.
  Two real routes: the saved `lastSource` + `autoResume` (starts the last source at launch, proven in the log for
  `capture`), and the `--pref key=value` and `--page`/`--dialog` switches, which are meant for screenshots.
  Details and what I could not prove are in section 8.
- Whether the Colour page, LUT, NR, VFG and HUD lock run **exactly** like capture cannot be proven from files.
  What can be shown: they are the same engine settings, and no QML gate ties them to the capture-card kind.
  Section 6 lists every place that does gate by source kind.

## 1. The source list on Home

`PF\qml\Veyra\HomePage.qml` lines 447-454 define six cards besides the capture card (my translation of the labels):

| Card (Chinese) | Meaning | act | Opens |
|---|---|---|---|
| 打开视频 | Open video (subtitle "MP4 · MKV · 图片" = MP4, MKV, image; line 177) | `file` | `veyra.openFileDialog()` (line 524) |
| 屏幕捕获 | Screen capture ("窗口或显示器", window or monitor; line 183) | `screen` | `openScreenCaptureDialog()` (528) |
| PS5 串流 | PS5 streaming | `ps5` | `openPs5Dialog()` (525) |
| PC 串流 | PC streaming (Sunshine/Moonlight) | `moonlight` | `openMoonlightDialog()` (526) |
| Xbox 串流 | Xbox streaming | `xbox` | `openXboxDialog()` (527) |
| 其他应用 | Other apps (Frame Input API) | `frameinput` | `navigate("frameinput")` (529) |

Also `Ctrl+O` opens the file dialog (`Main.qml:1179`), and `openNetworkDialog` exists (a URL, section 4).
Dropping files on the window works: `Main.qml:619-624` calls `veyra.openDroppedUrls(drop.urls)`.

Note on names: the file `PcSourceDialog.qml` you named is **not** window or monitor capture. It is the Moonlight/Sunshine
dialog ("PC 串流", key `moonlight`, `PcSourceDialog.qml:6-12`). Window and monitor capture is `ScreenSourceDialog.qml`
(title 屏幕捕获, key `screen`, lines 6-12).

## 2. PC source = screen capture (ScreenSourceDialog.qml)

What it is: "把一个窗口或整块显示器作为片源" = use one window or a whole monitor as the source (line 12).

- **Target type**: 窗口 (window) or 显示器 (monitor), `screen-kind` (lines 45-53). Target picked from a list
  (`screen-target`, 66-72), refreshed with 刷新.
- **API**: window capture is **Windows Graphics Capture (WGC) only**; monitor capture can be **WGC or DXGI**
  (`采集方式`, lines 96-104; hint line 97: "DXGI is the monitor compatibility mode, no mouse pointer; capturing a monitor
  shows no yellow border, and PushFPS itself does not appear in the capture").
  Exe strings confirm both: `IsBorderRequired` ("capture border: off") and `DuplicateOutput1` (DXGI).
- **Frame-rate cap** (帧率上限, lines 107-116): 跟随 (follow), 30, 60, 120, 144, 240. The red hint (line 108) says
  if DLSS5 (NR) is on, set 60 to reduce the work.
- Mouse pointer on/off (WGC only, 118-126), crop in source pixels (128-144), draggable crop preview (146-157),
  fit/fill (158-167).
- **Game mode** (游戏模式, lines 77-92): PushFPS goes fullscreen on that monitor and passes keyboard/mouse through.
  For a test pattern leave it **off**. The Watch page forces it off (`WatchPage.qml:60`).
- **Colour handling**: this dialog has **no** colour space or range option. The only colour options are in the
  capture-card dialog (`CaptureSourceDialog.qml:615-654`: input colour space auto / HDR PQ / HDR HLG / SDR 709,
  input range auto / limited / full, "convert to SDR display"). I found **no** statement of the pixel format of
  screen capture (RGB full range 8-bit, or HDR/FP16) in QML, README or docs. A "scRGB / floating point" string exists in
  the catalog (a UI label, not a statement about capture). HDR screen capture is **unknown**; `display-query` in
  the log says the 480 Hz MSI is `hdr=off` (`logs\pushfps-qml.log:33`), so the capture is SDR in practice here.
- **Browser black?** README line 960: if a browser window captures black, turn off hardware acceleration;
  copy-protected streams stay black.
- **Cross-GPU warning** and **other virtual desktop** warnings: lines 28-62. Both monitors are on the one RTX 5070 Ti
  (log lines 14-18 list one real adapter), so no cross-GPU copy is expected.
- Own-monitor trap: the Watch page says for a whole screen "PushFPS 请放在另一块屏幕上" = put PushFPS on
  another screen (`WatchPage.qml:159`). Capturing the monitor PushFPS presents on makes a loop (in DXGI mode README/dialog
  say PushFPS is excluded from the capture, line 97, which I cannot verify).

Steps (UI): Home > 屏幕捕获 card > pick 类型 窗口 or 显示器 > pick 捕获目标 > leave 游戏模式 off > 采集方式 (monitor only)
WGC or DXGI > 帧率上限 60 > 开始捕获 ("start capture", `ScreenSourceDialog.qml:16, 18-21`).
Alternatively Watch page (视频播放模式): 1. choose 窗口 or 整个屏幕, pick target, 开始播放 (`WatchPage.qml:136-175`).

Test-box idea (not run): put the test web page (`dispread -dweb`) in a browser on the ROG (DISPLAY2), capture that
window or monitor, and show the output fullscreen on the MSI (DISPLAY1, where the colorimeter sits).
Caveat: the colorimeter must read the MSI, so the patches must reach it through PushFPS, not from a browser on it.

## 3. Video playback mode (the "watch" page, WatchPage.qml)

Opened by the play button in the top bar (README line 953). Page id `watch`, title 视频播放模式 (`Main.qml:125`,
`WatchPage.qml:4`).

Choices in step 1, `watch-kind` (`WatchPage.qml:136-142`): 窗口 window, 整个屏幕 whole screen, 视频文件 video file, 其他应用
other app (Frame Input). Step 2 switches (lines 192-266): 更流畅 (frame generation, 2 to 4x), 更清晰 (super resolution),
AI 画面增强 (NR), SDR 转 HDR (video-hdr). Then 录制 recording, compare clips, instant replay. A button 专业模式
(Professional mode, line 274) jumps to the full controls: "按 F11 全屏观看。更多设置在专业模式里" = F11 fullscreen, more
settings are in Professional mode (line 270).

The file header (`WatchPage.qml:4-9`) states: "Every switch is an existing engine setting (the same ones as
Professional mode)". That is the best evidence that frame generation / NR / SR are the same code path as capture.

- **Files and containers**: the Open dialog filter (exe string) is
  `*.mp4 *.mkv *.mov *.avi *.webm *.ts *.m2ts *.jpg *.jpeg *.png *.bmp *.webp` (title "打开视频或图片" = open video or image).
  A second filter for adding to the playlist is longer: adds `*.mts *.m4v *.wmv *.mpg *.mpeg *.vob *.flv *.ogv *.asf *.3gp`.
  Dolby Vision profiles 5, 7, 8, 10 are converted for the screen (README line 963). RTP/UDP and HTTP/HTTPS/RTSP streams
  open from a URL box (`NetworkSourceDialog.qml:10-25`, 播放地址), optional live timeshift 1/2/5 min (lines 41-50).
- **Codecs**: bundled FFmpeg (`avcodec`/`swscale`/`swresample` DLLs present; `licenses\FFMPEG-COPYRIGHT.txt`), dav1d for AV1
  (`licenses\DAV1D-COPYRIGHT.txt`). The decoder choice is in Settings > 播放: 自动 (hardware first, falls back),
  强制硬解 (hardware only, error if it cannot), 软解 (software) (`SettingsPage.qml:586-590`). Exact codec list: not
  determined. An exe string says a forced hardware decode can fail on a file with "this file cannot be opened with hardware".
- **Frame rate handling**: `ensureVideoCadence()` (`WatchPage.qml:46-54`) sets duplicate removal (`contentRate`) to
  **auto (1)** when frame generation is on and it was 0, so that a 30 fps video in a 60 Hz capture is not interpolated between identical
  frames. Our preferences file already has `"contentRate": 1` (`qml-preferences.v1.json:14`). Whether a file is decoded at its
  own frame rate and frame generation gets the true 30 or 24 fps directly: **not determined** (decoder not readable).
- **Frame generation, AI enhancement, SR**: same engine settings (header above). A comment at `WatchPage.qml:35-37` says SR
  on a card without the NVIDIA upscalers needed a fix; availability is asked per effect via
  `Support.available(veyra, id)` (`EffectSupport.js:1-12`), which takes an effect id, **not** the source kind.
  So availability is the card's, not the source's. Good sign for "identical", not a proof.
- **Colour page and LUT**: `ColourPanel` (sections include `LUT`, `ColourPanel.qml:27`) is a Professional-mode block
  (`ProPage.qml:2477-2481`, `api: veyra`) with no `sourceKind` or `hasSource` condition around it
  (grep of `ColourPanel.qml` finds none). Not proven that it runs on a file, but nothing in QML stops it.
- **HUD lock**: `list-fg-hudlock` row (`ProPage.qml:2169-2175`) is shown when `!veyra.presentationOwned`. No source condition.
  The detection dialog needs any source (`PushHudDialog.qml:98-102`) but its wording says "connect the capture card" (UI text only).
- **Colour range / matrix flags in a file**: the exe logs `matrix=... range=... assumed=...` for capture
  (`HDR input transfer={} matrix={} assumed={} primaries={} assumed={}`), and has `sws_getCoefficients` and `sws_setColorspaceDetails`
  imported from swscale. Whether a **file's** colour flags (BT.709 limited) are honoured: **not determined**; no manual range setting exists for files
  (the range picker is in the capture dialog only). Safest: tag the test file explicitly (`-colorspace bt709 -color_primaries bt709
  -color_trc bt709 -color_range tv`) and check the log line for the source (see log keys under "How to verify").
- **Looping**: main file playback: **no loop switch found** in any QML. What exists: playlist window "播完后播放下一项" (play
  next when finished, `playlist-auto-advance`, `PlaylistWindow.qml:268-271`), 记住播放位置 (remember position,
  `SettingsPage.qml:555-560`). Looping a one-item playlist is not shown anywhere. The only 循环播放 (loop) switch is for media layers in
  Streaming mode (`StudioPage.qml:786-793`, default on: `loop !== false`), a different feature. For a long test, make the
  file long (ffmpeg `-stream_loop`) or add the same file to a playlist several times.
- **Still image / image source**: yes, `.jpg .jpeg .png .bmp .webp` go through the same Open dialog (title "open video or
  image"; Home card says "图片"), and `sourceKind === "image"` is a source kind (`ProPage.qml:328`, `NodePage.qml:441`). Source-state
  log has `image=`. A hold of a still has no motion, so VFG ghosting is not testable; colour is.
- **Browser window as source**: yes, section 2 (README lines 954, 960; `WatchPage.qml:158`).
- **Recording / compare clips**: `PushCompareDialog.qml:61` accepts `file`, `url`, `screen` and `frameinput` as "video source".

Steps (UI), file: top-bar play button > 视频文件 > 打开视频文件 (`watch-start`) > file dialog > pick > it plays. Or Home >
打开视频, or Ctrl+O, or drag the file onto the window.

## 4. Network streams and PS5 / PC / Xbox streaming

- **PS5 streaming** (`Ps5SourceDialog.qml`, chiaki-ng Remote Play), **PC streaming** (Sunshine/Moonlight,
  `PcSourceDialog.qml`), **Xbox streaming** (experimental). README lines 337-347: "Frame generation, AI enhancement, HUD protection,
  recording and every other PushFPS feature work on them the same way" (maker's claim, line 338). The dialog sub-line for PC streaming says
  the enhancement and colour grading "沿用软件自己的处理链" = reuse the app's own processing chain (`PcSourceDialog.qml:12`).
  They need a console or a host PC. Not useful for test patches, except a second PC running Sunshine could show them. Stream
  is compressed (README 346). Host options: resolution up to native, fps 30-144, bitrate 5-500 Mbps, codec H.264/HEVC/AV1, **HDR switch**
  (`PcSourceDialog.qml:248-295`). The picture crop "applies to console pictures" only (`PushCrop.js:18`: `capture, ps5, moonlight, xbox, frameinput`).
- **URL**: `NetworkSourceDialog.qml` (title 播放地址): HTTP, HTTPS, RTSP, RTP, UDP; RTP/UDP MPEG-TS must include the port (line 28).
  Opens through `veyra.openNetworkAddress(text)` (line 20). A local test could be served this way: `ffmpeg ... -f mpegts udp://127.0.0.1:PORT`.
  Not tried. Latency and buffering: Settings > 播放 (`SettingsPage.qml:763, 774`).
- **Frame Input API** (其他应用, `PushFrameInputDialog.qml`): apps send video through shared memory (`include/pushfps/FrameInput.h`,
  `docs/FRAME-INPUT-API.md` per the dialog header lines 4-8). I did not find `docs\FRAME-INPUT-API.md` in `PF\docs`
  (the installed docs list does not hold it; the dialog opens a link `frameInputDocs`). Header line 7: it "then works like a capture card". Senders are listed
  by name/channel, with a manual channel box (default channel name `default`, line 22). Whether the colour is RGB or YUV and the
  range: not determined (the header file is not installed). Fine for a test only if a writer exists; it would be a small program we write.

## 5. Does the chain run identically? Evidence table

| Stage | Capture card | File | Screen | Evidence |
|---|---|---|---|---|
| Frame generation (VFG) | yes | same setting | same setting | `WatchPage.qml:4-9`; README 108, 955; `EffectSupport.js` keyed by effect, not source |
| AI enhancement (NR) | yes | same setting | same setting | same; `WatchPage.qml:72-77` calls `addEffect("nr")` / `setAllNrEnabled` |
| Super resolution | yes | same | same | `WatchPage.qml:220-238` |
| Colour page + LUT | yes | no QML gate | no QML gate | `ProPage.qml:2477`; `ColourPanel.qml:27` |
| HUD lock | yes | no QML gate on the switch | same | `ProPage.qml:2169` |
| Crop/zoom picture editor | yes | **no** (console pictures only) | **no** | `PushCrop.js:18`, README 744-746 |
| Duplicate removal | manual or auto | forced to auto when FG on | same | `WatchPage.qml:46-54` |
| Input colour space / range | selectable | not selectable (UI) | not selectable (UI) | `CaptureSourceDialog.qml:615-640` only |
| Presentation at 480 Hz | Presentation page | same | same | **not shown for files**; see below |

Not determined: pixel-identical output between sources. Not confirmed by any file: that the presenter (`present`)
and the 480 Hz output use the same path for a file. The log shows `source=4` in a `present-cost` line (`pushfps-qml.log:281`)
but I cannot map the number to a source kind. The `pushBenchmark` entry (`qml-preferences.v1.json:56`) records a 30 fps game input to VFG 4x = 119.9 fps
(refresh 500 in that entry) for **capture** only.

## 6. Source-kind gates found in QML (so the "identical" answer has its limits)

- Picture crop: kinds `capture, ps5, moonlight, xbox, frameinput` only (`PushCrop.js:18`; `PushCropDialog.qml:31`).
- Audio menus: only for `capture` (`AudioSettingsDialog.qml:93`, `PlayerAudioMenu.qml:8`, `ProAudioPanel.qml:31`).
- Latency test: only `ps5` (`PushLatencyTestDialog.qml:24`, `ProPage.qml:2086`).
- Screen crop editor: only `screen` (`ScreenCropEditor.qml:11`).
- Comparison clip: `file, url, screen, frameinput` count as video source (`PushCompareDialog.qml:61`).
- Source kinds seen: `capture, file, image, url, screen, frameinput, ps5, moonlight, xbox`.
- No gate found for Colour, LUT, NR, VFG, SR, HUD lock.

## 7. Colour accuracy note for the PushFPS-test goal

- A file path lets us control the encoded values exactly (Argyll patches rendered to PNG or a lossless/near lossless mp4).
  Use a PNG (a still image source) for steady colour, and a short high-bitrate mp4 with a known BT.709 limited tag for the video path.
  Limit: the capture-card range/space switches do not apply to files (section 3), so a wrong flag is a **real finding**, not a setting to flip.
- A monitor/window capture carries the desktop's SDR RGB. It also carries any ICC or Windows colour management the
  source monitor has. The ROG (DISPLAY2) is the source monitor.
- Argyll's `dispread -dweb` is a web page. It must therefore live in a browser. A browser window is itself a possible
  PushFPS source. Capture is 8 bit; compare patch RGB at input vs what the colorimeter reads on the MSI.
- Not checked: the effect of the HDR profile in the preferences (`hdrProfiles` for `MONITOR\MSI3CF4`, `enabled: false`,
  lines 20-32) and `captureForceSdr: false` (line 11). Both are capture-oriented.

## 8. Automation from the command line or a file

Evidence only; nothing was run.

Command-line switches in `PushFPS.exe` (exe strings, listed together in one block):
`--portable-update-probe --page --tab --dialog --menu --aspect --compare --tip --export-out --full-bar --full-debug --data-dir
--import-1.4.4-data --scroll-to --pref --lang --theme --dock-pinned --size --motion-probe --exit-after --video-probe --reduced-motion
--intro-at --tour --no-update-check --slow-animations --output-cap --fg-auto --fg-auto-toggle --pref-at`.
Also README: `--safe-mode` (line 468), `--selftest 6` (line 1170, "checks the whole chain"; this one reads "selftest" in the README, I did not find the string in the exe except
inside OpenSSL text, so it may belong to other builds). `Main.qml:52` calls these "test switches ... (main.cpp, G0.3); empty in normal use". I know their intent,
and the actions from `Main.qml:1460-1481`:

- `--page NAME` opens the page (e.g. `watch`, `pro`). Pages seen: `home, pro, node, min, watch, set, ...`.
- `--tab` and `--dialog NAME` open a tab or a dialog by key (e.g. `capture`, `screen`, `frameinput`; keys at `DialogHost.qml`).
- `--pref key=value` (repeatable, `Main.qml:1464-1471`): writes preferences through `veyra.setPreference`, true/false/number/string.
- `--data-dir DIR`: use a separate data directory (own preferences).
- `--exit-after`, `--size`, `--lang`, `--theme`, `--no-update-check`, `--output-cap`, `--fg-auto`.
- `--video-probe MODE` exists ("invalid video probe mode" string). What it plays is **unknown**.
- `Main.qml:61-62` mentions "a source on the command line" and `Main.qml:1407` says "a file from the command line, a resumed source
  fades [the intro] out". That implies the program can take a file on the command line (a positional argument is the usual form).
  I could not prove the syntax or find any `QCommandLineParser` text. **Unproven: `PushFPS.exe C:\path\file.mp4`.**
  It is the first thing to try when a run is allowed; check the log for a `ui-startup` line.

Preferences (`PF\runtime_local\user-data-2.0.0\qml-preferences.v1.json`, UTF-8 JSON, plus `pushfps-preferences-last-good.json`):
- `autoResume: true` (line 4) and `lastSource` (lines 35-38): `{"kind":"capture","label":"Elgato 4K Pro"}`.
  The log proves it works at startup: `[ui-startup] automatically resuming the last source` then `[ui-resume-source] kind=capture`
  (`pushfps-qml.log:38-39`).
- Exe strings show `lastSource` fields `kind`, `summary`, `label`, `screenKind`, and resume handlers with messages for
  file ("上次的视频文件不存在：%1" = last video file does not exist), `ps5`, `xbox`, `moonlight`, and `screen` ("上次的捕获目标「%1」已不在" = last capture target is gone).
  So a `file` kind exists in resume. HomePage's comment (line 298) lists "capture card, PS5 or screen capture", not file; icon logic (line 322) knows `screen, capture`, else gamepad.
  **Unproven:** the key that carries the file path (probably `label`; `summary` is display text).
  A file/screen `lastSource` written by hand is therefore a guess. The reliable form is: open the file once by UI, then read what PushFPS wrote into `lastSource`,
  and copy that for later runs (only with PushFPS closed).
- Screen target is `screenTargetId`/`screenOptions` (`veyra` properties). I did not find them as keys in this preferences file; they may be in
  `capture-preferences.v1` or `ui-session.v1` (listed, not opened because they may hold device ids).
- Presentation block `qml-preferences.v1.json:45-52`: `display: 2`, `outputRate: 2`, `customFps: 120`, `vrr: false`, `nvidiaLowLatency: 1`.
- Backup before changes: `PF\runtime_local\backup-before-claude-2026-11-30\` has the same files.

Local control (Settings > "允许按钮盒和脚本控制", `SettingsPage.qml:1477-1490`): HTTP on 127.0.0.1, token per request, off by default.
The help text lists what it can do: start/stop recording, save replay, mark, screenshot, switch scene, read playing/recording. It says it **cannot read files or change
settings**, so it cannot select a source (`SettingsPage.qml:1480`; README 106, 896; `docs/LOCAL-CONTROL.md` is not in `PF\docs`).

Conclusion on automation: starting a given file hands-free is **not documented**. Options to test in a later, non-read-only run:
1. `PushFPS.exe "C:\...\test.mp4"` (positional, implied by `Main.qml:1407`).
2. Seed `lastSource` as written by PushFPS itself after one manual open, with `autoResume: true`.
3. UI automation of Ctrl+O (the `file-dialog.ps1` already in `msi-monitor-tools` drives a file dialog).
4. `--page watch` to land on the playback page.
Presentation settings (`presentation.display`, `outputRate`) are preferences and can be set with `--pref` but are not checked here.

## 9. How to verify identical processing later (when allowed)

- Log: `PF\logs\pushfps-qml.log` writes `source-state ...`, `ui-resume-source kind=`, `display-query ... refreshHz=480.004`,
  `present-cost ... source=N backend=...`, `ui-aspect ... image=WxH`. Compare these lines for capture vs file.
- The capture path logs `matrix=/range=/transfer=` (exe strings). Look for the same for the file.
- The existing `pushBenchmark` already measured VFG 4x 120 FPS with AI enhancement: quality 91.3 for VFG (`qml-preferences.v1.json:56`).

## 10. What I could not determine

- Command line syntax for opening a file or a source (section 8).
- The key holding the file path in `lastSource`, and exact `screenOptions` persistence.
- Whether file playback honours BT.709/limited tags, and which range is assumed for untagged files.
- Whether screen capture is 8-bit BGRA full range only, and what DXGI vs WGC differ in colour.
- Which decoders and codecs exactly (binary only), and how a file's own frame rate is passed to frame generation.
- Looping of the main file source (no switch found).
- Whether presentation at 480 Hz is identical for files (not shown in QML), and the `source=` code meaning.
- Frame Input header and docs (`FRAME-INPUT-API.md`, `FrameInput.h`) are not installed, so its pixel format is unknown.
- Everything above was read from files only; no behaviour was observed.
