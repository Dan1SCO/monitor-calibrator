# Monitor Calibrator

A kit you carry on a USB stick. Plug in the colorimeter (X-Rite i1Display Pro or Calibrite ColorChecker Display Pro),
run one program, and it walks you through calibrating a person's monitors. It works on Windows and on a Mac.

This first version is the engine, run from a terminal. The step-by-step window comes next (design in
`docs/ui-flow.md`).

## Try it (nothing here changes your screens)

```
cargo run -- detect          # lists your screens, refresh rate, HDR state and warnings
cargo run -- ddc-read --display 1 --caps   # reads the monitor's own settings
cargo run -- prepare-stick   # downloads and checks the colour tools into tools/
```

## On a Mac

The program is not signed, so macOS blocks it the first time. Either right-click the app, choose Open, then Open
again; or run `xattr -dr com.apple.quarantine "Monitor Calibrator.app"` in Terminal. The program never asks for your
password.

## Safety

The program only changes standard monitor settings (brightness, contrast, colour preset, RGB gains, gamma) that the
monitor itself lists, saves the old values first, and can put them back. It never writes the manufacturer codes that
once locked a monitor's menu.

ArgyllCMS (AGPL v3) does the measuring; see `tools/ARGYLL-NOTICE.txt` after `prepare-stick`.
