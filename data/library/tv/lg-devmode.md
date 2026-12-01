# LG webOS TVs: developer mode, patches, picture and low-latency control

Researched 2026-12-01. Research only: nothing was sent to any device. "UNCONFIRMED" means no primary source seen.

## Verdict (read this first)

- Developer mode is NOT needed for calibration, picture settings or game settings on LG. All of it goes over the TV's normal network control socket (SSAP, ports 3000/3001) after a one-time on-screen pairing prompt. The TV setting "TV On With Mobile" (General, Devices, External Devices) must be on. Source: https://github.com/chros73/bscpylgtv/blob/master/docs/guides/first_use.md
- Patches: LG TVs with the Alpha 7/9 chips (2019 and later) have an internal test pattern generator (iTPG) driven by the same socket. It draws windows and gradients inside the TV's own picture path, so no sideloaded patch app is needed. Source: https://github.com/chros73/bscpylgtv (README, "Using the internal Test Pattern Generator").
- Developer mode is only needed if we want our own web app on the TV (a custom full-screen patch app). Then the route is the Developer Mode app plus ares-cli.
- Setting everything automatically and reading it back works for LG. Backup is read-then-restore, and LG gives no single "export profile" call. We build it ourselves from the get calls (details below).

## 1. Developer mode and sideloading (official)

Official docs: https://webostv.developer.lge.com/develop/getting-started/developer-mode-app and https://webostv.developer.lge.com/develop/tools/cli-dev-guide

Steps (quoted from LG's page):
1. Install the "Developer Mode" app from the LG Content Store (needs a free LG Developer account), run it, sign in, press the Dev Mode Status button. The TV reboots.
2. In the app, turn Key Server on. The app shows a 6-character passphrase (case sensitive) and the TV address.
3. On the laptop, with ares-cli:
```
ares-setup-device --add tv1 -i "host=TV_IP" -i "port=9922" -i "username=prisoner"
ares-novacom --device tv1 --getkey          # asks for the 6 character passphrase
ares-device --system-info --device tv1      # check the link
ares-package ./patch-app                    # build the .ipk
ares-install --device tv1 com.example.patch_0.0.1_all.ipk
ares-launch  --device tv1 com.example.patch
ares-launch  --device tv1 --close com.example.patch
```
- The TV listens on port 9922, SSH user `prisoner`. Passphrase unlocks a private key the TV serves. The webosbrew page says the key can be fetched at `http://TV_IP:9991/webos_rsa` and checked with `ssh-keygen -y -P PASSPHRASE -f ~/.ssh/webos_rsa`: https://www.webosbrew.org/pages/sdk-configuration
- `ares-launch --hosted APP_DIR` runs a web app from the laptop without installing it (no JS services): official CLI guide above.
- Expiry (official): developer mode turns off after 10 reboots while the TV is offline, or when the session time runs out. When it turns off, installed dev apps are removed. The EXTEND button in the app lengthens the session, but only while time remains. The exact session length is not on that page: UNCONFIRMED (commonly quoted as 50 hours; not seen in an official source here).
- A rooted TV must NOT use the Developer Mode app (webosbrew warning, link above). Owner TVs are presumably not rooted: UNCONFIRMED.
- A Rust replacement for the CLI exists: https://github.com/webosbrew/ares-cli-rs (Apache-2.0, licence read via GitHub API). It has setup-device, novacom getkey, package, install, launch. For the stick this means no Node.js is needed.
- What the dev-mode app can and cannot do: it lets us install and launch our own web app. A normal web app is sandboxed: it cannot call the picture settings service or the calibration endpoint (UNCONFIRMED in LG docs; consistent with bscpylgtv needing the SSAP socket and a luna trick, see section 3). So the app would only draw patches. The laptop still drives settings over SSAP.
- Patch app option: a full-screen canvas web app whose colour is set by messages from the laptop (for example WebSocket to a small server on the laptop) is feasible. It goes through the TV's normal app picture path, so processing and tone mapping apply. Value: tests the real app path, 3840x2160. Cost: 8-bit web colour limits, HDR needs the app to be an HDR-capable surface (UNCONFIRMED). The iTPG is the better patch source for calibration. No existing open-source patch app for webOS was found in this research.

## 2. The network control socket (SSAP), from source

Library: bscpylgtv, MIT, Python, https://github.com/chros73/bscpylgtv (licence via GitHub API: MIT, copyright Karpienski 2017, Bendavid 2019). Windows binaries exist in its releases. Other maintained clients: LGTV Companion (MIT, C++/Windows, https://github.com/JPersson77/LGTVCompanion, its command-line doc is the best map of settings keys) and ColorControl (GPL-3.0, so do not copy its code into a non-GPL kit; https://github.com/Maassoft/ColorControl).

Wire format (from `webos_client.py`, `endpoints.py`):
- WebSocket to `ws://TV:3000` or `wss://TV:3001`. Frame: `{"id":N,"type":"request","uri":"ssap://<endpoint>","payload":{...}}`. Success has `payload.returnValue == true`.
- First connect shows a pairing prompt on the TV and returns a `client-key`; store it (bscpylgtv stores it in `.aiopylgtv.sqlite`). Pairing types in `constants.py`: PROMPT, PIN, COMBINED, LGSWITCH-PIN. The exact register message layout: UNCONFIRMED (not read; read `webos_client.py` register code before porting).
- Calibration endpoint: `externalpq/setExternalPqData` (set) and `externalpq/getExternalPqData` (get).
- Calibration payload (read from source):
```
{"command": CMD, "profileNo": 0, "programID": 1,
 "picMode": "expert1",                      # only on CAL_START
 "data": base64(raw array bytes), "dataCount": N,
 "dataType": "unsigned integer16" | "unsigned char" | "float",
 "dataOpt": 0 apply | 1 apply and save | 2 reset}
```
- Command strings (`cal_commands.py`): `CAL_START`, `CAL_END`, `1D_DPG_EN`, `1D_DPG_DATA`, `GET_1D_DPG_DATA`, `BT709_3D_LUT_DATA`, `BT2020_3D_LUT_DATA`, `GET_3D_LUT_DATA`, `1D_2_2_EN`, `1D_0_45_EN`, `GET_1D_2_2_EN`, `GET_1D_0_45_EN`, `3BY3_GAMUT_EN`, `BT709_3BY3_GAMUT_DATA`, `BT2020_3BY3_GAMUT_DATA`, `HDR_3BY3_GAMUT_DATA`, `GET_3BY3_GAMUT_DATA`, `GET_HDR_3BY3_GAMUT_DATA`, `1D_TONEMAP_PARAM`, `DOLBY_CFG_DATA`, `BRIGHTNESS_UI_DATA`, `CONTRAST_UI_DATA`, `BACKLIGHT_UI_DATA`, `COLOR_UI_DATA`, `PTN_SINGLE_WINBOX_ATTR`, `PTN_SINGLE_GRADATION_ATTR`, `PTN_CTRL`.
- Data shapes: 1D LUT `(3,1024)` uint16, 15-bit values (unity = arange(0,32768,32)). 3D LUT `(N,N,N,3)` uint16 with N=17 on Alpha 7 chips (W..H model codes) and N=33 on Alpha 9 (W..O/G codes), value range 0-4095. 3x3 matrices float32 `(3,3)`. Model code comes from `model_name` of `getCurrentSWInformation` (`HE_DTV_W22O...`, chip = characters 8-11). Unity-LUT generator and the exact element order of 3D LUT (the aiopylgtv source flips the last axis): read `constants.py` and `utils` before porting.
- Safety (author's warning, README): "Messing with the calibration data COULD brick your TV in some circumstances, requiring a mainboard replacement." Tested mainly on 2018 Alpha 7/9 and 2019/2021/2022 Alpha 9. Treat 2023+ as UNCONFIRMED, Light Illusion also says LG's calibration command set is inconsistent across years: https://lightillusion.com/lg_manual.html

Session rules: calibration commands only work between `CAL_START` (with a picture mode) and `CAL_END`. SDR, HDR10/HLG and Dolby Vision data are separate and the TV must be receiving that signal type. SDR modes: cinema, expert1, expert2, game, technicolorExpert, filmMaker. HDR10: hdr_cinema, hdr_game, hdr_technicolorExpert, hdr_filmMaker. DV: dolby_cinema_bright, dolby_cinema_dark, dolby_game.

## 3. Patch display from the TV (iTPG)

From `webos_client.py` (2019 and later models; "can be broken in many different ways in a given firmware version / picture mode"):
- Window: `{"command":"PTN_SINGLE_WINBOX_ATTR","fillR":0-1023,"fillG":..,"fillB":..,"winId":0-9,"width":100-7680,"height":56-4320,"startX":0-7579,"startY":0-4263,"programID":1}`
- Control: `{"command":"PTN_CTRL","enable":"true"|"false","numOfBox":0-10,"ptnType":0,"programID":1}`. `enable` must be a string on newer firmware (a bool on older).
- Gradation: `PTN_SINGLE_GRADATION_ATTR` with barId, strideSize, startR/G/B, stepR/G/B; `ptnType` 1 vertical, 2 horizontal.
- Level range: 2019 models want full range 10-bit (0-1023) in HDR10; 2020+ want limited range 10-bit (64-940); all want full range 0-1023 in Dolby Vision (README).
- Method used by the maintainer's script (`docs/scripts/lg-itpg-manual-measure-from-csv.py`): window 0 is a full-screen black background, window 1 is the patch, then `PTN_CTRL numOfBox=2`. Always re-send the complete state of both windows before each patch. Optional black-frame insertion between patches. Screen size is always the native panel size (3840x2160), not the signal.
- CSV patch sets in the repo: rgbw and 22-point white balance, full and limited 10-bit: https://github.com/chros73/bscpylgtv/tree/master/docs/scripts/csv
- Fit for the kit: the laptop sends a patch, waits for the TV to settle, reads the i1Display Pro through ArgyllCMS, repeats. No HDMI needed, no app needed, no dev mode.

## 4. Picture settings (read and set)

Read: `settings/getSystemSettings` payload `{"category":"picture","keys":["backlight","contrast",...]}` (a documented-by-use public endpoint). This returns real values, so read-back verification works.

Set, two routes (both in `webos_client.py`):
- `settings/setSystemSettings` `{"category":"picture","settings":{...}}`: direct SSAP; `set_system_picture_mode` needs webOS 9 (2024) or newer.
- Luna route: `com.webos.settingsservice/setSystemSettings` via the "alert" trick: `system.notifications/createAlert` with a button whose `onClick` is `luna://<uri>` and `params`, then `closeAlert`. It is a hack: the luna reply is never returned (LGTV Companion's author calls it "a black hole"). Therefore every luna write MUST be verified by a later `getSystemSettings` read.
- Per-input, per-mode category string: `picture$<input>.<picMode>.2d.x` for values; `picture$<input>.x.2d.<range>` for the picture mode, with ranges `sdr, sdrALLM, hdr, hdrALLM, technicolorHdr, technicolorHdrALLM, dolbyHdr, dolbyHdrALLM`. Inputs: `hdmi1..hdmi4`, `hdmi1_pc` etc.
- Picture mode names (set_picture_mode docstring): cinema, eco, expert1, expert2, filmMaker, game, normal, personalized, photo, sports, vivid, hdrCinema, hdrCinemaBright, hdrExternal, hdrFilmMaker, hdrGame, hdrPersonalized, hdrStandard, hdrVivid, dolbyHdrCinema, dolbyHdrCinemaBright, dolbyHdrDarkAmazon, dolbyHdrGame, dolbyHdrPersonalized, dolbyHdrStandard, dolbyHdrVivid.
- Keys (LGTV Companion doc https://github.com/JPersson77/LGTVCompanion/blob/master/Docs/Commandline.md and per-model dumps `docs/available_settings_C8/C9/C2/G5.md` in bscpylgtv):
  - Basics: backlight, contrast, brightness, color, tint, sharpness, hSharpness, vSharpness, colorTemperature, colorGamut (auto|extended|wide|srgb|native), gamma (low|medium|high1|high2), blackLevel, dynamicContrast, dynamicColor, peakBrightness, localDimming, smoothGradation, energySaving, ambientLightCompensation (the light sensor), eyeComfortMode.
  - Processing off: noiseReduction, mpegNoiseReduction, superResolution, edgeEnhancer, realCinema, truMotionMode (needs `current_app:true`), truMotionJudder, truMotionBlur, motionPro, motionProOLED, aiPicture, aiBrightness.
  - White balance: `whiteBalanceMethod` ("2" for 2-point; 20-point arrays `whiteBalanceRed/Green/Blue` (22 values on 2019+, 20 on 2018) plus `adjustingLuminance`; 10-point arrays `*10pt` on 2019+), `whiteBalanceColorTemperature` (cool|medium|warm1|warm2|warm3), `whiteBalancePoint`, `whiteBalanceIre`, `whiteBalanceCodeValue`, `whiteBalanceRedGain/GreenGain/BlueGain` and `*Offset` (2-point), `whiteBalanceLuminance`, `whiteBalancePattern`, `whiteBalanceApplyAllInputs`.
  - CMS: `colorManagement{Hue|Saturation|Luminance}{Red|Green|Blue|Cyan|Magenta|Yellow}`, `colorManagementColorSystem`.
  - `keyListForCopyWb` and `keyListForCopyCms` in the per-model dumps list exactly which keys make up the white balance and CMS groups. Use them as the backup key lists.
- Calibration side: uploading a 1D LUT greys out the user white balance, gamma and colour space controls and ignores the service-menu white balance (README). Choose one route per picture mode: either menu white balance (2/10/22-point, no LUT) or LUT upload (1D + 3D), not both. Service-menu white balance: luna `com.webos.service.pqcontroller/setWhiteBalance` `{"colorTemp":"warm","gain":[r,g,b],"offset":[r,g,b]}` (0-255 each; 2020+; UNCONFIRMED on newer firmware).
- Reset to factory (calibration data only): `reset_factory_data_sdr` sends dataOpt 2 with empty arrays for 1D, 3D BT.709/BT.2020 and gamut commands; `reset_factory_data_hdr10` for HDR10.

## 5. Low latency and game settings

All are keys in the `other` category through the luna route (so write, then read back with `getSystemSettings`). Source: LGTV Companion command-line doc and `-settings_other` key list (link in section 4).
- Game Optimizer per input: `gameMode` object `{"hdmi1":"off|on",...}`, plus `gameOptimizationHDMI1..4` ("on"/"off"; labelled Instant Game Response on 2020 models).
- Global: `gameOptimization` (VRR and G-Sync), `inputOptimization` (auto|on|standard|boost; "Prevent Input Delay"), `freesync`, `freesyncOLEDHDMI1..4`, `freesyncLCDHDMI1..4`, `freesyncSupport`, `enableQuickGame`.
- Related: `uhdDeepColorHDMI1..4` ("HDMI Ultra HD Deep Color", needed before game optimisation works per LG support: https://www.lg.com/us/support/help-library/lg-tv-how-to-turn-on-game-optimizer--20153119199646), `hdmiPcMode` (PC mode per input; or `com.webos.service.eim/setDeviceInfo` `{"id":"HDMI_1","icon":"pc.png","label":"PC"}`), `colorimetryHDMIn`, `eotfHDMIn`, `blackStabilizer`, `whiteStabilizer`, `gameAdjustContrast`, `gameBlackLevel`, `gameColorDepth`, `gameGenre`.
- ALLM (official behaviour, LG support https://www.lg.com/us/support/help-library/lg-tv-how-to-enable-allm-game-optimizer-and-game-dashboard--20154860259552): ALLM is set from the Game Optimizer menu. When ALLM switches the TV to the game picture mode, picture settings cannot be adjusted. Calibration therefore needs the console/PC ALLM signal off, or the data must be written to the `sdrALLM`/`hdrALLM` picture-mode slots (separate slots exist, see range list in section 4).
- The luna route can fail on some firmware: LGTV Companion issue #331 shows `-gameoptimization` returning "Cannot relay luna response" (the author says that is normal; check the TV). Always read back.
- Display latency: LG does not expose a latency readout over the network (UNCONFIRMED). Measure with a photodiode or the colorimeter's flash mode, outside this scope.

## 6. Backup and restore (build it ourselves)

No LG call exports a full profile. Plan:
1. Backup per (input x picture mode x signal type): `getSystemSettings` for the full key list of `picture` and `other` (take the key list from the per-model `available_settings_*.md` dumps, and `keyListForCopyWb/Cms/Psm`), and the picture mode itself.
2. Backup of calibration data: `get_1d_lut`, `get_3d_lut`, `get_3by3_gamut_data`, `get_3by3_gamut_data_hdr`, the two gamma flags (`GET_1D_2_2_EN`, `GET_1D_0_45_EN`). bscpylgtv writes them to `.1dlut`, `.3dlut`, `.matrix` files (`get_calibration_data`). Those calls need an active `CAL_START` session for the right picture mode (UNCONFIRMED whether gets work outside a session; the README says calibration commands run only in calibration mode).
3. Restore: re-upload the saved arrays with dataOpt 1, restore the keys, restore the picture mode. Verify by reading everything back and comparing. Factory reset of uploaded calibration is the fallback (`reset_factory_data_*`).
4. The reading of the unity/identity state: the "unity" LUT is a valid state. A TV that was never calibrated returns factory data, and restoring that by uploading it may differ from a reset: prefer reset (dataOpt 2) when the backup came from a never-calibrated mode (inference, UNCONFIRMED).

## 7. What needs what

| Job | Dev mode | Pairing only | Notes |
|---|---|---|---|
| Show patches (iTPG) | no | yes | 2019+ |
| Show patches (own web app) | yes | yes | draws only, laptop drives |
| Read picture or game settings | no | yes | real values returned |
| Set picture settings via SSAP | no | yes | webOS 9+ for picture mode |
| Set picture or game settings via luna | no | yes | no reply, read back |
| Upload 1D/3D LUT, matrices | no | yes | inside CAL_START/CAL_END |
| Service menu white balance, TPC/GSR | no | yes | luna, 2020+ |
| Install/launch own app | yes | n/a | ares-cli or ares-cli-rs |

## 8. Risks

- Brick warning from the bscpylgtv author for calibration data. Never write LUTs on a model that is not in the tested list without a reset path.
- Luna writes are blind. Read back every one.
- Firmware changes the command set (Light Illusion; C3 `enable` bool to string change). Pin per-firmware behaviour in a table, test on one TV first.
- Dev mode expires; installed dev apps vanish at expiry.
- LG Calman AutoCal is only validated on North American models (https://www.portrait.com/resource-center/lg-calman-ready-tvs-regional-support/). The open path is not region-gated as far as the sources show: UNCONFIRMED for EU/UK units.
- ColorControl is GPL-3: do not copy its code. bscpylgtv and LGTV Companion are MIT.

## 9. Rust plan

- WebSocket client: `tokio-tungstenite` with rustls; self-signed wss on 3001 needs a custom verifier (or use plain ws on 3000 on a home network).
- Pairing and key store: a small JSON file next to the stick.
- Commands as data: one table (JSON) mapping calibration command names to strings, shapes and dtypes, and one table mapping settings keys to category templates. One generic request function reads both.
- LUT payloads: `Vec<u16>` little-endian bytes, base64 (`base64` crate); `dataCount` is the element count.
- Cube/Argyll .cal readers: port `read_cube_file`, `read_cal_file` after reading their source (UNCONFIRMED here).
- Luna helper: createAlert then closeAlert, then verify with `getSystemSettings`.
- ares-cli-rs is a Rust crate (Apache-2.0) for optional app install; it can be called as a library or a bundled binary.
- Loop: iTPG patch, wait, read meter (ArgyllCMS), adjust, write, read back.

## Sources

- https://webostv.developer.lge.com/develop/getting-started/developer-mode-app (official)
- https://webostv.developer.lge.com/develop/tools/cli-dev-guide (official)
- https://www.lg.com/us/support/help-library/lg-tv-how-to-enable-allm-game-optimizer-and-game-dashboard--20154860259552 (official)
- https://www.lg.com/us/support/help-library/lg-tv-how-to-turn-on-game-optimizer--20153119199646 (official)
- https://github.com/chros73/bscpylgtv (MIT): README, `bscpylgtv/webos_client.py`, `endpoints.py`, `cal_commands.py`, `constants.py`, `docs/guides/first_use.md`, `docs/scripts/lg-itpg-manual-measure-from-csv.py`
- https://github.com/bendavid/aiopylgtv (original; payload and dataType map)
- https://github.com/JPersson77/LGTVCompanion (MIT), Docs/Commandline.md, issue #331
- https://github.com/Maassoft/ColorControl (GPL-3.0)
- https://github.com/webosbrew/ares-cli-rs (Apache-2.0), https://www.webosbrew.org/pages/sdk-configuration
- https://lightillusion.com/lg_manual.html
- https://www.portrait.com/resource-center/lg-calman-ready-tvs-regional-support/
