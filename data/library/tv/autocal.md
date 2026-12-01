# Can open-source tools do TV AutoCal (Calman-style) over the network?

Researched 2026-12-01. Every fact has a URL. "UNCONFIRMED" means no primary source seen. Nothing was tried on a TV.

## Verdicts

| Brand | Verdict | Why in one line |
|---|---|---|
| LG webOS | Automatic | Open MIT library uploads 1D/3D LUTs and resets factory data over the network. Our own loop around it is all that is missing. |
| Samsung Tizen | Partially | Open tools set 2-point/20-point white balance, CMS and gamma over the network, but only for manual use. Wire protocol not documented in anything we read. |
| Sony BRAVIA | Menu-guided only | The only write path is Sony's own "Calman for BRAVIA" app speaking a private protocol. The public REST/IRCC API cannot set white balance. |

No open-source tool does the whole Calman loop (measure, adjust, re-measure) for any brand. For LG, the TV side exists and the loop is ours to write. The kit already has ArgyllCMS for the meter.

## LG (webOS)

Models Calman AutoCal supports (Calman Ready; 2018 to 2026, Alpha 5/7/8/9/11 chips, OLED and QNED/NanoCell): https://www.portrait.com/resource-center/calibrating-lg-tvs-with-calman/ and https://store.portrait.com/calman-home-for-lg.html
- AutoCal is only validated on North American models (suffixes AAA, AUA, PUA and so on). Other regions "may not be available": https://www.portrait.com/resource-center/lg-calman-ready-tvs-regional-support/
- Open tools cover fewer models than Calman. aiopylgtv lists 2018 and 2019 Alpha 7/9 only: https://github.com/bendavid/aiopylgtv/ . bscpylgtv's chip table covers W18 to W26 (2018 to 2026) and says it was extensively tested on 2018 Alpha 7/9 and 2019/2021/2022 Alpha 9: https://github.com/chros73/bscpylgtv/ and https://github.com/chros73/bscpylgtv/blob/master/bscpylgtv/webos_client.py
- ColourSpace's own LG list, 2017 to 2026, says LG's calibration command protocol is "inconsistent" between models and years, and some EU models lack LUT calibration until reconfigured: https://lightillusion.com/lg_manual.html

Protocol, from bscpylgtv source (https://github.com/chros73/bscpylgtv/blob/master/bscpylgtv/webos_client.py and .../endpoints.py):
- WebSocket to the TV, port 3000 (ws) or 3001 (wss). JSON frames `{id, type:"request", uri:"ssap://...", payload}`. First connect shows a pairing prompt and returns a `client-key` to store.
- Calibration is one SSAP endpoint, `ssap://externalpq/setExternalPqData` (`CALIBRATION` in endpoints.py, read 2026-12-01; `GET_CALIBRATION` is `externalpq/getExternalPqData`), with payload `{command, profileNo:0, programID:1, picMode?, data(base64 of raw array), dataCount, dataType, dataOpt}`. `dataOpt`: 0 apply, 1 apply and save, 2 reset. Reading back is `externalpq/getExternalPqData` with `{command}`.
- Session = `CAL_START` with a picture mode, then commands, then `CAL_END`.
- Luna calls (internal service bus) go through a trick: create an alert whose button calls the luna URI, then close it. Replies are not readable. Used for `com.webos.service.pqcontroller/setWhiteBalance`, `.../setProperties`, `com.webos.settingsservice/setSystemSettings`.
- Exact `command` string constants and `dataType` codes live in the library's calibration constants file. UNCONFIRMED here (not read). Read them before porting.

What can be written (bscpylgtv README, https://github.com/chros73/bscpylgtv/):
- 1D LUT (`upload_1d_lut`, from `.cube` or Argyll `.cal`). 3D LUT BT.709 and BT.2020 slots (`upload_3d_lut_bt709`, `upload_3d_lut_bt2020`, from `.cube`). Alpha 9: 33-point cube. Alpha 7: 17-point.
- 3x3 gamut matrices, de-gamma/re-gamma switches (`set_1d_en_2_2`, `set_1d_en_0_45`), HDR10 tone-map parameters (2019+), Dolby Vision config, OLED light, contrast, brightness, colour, internal test-pattern generator (2019+).
- White balance 2-point from 2019 models; 1D LUT upload makes the user-menu gamma, colour space and white balance controls grey and ignores the service-menu white balance. Service-menu white balance: `set_sm_white_balance warm R G B` (2020+).
- No separate CMS call: colour correction is the 3D LUT. Picture modes: SDR `cinema expert1 expert2 game technicolorExpert filmMaker`; HDR10 `hdr_*`; Dolby Vision `dolby_cinema_bright dolby_cinema_dark dolby_game`. SDR, HDR10 and Dolby Vision data are separate, and the TV must be receiving that signal type.
- A 22-point white balance GUI built on bscpylgtv exists (manual, 2018 to 2023): https://www.avsforum.com/threads/lg-white-balance-gui-for-manual-calibration.3275621

Exact commands (from the README example, replace the IP; https://github.com/chros73/bscpylgtv/):
```
bscpylgtvcommand IP set_input HDMI_2
bscpylgtvcommand IP start_calibration expert1
bscpylgtvcommand IP set_bypass_modes_sdr true -s        # unity 1D LUT, same as a DDC reset
bscpylgtvcommand IP upload_1d_lut_from_file "x.cal"
bscpylgtvcommand IP upload_3d_lut_bt709_from_file "x.cube" -s
bscpylgtvcommand IP upload_3d_lut_bt2020_from_file "y.cube" -s
bscpylgtvcommand IP end_calibration
```
Read back and back up: `get_calibration_data` reads 1D LUT, 3D LUT, gamma transforms and 3x3 gamut data into `.1dlut`, `.3dlut`, `.matrix` files (same source file as above).
Pairing note: a webOS 26 handshake change broke clients; ColorControl and LGTVCompanion shipped fixes (https://github.com/Maassoft/ColorControl/releases/ , https://github.com/JPersson77/LGTVCompanion/releases). bscpylgtv webOS 26 status: UNCONFIRMED.

Safety:
- The README warns that calibration data "COULD brick your TV in some circumstances, requiring a mainboard replacement". Implemented functions "SHOULD be safe", no guarantee. https://github.com/chros73/bscpylgtv/
- Back up with the get commands first. Undo with `reset_factory_data_sdr|hdr10|dovi`. Uploading an empty list resets one LUT (`dataOpt` 2 in the source above).
- Do not use `set_dolby_vision_config_data` on 2020+ models (README).

Licences:
- bscpylgtv: MIT. https://github.com/chros73/bscpylgtv/
- aiopylgtv: licence not seen. UNCONFIRMED (https://github.com/bendavid/aiopylgtv/).
- ColorControl: GPL-3.0, C#, no sign it uploads LUTs; it sets picture options and has its own EOTF colour profiles (https://github.com/Maassoft/ColorControl/ , https://github.com/Maassoft/ColorControl/blob/master/LICENSE.txt). LUT upload there: UNCONFIRMED.
- LGTVCompanion: MIT, C/C++, power and settings only, no calibration found (https://github.com/JPersson77/LGTVCompanion).
- DisplayCAL has no LG upload; an integration request is open since 2023 (https://github.com/eoyilmaz/displaycal-py3/issues/254). So nobody has joined Argyll to LG yet in public.

Rust: yes. It is a WebSocket plus JSON plus base64 job. Crates `tokio-tungstenite`, `serde_json`, `base64`, and a rustls config that accepts the TV's self-signed certificate on 3001. Existing Rust webOS crates do remote control only and no calibration: `tv-rs-webos` (MIT, 0.7.1, unverified on hardware by its own README, https://crates.io/crates/tv-rs-webos) and `lg-webos-client` (non-standard licence, last update 2023, https://crates.io/crates/lg-webos-client). Plan: port the calibration part of bscpylgtv (about one Python file, MIT) and use `tv-rs-webos` only for ideas. One claim to check on a real TV: `tv-rs-webos` says webOS 23 and later drop the plaintext port 3000 (https://docs.rs/tv-rs-webos/latest/tv_rs_webos/client/struct.WebosClient.html). That looks like a source claim, not tested here.

## Samsung (Tizen)

Calman Ready models (2020 to 2025 QLED, OLED, Frame, Serif, Sero, Terrace, many UHD): lists at https://www.portrait.com/resource-center/samsung-2020-2024-autocal-guide/ and https://www.portrait.com/resource-center/calman-home-for-samsung-walkthrough/ . 2025 includes QN90F, QN95F, QN990F, S95F, S90F, S85F and others. Frame 2024/2025 listed too (The Frame LS03D, LS03F).

Calman side:
- TV setting: Settings > Connection > Network > Expert Settings > IP Remote > enable. Calman connects by IP and an on-TV permission prompt appears. The guide says Calman calibrates "via local network" and calls the network link the "IP DDC connection" (checked 2026-12-01 against the page; an earlier draft quoted a phrase "Samsung's integrated calibration interface" that is not on it). Serial (RS-232 via ExLink) is also supported, and the Cal-Day and Cal-Night modes appear over IP only after a first serial connection. https://www.portrait.com/resource-center/samsung-2020-2024-autocal-guide/
- Calman writes: picture mode reset ("Full DDC Reset"), 2-point white balance (SDR 20% and 100%; HDR 30% and 80%), multipoint greyscale (points picked in the AutoCal dialog; the guide gives no count, 20-point comes from the Light Illusion thread below), CMS (Custom colour space, saturation sets, multipoint CMS in Cal modes). Gamma, brightness, contrast too. Same page.
- Some steps stay manual: HDR tone mapping to Static and Custom colour to BT.2020 are set on the OSD by hand.

Open-source and free tools (all aimed at manual calibration, none runs a measure loop):
- SamsungController (C#, .NET 10, cross-platform web UI over the IP remote interface). Controls the picture menu items Samsung exposes. https://www.avsforum.com/threads/samsungcontroller-web-based-samsung-menu-controls-via-ip-remote.3351007/ . Repo is under user whipstein ("Cross-platform Samsung TV control and protocol research utility", https://safaia.net/whipstein). Licence and exact URL: UNCONFIRMED. Author says it was "vibe coded".
- Samsung Remote Control (Windows, free .exe, closed source): picture mode, brightness, contrast, gamma, 2-point and 20-point white balance, RGBCMY colour space, undo, export. Tested on an S90C. https://lightillusion.com/forums/display-calibration-8/samsung-remote-control-for-manual-calibration-windows-1631.html
- ColorControl has a Samsung controller (presets, service menu opener "FactoryMenu"), GPL-3.0. https://github.com/Maassoft/ColorControl/ and https://github.com/Maassoft/ColorControl/releases/tag/v9.9.0.0 . Whether it writes white balance: UNCONFIRMED.

Protocols found:
- Samsung's consumer "IP Control" is undocumented JSON-RPC 2.0 over HTTPS, port 1516 (2020+) or 1515 (2019 and earlier), needs IP Remote on, pairing by `createAccessToken` with an on-TV prompt, token reused. Picture setters exist: `contrastControl`, `brightnessControl`, `sharpnessControl`, `colorControl`, `tintControl`, `backlightControl`, `colorToneControl`. On a Frame 2024 most setters from the wider method list return "Method not found", and it was only tested on Frame models. White balance methods on other models: UNCONFIRMED. Source: https://github.com/TheFab21/ha-samsungtv-smart/blob/master/IP_Control_Protocol_Reference.md (MIT-licensed sibling: https://github.com/anjulahettige/home-assistant-samsung-tv-ip-control).
- Whether Calman and the tools above use this JSON-RPC port, the older WebSocket remote (8001/8002), or something else for white balance and CMS: UNCONFIRMED. Not stated in any source read. This is the main gap. Next step: sniff Calman or SamsungController traffic against a TV (rea has `inspect_pcap_capture`), or read SamsungController's source once its URL is confirmed.
- The service-menu path (deeper white balance, fan-out to panel controller) exists in the community, for example a Samsung S95F "display lab" that talks to the panel controller over an internal USB link from a shell on the TV. That needs code running on the TV and is far outside "over the network": https://github.com/TheMHD1/samsung-s95f-display-lab/blob/main/docs/advanced/tv-calibration/HOW-THE-TOOLS-WORK.md . Do not use.

What can be written: 2-point and 20-point white balance, gamma, CMS (RGBCMY hue/saturation/lightness), basic picture values. No LUT upload found for Samsung. Picture-mode reset exists in Calman ("Full DDC Reset"); the open tools offer undo and export of settings only (same forum thread).

Safety: all settings are menu-level and reversible by picture mode reset. No brick warnings found. Cal-Day/Cal-Night only appear after a serial connection once.

Rust: feasible once the protocol is pinned. HTTPS JSON-RPC (`reqwest` with `rustls`, self-signed certificate) is easy. If the write path is the WebSocket remote, `tokio-tungstenite` works. `tv-rs-drivers` already has Tizen and Samsung MDC drivers (remote control level only; https://github.com/Zakarialabib/tv-rs). Verdict stays "partially" until we have captured the calls that set white balance and CMS.

## Sony (BRAVIA, Android/Google TV)

Calman Ready list (Japan list dated 2026-09-07; includes BRAVIA 9 (XR90), 7 (XR70), 8 (XR80), 5 (XR50), A95L, A90K, BRAVIA 7 II and 9 II): http://www.edipit.co.jp/products/detail.php?id=312 and PDF http://www.edipit.co.jp/uploads/files/BRAVIA_Calman%20AutoCAL%E5%AF%BE%E5%BF%9C%E8%A1%A820260617%20update.pdf . Per model: greyscale 10-point or 20-point, colour (CMS) axis supported or not. RGB mini-LED models (BRAVIA 9 II) have no CMS, white balance only: https://www.avforums.com/reviews/sony-bravia-9-ii-k65xr95m2-rgb-mini-led-tv-review.23794/ . Calman needs v5.17.0 or newer: https://www.portrait.com/resource-center/sony-bravia-master-series-guide/

How Calman talks to it:
- A Sony app, "Calman for BRAVIA" (Google Play package `com.sony.dtv.calibrationmonitor`), runs on the TV, shows its IP, and Calman connects over Sony's "DDC protocol" by IP. The app "by itself does not perform calibration". https://play.google.com/store/apps/details?id=com.sony.dtv.calibrationmonitor and https://sonyglobal.akamaized.net/is/content/gwtvid/pdf/2018/MasterOOFM/Calibrating.MASTER.Series.with.CalMAN-updated.pdf
- The app also unlocks the Custom for Pro 1/2 modes and widens greyscale from 10 to 20 points on the first Calman connect (Sony PDF above; AVS thread https://www.avsforum.com/threads/2018-sony-master-series-lcd-calibration-thread.3024572 ).
- Wire format of that DDC protocol: UNCONFIRMED. No open-source implementation found.

What can be written (via Calman): luminance (per input and picture mode), 10/20-point greyscale and CMS HSL for RGBCMY (per colour-temperature slot Expert1/Expert2 and picture mode), and resets. HDR and Dolby Vision are derived from the SDR calibration (Sony guide above).

Public Sony APIs (from Sony's Pro BRAVIA docs): REST (JSON-RPC style, HTTP port 80, `X-Auth-PSK` header, needs Pre-Shared Key and "Control remotely" on) and IRCC-IP (SOAP, Base64 remote-key codes). https://pro-bravia.sony.net/remote-display-control/ and https://pro-bravia.sony.net/remote-display-control/rest-api/guide/ . These cover power, input, apps and remote keys, plus `setPictureQualitySettings` (checked in the API reference https://pro-bravia.sony.net/remote-display-control/rest-api/reference/ ) which sets only whole-picture targets: color, brightness, contrast, sharpness, pictureMode, colorSpace, colorTemperature (a preset, not RGB gains), hdrMode, autoLocalDimming and similar. No white balance gain/offset, multipoint, gamma or CMS target exists in that list. This is the Professional-display doc: whether a consumer BRAVIA exposes the same methods is UNCONFIRMED. The pro "Pro Settings" (`com.sony.dtv.b2b.prosettings`) is a hotel/commercial settings app; a third-party teardown lists IPC for hotel mode and IP control with a signature check, nothing for picture calibration (https://github.com/rendlavenu/sony-bravia-toolkit/blob/main/docs/sony_tv_end_to_end_analysis.md, secondary and unverified).

Menu-guided route that works today without Calman: service menu 2-point white balance and 20-point (multi-point) WB, per community notes (AVForums A9S post: https://www.avforums.com/threads/colour-calibration-settings-for-sony-a9s.2399791/ ). Opening the service menu with the remote and then driving it by IRCC key codes over the network is possible in principle (inference, UNCONFIRMED, and only moves cursor keys; no read-back of the values except by measuring).

Safety: Calman-set values live in the Pro picture mode and colour-temperature slots, and are restorable to factory by returning the white point; overwriting an existing slot is the risk. Sony says to avoid overlapping slots. The Calman app auto-closes when idle, and "other devices on your same network might incorrectly adjust picture quality settings" while it runs (Google Play page above).

Licences: nothing open to license. Sony REST/IRCC are documented but proprietary. Calman for BRAVIA is closed.

Rust: REST and IRCC are trivial (`reqwest`, SOAP string). Calibration is not reachable without capturing the Calman-for-BRAVIA DDC traffic (needs the app and a TV; reverse engineering terms of the app not reviewed).

## What this means for the kit

1. LG: write a Rust or Python module that wraps the MIT bscpylgtv calibration calls. Flow: back up (get LUTs), `start_calibration`, upload unity LUT and measure with Argyll, build the 1D LUT (Argyll `.cal` is accepted directly) and a 3D LUT, upload, verify, `end_calibration`. Needs a TV to confirm the command constants and webOS 26 handshake.
2. Samsung: offer menu-guided TV mode first (OSD paths in the model files). Add an "assisted" step that sets white balance values over IP once the protocol is captured.
3. Sony: menu-guided only. The model file should say whether Custom for Pro modes exist (they need the Calman for BRAVIA app run once) and give OSD paths for service-menu 2-point.
4. Household: Samsung and Sony TVs are the weaker cases; the LG route is the only one with a public write API.

Gaps to close on hardware: LG command constants and 22-point white balance schema (luna `setWhiteBalance` payload not read); Samsung write transport; Sony DDC wire format; SamsungController's licence.
