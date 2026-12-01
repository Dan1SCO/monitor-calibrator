# PushFPS 4.5.9: capturing and scoring the processed output (ghosting test)

Read only. Nothing in PushFPS was started, stopped or clicked. Only files in this folder were written
(`gen-test-clip.sh`, `score-recording.sh`, `work\`). Paths: `PF` = `C:\Users\Will\AppData\Local\Programs\PushFPS`.
"file:line" cites are into PF unless a full path is given. UI strings in the QML are Chinese; they were read
as-is (the English text is in the README).

## Answer in short

- Best capture: the **Record** feature (F8) with frame generation on. It records the processed frames, not the
  window (README:721-722), at "follow display" frame rate so the generated frames are included
  (SettingsPage.qml:1046). An existing recording from this machine is 2560x1440, 120 fps stamped, H.264 High,
  yuv420p, tv range, bt709 (ffprobe of `C:\Users\Will\Videos\PushFPS\PushFPS-2026-11-30-011904.mp4`).
- There is **no lossless mode**. The best is constant quality (level 1-51; "Best" in the dialog = level 18),
  8-bit 4:2:0, NVENC. So the ground truth is passed through the same RGB to yuv420p (bt709, tv) conversion
  before scoring, Y channel is read, and the encoder floor is measured by re-encoding the ground truth (sections 5, 7).
- Exact frame alignment comes from a 16-bit frame-index barcode burned into the clip, read back from the recording.
- Second path with raw frames: the **virtual camera** read by `ffmpeg -f dshow` into FFV1 (section 2, 6). It is
  SDR only, and its frame cadence is a grid, not the display cadence. Not tested (needs PushFPS running).
- Built-in measuring exists but is a different thing: the **frame quality test** (PSNR of withheld real frames,
  worst frame, worst of 144 tiles, HUD box PSNR, on-time share) and the **Optimise for my PC** benchmark that
  uses it. `PushFlowBench.exe` measures timings only, and only for PushFlow (not NVIDIA VFG, which the log
  shows is in use).

## 1. Record (F8)

| Item | Finding | Source |
|---|---|---|
| What is recorded | "what you see and hear, with the picture, sound profile and frame generation applied"; recordings are made from the frames, never from the window | README:857, 721-722 |
| Generated frames | Included when frame rate is "follow" (0). A limit (30/60/120) decimates ("按该帧率抽帧") | SettingsPage.qml:1046-1051 |
| Frame rate used | `fps = limit>0 ? min(limit, shown) : shown`, where `shown = realFps + generatedFps` (60 if unknown) | PushRecord.js:91-92, PushRecordDialog.qml:39-41 |
| Codec | H.264 or HEVC (`recordHevc`). HDR forces HEVC 10-bit; width or height over 4096 forces HEVC. NVENC on NVIDIA | SettingsPage.qml:1055-1062, README:899-900, PushRecord.js:94 |
| Container | MP4 (default) or MKV, only when "Advanced encoding" is on (`recordAdvanced`, `recordContainer` 0/1). Replay is always MP4. MP4 is rewritten as standard MP4 after recording (no re-encode) | SettingsPage.qml:1141-1149, README:903-907 |
| Quality choices | Dialog: Best = constant quality level 18 (`recordAdvanced=true, recordRateControl=2, recordQuality=18`), High = standard rate, Smaller = half rate. Standard rate = w*h*min(fps,60)+0.5*(fps-60) *0.3 bit, 10-160 Mbps (HEVC x0.65) | PushRecord.js:49-58, 66-83 |
| Advanced (OBS-like) | rate control VBR/CBR/constant quality; quality 1-51 (default 22); NVENC preset 1-7 (default 4); keyframe 1/2/4/10 s (default 2); multipass off/quarter/full; psycho-visual AQ on/off; audio kbps | SettingsPage.qml:1082-1170 |
| Lossless | Not offered. "Near lossless" exists only for comparison clips (README:125, 772-774). Constant quality 1 is the closest for Record | SettingsPage.qml:1094-1097 |
| Colour range / matrix | No setting. Observed output: yuv420p, `color_range=tv`, bt709 primaries/transfer/matrix (existing file) | ffprobe, see above |
| Timestamps | VFR stamped: r_frame_rate 120/1, avg 119.5, packet durations 8.22-9.08 ms (jitter), first frame 29.6 ms. Time base 1/90000 | ffprobe of the same file |
| Where files go | `veyra.recordingDirectory` is shown in Settings (SettingsPage.qml:896, "change" at :900). The folder holding PushFPS-YYYY-MM-DD-HHMMSS.mp4 files is `C:\Users\Will\Videos\PushFPS`. The preference value itself was not read (the prefs file has no record keys, so it is the default) | directory listing |
| Shortcuts | F8 record, F9 save replay, F6 mark (README:857, 863, 868). F8 never asks and uses the last choices (README:862) | |
| Dialog | Click on Record opens the dialog (`PushRecord.asks`, pref `pushRecordAsk`); start calls `veyra.startRecording("record-dialog")` | PushRecordDialog.qml:211-217, PushRecord.js:104 |
| Size | Pick the picture's own size (0) to avoid any scaling; any other size scales. Never enlarge | PushRecord.js:24-36, PushRecordDialog.qml:44-49 |
| Vertical copy | Second 1080x1920 file, max 60 fps. Keep OFF for the test (two encoders at once) | PushRecordDialog.qml:166 |
| Pitfalls | (a) Predict experiment on: recording contains the on-screen forecast frames unless Dual is on (Dual works only with Predict at 2X). Keep Predict off. (b) Crop recordings off (default) | ProPage.qml:2277, README:479-481, 744-745 |
| Audio | Not needed. Record without audio or ignore it; the README says audio runs one frame early with Dual only | ProPage.qml:2277 |

Settings to apply by hand for the test (not applied; read only): Settings, Recording: frame rate "follow",
size "same as picture", H.264 (HEVC is fine too), Advanced encoding on, rate control "constant quality", level 1
(or the lowest the card accepts), preset 7, multipass full, psycho-visual AQ OFF (it moves bits and would
colour the scores), container MKV (crash safe), vertical copy off, Predict off.

## 2. Instant replay, screenshot, virtual camera

- **Instant replay**: last 15 s to 10 min kept in memory, saved with F9, uses an extra hardware encoder, off
  by default (README:868-870). Always saved as MP4 (SettingsPage.qml:1143). Same encoder settings as Record,
  so no gain for this test; the advantage is only that it can be saved after the fact.
- **Screenshot**: `veyra.takeScreenshot()` (ProPage.qml:394, StudioPage.qml:900), shortcut `veyra.shortcuts.screenshot`
  (Main.qml:1098), folder `veyra.screenshotDirectory`, SDR as PNG and HDR as JPEG XR (SettingsPage.qml:837-844).
  A PNG is lossless, but it is one frame per click and I could not determine from the QML whether it takes the
  processed frame at full size or the window contents (the native side is not in the install). Use it only for
  the colour check of one steady frame, not for the motion test.
- **Virtual camera**: "PushFPS Virtual Camera" carries the whole processed picture (README:894-895), SDR only,
  sound not included, XeSS display-side generated frames not included (SettingsPage.qml:1425). Output rate
  setting Auto/30/60/120 (`virtualCameraFps`, SettingsPage.qml:1423-1431). Auto follows the rate the consuming
  program asks for. Cadence per `docs\VIRTUAL_CAMERA_CADENCE_2026-11-17.md`: the producer builds an even grid at
  the consumer's frame rate and picks the presented frame nearest each grid point (lines 14-15), 6-frame ordered
  ring with sequence numbers (14). The authors verified with ffmpeg ("ffmpeg 两种格式", line 33) and measured
  every frame's displacement by texture cross-correlation (line 23): the same method as in section 6.
  At 4X with a 120 fps consumer it should be one grid point per displayed frame; the doc reports 0 duplicates
  for 4X to 120 on a 1080p test, 320 Hz screen, RTX 5070 (line 30, 40). Not verified here at 1440p and 480 Hz.
  Status line shows output size, frames output and skipped, and consumer fps (SettingsPage.qml:1440-1441).
  Test trace env vars exist: `VEYRA_TEST_VIRTUALCAM_TRACE` (producer, per frame), `..._FILTER_TRACE` (line 41).

## 3. Built-in quality measurement

### Frame quality test (dialog key `qualitytest`, PushQualityTestDialog.qml)
- Method: for 4/6/10 s every second real frame is withheld, frame generation recreates it, the result is
  compared with the original (header lines 4-8). Needs frame generation running (2X or more) and motion.
- Outputs (lines 54-107): score /100 (accuracy, gain over a plain blend, HUD area, on-time), PSNR of generated
  frames vs the real frame (and PSNR of real frames through the same pipeline), PSNR of a 50/50 blend of
  neighbours, worst frame PSNR, worst place PSNR (frame divided in 144 tiles, worst tile per frame; ghosting
  shows here, line 87), share of pixels differing by more than 10/255 luma, HUD box PSNR (needs HUD boxes;
  "HUD smearing shows here", line 99), share of generated frames on time (spacing within half a frame).
- Limits: it withholds a real frame, so it tests 2X-style interpolation of one in-between frame, not the
  2nd and 3rd generated frames of a 4X chain; it does not see the encoder; I could not determine whether it
  supports the NVIDIA VFG backend the log shows (`fgBackend=4`, `[vfg] ... multiplier=4`, log lines 165,
  2110). The dialog header says "Optimise for my PC runs the same test for every method" (line 9).
- Source file is PushQualityProbe.h (engine, not in the install), so exact maths not read.

### Optimise for my PC (PushOptimizeDialog.qml)
- Runs the frame quality test per option; the score replaces the speed estimate (lines 44, 306-313). Per
  option it shows "quality N, X dB" (line 589); score maps to 0-6 via `score/100*6` (line 324). It logs
  `push-optimize quality score=... psnr=... blend=...` through `veyra.logUi` (line 312).

### PushFlowBench.exe (strings of the exe; not run)
- `PushFlowBench [--sizes 1920x1080,2560x1440] [--tiers 0,1,2] [--pairs 40] [--out file.json] [--warp]
  [--compare-shapes] [--compare-sync]`
- `PushFlowBench --fp16-probe [--adapter-luid <n>] --out result.json` (half precision safe and faster?)
- `PushFlowBench --teardown-check 10 --out result.json`; also strings `--leak-c...` (leak check),
  `--runtime`, `--help`; default output file `pushflow-bench.json`.
- Reports per size and tier: model, precision, `selfCheckDb`, network p50/p95 ms, call p50, pair 2X/3X/4X ms,
  warm-up. fp16 probe reports `matchDb` between full and half precision.
- It is a timing tool for PushFlow. It does not score image quality against ground truth, and does not
  touch NVIDIA VFG. README:494-495 refers to `docs/PUSHFLOW.md`, which is not in `PF\docs` (29 files), so the
  option meanings beyond the usage string are not documented here.

### Log lines (`PF\logs\pushfps-qml.log`, 15 MB, current session)
- `[fg-drops] revision=5 deadline=N capacity=N cap=N graceMs=...` : session totals of frames dropped before
  Present, by reason (line 283, repeated about once a second: lines 332, 348).
- `[capture-timing] ... received=61 processed=30 dropped=0 callbackFps=59.89 ... expiredGenerated=1 nr=30
  nvof=29 generated=56 historyResets=1 presentationCompletedReal=29 presentationSkippedGenerated=0 ...
  gpuFgBatchP95Ms=15.878` (line 328). Fields to watch for ghosting-test validity: `expiredGenerated`
  (generated frames that missed their slot), `presentationSkippedGenerated`, `historyResets`,
  `received` vs `processed` (59.94 in, 30 content frames: confirms duplicate input frames are folded), `dropped`.
  Totals or per-interval was not determined; treat as per second samples and take deltas.
- `[vfg] SDK version=0x01030000 ... size=2560x1440 multiplier=4 quality=3 models=2+1 (middle subframe 2 /
  others 1) shotChange=gpu-pair-test async=1` (lines 165, 2110): generated frames are NVIDIA VFG, three per
  real frame at 4X, the middle one uses a different model count. So score the three generated classes
  separately (section 6).
- No per-frame quality log lines exist; no recording log lines were found in the current log (grep for
  record/replay/screenshot tags found none).

## 4. Is a file played into PushFPS representative?

- Video playback mode takes a window, a whole screen or a video file as source, with **Smoother** (frame
  generation, "24 or 30 FPS video looks like 60 or 120"), and F11 fullscreen (README:953-958). The record buttons
  are present there (PushRecordDialog.qml:6-8). So the test can be run on a file with no hardware change.
- Not determined: whether Smoother uses the same NVIDIA VFG backend, multiplier and preset as the capture
  card source (the README says 60 or 120, which is 2X or 4X of 30; I read no more), and how a file is paced
  against the display. The log from the last session shows the capture-card path: `fgBackend=4`, `[vfg] ...
  multiplier=4` (log lines 26, 2110).
- A file does not exercise the Elgato YUY2 input, the card's range handling or its own colour conversion. For
  the user's real path the exact option is: PC HDMI out (a spare GPU output set to 2560x1440 at 59.94 Hz) into
  the Elgato 4K Pro, playing `play5994.mp4` and `bars.mp4` fullscreen from a player on that output. That needs
  the user to move a cable; it is not done here. Without it the colour check only proves PushFPS's file path.
- `play5994.mp4` copies the real source's cadence: 59.94 fps, each content frame twice. The log shows PushFPS
  folds those (`received=61 processed=30`, log line 328).

## 5. Test design

Ground truth and test clip come from the same motion rendered once at 120000/1001 fps, as a function of the
frame number n only. The 30 fps source is every 4th ground-truth frame (a pixel-exact subset: all motions are
whole pixels per frame), so a perfect 4X interpolation reproduces the ground truth.

Content (`gen-test-clip.sh`): band-limited texture panned 8 px per ground-truth frame (32 px per source frame)
and seamless (two identical 2560 px halves, so no hard cut that VFG would treat as a shot change,
`shotChange=gpu-pair-test`, log line 165); sharp-edged 160 px white box bouncing at 10 px per frame; scrolling
black-on-white text at 5 px per frame; static red HUD box with white text at (40,40) 420x90 (the ghosting
canary, must stay exact); a 16-bit frame-index barcode in the bottom strip (y 1380-1440) for exact alignment.

```
bash C:\Users\Will\Documents\msi-monitor-tools\pushfps-tests\gen-test-clip.sh 12 C:\Users\Will\Documents\msi-monitor-tools\pushfps-tests\work
```
Writes `tex_bg.png`, `gt120.mkv` (FFV1 gbrp), `src30.mkv` (FFV1, 30 fps), `play5994.mp4` (59.94 fps, each
source frame twice, yuv420p bt709 tv, x264 crf 0). (mkv reports odd average frame rates such as 29011/242
because of 1 ms timestamps; counts are right: 120 per second GT, 30 source, 60 play file.) Key commands, as in the script:

```
# ground truth. N = round(t*120000/1001) is the ground-truth frame number
ffmpeg -loop 1 -framerate 120000/1001 -i tex_bg.png -f lavfi -i "color=c=white:s=160x160:r=120000/1001" -t 12 -filter_complex "
 [0:v]crop=2560:1440:x='mod(8*N,2560)':y=0[bg];
 [bg][1:v]overlay=x='abs(mod(10*N,4800)-2400)':y=600:eval=frame,
 drawtext=fontfile='C\:/Windows/Fonts/consola.ttf':text='GHOSTING TEST 0123456789 ABCDEFGHIJ':fontsize=72:fontcolor=black:box=1:boxcolor=white:x='w-mod(5*N,w+tw)':y=200,
 drawbox=x=40:y=40:w=420:h=90:color=0xff0000@1:t=fill,
 drawtext=...:text='HP 100  AMMO 30':fontsize=48:fontcolor=white:x=60:y=62,
 drawbox (black strip) then 16 x drawbox=x=768+64*b:y=1380:w=64:h=60:color=white:t=fill:enable='gte(mod(floor(n/2^b),2),1)',
 format=gbrp[v]" -map "[v]" -c:v ffv1 -level 3 -pix_fmt gbrp gt120.mkv
# 30 fps source
ffmpeg -i gt120.mkv -vf "select='not(mod(n,4))',setpts=N/(30000/1001)/TB" -fps_mode passthrough -c:v ffv1 -level 3 -pix_fmt gbrp src30.mkv
# play file: each source frame twice at 59.94, explicit bt709 limited range
ffmpeg -i src30.mkv -filter_complex "[0:v]split[a][b];[a][b]interleave,setpts=N/(60000/1001)/TB,scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv" -c:v libx264 -crf 0 -preset veryfast -color_range tv -colorspace bt709 -color_primaries bt709 -color_trc bt709 play5994.mp4
```
Disk, measured for a 10 s clip: ground truth 2.2 GB, source 0.56 GB, play file 14 MB; generation took under
a minute. (A 12 s clip is about 2.7 GB.)

Procedure: NVIDIA VFG 4X as in normal play, no Predict, HUD protection first off, then on with the box drawn at
40,40-460,130. Play `play5994.mp4` (Video playback mode or the HDMI loop), start Record (F8) before or
during playback (the barcode removes the need to start on the first frame), record at least 12 s, stop.
Recorder settings from section 1. Keep the recording at 2560x1440 (the barcode is read at fixed pixels).

### Alignment (handled by the barcode)

Recording frame i shows ground-truth frame n = i - L; L is unknown (F8 is pressed mid-playback, the real
frame may be shown late, the recorder may duplicate or drop frames; the existing recording shows VFR
timestamps with 8.2-9.1 ms deltas). `score-recording.sh` step 1 reads the 16 blocks of every recording frame
(`crop=1024:60:768:1380,scale=16:1:flags=area,format=gray` to a raw file, 16 bytes per frame; threshold 125 on
the tv-range luma, "clean" means every block is under 40 or over 210):
- clean code = a real frame with exact n; blended blocks = a generated frame (this labels real vs generated);
- L = the most common i - n; every change of L among clean frames is printed = a duplicated or dropped
  recording frame, and with its position;
- the n mod 4 of the clean frames shows the real-frame phase.
Step 2 then pairs recording frame (START*120 + L + k) with ground-truth frame (START*120 + k), start
index-stamped (`setpts=N/(120000/1001)/TB`) so the psnr/ssim/libvmaf filters pair by index.
If L changes mid-clip, score windows between changes (run the script with a different START and LEN), or
discard those windows; the number of changes per clip is itself a result (recorder or pacing faults).

Scoring commands (script step 2; both sides go through the same RGB -> yuv420p tv bt709 path, barcode strip
cropped off at y 1360, so 4:2:0 chroma loss is not charged to the interpolator; Y channel is the number to read):
```
ffmpeg -i REC -i gt120.mkv -t 8 -filter_complex "
 [0:v]trim=start_frame=$((SF+L)),setpts=N/(120000/1001)/TB,format=yuv420p,crop=2560:1360:0:0,split=3[r1][r2][r3];
 [1:v]trim=start_frame=$SF,setpts=N/(120000/1001)/TB,crop=2560:1360:0:0,scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p,split=3[g1][g2][g3];
 [r1][g1]psnr=stats_file=psnr.log[p]; [r2][g2]ssim=stats_file=ssim.log[s];
 [r3]crop=420:90:40:40[rh];[g3]crop=420:90:40:40[gh];[rh][gh]psnr=stats_file=psnr_hud.log[h]" -map "[p]" -f null - -map "[s]" -f null - -map "[h]" -f null -
# VMAF on the same pair: ...[r][g]libvmaf=log_fmt=json:log_path=vmaf.json:n_threads=8
```
Output: per class k mod 4 (class 0 = the real frame when the barcode phase is 0; the other three are the 3
generated frames of the 4X chain, which use different model passes per the log's `models=2+1`, so keep them
apart): mean and worst PSNR Y, HUD box PSNR Y, SSIM Y, VMAF json.

### Ghosting specific measures (not in the script yet; the filters are standard)
- HUD box PSNR (in the script). It should equal the real-frame class to within encoder noise; lower in the
  generated classes means smear or trail over the static HUD.
- Trail energy behind the box: difference image and its statistics:
  `[r][g]blend=all_mode=difference,format=gray,signalstats,metadata=print:key=lavfi.signalstats.YMAX:file=ghost.txt`
  on the lane strip `crop=2560:200:0:560`; a ghost shows as a second edge of 160 px lag.
- Worst place (same idea as the built-in 144 tile measure, PushQualityTestDialog.qml:87): after the difference,
  `scale=16:9:flags=area,format=gray,signalstats` with `metadata=print:key=lavfi.signalstats.YMAX`.
- Baselines needed to read any number: (a) the encoder floor, the real-frame class and a re-encode of
  `gt120.mkv` with the recorder's settings (`h264_nvenc -rc constqp -qp 12`) scored by the same script
  (self-test below); (b) the plain blend of the two neighbouring real frames vs the ground truth (what the
  built-in test calls blend, PushQualityTestDialog.qml:71): `blend=all_mode=average` of src30 frame k and k+1
  against the ground-truth frames 4k+1..4k+3 (weights 0.75/0.25, 0.5/0.5, 0.25/0.75 with `blend=all_expr`).

### Colour check through the recording
```
ffmpeg -f lavfi -i "smptehdbars=s=2560x1440:r=60000/1001,format=gbrp" -t 4 -c:v ffv1 bars_rgb.mkv
ffmpeg -i bars_rgb.mkv -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv" -c:v libx264 -crf 0 bars.mp4
```
Play `bars.mp4` (static, so no interpolation), record 3 s, then compare patch centres (not edges: the
4:2:0 encode blurs chroma edges):
`ffmpeg -i REC -i bars_rgb.mkv -filter_complex "[0:v]scale=in_range=tv:in_color_matrix=bt709,format=gbrp[r];[1:v]format=gbrp[g];[r][g]psnr" -f null -`
or per bar `-vf "crop=100:100:X:Y,signalstats"` and compare YAVG/UAVG/VAVG with the same crop on
`bars.mp4`. Differences show a range, matrix or gamma change in PushFPS (the picture and sound editor is
applied to what is recorded, README:849; keep every picture control at default for this run). This proves the
digital output only. How the MSI panel then shows it is for the colorimeter. HDR (HEVC 10-bit, README:900) not compared.

## 6. What could not be determined

- Whether Video playback "Smoother" uses the same frame generation path and VFG model as the capture card.
- Whether the frame quality test and Optimise support the NVIDIA VFG backend, and the maths in
  PushQualityProbe.h (not in the install; only the QML labels were read).
- Whether Screenshot saves the processed frame at output size.
- `docs/PUSHFLOW.md` and `docs/PUSHFLOW2.md` are not installed. PushFlowBench options beyond its usage
  string (what `--warp`, `--compare-sync`, `--compare-shapes`, the leak check print).
- Whether NVENC accepts constant quality level 1 here (README:881-882: unsupported combinations fall back to the
  standard settings and the recording says so; check the saved file with ffprobe).
- The virtual camera pixel format seen by dshow, and one-frame-per-display-frame at 1440p/480 Hz. Untested
  command: `ffmpeg -f dshow -video_size 2560x1440 -framerate 120 -rtbufsize 1G -i video="PushFPS Virtual Camera" -c:v ffv1 -t 12 cam.mkv`
  (lossless raw frames, SDR; the barcode alignment applies unchanged).
- The recorded barcode may be degraded by NVENC at high QP; if no frame is clean, lower QP or widen the
  thresholds (script uses 40/210).
- Whether the real-frame phase is always 0 (the script prints it).
- Whether `[capture-timing]` counters are totals or per interval (the fg-drops line says "session totals").

## 7. Pipeline self-test (no PushFPS)

Scripts run on a 10 s clip and a simulated recording: ground truth delayed 5 frames (`tpad=start=5`), NVENC
constqp 12, yuv420p tv bt709. Expect L=5.

Result (`work\simrec_L5.mp4` scored with `score-recording.sh simrec_L5.mp4 gt120.mkv 2 6`, scoring 720 frames):
- Barcode: 1204 of 1204 recording frames decoded clean; L=5 (1199 frames), the 5 padded start frames
  reported as L changes 0..4 -> 5 (so a start-of-recording pad shows up as expected).
- PSNR Y per class k mod 4: 51.61 / 51.64 / 51.62 / 51.63 dB (worst frame 51.05); HUD box PSNR Y 58.08 dB
  (worst 57.74); SSIM Y 0.993 (worst 0.992); VMAF 99.92. These are the encoder floor of NVENC constqp 12: a
  real PushFPS recording is meaningful only to the extent it falls below them. At the recorder's own
  "constant quality" setting (level 18 or 22) the floor will be lower; re-run the self-test at the same
  level to get the real floor.
- Two bugs found and fixed by this run: ffmpeg needs `C\:/` escaped paths inside `stats_file`/`log_path`;
  and stamping the 1 ms-time-base ground truth at N/rate made the psnr filter pair one frame wrong about every
  120 frames (PSNR dropped to 23-29 dB there); both sides are now re-stamped in a 1 microsecond time base
  (`settb=1/1000000,setpts=N/(120000/1001)/TB`). After the fix no frame is below 50.9 dB.
- Not tested: duplicated or dropped recording frames (the barcode logic is written to list them), a recording
  with generated (blended) frames, 2560x1440 recordings from NVENC at other settings, HEVC.
- Files kept in `work\`: gt120.mkv, src30.mkv, play5994.mp4, tex_bg.png, simrec_L5.mp4, score\ (barcodes.txt,
  psnr.log, psnr_hud.log, ssim.log, vmaf.json), gt_test.mkv (first throwaway test render), tail.md,
  recording.new (drafts of this file).
