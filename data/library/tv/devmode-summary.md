# TV Developer Mode: What It Unlocks For The Calibration Kit

Reviewed 2026-12-01. Research only: no device on the network was contacted. Tags: [OK] source re-opened and supports the claim, [PART] supported only in part, [NO] source does not support it for consumer TVs, [U] unconfirmed, must be proven on the real TV.

## Short Answer

Developer mode is real and useful, but it is not the settings channel on any of the three brands. It gives you a way to put our own patch app on the TV (and, on Sony, to press menu buttons over ADB). The picture and game settings come from each TV's network control interface, which works without developer mode.

- LG: best case. Settings, white balance, LUTs and low-latency keys are all reachable over the network. Patches come from the TV's built-in generator. Developer mode is optional.
- Sony: partial. Picture mode, brightness, contrast, colour temperature, colour space, HDMI signal format and VRR over the REST API. White balance, gamma and CMS only through Sony's closed DDC protocol (the Calman for BRAVIA app) or blind menu driving.
- Samsung: weakest. Basic picture sliders over IP Control. White balance, gamma and colour space are named in Samsung's commercial list but are not confirmed on consumer TVs. No setter found for Game mode, Input Signal Plus or VRR.

## Plain Verdicts

### LG webOS

- Patterns on the TV: yes, with no app. The built-in test pattern generator (2019 and later) is driven over the network. Optional: our own web app via developer mode.
- Picture settings: automatic. Read-back returns real values. Includes white balance 2/10/22-point, gamma, colour gamut, motion, light sensor, LUT upload.
- Low-latency settings: automatic through the "other" settings keys (Game Optimizer per input, Prevent Input Delay, VRR/FreeSync, PC mode). The writes give no reply, so every one must be read back. ALLM must be off during calibration (LG's own page says picture cannot be adjusted while ALLM is active).

### Sony BRAVIA (Google TV)

- Patterns on the TV: yes, via our own APK installed over ADB (developer mode needed). SDR is straightforward. HDR is [U]: needs pre-made HDR video clips as the fallback.
- Picture settings: partial. Automatic for picture mode, brightness, contrast, colour, sharpness, colour temperature, colour space, light sensor, HDR mode, local dimming. Menu-only (or Calman-DDC) for gamma, 2/10/20-point white balance, CMS, Motionflow, noise reduction.
- Low-latency settings: partial. Picture mode or content type Game, HDMI signal format (Standard or Enhanced) and VRR are REST targets. ALLM has no switch; it follows the source.

### Samsung Tizen

- Patterns on the TV: yes, via a signed web app (developer mode, certificate, DUID, per TV). Or the TV browser opened at a laptop URL by IP command, which worked on one 2020 TV only. 8-bit SDR is easy. HDR only as pre-made HDR video clips.
- Picture settings: partial. Picture mode and basic sliders are confirmed on a 2024 Frame and a 2026 S95H. White balance, gamma and colour space: [U] on consumer TVs, treat as menu-only until a read-only method list from the owner's own TV proves otherwise.
- Low-latency settings: menu-only. No setter found. ALLM follows the source.

## Claim-By-Claim Review

### Sony

- ADB over network, install, `am start`, `input keyevent`: [OK] Sony's own FAQ (pro-bravia.sony.net/faq/59) and Sony staff forum answer. Per model availability of network ADB is [U].
- REST `getPictureQualitySettings` / `setPictureQualitySettings`, v1.0 target list, v1.1 HDMI targets: [PART]. The official reference page is for BRAVIA Professional Displays. The target names re-read in this review came from a third-party mirror of Sony's reference for a Crystal LED pro model (ai4av, XRM-X95). No real consumer BRAVIA dump exists in the sources. The consumer picture-mode list (customForPro1/2 etc.) comes from one Home Assistant forum post.
- `customForPro1/2` as a safe sandbox slot: [PART]. Sony's Calman slides say the Calman for BRAVIA app is "a key to enable designated picture modes for calibration (Custom for Pro 1 and 2) and 20-point grayscale". So the slots may not exist until the app has run once. Whether REST can select them before that is [U].
- Where CMS and grey-scale are stored: sources disagree. Portrait's 2026 guide says CMS and multipoint grayscale are stored in the colour-temperature slot (Expert 1/2). Sony's 2020 slides say CMS is per picture mode and grayscale is per colour-temperature mode, and luminance is per input plus picture mode. A backup must therefore record input, picture mode and colour temperature together. Do not assume either version.
- Calman for BRAVIA / DDC: [OK] the app exists, runs on the TV, talks to Calman over "DDC", and Sony warns that while it runs, other devices on the network can change picture settings. No public protocol spec. Port 9022 is a forum claim [U]. Writing our own client means reverse engineering a licensed product's traffic: legal status [U], owner decision.
- Pro-only appControl installApp/prepareAppUpload: [OK] FW-BZxxx only, localhost only, as the reference states. Not usable.
- ALLM no software switch, VRR forces Game: from Sony support articles, not re-opened [U].
- Rust crates `bravia_api`, `adb_client` licences: [U].

### Samsung

- Developer mode, DUID-bound distributor certificate, Samsung Developers account, Certificate Manager: [OK] Samsung's certificate page. "Free" and the one-year lifetime are [U] (vendor claim, KROMA).
- Picture modes `Standard, Movie, FilmmakerMode, Eco, Dynamic` plus contrast, brightness, sharpness, colour, tint over port 1516: [OK] the TheFab21 protocol reference, measured on a 2024 Frame and a 2026 S95H. Writes refused in Dynamic and in Art Mode, as stated.
- "Samsung's command list names WB 2-point, 20-point, gamma, colour space": [PART]. True, but the PDF is the Wall/commercial list for "authorized Control Partners". The same TheFab21 reference says most of those setters answer -32601 "Method not found" on a consumer Frame 2024. So this is partner-level on commercial panels, not proven for the owner's TVs. The claim that Calman and SamsungController set them on S90F/S95H class TVs rests on forum and AVS posts: [U].
- `directAccessControl` opening the browser at a URL: [OK] one 2020 Q80T only.
- Licences: [U] for py-samsungtv, TheFab21 notes and SamsungController. Do not copy code.

### LG

- No developer mode needed for settings; "TV On With Mobile" must be on; pairing prompt: [OK] bscpylgtv first_use guide. bscpylgtv licence MIT: [OK] (GitHub page).
- Developer Mode app steps, port 9922, user `prisoner`, key server and passphrase, expiry after ten offline reboots or when session time runs out, dev apps removed: [OK] LG's official page. The 50-hour figure is [U]. LG's page says an expired session cannot be extended.
- iTPG commands, LUT shapes, brick warning, per-model setting dumps: [U] in this review. The README fetch was cut off before those sections, and the code files were not re-opened. Treat as author claims to read at source before porting.
- ALLM blocks picture adjustment: [OK] LG's support page. It also says ALLM can be switched off in the Game Optimizer menu, so a menu route exists even if no key is found.
- Luna writes returning nothing: [U], from LGTV Companion issue text, not re-opened.

## Things That Can Brick, Reset Or Leave A TV In A Bad State

Never send these from the kit. Put them on a deny list in the data file.

- LG calibration data writes (LUTs, matrices): the bscpylgtv author says they could brick a TV and need a mainboard replacement [U, not re-verified here]. Tested mainly on 2018 to 2022 Alpha 7/9. 2023 and later are [U]. Only write after reading the original data and proving the reset path (dataOpt 2) works on that exact TV.
- LG hidden menus listed in the bscpylgtv README: `set_sm_white_balance` (service-menu white balance), `enable_tpc_or_gsr`, the installation menu (Hotel Mode, IP Control, USB cloning), the factory service menu, `svcMenuFlag`, `reboot`, `set_configs`. Not needed, all can change factory state. Do not use.
- LG Developer Mode app: expiry removes sideloaded apps; do not use it on a rooted TV (webosbrew warning).
- Samsung `KEY_FACTORY` is in the unofficial key list: never send. Also a DDC "full reset" wipes the picture mode. Back up first.
- Samsung developer mode opens sdb to one host IP. Turn it off when finished. A firmware update can remove sideloaded apps.
- Sony network ADB and the REST pre-shared key leave the TV controllable from the LAN. Revoke ADB keys and clear the key when done. The Calman for BRAVIA app accepts any LAN client while open: close it.
- Sony blind menu driving over IRCC or `input keyevent` can change the wrong setting, and may move the owner's own picture modes. Always verify by reading back.
- Sony `pm grant`, `settings put`, `pm uninstall` over ADB: avoid. Only `install`, `am start`, `am force-stop` of our own package.
- All brands: a write that returns success may do nothing (Samsung SmartThings did this). Read back, then measure with the meter.

## Paid Certificates, Partner Access, Accounts

- Sony: no certificate. ADB and REST need no partner agreement. Sony's pro-only APIs (BZ models) and the Calman software licence (needed to observe or use the DDC route with Calman itself) are the paid or restricted parts.
- Samsung: free Samsung Developers account and Tizen Studio with the Certificate Extension; a certificate per TV bound to its DUID, done by browser sign-in. Partner-only: b2bcontrol, systemcontrol, the commercial IP command list. CAL-DAY and CAL-NIGHT only appear after a serial connection once (Portrait), so IP-only users get Movie and Filmmaker Mode.
- LG: free LG Developer account for the Developer Mode app. No certificate for the network socket. Calman AutoCal is validated only on North American models; the open-source route is not region-gated in the sources read (EU/UK [U]).
- Licences: ColorControl is GPL-3.0, so do not copy its code. Read each LICENSE before reuse of Samsung and Sony community code.

## Safest Implementation Order For The Kit

1. Read-only core (all brands, no writes): pairing, read picture settings, read input and signal state, write a full backup file with TV model, firmware, input, picture mode and signal type. Verify the backup file re-reads cleanly.
2. Restore command and deny list, tested on a harmless setting (a backlight step and back) before anything else is written.
3. LG first: iTPG patches (no app), then picture settings and low-latency keys with a read after every write. Calibration writes come last, one TV at a time, with the reset path proven first.
4. Sony second: REST read dump of the owner's real TV (this settles which targets exist), then picture mode, colour temperature and HDMI signal format sets with read-back. Sideload the patch APK over ADB for SDR patches; measure the app path against the HDMI path before trusting it.
5. Samsung third: IP Control read and basic sliders, then the signed web app for patches. Leave white balance, gamma and game settings as guided menu steps until a read-only method list from the owner's own TV says otherwise.
6. Last, and only with the owner's decision: Sony DDC reverse engineering, Samsung method enumeration beyond read-only, HDR patches via video clips.
7. Cleanup step in every run: close the Calman app, revoke ADB keys, switch developer mode off where it was not on before, and confirm the restored settings by a final read and diff.

## What Still Needs The Real TVs (With The Owner's Say-So)

- Sony: the real `getPictureQualitySettings` dump, whether Custom for Pro slots work before the Calman app runs, HDR route, network ADB on each model.
- Samsung: read-only method list on the owner's TVs, 2024+ port behaviour (8001/8002 reported disabled by one source, open by another), browser patch overscan.
- LG: webOS version and chip of each TV, iTPG on that firmware, whether getting calibration data works outside a session.
- All: patch path versus HDMI input path, measured with the i1Display Pro.
