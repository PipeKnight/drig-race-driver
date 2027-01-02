# PC graphics options: the original's presets and the port's switches

How the original's PC graphics options (`system/hardware_settings_options.xml`, the Graphics Options and Advanced Graphics Options screens) work, and how the port maps them onto its own render switches (FIDELITY_BACKLOG row 92, December 2026). Static analysis of the shipped XML and of the unpacked executable (`grid_re.py lookup|decompile`, master Ghidra project read-only); no runtime trace of the original. Labels: [O] observed in the original (data or code), [I] inferred, [?] open.

## 1. Short answer

- The original has one overall setting, `graphicsDetail` (ultralow, low, medium, high, ultra; medium is the file's `type="default"`) [O]. Each preset is a list of `<ref category="X" option="Y"/>` lines that pick one option of each advanced setting [O].
- The Advanced screen changes single settings; the overall setting then reads "Custom" (`graphics_option_custom`) [O].
- The port reads the same choice from `[graphics]` in the settings file. `detail` picks a preset, and each option key overrides its setting (section 4). One function maps a choice onto the port's switches (`graphics_options::Choice::knobs`), so the menu, the INI file and the presets share one path.
- **Without a `[graphics]` section nothing changes**: every switch keeps the port's previous default, which matches no single preset, so the menu shows "Custom". The presets are opt-in; changing the default look needs the owner's decision.

## 2. The original's options

The overall preset table, read from the installed file (`presets_match_the_installed_options_file` checks the port's copy against it):

| Setting (XML category) | ultralow | low | medium | high | ultra |
|---|---|---|---|---|---|
| multisampling | 2x | 2x | 2x | 4x | 4x |
| shadows | low | low | medium | high | high |
| particles | off | low | medium | high | ultra |
| crowd, cloth, motionBlur, skidmarks | off | off | on | on | on |
| mirrors, track_relections | off | off | on | on | on |
| groundCover | low | low | medium | high | high |
| trees | low | low | medium | high | high |
| vehicleDrivers | off | low | medium | high | ultra |
| vehicleLOD | low | low | medium | high | ultra |
| reflections | low | low | medium | high | ultra |
| headlights | low | low | medium | high | high |
| wind | off | off | off | on | on |
| post, physics | on, high in every preset | | | | |

What each option sets [O, the option bodies in the same file]:

- shadows: off has no shadow map and no ambient occlusion; low has no shadow map but keeps `dynamic_ambient_occ`; medium uses 1024 maps and high 2048 ([SUN_SHADOWS.md](SUN_SHADOWS.md) 3.2).
- particles: off, then a maximum of 500, 2000, 4000 and 6000 particles; collisions from high. [V] The maximum has no effect: `0x737D20` hands it to the particle manager (+0x3884, set at `0x893D6C`), whose only reader is the debug text "Particles number %d/%d" (`0x88D75A`); the pool holds 6000 at every level. So low is medium and high is ultra.
- groundCover: off, then 1, 2 and 4 layers (no preset picks off); section 2.1. trees: visibility 500, 1000 and 2000 m.
- vehicleDrivers: `characterQuality` 0..4. vehicleLOD: `lodQuality` 0..3.
- multisampling: off, 1..8 and the vendor modes (2x/4x/8x/16x MSAA, 8x/16x CSAA, 8x/16x QCSAA).

Where the executable reads them (`docs/re/symbols.tsv`):

| Address | Reads or does |
|---|---|
| 0x553D40 | the Graphics Options menu |
| 0x601B30 | `hardware_settings_read_graphics`: the shadow, post and AO blocks |
| 0x602400 | `renderer_create_race_passes`: passes by the read settings |
| 0x7307D0 | multisampling and gamma at device creation |
| 0x5F9790 | particle collisions |
| 0x737D20 | particle counts and wind |
| 0x63A150 | crowd enabled |
| 0x5C6640, 0x5F5D50 | cloth enabled: the world-database cloth setup and the cloth objects |
| 0x60CD50 | motion blur: picks the `_noblur` render-persistent data when off |
| 0x7C1430 | physics: `environmentalDamage` |
| 0x733DE0 | ground cover setup and its default draw distances |
| 0x9637C0, 0x981D40 | tree buffer counts and species LOD thresholds |
| 0x734120 | ground cover: wind and `layers` (code default 4; 0 is read as 1; at most 4) |
| 0x73E430 | skid marks |
| 0x735740 | headlights |
| 0x5C8080 | `dynamic_ambient_occ` |
| 0x5F4990, 0x8F2A60 | `characterQuality`: the driver sets; 0 means no drivers |
| 0x5F48B0 | vehicle `lodQuality` |

[O] The original never reads `<mirrors enabled>` ([COCKPIT.md](COCKPIT.md)); its mirrors draw whatever the preset says.
### 2.1 Ground-cover layers [D]

- The constructor `0x97B290` holds the largest number of layers between 1 and 4 (+0x3C, always 4 here) and the chosen number between 1 and that (+0x40).
- `0x977400` gives each patch one scatter object per possible layer, with the layer's number at +0xC. `0x95C4C0` scatters a 0.5 m cell only into the object whose number the table `0xD11698` names for that cell, so each layer has a quarter of the cells.
- `0x94F340` runs each frame over the layers below the chosen number and draws each within its own distance (`lod0..lod3` of `ground_cover.xml`).
- So low draws layer 0 (a quarter of the cells, and the one that reaches farthest), medium layers 0 and 1, high all four.

## 3. Mapping onto the port

| Setting | Port switch | Off / lowest | Notes |
|---|---|---|---|
| shadows | `[video] shadows` quality and screen-space AO | off: no map, no AO; low: no map, AO on; medium: 1024; high: 2048, and spectators cast shadows (computers only) | `[video] shadows` still wins when set (it also has the owner's 512 and 4096 levels) |
| multisampling | the anti-aliasing filter | off: no filter (`--aa off`) | [I] 2x..8x keep the port's SMAA, so the menu offers off and on. Phones have neither, so the row is not there. Hardware MSAA stays at Bevy's 4 samples; the port switches MSAA only in perf tests |
| particles | tyre smoke and wheel debris | off: neither | low..ultra: both, as in the original, where only collisions differ (the port's debris always collides). The menu offers off and on |
| crowd | crowd billboards | off: none | |
| cloth | moving cloth simulation | off: cloth stays in its rest pose | |
| groundCover | ground detail scatter | off: none | 1, 2 and 4 layers, as in section 2.1 |
| motionBlur | Type2 motion blur | off: no blur | |
| skidmarks | skid marks | off: none | |
| vehicleDrivers | exterior driver set (`characterQuality`) | off: no exterior drivers | the cockpit driver stays, as in the original |
| vehicleLOD | car LOD set (`lodQuality`) | low | was hard-coded to quality 2 (medium) before |
| trees | full-tree and card LOD distances | low and medium: `lodQuality=1`, high: `2` | The lower two settings disable the near interval. The separate XML visibility values are not mapped. See [tree quality](SOURCE_VEGETATION.md#tree-quality-and-near-eligibility). |

Not mapped, with the reason:

- mirrors: the original ignores the option.
- reflections and track_relections: the car reflection pass is being changed by another task; left alone.
- wind: the port has no wind on vegetation or ground cover.
- headlights: the meaning of the three levels was not settled.
- physics: `environmentalDamage` would change the damage model (owner decision: keep it as is).
- post: on in every preset.
- The presets' resolution, gamma and aspect lines: the port has its own `[video]` settings.
- Particle counts: the original does not use them either. Collisions: the port's debris always collides.

Each option keeps one port default (`Spec::port_default`), which is what the port drew before row 92: multisampling 2x (SMAA), shadows high, particles high, crowd, cloth, motion blur and skid marks on, ground cover high, drivers medium, vehicle LOD medium, trees high. One exception: on the phone, ground cover is off without a key or a preset (owner, 2026-12-22, Q66 and row 503).

## 4. Settings, menu and logs

```ini
[graphics]
detail = ultralow      # ultralow, low, medium, high, ultra
crowd = on             # each option overrides the preset
```

- Keys: `detail`, `multisampling` (`off`, `2xmsaa`, `4xmsaa`, `8xmsaa`), `shadows`, `particles`, `ground_cover` (`off`/`low`/`medium`/`high`, `ultra` for particles), `crowd`, `cloth`, `motion_blur`, `skidmarks` (`on`/`off`), `vehicle_drivers` (`off`..`ultra`), `vehicle_lod` (`low`..`ultra`), `trees` (`low`/`medium`/`high`). Unknown keys or values are refused with the line number.
- Read at start-up (`scene_args`); a run with a choice prints `graphics_options version=1 detail=... ...`. The CLI's `--aa` and `--ao` still win.
- PC Settings > Graphics ([SETTINGS.md](SETTINGS.md) "PC Settings pages") has the original's overall detail (`pc_gfx_title_overall`) and, under it, the mapped options above. Left and right go to the next level that draws something else, and a row without such a level is not shown; undo restores the page's starting values; leaving PC Settings saves `[graphics]` with the other keys. Picking a detail level clears the single overrides, as in the original.
- On a phone the original's low shadows are off (no shadow map, and phones draw no ambient occlusion), so the row has off, medium and high, and `Near only` while no level is chosen: the phone's own 256 map within 25 m.
- `[video] shadows` in the file wins over `[graphics]`. The Shadows row shows it; a step of that row or of Detail takes its place and removes the key.
- `shadows` at `high` or `ultra` also lets the cars block street lamps and headlight beams at night, with the enhanced look on a computer ([NIGHT_LIGHTS.md](NIGHT_LIGHTS.md#car-shadows-ours-row-660)).
- The save writes `detail` and only the options that differ from the preset; it removes the section when nothing is chosen.

## 5. Checks

- Unit tests (`graphics_options.rs`): no choice keeps the port defaults; every preset sets every switch; an option overrides its preset; menu steps and keys round-trip; the ignored `presets_match_the_installed_options_file` compares the table with the installed XML (`GRID_GAME_ROOT`).
- `settings.rs` `graphics_options_are_saved_and_read_back`; `front_end.rs` `graphics_detail_and_advanced_settings`.
- Build gate smoke ([TOOLCHAIN.md](TOOLCHAIN.md) "Build gate"): `tools/build_gate/graphics-ultralow.ini` and `graphics-ultra.ini` drive the three-lap Donington race at the two extreme presets.
