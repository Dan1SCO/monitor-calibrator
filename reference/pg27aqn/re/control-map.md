# PG27AQN control map (DISPLAY2, AUS27BC, DP)

Merged from five read-only routes: asus-software, firmware, nvidia, usb-hid, community. Nothing was written to hardware. Route notes are in the folders beside this file. The DDC base data is `..\ddc-read-full-scan.txt`, which I re-opened. It prints only successful reads. It shows these values:

- 0x0B=1, 0x0C=3500, 0x10=250/450, 0x12=100/150
- 0x14=5 (max reads 1280), 0x16/18/1A=100/150
- 0x2E=3/3, 0x52=255, 0x59-0x5E=127/255
- 0x72=30720, 0x8A=158/200, 0xC8=8959/2002, 0xCA=2, 0xCC=0
- 0xDC=0, 0xDF=514, 0xE0=0, 0xE1=0, 0xE2=94, 0xE3=100, 0xE6=0
- 0xF9=52, 0xFA=4608, 0xFB=257/3855, 0xFC=3, 0xFD=57, 0xFE=2233, 0xFF=8192/128
- No 0xEF, 0xE5, 0xEE, 0x60, 0x9B-0xA0, 0xEB or 0xEC line

## Bottom line

- **Proven in code and seen on this unit:** brightness, contrast, colour preset, RGB gains, Kelvin, gamma step, six-axis saturation. Three routes agree on the codes. Only the reads are observed. No write has been tested on this unit.
- **Mode and feature settings have no proven code.** GameVisual, Overdrive, colour space, Variable Backlight, Dark Boost, Blue Light Filter, ULMB 2 and its pulse width, Shadow Boost, Reflex, timeouts and LED have none. Only candidates exist: 0xDC, 0x52, 0x2E, 0xE6 and the NVIDIA E0/E1 page-unlock pair. All are untested and unproven.
- **The firmware cannot be decompiled to a table.** The blob is encrypted and signed (entropy 7.98), and the updater only sends it as video pixels plus DP AUX. The ASUS and NVIDIA tools use plain MCCS plus manufacturer codes. No USB or HID route exists, because the monitor's USB upstream cable is not connected.
- **Cheapest way to get the missing maps:** the owner plugs in the USB-B upstream cable, which opens the USB route. The other way is a controlled diff (change one OSD item by hand, re-scan 0x00-0xFF). The diff needs the owner at the OSD and runs only after the DISPLAY1 calibration. It is the route the community report recommends for finding the rest.

## Control map

Confidence: P = proven in code and the value fits this unit's read; C = code only, never tested on this unit; I = inference or candidate.

| Setting | Best PC-side method | Value encoding | Evidence | Conf. | Conflicts |
|---|---|---|---|---|---|
| Brightness | VCP 0x10 | 0..450 raw (reads 250), not a percent | scan line 10; DWC VCPAPI.cs SetBrightness; disp.exe 0x14003d7a0; community | P | none |
| Contrast | VCP 0x12 | 0..150 (reads 100) | scan; disp.exe 0x14003e680; DWC | P | none |
| Colour temperature preset | VCP 0x14 | 3=4000K, 4=5000K, 5=6500K, 6=7500K, 7=8200K, 8=9300K, 9=10000K, 0x0B=User1, 0x0C=User2 | caps `14(03..09 0B 0C)`; DWC GameVisualPage.xaml.cs ~9990-10080; community | P | scan shows 0x14 max=1280, which is not 0x0C. Ignore that max and use the caps list. |
| User RGB gain | VCP 0x16/0x18/0x1A, only in User1 | 0..150, 100 nominal | scan; DWC; disp.exe 0x14003a180/0x140042cb0; Blur Busters 2014 how-to (via community) | C | none |
| Kelvin (fine) | VCP 0x0B increment, 0x0C = (K-3000)/inc | reads 0x0B=1, 0x0C=3500, i.e. 6500K | nvidia disp.exe 0x14003e230 | C | The reading is only in the NVIDIA route. DWC does not use it. Reads match 0x14=5. |
| Gamma step | VCP 0x72, high byte | 0x5000=1.8, 0x6400=2.0, 0x7800=2.2 (current), 0x8C00=2.4, 0xA000=2.6 | DWC SetGamma ~9863; disp.exe 0x14003fcc0; caps `72(00 78 FF)` | C | The caps list only 0x78. Other steps are untested. |
| Six-axis saturation R,Y,G,C,B,M | VCP 0x59, 5A, 5B, 5C, 5D, 5E | 0..255, 127 neutral | scan lines 18-23; DWC; disp.exe 0x1400435e0 | C | The OSD locks six-axis in Racing and sRGB modes (manual p.3-4), so a write may be refused there. |
| Six-axis hue | VCP 0x9B-0xA0 | 0..255 | DWC only | I | Absent from the scan, so probably not supported. |
| GameVisual mode | VCP 0xDC, low byte | DWC gaming list: 1 Cinema, 2 Scenery, 3 sRGB, 4 User, 5 Racing, 6 RTS/RPG, 7 FPS, 8 MOBA, 9 NightVision, 0x0A sRGB Cal | DWC VCPAPI.cs SetDisplayMode; scan 0xDC=0/0; caps `DC` has no value list | I | Reads 0 with max 0. DWC treats max 0 as unsupported. This unit's numbering and whether it takes writes are unknown. The XG34WCDG and PG42UQ maps differ. NVIDIA uses 0xDC for G-SYNC preset, so it may be a different thing. |
| Display Color Space (sRGB/Wide Gamut) | Candidate: high byte of 0xDC (00 Wide, 01 sRGB, 02 P3, newer ASUS scheme) | unknown | community.md (XG34WCDG doc) | I | Likely a different scheme on this older firmware. No code found. |
| G-SYNC preset (Default/Esports) | VCP 0xDC (NVIDIA name VCP_GSYNC_PROFILE) | low byte id; ids live in rise_engine.dll, not decompiled | disp.exe 0x140039870/0x140040d00 | I | The same 0xDC is GameVisual in DWC. This is a real conflict between routes. gassist said monitor_preset is not available. |
| Overdrive | Candidate 1: VCP 0x52 (NVIDIA VCP_OVER_DRIVE name; reads 255). Candidate 2: VCP 0xE0 (DWC SetOverDrive, slider 0..max; reads 0/0) | OSD has 4 levels (Extreme, Esports, Normal, OFF); other ASUS models use 0/20/40/60/80/100 | scan lines 17, 38; DWC VCPAPI.cs SetOverDrive; disp.exe name table; manual p.3-3 | I | 0x52 vs 0xE0 conflict. Also E0 and E1 are the NVIDIA unlock registers (see Never-write). Prefer reading 0x52 first. |
| Variable Backlight / Dark Boost | Candidate VCP 0x2E (reads 3 of max 3) | 3 levels plus off each in the OSD | scan line 16; community.md (PG278Q lists it too) | I | Only one of the two could be 0x2E, and which is unknown. The other has no route. |
| Blue Light Filter | Candidate VCP 0xE6 (reads 0/0, in caps) | OSD levels 0-4 | DWC SetBlueLightFilter; community (XG34WCDG) | I | DWC says max 0 means no levels from DDC. |
| Shadow Boost | DWC VCP 0xE5 | 0..4 | DWC VCPAPI.cs | C | 0xE5 is not in caps or the scan, so not available over DDC. |
| ULMB 2 on/off, pulse width, pulse offset | none | OSD, after G-SYNC VRR is off in NVIDIA Control Panel | ASUS and NVIDIA ULMB 2 articles (community.md) | none | DWC has no ULMB code. NVIDIA's Pulsar path (0xE3/0xF0 after page unlock) is for Pulsar monitors. This is the older 360 Hz module, so it likely does not apply. |
| NVIDIA Pulsar/ULMB flag and low-fps value | VCP 0xE3 (read bits as 0x100 on, low nibble type) and 0xF0, after unlock 0xE0=0x4E56, 0xE1=0x5652 | see nvidia.md | disp.exe 0x140039fc0, 0x140041fe0, 0x140039df0, 0x1400413e0, unlock 0x14004aa50 | I | Unlocked meaning is a decompile reading only. Unlocked and locked 0xE3 differ (locked reads 100). DWC says 0xE3 is a ProArt mode code. |
| Adaptive brightness / colour | VCP 0xE9 after page-7 unlock (0xE0=0x4E56, 0xE1=0x4553) | high byte 1 or 2; OR 5 colour, OR 0xA brightness | disp.exe 0x140038ba0, 0x14003f440, 0x140043d90 | I | Same unlock risk. |
| G-SYNC hardware generation | VCP 0xC8 read | 0x22FF; (v>>12)&0xF, plus 2 if nonzero | disp.exe 0x140038d20; scan 0xC8=8959/2002 | C | read-only |
| HDR mode | DWC VCP 0xE2 or 0xF8 | DWC 1-6 | DWC CapabilityConfigManager.GetHDRSettingsConfig | I | 0xE2 reads 94, which does not fit. Treat as not mapped. |
| ASCR / VRR / frame boost flags | VCP 0xFD flags | reads 57 (0x39); DWC bits 1, 2, 4, 0x100, 0x200 | DWC ToggleSettings2 | I | Unknown whether the module uses them. Read only. |
| Input source | none (VCP 0x60 not in caps) | n/a | caps; Blur Busters t=12563 reports it fails on a PG27AQN | none | DWC and NVIDIA agree on 0x60 in code. This unit does not list it. |
| Volume / mute | VCP 0x62 / 0x8D | both read 0 | scan; disp.exe | C | This monitor has no speakers in the product description we have. Unknown. |
| Key lock | VCP 0xCA (reads 2 = unlocked) | 1 locks, 2 unlocks (MCCS) | community; scan | C | Writing 1 locks the buttons. Test only with a read-back and a restore, and avoid it, since unlocking would need the buttons if it fails. |
| OSD language | VCP 0xCC (caps `CC(02 14)`, reads 0) | 2 = English per DWC list | DWC | I | Reads 0 not 2. |
| OSD timeout, sleep, LED/Aura, power setting, aspect, auto SDR brightness, YCbCr gamma | none | n/a | no code in DWC, disp.exe or community | none | Aura is a USB device (Armoury Crate). It needs the USB cable. |
| Reflex Latency Analyzer settings | none on the monitor side | overlay-side only in the NVIDIA App | osc js (nvidia route) | none | The analyzer is a USB device (needs upstream cable). |
| Firmware and component versions | gsyncflash.exe --version | prints GFX, panel, DP_CPU, CPU2, eUC, OSD, RTL | firmware.md; strings file | I | Not run: needs admin, changes display config, and DISPLAY1 is under calibration. Never use it with an update flag. |
| USB / HID (Aura, Reflex analyzer, hub) | none yet | n/a | usb-hid.md: no monitor USB device on the PC | none | Plug a USB-A to USB-B cable from the monitor upstream port to the PC and re-run `..\re\usb-hid\hid-caps.ps1` with -Vid 0B05 and 0955. |

## Conflicts between routes

1. **0xDC** is GameVisual in DWC, G-SYNC preset in NVIDIA, and GameVisual plus colour space in the community notes. Only a read after changing the OSD mode tells which. The value reads 0 here, max 0.
2. **0xE0 / 0xE1** are Overdrive and ASCR in DWC, but the unlock registers in NVIDIA's disp.exe (writing 0x4E56, then 0x5652 or 0x4553; those are ASCII "NV", "VR", "ES"). The two cannot both be right on one monitor. This is why these two are on the never-write list.
3. **0xE3** is ProArt mode in DWC and Pulsar after unlock in NVIDIA. The unit reads 100 locked.
4. **Overdrive** is 0xE0 (DWC) vs 0x52 (NVIDIA name table, matched by order, not pointer-confirmed). 0x52 reads 255 here and is in caps. The 0x52 route looks more plausible for a standard-range value, but this is inference.
5. **0x2E** is the community candidate for Variable Backlight or Dark Boost. DWC and NVIDIA do not use it.
6. **Input switching:** DWC and NVIDIA code both use 0x60, but this unit does not list it, and Blur Busters reports failure. Not available.
7. **Kelvin and 0x14:** NVIDIA's 0x0C Kelvin read (3500, which gives 6500K) agrees with 0x14=5. No conflict, but the 0x14 max of 1280 in the scan is odd and unexplained.
8. **Blur Busters** says only brightness and contrast worked over DDC on a PG27AQN. That is a single user report, but it is a warning that the gains, gamma and six-axis writes may be ignored. The test plan checks each by read-back.
9. **DWC support gate:** DWC will not list this monitor because 0xEF is not readable. So DWC cannot be used as a front end. Reading its code is still useful.

## Settings with no route found

GameVisual numbering, Display Color Space, Variable Backlight vs Dark Boost (only one candidate for the pair), Blue Light Filter (weak candidate), Overdrive level encoding, ULMB 2 on/off, pulse width, pulse offset, Shadow Boost, input source, sleep, LED/Aura, OSD timeout and position, power setting, aspect control, Auto SDR/HDR brightness, vibrance, DP/HDMI YCbCr gamma, GamePlus, Reflex Latency Analyzer, DSC. The firmware route and the USB route also gave nothing.

## Never write

- 0x04 (factory reset), 0x05 (reset brightness and contrast), 0x08 (colour reset): no write. NVIDIA's reset helper writes 0x08=1, 0x05=1 and 0xDC=0.
- 0xE0 and 0xE1 with any value, including the NVIDIA unlock values 0x4E56, 0x5652, 0x4553. Meaning conflicts between routes, and some E/F writes reach EEPROM on a related ASUS monitor (PG42UQ firmware RE, in community.md).
- 0xEB (EZ-OSD key injection), 0xEC (reset), 0xCC (language, since the OSD may become unreadable).
- 0xCA=1 (locks the monitor buttons).
- 0x60 (input select), even though it is not listed. A wrong input blanks the display. Also 0xD6 power mode (DPMS off) if it ever appears.
- 0xF8-0xFF and 0xC8/0xC0/0xC9/0xAC/0xAE/0xB6/0xDF/0xFE (identity, counters, state): read only.
- Anything in the firmware path: gsyncflash.exe, a .gsfw, the DisplayPort AUX/DPCD channel, the ASUS firmware updater, Armoury Crate, ASUS or NVIDIA installers, and `gsyncflash.exe` with any flash argument. A failed G-SYNC module flash can brick the monitor.
- DISPLAY1, Gaming Intelligence, and any display mode, refresh rate, HDR or colour change during the calibration.

## Ordered write-test plan (DISPLAY2 only, after the DISPLAY1 calibration)

Rules for every step: first read the setting with `ddc-read.ps1` and save the value. Write one value. Read back and compare. Restore the saved value and read back again. Stop at the first step that fails. Keep the OSD within reach in case the monitor ignores a write. Target the DISPLAY2 physical monitor handle only.

1. **Baseline.** Re-run `ddc-read.ps1` on DISPLAY2 only and keep the output. Read-back: it matches `ddc-read-full-scan.txt`, so nothing changed since.
2. **Brightness 0x10.** Write 240, then restore 250. Read-back 0x10 = 240, then 250. Also check the OSD brightness changes (visually, or by luminance if a meter is free).
3. **Contrast 0x12.** Write 95, then restore 100. Read-back 0x12.
4. **Gamma 0x72.** Write 0x6400 (2.0), read back 0x72, then restore 0x7800. Read-back must show 30720. If the write is refused or reads as 0x7800, mark the non-0x78 steps unsupported (caps list only 0x78).
5. **Six-axis 0x59.** Write 120 (from 127), read back, restore 127. Do this in the current mode only. If the read-back does not change, check whether the current GameVisual mode locks it.
6. **Colour preset 0x14 to User1 (0x0B).** Read 0x14. Write 0x0B, read back, then restore 5. Confirm 0x16/0x18/0x1A still read 100.
7. **Gains 0x16/0x18/0x1A in User1.** With 0x14=0x0B, write 0x16=98, read back, restore 100, then restore 0x14=5. Read-back for each.
8. **Kelvin 0x0C.** Optional. In User1 only, write 0x0C=3500 (same value), read back. Then try 3400 and restore 3500. Mark as unsupported if rejected.
9. **0x52 (Overdrive candidate).** First read it twice. If the OSD overdrive level was set by hand to a known value, compare. Write only one step away from the current value (255 is likely the top, so write nothing above it). Read-back, restore. Watch for any visible artefact or blanking.
10. **0x2E candidate (VB/Dark Boost).** Write 2, read back, restore 3. Compare the OSD item (Variable Backlight or Dark Boost) at the OSD afterwards, by hand, to find which one it is. This needs the owner's eyes.
11. **0xE6 candidate (Blue Light Filter).** Skip unless its max becomes nonzero. If tried, write 1, read back, restore 0.
12. **0xDC candidate.** Last. Only after the owner sets each GameVisual mode by hand, read 0xDC after each change and record the mapping (read-only mapping run, no writes). A write test of 0xDC comes only after that map is known, and then to a mode the owner names.
13. **Diff method for the rest.** For each unmapped OSD item, the owner changes one item, the session re-scans 0x00-0xFF and diffs. Never write to the codes the diff finds until the item and its value range are known from at least two readings.

Stop rule: if any read-back returns an error, a blank screen, or an OSD change the owner did not ask for, stop, restore the saved value, and check DISPLAY2 is still enumerated.

## Sources

- `..\ddc-read-full-scan.txt`, `..\ddc-read-output.txt`, `..\control.md`, `..\modes.md`, `..\plan.md`
- `asus-software\asus-software.md`, `asus-software\vcpapi-table.tsv`, `asus-software\decomp\main\DisplayWidgetCenter\VCPAPI.cs`, `GameVisualPage.xaml.cs`, `CapabilityConfigManager.cs`, `DisplayManager.cs`
- `firmware\firmware.md`, `firmware\gsyncflash104.strings.txt`, `firmware\api\bios1.json`
- `nvidia\nvidia.md`, `nvidia\strings-disp.exe.txt`, `C:\ProgramData\NVIDIA Corporation\nvtopps\rise\disp.exe` (functions by address as cited above)
- `usb-hid\usb-hid.md`, `usb-hid\hid-caps-output.txt`
- `community\community.md`, `community\manual\PG27AQN_English.txt`

I only re-opened the DDC scan to check the values the routes cite. The route-reported function addresses and file offsets were not re-opened.
