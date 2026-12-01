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
Disk: a 10 s ground truth is about 1.6 GB, the source about 1 GB (measured on the first run of the final script).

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

RESULTS
