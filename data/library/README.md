# Monitor library (staging)

Facts about monitors, grouped the way the hardware is shared. Vendors reuse one panel in many models, and one firmware
(e.g. MSI's) in many panels, so the kit never keys settings off the brand name alone.

    models/<brand>/<model-slug>.toml   one marketing model: OSD paths, EDID ids, DDC notes, links to its panel
    panels/<panel-id>.toml             one real panel (or family): tech, gamut, spectral correction (ccss), measuring traps
    ccss/<model-slug>.ccss             spectral correction files from the DisplayCAL colorimeter-corrections database
    _scratch/                          raw downloads and build scripts (kept)

## Model file (`models/<brand>/<model-slug>.toml`)

| key | meaning |
|---|---|
| `brand`, `model`, `aliases` | marketing name and regional SKUs |
| `edid = [{pnp, product}]` | 3-letter PnP vendor id and EDID product code. Omitted when not found. One id can cover several sibling SKUs (MSI reuses codes), so an id is a candidate list, not proof |
| `panel` | id of a file in `panels/` (always exists; a `# was ...` comment records a renamed id) |
| `size_in`, `resolution`, `max_hz`, `year` | basics |
| `srgb_mode` | how to get an sRGB clamp (OSD path or mode name) or `none` |
| `modes_locking_colour` | picture modes that grey out RGB gains |
| `measure_off` | features to switch off while measuring (OLED care, ABL/static dimming, local dimming, dynamic contrast, eco/eye saver, auto brightness, HDR), with OSD path |
| `ddc` | DDC/CI notes: works, gains writable, gamma 0x72, quirks. Most are marked unverified: probe on hardware |
| `factory_calibrated`, notes, `sources` | |
| `[persist]` | How the monitor keeps what the kit sets ("make it stick"). Optional, also allowed in a panel file and in the kit's own `data/monitors/<model>.toml`; each layer overrides only what it states (panel, then model, then the kit's file, over the brand default in `data/persist.toml`). Keys: `strategy` (ordered list of `ddc_save`, `auto`, `osd_confirm`, `vendor_app`, `os_side`), `fallback` (used instead of `ddc_save` when the monitor does not list command 0x0C), `save_after_write` (false turns the save command off for a monitor that mishandles it), `kept_by_monitor` (menu-only settings the monitor keeps itself), `vendor_app` (the brand's own program), `osd_note` (a guided step in plain words), `note`, `source` and `guess` (say where it came from; a guess says so) |

### TV models (`models/<brand>-tv/`, also `models/other-tv/`)

Same keys as above plus a `[tv]` section (the canonical one per brand lives in one file; sibling files point to it):

| key | meaning |
|---|---|
| `[tv] class`, `path_root` | `"tv"` and the menu root (for example `Home > Settings > All Settings > Picture`) |
| `[tv.picture_mode]` `best`, `alternatives`, `avoid`, `calman_modes_sdr` | the mode to measure in, others that work, and modes to avoid |
| `[tv.white_balance]` `layout`, `points`, `gamma_menu` | where the white-balance and gamma controls are and how many points |
| `[tv.*]` `autocal`, `lut_upload`, `colour_management`, `hdr`, `game_mode` | vendor AutoCal or LUT upload support (see `tv/autocal.md`), CMS, HDR notes |
| `[tv.*]` `pc_content`, `input_signal_plus`, `options` | HDMI PC / 4:4:4 labelling per input and range options (Limited/Full/Auto) |
| `measure_off` | the processing to switch off (energy saving, AI picture, dynamic contrast, motion smoothing, ambient sensor), each with its menu path |
| `unverified = [...]` | facts with no primary source read. Treat as unknown until tried on the set |

### Projector models (`models/projectors/<brand>/<model-slug>.toml`)

Same basics as above (`brand`, `model`, `aliases`, `panel`, `resolution`, `year`, `measure_off`, `sources`) plus:

| key | meaning |
|---|---|
| `type` | `"projector"` |
| `imaging`, `light_source` | chip type (3LCD, SXRD, D-ILA, single-chip DLP) and light source (lamp, laser phosphor, RGB laser, hybrid, LED) |
| `best_mode` | the picture mode to measure in and why |
| `white_balance`, `gamma`, `colour_space` | which controls exist and their menu paths |
| `control` | remote-control protocol (ESC/VP.net, ADCP, JVC external command, PJLink) and what is known about writing gains |
| `colorimeter` | which `ccss_family PROJECTOR` file to use and the measuring caveats (screen gain and tint, warm-up, wheel or laser flicker) |

`panel` points to `panels/proj-*.toml`, one per light engine (not per marketing model). `projectors/notes.md` covers how to measure.

## Panel file (`panels/<panel-id>.toml`)

| key | meaning |
|---|---|
| `maker`, `part_numbers` | panel maker and module numbers. Ids are the real part number where known, otherwise `<maker>-<tech>-<size>-<res>-<hz>` or `generic-*` for an unidentified family |
| `tech`, `backlight`, `gamut`, `native_contrast` | physical description |
| `ccss` | human summary: family plus the exact database entries |
| `ccss_family` | one of `QD-OLED`, `WOLED`, `PFS_Phosphor`, `RG_Phosphor`, `WLED`, `QD-LED`, or `PROJECTOR` (projector light engines; the kit needs a branch that picks `proj-*` panels by this value): the generic spectral family to use when no exact file exists |
| `ccss_files` | exact correction files as `ccss/<slug>.ccss`, best match first. Empty means: use the family only |
| `ccss_sources` | `<file-slug>: <database URL>` for each file |
| `ccss_notes` | older free-text notes kept from the research pass (only some panels) |
| `traps` | things that break a reading on this panel |
| `used_in`, `models` | human list and machine list (`<brand>/<model-slug>`) of models using it |

## Spectral correction (ccss)

Family by panel tech (what Argyll/DisplayCAL call the light source type):

| panel | family |
|---|---|
| Samsung QD-OLED | `QD-OLED` |
| LG WOLED (incl. MLA, tandem) | `WOLED` |
| IPS/VA with standard white LED | `WLED` |
| wide-gamut KSF/PFS phosphor white LED (AUO 95% P3 IPS, Apple ProDisplay, Samsung 2020 VA) | `PFS_Phosphor` |
| LG Nano IPS | `RG_Phosphor` |
| quantum-dot film or QD mini-LED | `QD-LED` |

`ccss/*.ccss` come from https://colorimetercorrections.displaycal.net/ (made with a spectrometer, mostly i1 Pro 2). A `.ccss`
is spectral data of the display, not tied to a meter, so it works with an i1 Display Pro / ColorMunki Display through
Argyll (`-X file.ccss`) and DisplayCAL. Each panel file records the source URL. Files measured in a clamped mode
(sRGB preset) are avoided; the ones chosen are native or wide-gamut modes. Entries are other people's measurements of
a sibling unit: a better match is the family's best file; a measured spectrum of the actual unit beats all of them.
The DB had no entry for several panels (Samsung 34 inch gen 2, LG 42/48/45 inch WOLED, Philips 25M2N3200W, Corsair
Xeneon 32QHD165, BOE NF0/NF1, Sony M9): those use `ccss_family` only, or borrow a sibling noted in the file.

## How the kit picks

1. Read the EDID: `pnp` + `product`.
2. Find models whose `edid` list matches. One match: that model. Several (sibling SKUs): ask or use the EDID name string and
   native resolution/refresh to choose. Take its `panel`, then the panel's `ccss_files[0]` (or `ccss_family`) and `traps`.
3. No model match: choose the panel from EDID hints, then a generic file:
   - OLED: no backlight, EDID name contains `OLED`/`ODYSSEY OLED`, or the EDID blue primary is deep (about 0.14, 0.05 or
     lower) with red x near 0.68 and green y high. Tell QD-OLED from WOLED by maker (Samsung vs LG) in the name or
     panel string, else offer both and use the primaries: QD-OLED has a very saturated green (about 0.26, 0.69 or higher) and
     narrow peaks; WOLED red is more orange. Fall back to `QD-OLED` or `WOLED` family.
   - wide-gamut LCD: EDID primaries near P3 (red x about 0.68, green y above 0.68) means phosphor or QD. With a spectrometer, check
     peaks: two narrow ones (green about 530, red about 630) is `QD-LED`, a narrow red with a broad green is
     `PFS_Phosphor`. Without one use `PFS_Phosphor`.
   - sRGB-class primaries (red x about 0.64, green y about 0.33 to 0.60): `WLED`.
   - mini-LED/FALD or any local dimming: add the local-dimming trap (large patches, grey surround) whatever the family.
4. Always apply the model's `measure_off` list before measuring, and the panel `traps`.

## Coverage and confidence

- 209 model files (142 monitors, 40 TVs in 8 brand folders, 27 projectors), 106 panel files, 101 ccss files. Nothing was measured on hardware: `edid`, `ddc`,
  OSD paths and some part numbers are source-based and marked unverified where the file says so.
- `generic-*` panels group models whose module number was not found; replace the id when a part number is confirmed.
- Not covered yet: see the per-brand gaps in the research notes (many newer 2025/2026 SKUs, most EDID product codes).
