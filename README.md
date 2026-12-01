# Monitor Calibrator

A kit you carry on a USB stick. Plug in the colorimeter (X-Rite i1Display Pro or Calibrite ColorChecker Display Pro),
run one program, and it walks you through calibrating a person's monitors, or matching them to each other. One Rust
codebase, a window program for Windows (`.exe`) and for macOS (`.app`, Apple Silicon and Intel).

## Make the stick

Needs an exFAT-formatted stick (Windows and macOS both read and write it, and a Mac sees its files as runnable).
About 1 GB free. Steps, from the project folder:

```
cargo build --release                                  # the Windows program
cargo run --release -- prepare-stick --dest E:\        # colour tools, data, instructions, program
```

`prepare-stick` downloads the pinned ArgyllCMS builds (`data/tools.toml`: version, URL, SHA-256), refuses a file whose
SHA-256 does not match, and unpacks `tools/win`, `tools/mac-arm64` and `tools/mac-x64`. It also fetches the pinned
Windows ffmpeg (for the signal check and the television video) into `tools/win`, with its licence and notice; on a Mac
the program uses Homebrew's ffmpeg (`brew install ffmpeg`). It copies `data/`, `stick/README.txt`,
`stick/OPEN-ON-MAC.txt`, writes the signal check's grey steps into `Signal check/`, makes an empty `Displays/` and copies
`monitor-calibrator.exe`.
Downloaded archives are kept in the project's `tools/downloads`, not on the stick, so the next stick needs no download.
`--only win` (or `mac-arm64`, `mac-x64`) limits it to one platform. A stick or checkout without the colour tools
offers `Get the measuring tools` on its first screen, which runs the same pinned, checked download for that computer.

`cargo run -- report-demo` draws the before and after report from real readings in `data/demo/` into
`docs/report-demo/`, so the report can be looked at without measuring.

The Mac app is built on a Mac (the stick can be prepared from either computer):

```
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
cargo run --release -- package-mac-app --out /tmp/app \
  --bin target/aarch64-apple-darwin/release/monitor-calibrator \
  --bin target/x86_64-apple-darwin/release/monitor-calibrator     # joined with lipo, signed ad hoc
cargo run --release -- prepare-stick --dest /Volumes/STICK --mac-app "/tmp/app/Monitor Calibrator.app"
```

Run `prepare-stick` on a Mac at least for the Mac tools if the stick is not exFAT: unpacking on Windows to NTFS or FAT
loses the execute bit of the Mac binaries. GitHub's CI builds both programs and uploads them (see `.github/workflows`).

The finished stick:

```
monitor-calibrator.exe     Monitor Calibrator.app     README.txt     OPEN-ON-MAC.txt
data/    tools/win  tools/mac-arm64  tools/mac-x64     Displays/     Signal check/
```

## Use it at someone's house

1. Plug the colorimeter into the computer, then open the program (Windows: double-click the `.exe`; Mac: see below).
2. Press **Calibrate** and follow the steps. Choose what to do for each screen: calibrate to a target, use one screen as
   the trusted reference, or match the others to the best-looking screen. The first choice is already made for you.
3. The last screen has the report (`Displays/<Name>/Reports/<date> <Target>.html`, readable on a phone) and an Undo.

The other button on the first screen is **Extras**: check that each screen's calibration is still on, switch a screen
between day and night, check what a console or streamer sends through a USB capture device, set up a television, and
how colours are measured. A finished screen also offers fine-tune by eye, evenness, saving it as a reference, before and
after, Apple's Fine-Tune numbers, HDR and a 3D LUT. Pictures of every screen are in [`docs/screens/`](docs/screens)
(desktop, and `-phone` for a 360 px wide window); the design is in `docs/ui-flow.md`.

![The first screen](docs/screens/welcome.png) ![The Extras screen](docs/screens/extras.png)

No administrator or password is asked for. Windows: the profile is installed for the current user only
(`dispwin -S u -I`). A step that needs an administrator (pausing the display calibration loader) shows a button with the
shield icon and says why; without it the run carries on and notes it in the report. Mac: the profile goes into
`~/Library/ColorSync/Profiles` and is set as the display's profile through ColorSync, so macOS loads its curve.

### On a Mac

The program is not signed, so macOS blocks it the first time. Right-click the app, choose Open, then Open again; or run
`xattr -dr com.apple.quarantine "Monitor Calibrator.app"` in Terminal. Run it from the stick (it finds `data/` and
`tools/` next to the app). While measuring, turn off True Tone, Night Shift and Automatically adjust brightness.

## Monitors

`data/monitors/*.toml` holds what is known per model, found by EDID vendor and product: panel type, which correction
file to use, which standard DDC codes may be written, the menu steps to do by hand, and traps (OLED dims static
patches, local dimming). Starters: MSI MPG 271Q X50 and ASUS ROG PG27AQN. A screen with no file uses
`data/generic-monitor.toml`. Add a model by copying a file and changing the EDID ids (`cargo run -- detect` prints them);
no rebuild is needed.

## Try it (nothing here changes your screens)

```
cargo run -- detect                          # screens, refresh rate, HDR state, warnings
cargo run -- ddc-read --display 1 --caps     # reads the monitor's own settings
cargo run -- flow-check                      # checks the step list and texts
```

## Safety

The program only changes standard monitor settings (brightness, contrast, colour preset, RGB gains, gamma) that the
monitor itself lists, saves the old values first, and can put them back. It never writes the manufacturer codes that
once locked a monitor's menu. On Apple Silicon Macs, changing settings over DDC uses private macOS calls and needs an
external monitor; built-in screens and Intel Macs get guided menu steps instead.

ArgyllCMS (AGPL v3) does the measuring; see `tools/ARGYLL-NOTICE.txt` after `prepare-stick`.
