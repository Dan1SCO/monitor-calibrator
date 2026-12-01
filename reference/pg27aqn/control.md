# ROG Swift PG27AQN (DISPLAY2): control and read-back without the OSD

Date: 2026-11-30. READ-ONLY research: nothing was written to the monitor or Windows; no gassist set tool; no colorimeter.
Files here: `ddc-read.ps1` (read-only DDC/CI reader; a later edit by someone else replaced my first version, the current one
takes `-Codes "10,16"` and `-NoCaps`, default scans 0x00-0xFF; neither version declares or calls SetVCPFeature),
`ddc-read-output.txt` (first run, caps + standard/manufacturer codes), `ddc-read-full-scan.txt` (0x00-0xFF scan).

## Answer first
- DDC/CI WORKS on DISPLAY2 through the normal Windows dxva2 path (same API as `msi-monitor-tools\ddc.ps1`), even though the
  monitor has the G-SYNC module. A physical-monitor handle exists ("Generic PnP Monitor"), caps string and VCP reads succeed.
  So write and read-back of brightness, contrast, colour preset and R/G/B gain is possible with VCP 0x10/0x12/0x14/0x16/0x18/0x1A.
  (Writes NOT tested, by instruction. Whether a write sticks and persists per mode is unknown until tested.)
- G-Assist cannot do monitor presets or colour for this monitor right now (monitor_preset "not available").
- ASUS software (DisplayWidget Center, Armoury Crate) is NOT installed. Whether DisplayWidget Center supports this model is not confirmed.
- Best calibration-loop path: DDC/CI VCP 0x16/0x18/0x1A gains + 0x14 preset, read back with the same calls. Needs a write test.

## 1. DDC/CI (measured)
Capabilities string (DISPLAY2):
`(prot(monitor)type(lcd)model(ROG PG27AQN)cmds(01 02 03 06 07 0C E3 F3)vcp(00 02 03(01) 04 05 08 0B 0C 10 12 14(03 04 05 06 07 08 09 0B 0C) 16 18 1A 2E 52 59 5A 5B 5C 5D 5E 62 72(00 78 FF) 8A 8D AC AE B6 C0 C8 C9 CA CC(02 14) DC DF E2 E3 E6)mccs_ver(2.2)vcpname(10(Brightness))mswhql(1))`
- MCCS 2.2. Command 0C (Save Current Settings) is declared.
- 0x14 preset values declared: 03=4000K, 04=5000K, 05=6500K, 06=7500K, 07=8200K, 08=9300K, 09=10000K, 0B=User1, 0C=User2
  (MCCS names from https://www.ddcutil.com/vcpinfo_output/). The OSD lists 4000/5000/6500/7500/8200/9300/10000K + User
  (PG27AQN manual, https://dlcdnets.asus.com/pub/ASUS/LCD%20Monitors/PG27AQN/PG27AQN_English.pdf, section 3.1.2 "Color").

Current values read (what the monitor is set to now; which OSD mode is active is NOT known):
| VCP | meaning (MCCS) | cur | max | note |
|---|---|---|---|---|
| 10 | Brightness | 250 | 450 | range is 0-450, not 0-100; 250 is not a percent. Scale unknown. |
| 12 | Contrast | 100 | 150 | max 150 |
| 14 | Colour preset | 5 | 1280 (0x0500, ignore max) | 5 = 6500K |
| 16/18/1A | Gain R/G/B | 100/100/100 | 150 each | gain range 0-150, 100 = neutral default presumably |
| 72 | Gamma | 30720 = 0x7800 | | high byte 0x78 = 2.20 absolute (per ddcutil decode of the same value on the PG278Q, https://github.com/ddccontrol/ddccontrol/issues/84). OSD gamma 1.8/2.0/2.2/2.4/2.6 so this probably reads the selected gamma. |
| 59-5E | six-axis saturation/hue (MCCS) | 127 each | 255 | six-axis saturation (OSD has it); neutral = 127 |
| 8A | Colour saturation | 158 | 200 | |
| 2E | Gray scale expansion | 3 | 3 | maybe Dark Boost-related (guess) |
| 0B / 0C | Colour temp increment / request | 1 / 3500 | | |
| DF | VCP version | 514 = 2.2 | | |
| E2 E3 E6 E0 E1 DC CC | manufacturer / caps-declared | 94, 100, 0, 0, 0, 0, 0 | | meaning unknown |
| F9-FF | manufacturer, undeclared | 52, 4608, 257/3855, 3, 57, 2233, 8192/128 | | meaning unknown (other ASUS monitors give no meaning either: https://github.com/ddccontrol/ddccontrol/issues/84) |
| AC AE | H/V frequency | 44842, 36000 | | AE 36000 = 360.00 Hz |
| B6 C0 C8 C9 | tech type, usage time, controller type, firmware | 515, 26108, 8959, 13245 | | informational |
| 02 52 CA | new control value, active control, OSD/button | 2, 255, 2 | | |

Not readable: 0x60 (input), 0x6C/6E/70 (black level), 0xD6 (power), 0x13, 0x1F, 0x73 etc.
Black-level offset VCPs do not answer, so only gain (white balance), not offset, is adjustable by DDC.

G-SYNC module routing: the answer is that DDC reaches the module's scaler normally on this PC; nothing special was needed.
Unknown: whether writes are accepted while G-SYNC/VRR is active, and write latency. Other-model note: a PG42UQ firmware
analysis lists 0x14/16/18/1A as RW and hidden 0x6C/6E/70 as writable (https://github.com/schlarpc/asus-pg42uq-firmware-re/blob/main/ddc_surface.md);
that does not apply to the PG27AQN (those reads fail here).

Caveats to check before a loop:
1. In the OSD, sRGB GameVisual mode locks Color Temp, Brightness, Contrast, Gamma (manual section 3.1.2); VCP writes there may be
   ignored. Other modes (Racing, Cinema, RTS/RPG, Scenery, G-SYNC Esports) allow user colour temp; RGB gain probably needs
   Color Temp = User (0x14 = 0x0B), as on other monitors (e.g. touching a gain switches the preset to User 1,
   https://github.com/andres-valencia/ddc-toolkit/blob/main/REGISTERS.md for a Lenovo; unverified on ASUS).
2. The caps string of ASUS monitors can lie; trust a write-then-read test, not the string.
3. No VCP for "current GameVisual mode" was identified (0xDC DisplayMode reads 0; not declared as the mode selector in practice). Mode
   switching through DDC is therefore UNKNOWN and probably not possible; modes might be switched only by OSD or ASUS software.

## 2. G-Assist (gassist_query_feature_status, gassist_help, gassist_list_all_plugins)
- monitor_preset: "not available". gsync: "ROG PG27AQN: fullscreen and windowed applications" (G-SYNC on, plus the MSI listed).
  gsync_pulsar, adaptive_color, adaptive_brightness: not available. reflex: no Reflex game running.
- gassist_help lists no colour or preset function. No plugins installed.
- The tool schema does contain gassist_set_display_color_temp/gamma/rgb_gain/brightness/contrast/color_balance and
  gassist_set_monitor_preset, but there is no read-only query for current colour values (query_feature_status has no
  colour feature). Whether they work on this monitor could only be learned by a set call (not allowed here). They are described as
  native-G-SYNC-only; this monitor is native G-SYNC. They likely drive the NVIDIA driver's display-colour path
  (NvAPI, probably DDC-based, unconfirmed), so DDC (section 1) is the more direct, readable route.

## 3. ASUS software
- Installed: no. No ASUS packages (Appx, Uninstall registry, services other than AsusCertService stopped, no processes).
  Leftover folders: `C:\ProgramData\ASUS\ARMOURY CRATE Diagnosis`, `...\AsusInstaller`, `C:\Program Files (x86)\ASUS\AsusCertService`.
- DisplayWidget Center: ASUS FAQ says control brightness, contrast, colour temperature, GameVisual/Splendid/Preset modes, App Tweaker,
  and import/export of settings (https://www.asus.com/us/support/faq/1050223/ and
  https://www.asus.com/us/content/monitor-software-osd-displaywidgetcenter/). Support is per model, listed in the product specs.
  The PG27AQN spec page (https://rog.asus.com/monitors/27-to-31-5-inches/rog-swift-360hz-pg27aqn-model/spec/) does not list DisplayWidget Center
  and the ASUS support page for the PG27AQN lists only Armoury Crate (v3.3.6.0, 2025/11/04) as utility
  (https://www.asus.com/au/supportonly/pg27aqn/helpdesk_download/). So: probably NOT supported, not proven.
- Armoury Crate: PG27AQN is on its Aura Sync (lighting) support list (https://www.asus.com/us/support/faq/1044426/), and that is
  lighting only; no colour controls documented, and Aura needs the USB-B cable.
- TFTCentral says DisplayWidget Center import/export is a profile file on supported models and that an AI-agent CLI exists since 6 Aug 2026
  (https://tftcentral.co.uk/articles/easy-asus-monitor-adjustment-and-download-our-best-settings-displaywidget-center-guide), not checked for this model.
- Not determined: file format of any export; whether a CLI exists for PG27AQN.

## 4. Recommendation for a calibration loop
1. Reliable path: DDC/CI via dxva2 (own script, modelled on `..\ddc.ps1`): set 0x14=0x0B (User), write 0x16/0x18/0x1A (0-150), read back,
   measure, iterate; use brightness 0x10 (0-450 range, work out cd/m2 with the colorimeter) for the luminance target. Gamma 0x72 (0x7800 = 2.2) may be writable.
   Persist: "Save Current Settings" is DDC/CI command 0x0C (dxva2 `SaveCurrentSettings`), declared in cmds(); test it.
2. Needed tests when writes are allowed (all untested): does a write change the screen; does the OSD show the same value; does it survive
   power cycle and mode switch; are gains stored per GameVisual mode; does sRGB mode accept writes; do reads work while G-SYNC active.
3. Mode switching: no known VCP. Probably OSD or an ASUS tool only. Calibrate one mode via DDC (per-mode gains if the monitor stores them per mode), switch mode with
   OSD for the others, and read back (0x14/0x16/0x18/0x1A) to verify.
4. G-Assist: not usable for read-back; unknown for writes. DisplayWidget Center: only if it detects the monitor; install is a decision to take (not done).
5. The owner's dark room: monitor faces away from the main one; run measurements with the sensor on the PG27AQN screen only after the MSI session ends (colorimeter busy).

## Could not determine
- Which OSD GameVisual mode is active now; meaning of 0xE0-0xFF manufacturer codes; DDC write behaviour; persistence; DisplayWidget Center support for this model;
  whether gassist colour setters work here; brightness scale (250/450).
