# Samsung Tizen TVs: developer mode, patch app, picture and low-latency control

Research only (2026-12-01). Nothing was sent to any device. Sources are cited inline; "UNCONFIRMED" marks anything not shown by a source I read.

## Verdict (short)

1. Developer mode lets you sideload your own signed web app. It does not give any picture-settings API. Retail sdb has no shell, no root, no file pull.
2. Picture settings (picture mode, WB 2/20-point, gamma, colour space, motion, backlight) are controlled over the TV's network "IP Remote" interface, not via developer mode. This is what Calman AutoCal uses.
3. Low-latency settings (Game mode, ALLM, Input Signal Plus, VRR): no documented or reverse-engineered setter found. Treat as menu navigation by remote keys, read back by screenshot or by the TV state. UNCONFIRMED per model.
4. Patches through the TV's own picture path: feasible as a sideloaded Tizen web app (or, with no sideload, the TV's Samsung browser opened by IP command). SDR 8-bit is easy. HDR10 from a web app is only documented via the video element/AVPlay, not canvas.

## 1. Developer mode, sdb, certificates, sideloading

- Enable: Apps, then type 1 2 3 4 5 (use the on-screen 123 pad on 2024+), set Developer mode On, enter the PC's IP, cold-restart the TV. Source: KROMA install guide https://kroma.tv/docs/samsung-tv ; You.i TV https://developer.youi.tv/6.15/rn/platform-tizen/tizen-tv-config/
- One host PC only (its IP is whitelisted on the TV). A laptop on a different IP or DHCP lease must re-enter it. Same sources. If the dialog does not appear, a Smart Hub reset plus a full unplug for about 60 s worked on one 2024 set (single field report, https://github.com/MankhongGarden/samsung-tizen-tv-home-notes via mirror safaia.net).
- sdb port is 26101 (`sdb connect IP:26101`), then `tizen install -n app.wgt -t <name from sdb devices>`. Only .wgt installs on TV via the Tizen CLI: https://developer.samsung.com/smarttv/develop/getting-started/using-sdk/command-line-interface.html . Newer TVs may want .tpk (KROMA ships .tpk for 2021+; UNCONFIRMED why).
- Retail firmware: `intershell_support:disabled`, `sdbd_rootperm:disabled`, `rootonoff_support:disabled`; only `sdb shell 0 applist|getduid|was_execute`, install, uninstall, debug. Sources: https://github.com/DemonKingSwarn/samsung-tv-tizen-root/blob/main/docs/DEBLOAT.md ; https://github.com/Gathin23/cleanyourtv/blob/main/docs/devices/samsung-tizen.md ; Bishop Fox https://bishopfox.com/blog/samsung-tizen-os-version-through-9-0 (shell is blocked on branded images; an sdb command-injection existed through Tizen 9, needs dev mode and the host IP).
- Certificates: every app must be signed. A home user can do it free: Tizen Studio + Samsung Certificate Extension, Samsung account, author cert, and a distributor cert that lists the TV's DUID (get it via sdb or Settings > Support > Contact Samsung > Unique Device ID). Docs: https://developer.samsung.com/smarttv/develop/getting-started/setting-up-sdk/creating-certificates.html
- Since Sep 2025 Certificate Manager must be 2.0.74+ or new certs cannot be created; reuse the old author cert and make a new distributor cert. https://samsungtizenos.com/blog/update-samsung-certificate-extension-for-smart-tv-sdk/
- Generic or Tizen-public certs fail on 2024+ TVs with "Invalid certificate chain"; a DUID-bound Samsung distributor cert works. https://github.com/Georift/install-jellyfin-tizen/issues/21
- Certificate lifetime about one year (KROMA, vendor claim). A firmware update can remove dev-mode apps (KROMA troubleshooting; Jellyfin issue above). Partner-level privileges (b2bcontrol, systemcontrol) are not available to home users: https://github.com/screentinker/screentinker/blob/main/tizen/README.md
- Consequence for the kit: the USB stick cannot be zero-setup. Per TV, once: dev mode, DUID, Samsung-account certificate, install. Signing needs the Java Tizen CLI (`tizen package -t wgt -s PROFILE`); keep it as an external tool, not Rust. The Samsung-account sign-in is a browser step.
- No sideload alternative: IP Control `directAccessControl` with `applicationName: "webBrowser"` and a `url` opened the Samsung browser at that URL on a 2020 Q80T (https://github.com/TheFab21/ha-samsungtv-smart/blob/master/IP_Control_Protocol_Reference.md). Browser chrome, overscan and colour handling are UNCONFIRMED.

## 2. Patch-display web app

- Engines: Chromium M108 (2024), M120 (2025), M130 (2026), M94 (2023), M85 (2022), M76 (2021), M69 (2020). Canvas, WebGL, Fullscreen API listed. CSS `rec2100-pq` colour space only on Tizen 10 (2026). https://developer.samsung.com/smarttv/develop/specifications/web-engine-specifications.html
- Architecture that fits: a thin .wgt that opens a WebSocket to the laptop and paints a full-screen canvas or div with the RGB the laptop sends. A hosted-page variant (location to http://laptop:port) is plausible; Samsung's simulator doc lists "hosted web applications" as a device-only feature but the exact config.xml (access origin, CSP) is UNCONFIRMED. CSP and network privilege are needed for external hosts (https://developer.samsung.com/smarttv/develop/guides/multimedia/media-playback/using-avplay.html).
- Bit depth: canvas is normally 8-bit sRGB. A 10-bit canvas path on Tizen is UNCONFIRMED. For 10-bit and HDR, the documented route is video: HTML5 video or AVPlay with HEVC Main10, HDR10/HDR10+/HLG supported (https://developer.samsung.com/smarttv/develop/guides/multimedia/adaptive-streaming.html). Check `webapis.avinfo.isHdrTvSupport()` (https://developer.samsung.com/smarttv/develop/api-references/samsung-product-api-references/avinfo-api.html).
- Practical HDR plan: pre-render PQ HDR10 clips of each patch (static frames, signalled BT.2020/PQ with mastering metadata) and play them via AVPlay full screen; use window sizes (2% QD-OLED, 10% LCD) as Calman does. Whether the TV tone-maps or passes through app video at the same levels as HDMI input is UNCONFIRMED and must be measured with the colorimeter. A video element and AVPlay cannot run together (https://developer.samsung.com/smarttv/develop/faq/multimedia.html).
- Risk: the app pipeline is not an HDMI input. Picture mode, ALLM and processing may differ, and Samsung stores picture settings per picture mode and may keep them per input (SamsungController's saved states are tied to input type, https://www.avsforum.com/threads/samsungcontroller-web-based-samsung-menu-controls-via-ip-remote.3351007/). Calibrating on the app path and watching on HDMI could mismatch. UNCONFIRMED; verify by measuring both.
- AVPlay fixes its display area to 1920x1080 coordinates; use `setDisplayRect(0,0,1920,1080)`. The video plane cannot be read back to a canvas (screentinker note), so no software screenshot of what the TV shows.
- Samsung also has built-in patterns: Calman's Samsung workflow has "pattern insertion" for QD-OLED (https://www.portrait.com/resource-center/samsung-autocal-guide/). Mechanism and whether it is exposed to third parties: UNCONFIRMED. Samsung's own phone-based Smart Calibration exists for 2022-2025 Movie mode (https://www.samsung.com/au/support/tv-audio-video/how-to-use-smart-calibration-on-your-samsung-tv/); not scriptable.

## 3. WebSocket remote API (menu navigation)

- Endpoint: `wss://TV:8002/api/v2/channels/samsung.remote.control?name=<base64 app name>&token=<token>` (8001 plain ws on older sets). First connect: empty token, TV shows an Allow prompt, the `ms.channel.connect` reply carries `data.token`; reuse it. Key message: `{"method":"ms.remote.control","params":{"Cmd":"Click","DataOfCmd":"KEY_ENTER","Option":"false","TypeOfRemote":"SendRemoteKey"}}`. Sources: https://github.com/pkapteijn/samsungtv-rc ; https://github.com/xchwarze/samsung-tv-ws-api/blob/master/samsungtvws/remote.py
- Device info: GET /api/v2/ on 8001/8002 (pkapteijn above).
- Keys (unofficial list, model dependent): KEY_MENU, KEY_TOOLS, KEY_HOME, KEY_SOURCE, KEY_HDMI, KEY_UP/DOWN/LEFT/RIGHT, KEY_ENTER, KEY_RETURN, KEY_GAME, KEY_PMODE, KEY_PICTURE_SIZE, KEY_FACTORY, KEY_0..9 and more. https://github.com/xchwarze/samsung-tv-ws-api/blob/master/COMMANDS.md
- 2024+ caveat: py-samsungtv says Samsung disabled 8001 and 8002 on 2024+ (https://github.com/iloveicedgreentea/py-samsungtv); other reports show 8001/8002 info endpoints open on a 2024 DU7000 with dev mode on (Gathin23 doc above). Model and firmware dependent; UNCONFIRMED per set.
- Use: blind menu navigation for settings with no API (Input Signal Plus, Game mode toggles). Needs a known menu path per model and a way to verify (see section 7). Fragile; keep as a last resort. Exact Samsung menu path for Input Signal Plus: UNCONFIRMED here.

## 4. IP Control (JSON-RPC, the Calman route) and picture settings

- Calman's "Samsung IP" display driver covers 2020-2026 models over the network; the TV needs Settings > Connection > Network > Expert Settings > IP Remote on, and shows an accept dialog. 2025+ models are IP only (no serial). Sources: https://www.portrait.com/resource-center/samsung-2020-2024-autocal-guide/ ; https://www.portrait.com/resource-center/samsung-autocal-guide/ ; https://www.portrait.com/legacy-downloads/
- The consumer interface is HTTPS POST JSON-RPC 2.0 on TCP 1516 (2020+) or 1515 (2019 and older), self-signed cert, token from `createAccessToken` (needs an on-screen Allow; TV on and not in Art Mode), token goes in `params.AccessToken`. Reference: https://github.com/TheFab21/ha-samsungtv-smart/blob/master/IP_Control_Protocol_Reference.md . That Calman uses exactly this transport is UNCONFIRMED (not stated), but the setting names match.
- Samsung's own command list (Wall/commercial, "authorized Control Partners") names the settings: Picture Mode (Dynamic, Standard, Movie, Filmmaker Mode, CAL-DAY, CAL-NIGHT), Contrast 0-50, Brightness -5..5, Sharpness 0-20, Color 0-50, Tint -15..15, Backlight 0-50, Auto Motion Plus (Off/Auto/Custom, blur 0-10, judder 0-10, LED clear motion), Local Dimming, Film Mode, Contrast Enhancer, Color Tone, WB 2-point (R/G/B gain and offset -50..50), WB 20-point on/off + interval 5%..100% step 5 + R/G/B -50..50, Gamma mode BT.1886/ST.2084/HLG/2.2 with -3..3 adjusts, Color Space Auto/Native/Custom with per-primary R/G/B 0-100 at 50/75/100%. https://image-us.samsung.com/SamsungUS/samsungbusiness/resources/pdfs/ip-command-list/IP-Command-List_2023.pdf
- That list is for commercial panels. On a consumer 2024 Frame most picture setters answer -32601; the observed set is power, art mode, mute, volume, picture mode (OCF names `Standard`, `Movie`, `FilmmakerMode`, `Eco`, `Dynamic`), contrast/brightness/sharpness/color/tint, backlight, colour tone, contrast enhancer, peak brightness, HDR tone mapping (Active/Static), energy saving; status via `getTVStates` (7 fields) and `getVideoStates` (5 fields). Writes are picture-mode gated (-32002 in Dynamic). Same TheFab21 reference. The WB 20-point, gamma and colour-space method names on consumer TVs are UNCONFIRMED in what I read, but Calman and SamsungController do set them on S90F/S95H class TVs (AVS thread above, https://www.displaycalibrations.com/colourspacezro_order.html lists picture mode, brightness, contrast, gamma, 2/20-point WB and RGBCMY CMS).
- Open-source implementations and licences:
  - iloveicedgreentea/py-samsungtv (clean-room, 2024+, aiohttp): https://github.com/iloveicedgreentea/py-samsungtv ; licence UNCONFIRMED (not shown in what I read).
  - anjulahettige/home-assistant-samsung-tv-ip-control: MIT; 52 allowlisted commands, SHA-256 cert pinning, tested on a 2025 TV. https://github.com/anjulahettige/home-assistant-samsung-tv-ip-control
  - TheFab21/ha-samsungtv-smart (protocol notes, measured on 2024/2025/2026 sets): licence UNCONFIRMED.
  - whipstein/SamsungController (C#/.NET 10, web UI, saved state recall, used with ColourSpace): https://github.com/whipstein/SamsungController ; described as "protocol research utility"; licence UNCONFIRMED. Read its LICENSE before reusing code. Best evidence that WB/gamma/CMS are settable and readable without Calman.
  - samsung-tv-ws-api (xchwarze, NickWaterton fork): LGPL-3.0. Keys and art mode, plus IP Control pairing in the fork.
  - vgavro/samsung-mdc: BSD-3-Clause; MDC protocol v15 over RS-232C/TCP for signage; includes WB gains. Consumer TVs: UNCONFIRMED.
- Rust plan note: JSON-RPC over rustls with a pinned self-signed cert is simple (reqwest with custom verifier). Implement from the protocol notes and observation, not from copied code, unless the licence allows.

## 5. SmartThings API

- Capabilities seen on TVs: `custom.picturemode` (`pictureMode`, `supportedPictureModes`, `supportedPictureModesMap`, command `setPictureMode`), `samsungvd.pictureMode`, `custom.soundmode`, `mediaInputSource` and `samsungvd.mediaInputSource` (`setInputSource`), `switch`, `refresh`. Sources: https://github.com/ollo69/ha-samsungtv-smart/blob/master/custom_components/samsungtv_smart/api/smartthings.py ; https://developer.smartthings.com/docs/devices/capabilities/capabilities-reference
- Gotchas: `setPictureMode` wants the display name ("Movie", "FILMMAKER MODE"), not the id ("modeMovie"); the id returns 200 COMPLETED and does nothing. A S90C listed Dynamic, Eco, FILMMAKER MODE, Movie, Standard. https://github.com/TheFab21/ha-samsungtv-smart/issues/116
- State is stale unless you send `refresh` and wait a second or two (SmartThings community, Apr 2026: https://community.smartthings.com/t/the-api-does-not-return-the-current-picturemode/308861). Personal access tokens last 24 h; a self-published OAuth app is needed for longer.
- No white balance, gamma, colour space, game mode or ALLM capability found. It is cloud-routed and needs an internet account. Verdict: not suitable for a portable offline kit. Use only as optional picture-mode read-back.

## 6. Low-latency settings

- ALLM is negotiated by the HDMI source; Samsung switches to Game mode automatically (Auto Game Mode). Game mode has its own sub-modes (Original, Standard) and is not in the normal picture-mode list; Original has lower peak brightness. https://www.flatpanelshd.com/review.php?id=1751526539&subaction=showfull ; https://image-us.samsung.com/SamsungUS/samsungbusiness/tv-ci-resources/S95D_Spec_Sheet.pdf
- Input Signal Plus / Enhanced format (HDMI UHD colour 4:4:4, needed for 4K60 HDR from PCs): no IP method found. UNCONFIRMED menu path and read-back.
- VRR: follows source and FreeSync/game mode; no setter found.
- Plan: detect state rather than set it. Read picture mode (`getTVStates.pictureMode` shows variants such as `StandardHDR`), input, and measure input lag with the user's own tester. Anything that must change goes through guided menu steps or a prompt to the owner.

## 7. Reading back state and verification

- Reliable read: `getTVStates` and `getVideoStates`, plus per-setting getters with no params (set and get share one method name, TheFab21 reference). Reads can be stale in Art Mode; `pictureModeControl` answers -32601 while art is on screen.
- Fields vanish rather than error on some inputs (colour and tint dropped on PC-classified inputs on a 2018 set); record input type with every backup.
- Back up: before any change, read every setting you will touch for the active picture mode and signal type (SDR/HDR), store JSON with TV model, firmware, input, picture mode. Restore by writing the same values back in the same order (picture mode first, then WB mode on, then values). Settings that cannot be read (Game mode, Input Signal Plus) go in the backup as "unknown, set by owner".
- Verification: re-read after write; confirm with the colorimeter. A write returning success does not prove the panel changed (SmartThings returned COMPLETED while doing nothing).
- Calman notes worth copying: calibrate per picture mode (each mode is its own memory slot), disable Color Booster, use Static HDR tone mapping and BT.2020 colour space, 2-point WB at 20%/100% SDR and 30%/80% HDR, and a "Full DDC Reset" that wipes the mode first (so back up before it). https://www.portrait.com/resource-center/samsung-2020-2024-autocal-guide/ . CAL-DAY and CAL-NIGHT only appear after a serial connection once (same page); IP-only users get Movie and Filmmaker Mode.

## 8. Safety

- Dev mode opens sdb to one host IP and had a command-injection bug through Tizen 9 (Bishop Fox). Turn it off when finished; keep the app signing cert backed up.
- Do not store the IP token or TV certificate fingerprint in the repo. Pin the TV certificate on first use (as the MIT HA integration does) and warn if it changes.
- Pairing shows an Allow prompt on the TV; it needs someone present. Never retry blindly.
- A DDC reset or wrong 20-point write can leave a picture mode badly off; keep the backup and offer restore. Writes are gated per picture mode.
- Do not touch HDMI inputs and the TV's power or reset keys while the owner is watching without telling them. Do not use `sdb uninstall` on platform packages.
- All four TVs' firmware can change behaviour on update; record firmware string in each backup.

## 9. What a Rust tool can do (plan)

- Do now (no sideload): discover TV by user-entered IP; GET /api/v2/ for model; pair IP Control on 1516 with fingerprint pinning; read states; set picture mode and basic sliders; save and restore JSON backups; send WS keys on 8002 for menu steps; open the Samsung browser at a laptop URL for 8-bit patches (test first).
- Do with sideload: signed .wgt patch viewer driven over WebSocket from the laptop; HDR via pre-rendered PQ clips in AVPlay. Needs the one-time certificate setup per TV and measurement against HDMI.
- Do not rely on: SmartThings (cloud, stale), sdb shell (blocked), Game mode/Input Signal Plus setters (not found).
- Next research that needs the TV, when the owner allows: enumerate the actual JSON-RPC method names for WB 20-point, gamma and colour space on the owner's models (read-only), and measure app-path versus HDMI patch levels.
