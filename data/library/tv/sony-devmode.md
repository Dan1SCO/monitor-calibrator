# Sony BRAVIA (Google TV / Android TV) with developer mode: what the calibration kit can do

Researched 2026-12-01. Research only: no device on the network was contacted. Tags: [C] confirmed in a cited source, [R] reported by a community source or inferred from one, [U] unconfirmed, must be proven on the real TV.

## Verdict

Developer mode is useful but it is only half of the answer. It gives ADB (install and launch our patch APK, drive menus, screencap, dump state). Sony's picture and low-latency settings are mostly reached by two other routes that do not need developer mode:

1. BRAVIA REST API (JSON-RPC over HTTP, PSK) for picture mode, brightness/contrast/colour/sharpness, colour temperature, colour space, light sensor, HDR mode, HDMI signal format, VRR. No gamma, no white balance, no CMS in the documented target list. [C]
2. "Calman for BRAVIA" (Sony app, `com.sony.dtv.calibrationmonitor`) which opens Sony's proprietary DDC protocol for brightness, 10/20-point greyscale, CMS, gamma. Not publicly specified. [C that it exists, U on protocol]

Best plan: ADB for the patch APK and as fallback, REST for settings and read-back, IRCC to drive menus, and a decision on DDC (see "Gaps": reverse engineering or use Calman-compatible app only).

## 1. ADB over the network

Enable: Settings > Device Preferences (or System) > About > press "Android TV OS build" 7 times, then Developer options > USB debugging (network debugging), or Wireless debugging where present. Sony's own steps: press Home, Settings, About, Build x7, then Developer options > Debugging > ADB debugging. [C: Sony forum answer by Sony staff https://stackoverflow.com/questions/39834242/ ; VYS guide https://www.vystv.nl/en/how-to/enable-developer-options-android-tv/]

- Legacy: `adb connect <ip>` (port 5555); TV shows an "Allow debugging?" dialog, tick "Always allow". [C, same Sony answer]
- Android 11+ wireless debugging: connection port is random per enable and differs from the pairing port; `adb pair <ip>:<pairport>` once with the 6-digit code, then `adb connect <ip>:<connport>`. The pairing entry shows `offline` afterwards, that is normal. [R: https://l-homme.com/posts/debloat-sony-android-tv-sans-root/ (Sony Android 14), https://nextaix.com/adb-help/tutorials/android-tv]
- If `adb connect` is refused: toggle ADB debugging off and on. [C: https://pro-bravia.sony.net/faq/59/]
- Some firmware has USB debugging but no network ADB. Whether each of the owner's Sony models has it must be checked on the TV. [R: https://natnt.com/guides/connect/]
- Network ADB means anyone on the LAN with the key approval can control the TV. The laptop should keep its own adb key and offer "revoke" at the end.

What shell can do (Android generics, [C] unless noted):
- `input keyevent` (DPAD_*, HOME, BACK, MENU, KEYCODE_TV_INPUT, KEYCODE_SETTINGS), `input text`. Navigates any menu blind.
- `am start -n pkg/.Activity`, `am start -a android.intent.action.VIEW -d ...`, `am force-stop`. Launches our APK. Launch intent for Sony's Settings screens: [U], find with `dumpsys activity activities` on the TV.
- `pm install -r`, `pm grant <pkg> android.permission.WRITE_SECURE_SETTINGS` (works from shell on Android TV; used by https://github.com/alexrcq/picture-settings-for-android-tv) [R].
- `settings get/put/list system|secure|global`: on generic Android TVs picture values sometimes live in Global settings and a system service reacts (`tv_picture_*`, `picture_backlight`), but this is vendor specific and on some TVs writing does nothing. [R: https://stackoverflow.com/questions/68387932/ (Hisense), https://stackoverflow.com/questions/70298533/ (Sony X850G: `settings put system screen_brightness` does nothing; REST worked)]. Sony picture settings in `settings`: [U]. Test by `settings list global` before and after changing a value in the menu, diff.
- `dumpsys display` (current mode, supported HDR types, colour modes) [C general, https://developer.android.com/tools/dumpsys], `dumpsys SurfaceFlinger` (layer dataspace, HDR layer, composition), `dumpsys hdmi_control`, `dumpsys media.codec`. Whether any of them reports the Sony picture mode or the HDMI input signal (resolution, HDR, VRR, ALLM) is [U]. Sony's picture engine is outside Android, so expect little.
- `screencap -p`: SDR, HDR is tone-mapped to SDR in screenshots [C: https://developer.android.com/media/grow/ultra-hdr/display]. Useful to read menu text. Sony's own `getScreenshot` REST call is only for pro FW-BZ models, localhost only [C]. Do not use screencap as a measurement.
- Sony vendor ADB settings the owner can use for navigation: none confirmed.

Backup/restore via ADB: only for what `settings`/`content` expose, so treat ADB as a launcher and navigator, not as the settings channel.

## 2. BRAVIA REST API (IP Control, Pre-Shared Key)

Official: https://pro-bravia.sony.net/remote-display-control/rest-api/ (guide, structure, reference), per-API pages at `https://pro-bravia.sony.net/develop/integrate/rest-api/spec/service/<svc>/v1_0/<method>/`. The docs are written for BRAVIA Professional Displays; consumer Google TV BRAVIA implements a subset. [C for pro, R for consumer]

Enable on the TV: Settings > Network & Internet > Local network setup > IP control > Authentication = Normal and Pre-Shared Key (or "Pre-Shared Key"), set Pre-Shared Key; and Remote device settings > Control remotely = On. Menu names vary by model. [C: https://pro-bravia.sony.net/remote-display-control/rest-api/guide/]

Transport: `POST http://<ip>/sony/<service>` JSON `{"method","id","params":[...],"version"}`, header `X-Auth-PSK: <key>`. Port 80. Auth levels: none (reads), generic (changes), private (encrypted params). [C: .../rest-api/structure/]. Check HTTP 200 body for an `error` field. [C]

Discovery calls: `guide/getSupportedApiInfo` (what this TV supports, with versions), `system/getSystemInformation` (model, generation, private level), `system/getSystemSupportedFunction`.

Video service, `/sony/video` [C: https://pro-bravia.sony.net/remote-display-control/rest-api/reference/ ; mirrored in https://docs.rs/bravia_api/latest/bravia_api/video/struct.VideoService.html]:
- `getPictureQualitySettings` v1.0 and v1.1 (auth none). Params `{"target":""}` returns everything. Each item: `target`, `currentValue`, `isAvailable`, `candidate[{value|max,min,step}]`.
- `setPictureQualitySettings` v1.0/v1.1 (generic). Params `{"settings":[{"target":..,"value":..}]}`. Values are strings.
- v1.0 targets: color, brightness, contrast, sharpness, pictureMode, lightSensor, colorSpace, colorTemperature, autoPictureMode, hdrMode, autoLocalDimming, xtendedDynamicRange.
- v1.1 adds at least `contentType`, `hdmiSignalFormat`, `hdmiSignalFormatVrr` (named in Sony's own note: one target per request for the two HDMI ones, multi-target requests can fail under some HDMI signal conditions). [C via mirror https://github.com/vesalaasanen/ai4av/blob/main/specs/sony/sony_xrx95_series_ip.md, retrieved 2026-06 from Sony's reference]. Value lists for those three: [U], read them from `candidate` on the TV.
- Gamma, white balance (2/10/20-point), RGB gain/bias, CMS, black adjust, Motionflow, Live Colour, per-HDMI-input settings: not in the documented target list. [C by absence; a full `target:""` dump on the real TV is the proof, [U]]
- Picture mode values reported by a real consumer TV (HA forum): vivid, standard, cinema, game, graphics, photo, custom, customForPro1, customForPro2, imax, dvDark, dvBright, dvVivid. [R: https://community.home-assistant.io/t/solved-automate-switching-of-sony-bravia-tv-scenes-to-change-post-processing-or-picture-mode-for-certain-content/185313/8]. `customForPro1/2` are the Calman slots.
- Home Assistant issue lists the same 12 targets and says pybravia has `get_picture_setting_full` / `set_picture_setting`. [R: https://github.com/home-assistant/core/issues/156674]
- `videoScreen/getSceneSetting|setSceneSetting` (auto, auto24pSync, general): scene, not picture mode. Not supported on BZ40P/35P/30P. [C]

Other useful services: `avContent/getCurrentExternalInputsStatus` v1.1 (input list with signal status, so the laptop can tell which HDMI has signal), `avContent/setPlayContent` `{"uri":"extInput:hdmi?port=2"}` (switch input), `system/getPowerStatus|setPowerStatus`, `system/setPowerSavingMode` (off/low/high/pictureOff). [C]

Pro-only, localhost-only (so not usable remotely, and only FW-BZxxx PKG 6.2512+): `appControl/prepareAppUpload`, `installApp` (APK upload to `/sony/appupload/<assetId>`), `uninstallApp`, `system/getScreenshot`. [C: reference]. Not for the owner's consumer TVs, use `adb install`.

Game / low latency by REST (what exists):
- Picture mode `game` or content type Game [R, C: Sony help says Content type "Game" gives low-latency on XR models https://www.sony.com/electronics/support/articles/00160270].
- ALLM: automatic from the source (PS5 etc.), forces Game and locks picture mode/content type while active. [C: https://www.sony.com/electronics/support/articles/00277404]. No documented ALLM on/off REST target. [U]
- Enhanced format and VRR: `hdmiSignalFormat`, `hdmiSignalFormatVrr`. When VRR is on, picture mode is fixed to Game. [C: same Sony article]. Menu name on newer models: Channels & Inputs > External inputs > HDMI signal format/VRR. [C]
- Motionflow is auto-disabled in Game mode on 2023+ models [C: https://experience.sony-asia.com/sg/home/exploredetail/1632].
- "Input Signal Plus" is Samsung wording, Sony's equivalent is HDMI signal format (Standard / Enhanced).

Read-back: after every set, call `getPictureQualitySettings` for that target and compare `currentValue`; also check `isAvailable` (a setting greyed out by another one reads false and set fails). Order sets: pictureMode / contentType first because most values are per picture mode, then values.

Backup/restore design (REST part):
1. Before any change: `getPictureQualitySettings target:""` saved verbatim as JSON, plus `getSupportedApiInfo`, current input, power saving mode.
2. Work only in a sandbox slot: pictureMode `customForPro2` (and colour temperature Expert2) so the owner's Custom/Pro 1 are untouched. Sony stores brightness/contrast in the picture mode and CMS/multipoint greyscale in the colour-temperature slot, luminance per HDMI input and mode on 2024+ models. [C: https://www.portrait.com/resource-center/sony-bravia-master-series-guide/, https://www.edipit.co.jp/products/detail.php?id=312]. Restore = switch back to the previous mode; plus replay the saved JSON for values we touched.
3. Never trust "restore" without a second full dump and a diff.

## 3. IRCC-IP remote codes

SOAP `POST http://<ip>/sony/ircc` (older sets use `/sony/IRCC`), headers `Content-Type: text/xml; charset=UTF-8`, `SOAPACTION: "urn:schemas-sony-com:service:IRCC:1#X_SendIRCC"` (quoted), `X-Auth-PSK`. Body `<u:X_SendIRCC xmlns:u="urn:schemas-sony-com:service:IRCC:1"><IRCCCode>BASE64</IRCCCode></u:X_SendIRCC>`. [C: https://github.com/cmos486/Bravia-REST-API/blob/main/RESEARCH.md, HA forum https://community.home-assistant.io/t/ip-control-of-sony-tv-with-ha/36216; Sony code list https://pro-bravia.sony.net/develop/integrate/ircc-ip/ircc-codes/index.html]

Ask the TV: `system/getRemoteControllerInfo` returns name/value for every code it supports. Sony table: Input `AAAAAQAAAAEAAAAlAw==`, Home `AAAAAQAAAAEAAABgAw==`, Confirm `AAAAAQAAAAEAAABlAw==`, Up `...B0Aw==`, Down `...B1Aw==`, Left `AAAAAQAAAAEAAAA0Aw==`, Right `AAAAAQAAAAEAAAAzAw==`, Back `AAAAAgAAAJcAAAAjAw==`, Options `AAAAAgAAAJcAAAA2Aw==`, Display `AAAAAQAAAAEAAAA6Aw==`, Help `AAAAAgAAAMQAAABNAw==`, Hdmi1-4 `AAAAAgAAABoAAABaAw==`..`...BdAw==`. [C: Sony getRemoteControllerInfo page https://pro-bravia.sony.net/develop/integrate/rest-api/spec/service/system/v1_0/getRemoteControllerInfo/]. Quick-settings/Action menu code names (`ActionMenu`, `AndroidMenu`) come from third parties and must be taken from the TV's own list. [R]

Use: to drive the TV menus for settings REST cannot reach (gamma, 2/10/20-point if DDC is not used, ALLM/VRR toggles), with a screencap or a REST read to verify. Slow and fragile across firmware, so keep as fallback and verify every step.

## 4. Calman for BRAVIA and DDC (the real white balance route)

- App `com.sony.dtv.calibrationmonitor`, Google Play, by Sony; the app "interacts with and allows Calman to directly adjust this TV's picture quality settings (brightness, white balance, etc.) through DDC and AutoCal". It shows the TV IP (and port; a community post says port 9022, [R/U]) and waits for Calman. It unlocks the picture modes Custom for Pro 1 and 2 and 20-point greyscale. Terminates itself when idle. [C: https://play.google.com/store/apps/details?id=com.sony.dtv.calibrationmonitor, Sony slides https://sonyglobal.akamaized.net/is/content/gwtvid/pdf/2018/MasterOOFM/Calibrating.MASTER.Series.with.CalMAN-updated.pdf]
- It appears in the TV's application list as `com.sony.dtv.calibrationmonitor.ActionCheckActivity` (so `am start` can launch it). [R: HA forum https://community.home-assistant.io/t/sony-bravia-tv-lovelace-custom-tv-remote-card/324782]
- Models: AutoCal 20-point supported on A95L, A90K, Bravia 7/8/9 (XR70/XR80/XR90), XR70M2, XR90M2; XR80, XR70M2, XR90M2 have no colour-gamut adjustment and only the preset Pro modes up to 20 points. 2024+ models changed picture design; results are stored per colour-temperature slot. [C: https://www.edipit.co.jp/products/detail.php?id=312 (Calman support list dated 2026), Portrait guide]
- Sony notes: HDR calibration derives from SDR; Dolby Vision needs D65 Judd offset (Sony's white point x 0.3067 y 0.318 OLED, 0.3067/0.3205 LCD); on A95L the autocal gamma landed at menu value -2. [C, edipit, DDay.it https://global.dday.it/2023/11/24/31/oled-perfection-with-a-hiccup-can-the-a95l-deliver-on-its-promise]
- Protocol (DDC): no public specification found. Options: (a) implement our own client by reverse engineering the Calman-to-app traffic (needs a Calman licence to observe; legal and licence status [U]), (b) skip DDC, use REST plus menu driving by IRCC/ADB for the few values REST lacks. Decision belongs to the owner.
- Calman requires an external HDMI pattern generator, the app does not display patches. [C: Portrait guide]

## 5. Patch-display APK (our own)

Install: `adb install -r patch.apk` after `adb connect`; launch with `adb shell am start -n <pkg>/.MainActivity`; manifest needs `android.intent.category.LEANBACK_LAUNCHER` and `android.software.leanback` not required. APK is signed with a debug/own key. [C generic Android]

Design:
- One Activity, one full-screen `SurfaceView`, `FLAG_KEEP_SCREEN_ON`, immersive, no UI. Raw TCP or WebSocket server on a fixed port, messages like `{"r":..,"g":..,"b":..,"bits":10,"size":0.1,"mode":"sdr|hdr10"}`. Laptop discovers by the TV IP it already knows.
- SDR 8-bit: fill a `HardwareBuffer` RGBA_8888 or use `Canvas.drawColor`; disable dithering and scaling. SDR 10-bit: RGBA_1010102 buffer. [C: AOSP colour management lists 10:10:10:2 as the wide-colour surface config https://source.android.com/docs/core/display/color-mgmt]
- HDR10 path on Android: window `colorMode = COLOR_MODE_HDR` (ActivityInfo; Android 15 also has `desiredHdrHeadroom`) and tag the layer with a PQ dataspace. [C: https://android-developers.googleblog.com/2025/09/hdr-and-user-interfaces.html]. Dataspace constants: `DATASPACE_BT2020_PQ` = standard BT2020, transfer ST2084, range FULL (0x09c60000); limited-range PQ variants exist for narrow-range. [C: https://developer.android.com/reference/android/hardware/DataSpace]. The NDK call `ASurfaceTransaction_setBufferDataSpace` / `ANativeWindow_setBuffersDataSpace` exists; the public Java `SurfaceControl.Transaction.setDataSpace` availability is [U] (it is in AOSP `android_view_SurfaceControl.cpp` nativeSetDataSpace, whether public on the TV's SDK level [U]).
- SurfaceFlinger only enters HDR output when a layer carries BT2020_PQ or HLG dataspace and the display reports HDR10 in `Display.getHdrCapabilities().getSupportedHdrTypes()`. [C: AOSP Output.cpp getBestDataspace, https://source.android.com/docs/core/display/hdr]
- The reliable HDR10 route used by video apps is `MediaCodec` playing a generated HEVC Main10 HDR10 stream with static HDR metadata (Main10HDR10 profile), ideally tunneled; the TV then switches to its HDR picture path and mode. AOSP says only tunneled decoders are guaranteed to keep HDR. [C: https://source.android.com/docs/core/display/hdr]. A pre-baked set of one-frame HEVC clips per patch is heavy but robust; to be tried first as the HDR path if the dataspace route is rejected. [U which of the two works on Sony's SoC (MediaTek/Realtek, [R] a Sony Android 14 unit is Realtek 32-bit)]
- Screenshots are SDR-tonemapped, so verification of the patch value is by the colorimeter, not by the TV.

Open issues that must be measured, not assumed: [U]
1. Does the TV treat an app layer as full range or limited range, and does it apply the same picture mode as HDMI? Sony stores luminance per HDMI input and picture mode, so an app-path calibration may not equal an HDMI-input calibration. Measure a ramp through both.
2. Does Sony add processing to the app layer (auto picture mode, Eco, light sensor, local dimming)? Turn off lightSensor and autoPictureMode through REST before measuring.
3. HDR APL/window size limits (OLED ABL): patch size and duration need to be settable.
4. Does `HDR10` indicator show, which `hdrMode`/picture mode is active (Sony has separate HDR picture settings, [C: FlatpanelsHD Bravia 9 review https://www.flatpanelshd.com/review.php?id=1728467405&subaction=showfull]).

## 6. Mapping to the owner's goals

| Goal | Route | Status |
|---|---|---|
| Patches through the TV's own path | own APK via ADB | feasible SDR, HDR path [U] |
| Picture mode (Pro, Custom for Pro 1/2), brightness, contrast, colour temp, colour space, light sensor, HDR mode, local dimming | REST set/get | documented [C] |
| Processing off (sharpness, Motionflow, noise reduction, Live Colour) | REST only partly (sharpness); rest by menu/IRCC | [U] |
| White balance 2/10/20-point, gamma, CMS | Calman DDC only, or menu driving | no public API [U] |
| Game mode / ALLM / Enhanced format / VRR | REST `pictureMode`/`contentType`/`hdmiSignalFormat`/`hdmiSignalFormatVrr`; ALLM is source-driven | partly [C], values [U] |
| Read-back | REST get + diff | [C] |
| Backup/restore | REST JSON dump + sandbox slot Pro 2/Expert 2; DDC values need DDC read | partial |

## 7. Rust implementation plan

- REST/IRCC client: `reqwest` (or `ureq`) + `serde_json`; one function `set(target,value)` that sends, then gets and compares. The Rust crate `bravia_api` already wraps video/system services (https://docs.rs/bravia_api/); licence [U], read before use, otherwise write our own (small).
- ADB: spawn an `adb` binary shipped on the stick (Google platform-tools licence for redistribution [U]) or a pure-Rust crate such as `adb_client` [U licence]. Required operations: pair, connect, install, am start, shell, screencap, pull.
- Settings model as data: a TOML per TV model listing targets, values, order, and which route sets/reads each, so new models need no rebuild.
- Safety: backup file written and verified before first write; restore command; sandbox slot only; rollback if read-back differs.
- Calibration loop: laptop sends patch to APK socket, reads i1Display Pro via ArgyllCMS, adjusts through REST/DDC, re-reads.

## 8. Gaps and what could not be checked

- The live REST reference page returned truncated content, so v1.1 target value lists (hdmiSignalFormat, contentType) were not read. Read them from the TV's `candidate` field.
- No real `getPictureQualitySettings` dump of a 2021-2026 consumer BRAVIA was found, so which targets the owner's models expose is [U].
- Sony's DDC protocol is undocumented; port 9022 is a forum claim.
- Whether `settings`/content providers expose Sony picture state: [U].
- ALLM on/off by software: no documented control; source-driven.
- HDR dataspace API availability and the Sony HDR/ app-layer behaviour: [U], needs a test on the TV.
- Models: the research did not confirm per-model Android version or developer-option labels for A80/A90/A95, Bravia 7/8/9, X90/X95.
