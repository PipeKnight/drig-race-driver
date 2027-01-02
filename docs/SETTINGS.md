# Settings file, install discovery and private parameters (P5)

Step P5 of [PLATFORMS_AND_INPUT_RESEARCH.md](PLATFORMS_AND_INPUT_RESEARCH.md) section 7: portability groundwork for the Android build. Code: `crates/grid-app/src/settings.rs`, `crates/grid-tools/src/install.rs`, `crates/grid-tools/src/private_parameters.rs`, `crates/grid-tools/src/bin/grid-private-parameters.rs`, `settings/*.ini`, the `launchers/Play GRID *.cmd` launchers.

## 1. Settings file

A plain text file in the style of the existing assists file. `grid-app` reads, in this order (later values win):

1. built-in defaults;
2. `<data dir>/settings.ini`, if present (the user's own preferences; in the owner's checkout `local/settings.ini`, ignored by git);
3. each `--settings FILE`, in command-line order (the launchers pass a profile from `settings/`);
4. every other command-line flag (`--game-root`, `--opponents`, `--assists`, …). The CLI stays a full desktop override.

Grammar:

- `[section]` headers; `key = value` lines; a `#` starts a comment at the start of a line or after whitespace (so `C:\Data#1\x.bin` keeps its `#`; a value cannot contain ` #`).
- Lines before any header belong to `[assists]`, so an old `local/assists.txt` is a valid settings file.
- `[assists]` and `[input]` use the existing `key=value` grammar (`Assists::parse`, `input::Settings::parse`); several files' sections are concatenated, so later keys win.
- Unknown sections and keys are refused with the line number. The file size limit is 64 KiB.
- Relative paths in `[drive]` and `[private]` resolve against the data dir, so a profile can say `body_contacts = body-contact-directions.bin`.

| Section | Key | Values | CLI equivalent |
|---|---|---|---|
| `[game]` | `root` | `auto` (Steam first, then registered GOG on Windows or Applications on macOS) or a folder / Feral GRID.app | `--game-root` |
| | `mods` | `auto` (default: `<data dir>/mods`), `off` or a folder (relative to the data dir): files there shadow the install's files ([MODS.md](MODS.md)) | – |
| | `extra_content` | `on` (default on computers; owner, 29 December 2026): the downloadable packs that the player's own folder holds ([DLC_PACKS.md](DLC_PACKS.md)), and what the original holds without offering it. `packs`: the packs only; without a pack the same as `off`. `off` (default on Android): the original game. The environment variable `GRID_EXTRA_CONTENT` goes before the file. `on` sells the Porsche 911 GT3, gives the rival's car, or a sum to a team that has it, for the first win of a head-to-head ([CUT_CONTENT.md](CUT_CONTENT.md) section 4.1), adds five routes to career events, scores the events of each region with its own points and rewards Realistic Damage (sections 3.3, 4.2 and 6.6), and lets the race engineer say recorded lines that the original never plays ([EXTRA_SPEECH.md](EXTRA_SPEECH.md)). It also adds Slow Motion to the wreck menu ([REPLAY.md](REPLAY.md) section 2.5) | – |
| | `opening_film` | `on` (default) or `off`: the original's film when the game starts; a key, a click or a button skips it ([FILMS.md](FILMS.md)) | – |
| | `route` | `tracks/<region>/<track>/<route>` | `--route` |
| | `car` | `cars/<stem>` name, e.g. `lac` (default) or `bmw` | `--car` |
| | `livery` | the player's livery number `NN` of `cars/<stem>/livery_NN` (default 0, the original's). A number whose high-detail package is missing falls back to 0 with a log line. The event menu writes it for a mod livery ([MODS.md](MODS.md) section 5) | `--livery` |
| | `opponent_cars` | `STEM[,STEM...]`, cycled over the opponents (default: the player's car) | `--opponent-cars` |
| | `series` | `pro_tuned`, `touring`, `gt1`, `gt2`, `le_mans_series`: the free-race series; the route must be in its pool, the opponents are its original free-race field (docs/SERIES.md; GRID_SERIES_SEED fixes the draw) | `--series` |
| | `series_seed` | the seed of the series' field and grid (career Le Mans races, F507); `GRID_SERIES_SEED` overrides it; without either the `ai_seed` of a run that fixes one, `0x5eed` in a scripted run (`--drive-ticks`), else the clock | – |
| | `player_name` | the player's name, up to 32 characters, on the race HUD, the results and the career standings; default: "You" (the original asks for a first and last name in its profile screen) | – |
| | `speech_language` | the voices: `auto` (default: the installed game's own language, as Steam set it, else English), `english`, `french`, `german`, `italian`, `spanish`. Voices the installation lacks give English. PC Settings > Audio > Voices | – |
| | `audio_name` | the name the engineer and the guide call the player: `M_01`..`M_100`, `F_01`..`F_55`, `N_01`..`N_42`, or `off`. The numbers are other names in other languages, so a name of another language has it in front: `german M_46`. With other voices the name spelled the same is said, or none. PC Settings > Audio > Audio Name. Absent: the spoken name that equals `player_name`, else Jack in English and none in the others ([SPEECH_AUDIO_RESEARCH.md](SPEECH_AUDIO_RESEARCH.md) §21) | – |
| | `nationality` | the player's nationality by the game's own name for it (`english`, `american`, `german`, `south_african`, 60 in all): the career shows money in its currency (pounds, dollars or euros) and its flag on the driver rankings, and numbers have its thousands separator (a dot with euros); default: dollars and no flag. PC Settings > System > Nationality sets it, and `speed_units` with it | – |
| | `teammate` | the hired team mate's opponent number, `0` for none (written by the career, F771); shows the team mate's name tag | – |
| | `career_event` | the career race's `event.id`, written by the career; its format, discipline and head-to-head flag set the AI difficulty ([AI_DRIVER_PORT.md](AI_DRIVER_PORT.md)) | – |
| | `career_no_team` | `on` for a career event or offer driven before the team is founded, written by the career: the opponents' difficulty is 0.05 lower ([AI_DRIVER_PORT.md](AI_DRIVER_PORT.md)) | – |
| | `rival` | `leader` (the race leader, or second place when the player leads; more than two cars) or opponent number K (the career standings leader); `0` or no key: no rival tag ([RACE_HUD.md](RACE_HUD.md), driver name tags) | – |
| | `rival_team` | a team number of `opponent_teams`: its cars carry the name tags, seven at most, instead of the rival and the team mate (written by the career for a driver offer that asks to beat a team) | – |
| `[drive]` | `enabled` | `on`/`off` | `--drive` |
| | `laps` | `0` (free practice) or 1..99 | `--time-trial-laps` |
| | `opponents` | `0` or 1..11 | `--opponents` |
| | `grid_position` | `front`, `middle`, `back` or `random` (the original's Race Options choice, docs/SCREEN_FLOW.md §3), `0` (pole, default) or 1..opponents+1 | `--grid-position` |
| | `ai_characteristics` | skills for opponents without a database driver (a named driver uses the installed game's own row); local TSV, **used only when the file exists** | `--ai-characteristics` (must exist) |
| | `discipline` | `race` (default), `drift_battle`, `drift_grand_prix`, `drift_freestyle`, `demolition_derby`, `pro_touge` or `midnight_touge` ([disciplines](DISCIPLINES.md), [Touge](TOUGE.md)) | `--discipline` |
| | `time_limit` | a Freestyle run's or a timed race's seconds; `none`: a Freestyle run without a limit, ended from the pause menu (Custom Race) | – |
| | `reset` | `start`: Reset Vehicle in a drift area goes back to the start place (Custom Race); `track`: to the track's line (default) | – |
| | `drift_rivals` | a Drift GP or freestyle's virtual rivals, 1..20 (written by the career, row 182; default: the route's free-race pool) | – |
| | `drift_base_result` | the base result of those rivals' estimates, > 0 (the career race's `base_results` sum; default: the pool's) | – |
| | `realistic_tyres`, `realistic_brakes` | `on` / `off` (default): two extras for every car of the race, grip that depends on the tyres' temperature and brakes that fade when they overheat ([HEAT_MODEL.md](HEAT_MODEL.md)) | – |
| `[private]` | `body_contacts` | `derive`, a CD01 path, or `off` | `--body-contacts PATH\|derive` |
| | `body_events` | `derive`, a BP01 path, or `off` | `--body-events PATH\|derive` |
| | `deformation` | `derive`, a DF01 path, or `off` | `--deformation PATH\|derive` |
| `[assists]` | `tcs`, `stability`, `braking`, `gearbox`, `input` | as `--assists`; `tcs` and `braking` also `0`/`25`/`50`/`100` (25/50 % are AUTHORED graded aids, [DRIVER_AIDS.md](DRIVER_AIDS.md)). The front end's Driver Aids screen saves `tcs`, `stability`, `braking`, `gearbox` here in `<data dir>/settings.ini` | `--assists`, `--assists-file` |
| `[input]` | `device`, `*_deadzone`, `*_saturation`; phone controls `touch`, `touch_steering`, `touch_sensitivity`, `touch_dead_zone`, `touch_mirrored`, `touch_layout`, `tilt`, `tilt_max_angle`, `tilt_neutral`, `tilt_smoothing` ([ANDROID.md](ANDROID.md) "Controls"); force feedback `force_feedback`, `feedback_force`, `feedback_friction`, `feedback_effects` and the generic wheel preset's `wheel_*` keys ([FORCE_FEEDBACK.md](FORCE_FEEDBACK.md) §7.1) | as `--input` | `--input` |
| `[ai]` | `difficulty` (0..1 or `normal`), `catchup` (`on` = `rd_{star+1}_star` of the difficulty, `touge` = its `_touge` variant, `h2h` = `gw_{star+1}_star_h2h`, a career head-to-head, an explicit `rd_N_star`, `off`), `choreographer`, `mistakes` (`on`/`off`) | 0.606, `on` (`rd_2_star`), on, on (AI_DRIVER_PORT.md, "Mistakes, failures and race pacing") | `--ai` |
| `[ai]` | `nearest_class` | `on`: a car whose class has no brake lines on the route takes those of the listed class that brakes most like it (Custom Race) | off |
| `[sound]` | `effects` | 0..100, percent (default 100): the pause menu's Effects Volume, engine and tyre sound | none |
| | `speech`, `music` | 0..100, percent (default 100): the pause menu's Speech and Music Volume | none |
| | `race_music` | `off` / `key_events` (default, as the original) / `on`: "Race Music" in the Sound Setup and in PC Settings > Audio. `key_events`: the career's head-to-heads and the races that can earn a licence or the own team; `on`: a random song in every race; `off`: also no music after the race ([MUSIC_RESEARCH.md](MUSIC_RESEARCH.md)). Without the songs in the installation, as on phones, the pause menu has no such row and PC Settings greys it with the reason | none |
| | `speakers` | `auto` (default: the output device's layout, so stereo on headphones and the phone), `mono` (both channels the same: the master voice folds the stereo mix to (L + R) / 2; no HRTF), `stereo` (also `headphones`), `quad`, `5.1`, `7.1` ([AUDIO_RESEARCH.md](AUDIO_RESEARCH.md) §40). The owner kept this default on 2026-12-11 ("Auto, HRTF выкл."). The pause menu's Sound Setup has a Speakers row for it (since Q54); a change plays from the next race start | none |
| | `hrtf` | `on` / `off` (default): the optional binaural headphone mode, "3D headphones (HRTF)" in the pause menu's Sound Setup. Stereo output only (ignored with a log line otherwise); takes effect at the next race start ([AUDIO_RESEARCH.md](AUDIO_RESEARCH.md) §43) | none |
| | `extra_damage` | `on` (default) / `off`: "Extra damage sounds" in the pause menu's Sound Setup and in PC Settings > Audio. Hanging parts scrape over the road, a burst tyre bangs without the metal clang, a flat tyre thumps and its rim scrapes. `off` is exactly the original's sounds. Takes effect at once ([AUDIO_RESEARCH.md](AUDIO_RESEARCH.md) §60) | none |
| `[front_end]` | `show` | `on` (default) / `off`: the Race Options front end with Driver Aids before the race ([DRIVER_AIDS.md](DRIVER_AIDS.md)); never shown for scripted or autopilot runs | none |
| `[front_end]` | `event_menu` | `on` (default) / `off`: Android starts in the event menu ([EVENT_MENU.md](EVENT_MENU.md)); off = the old direct start. The desktop opens the menu with `--menu` only | none |
| `[event]` | `type`, `route`, `car`, `laps`, `opponents`, `rivals` (`class`, `same`, `mixed`: a Custom Race's opponents' cars), `time`, `direction`, `difficulty`, `grid`, `livery` | the event menu's last choice, written by the menu and read only by it ([EVENT_MENU.md](EVENT_MENU.md)) | none |
| `[update]` | `check`, `last_check` | `check`: `ask` (player default: the menu asks once), `on`, `off` (developer default); `last_check`: Unix seconds of the last request, written by the program. Never active with `RECOMPLAUNCHER=1`, on Android or in `GRID_MENU_AUTO` runs ([UPDATES.md](UPDATES.md)) | none |
| `[osd]` | `lap_timer`, `position`, `minimap`, `dials` | `on` (default) / `off`: the pause menu's Screen Setup, the HUD's lap group, race position, minimap and dial (docs/RACE_HUD.md) | none |
| `[osd]` | `speed_units` | `kph` (default) or `mph`: speed and distance on the HUD and loading panel | none |
| `[osd]` | `hud_scale`, `hud_margin_x`, `hud_margin_y` | The race HUD's size, 50..150 % (default 100, the original), and the distance of its visible edges from the left and right edges of the screen and from the top and bottom: `original` (default: every part where the original has it, about 8 % at the sides and 9 % at the top and bottom) or 0..20 % of the screen; 0 touches the edge. A value the screen has no room for is held at the largest that fits ([RACE_HUD.md](RACE_HUD.md) section 6.9). PC Settings > System, live | none |
| `[osd]` | `drift_meter` | `original` (default): the drift angle meter shows only from the bumper and the bonnet, as in the original; `all`: in every view, in the chase and cockpit views beside the minimap, with touch buttons at the bottom centre in all of them ([RACE_HUD.md](RACE_HUD.md) sections 6.9 and 6.10). PC Settings > System "Drift meter", live | none |
| `[osd]` | `heat_display` | `on` / `off` (default): the four tyres and brakes by colour beside the dial, blue cold, light right, yellow and red too hot. Shown only with `[drive] realistic_tyres` or `realistic_brakes` on ([HEAT_MODEL.md](HEAT_MODEL.md)) | none |
| `[osd]` | `corner_light` | The light beside the minimap for a speed that is too high for the corner: `original` (default, the original's red light), `colours` (the port's lamp in green, yellow and red) or `off` ([RACE_HUD.md](RACE_HUD.md) section 6.11). Screen Setup and PC Settings > System, live | none |
| `[osd]` | `rival_arrows` | `on` / `off` (default): arrows at the edge of the screen that point at dangerously close rivals the camera does not show ([RACE_HUD.md](RACE_HUD.md) section 6.12). Screen Setup and PC Settings > System, live | none |
| `[osd]` | `fps` | `on` / `off`: frame-rate counter at the top (FPS, mean and worst frame time of the last second) and one `frame_stats` log line per second; default `on` on Android, `off` on the desktop, where F9 toggles it ([ANDROID.md](ANDROID.md) "Frame rate") | none |
| `[video]` | `render_height` | How many rows the 3D view is drawn with: `auto`, `native`, `50%`..`100%` of the window's rows, or 240..4320 rows. The view keeps the window's shape, and the HUD and the menus stay at its resolution. The Display page shows this key as two lines, both applied at once: "Dynamic resolution" is `auto`, "Render resolution" the share (steps of 5 %). `auto` adjusts the height by frame time. Windows and Linux start at every row and go down to half of them (rounded up to 24 rows) while 60 FPS, or the rate of a slower display or a lower `fps_limit`, is not held. A phone starts at half the screen's rows and rises to at most 720 only while 60 FPS is held, or the player's own lower `fps_limit` with time to spare. A Retina Mac starts at half the physical height (1512×945 on 3024×1890), stays between 945 and 1440 rows and aims at 60 FPS; its windows below 945 physical rows stay native. Windows and Linux draw the garages at twice the size per axis in windows of up to 1080 rows while every row is drawn and the GPU keeps up. Default `native` on Windows, `auto` on Linux, macOS and Android (owner, 2027-01-01, Q92); the pages write the key only when it differs from that | none |
| `[video]` | `render_height_fixed` | written by the pages while `render_height` is `auto`: the "Render resolution" that comes back when "Dynamic resolution" is switched off. Same values without `auto`. Default 100 % on Windows, 50 % elsewhere | none |
| `[video]` | `upscaler` | Phones only: how the 3D scene is stretched to the screen. `gsr2` builds the picture from several frames (Snapdragon Game Super Resolution 2), with steadier edges for about 2 ms of GPU time per frame; `bilinear` (default) only stretches. Display page: "Upscaling", applied at once. Measured on an Adreno GPU only; garages and the native height do not use it | none |
| `[video]` | `metalfx` | macOS only; Display page: "Upscaling" (Auto, MetalFX Temporal, MetalFX Spatial, Standard), applied at once. `spatial` (or `on`) scales the current 3D frame. `temporal` also uses depth, motion and previous frames, with single-sample rendering. An existing TAA pass keeps Spatial to avoid two temporal filters. `off` uses ordinary filtering. When omitted, scaled windows prefer Temporal. If Temporal is unavailable or repeatedly fails, the session switches to Spatial. Scaled Spatial with SMAA keeps the scene single-sampled by default. In developer builds, set `GRID_SPATIAL_COVERAGE=thin` to rasterize a separate 4× coverage mask for the player's rear wing, roof aerial and nearby upright track details. This experiment uses the current single-sample colours and scene depth in the Type2 motion pass. It preserves the encoded lamp and glass path. Set `GRID_SPATIAL_COVERAGE=4` for full-view 4× MSAA, which uses standard linear lamp and glass rendering and costs additional GPU time and memory. Unset the variable or set it to `0` for the default. Temporal replaces SMAA and selects finer texture mip levels. In the Type2 motion path it reconstructs the linear scene before motion blur, bloom and grading. Other views or unsupported linear inputs use the final sRGB scene. Both paths apply bounded sharpening (0.4) before the HUD. Single-sample scaled MetalFX views limit lamp and glass seed and resolve draws to the projected span bounds. Developer builds accept `GRID_LAMP_SCISSOR=0` for full transfers, `GRID_TEMPORAL_ORDER=late` to scale the graded frame and `GRID_METALFX_SHARPEN=0` or `1` for no sharpening or the stronger 0.85 filter. Native rendering bypasses scaling. If Spatial is also unavailable, the view uses ordinary filtering. | none |
| `[video]` | `render_height_version` | written with every save of the settings pages (2 since F559). With the mobile preset a `render_height` without it reads as `auto` (one-time migration) | none |
| `[video]` | `refresh_pacing` | `auto` (default) / `on` / `off`: with vsync (`fifo`, `auto_vsync`), frames are paced to the highest rate that divides the display's refresh rate evenly, is at least 60 and that the measured frame time sustains with a margin (120 Hz: 60 when frames take 9-14 ms; 144: 72; 165: 82.5; 240: 120/80/60; 60, 75 and 100 Hz keep plain vsync). The rate is read at run time and followed when the window moves to another screen. `auto` is on for macOS, iOS and Android and off on Windows and Linux (variable-refresh monitors). Logged as `refresh_pace ...` lines and `pace_hz=` in `frame_stats` (refresh_pace.rs, F964) | none |
| `[video]` | `fps_limit` | `off` (default) / `below_refresh` / 20..1000: frames are held at or below this rate, in the race and the menus; `below_refresh` = the display rate minus rate²/3600 (165 Hz: 157.4), for G-Sync and FreeSync displays ([VRR.md](VRR.md)). On Android a limit below 60 is held evenly: the screen is asked for a rate that it divides (40: 80 or 120 Hz), and a rate that the player chose wins ([ANDROID.md](ANDROID.md) "Frame rate"). The lowest of this, Android's `refresh_hz` cap and the refresh pace applies. Also PC Settings > Performance, live. The page opens from Race Options, the pause menu and the main menu's Options | none |
| `[video]` | `heat_protection` | `off` (default) / `on`, phones only: while the phone is hot, fewer rows, then at most 40 and at last 30 frames per second, and back when it has cooled ([ANDROID_CPU.md](ANDROID_CPU.md) section 4). Also PC Settings > Performance, live | none |
| `[video]` | `anti_aliasing` | `auto` (default) / `smaa` / `dlaa` / `dlss-quality` / `dlss-balanced` / `dlss-performance` / `dlss-ultra-performance` / `off` / `taa` (diagnostic). Auto requests DLAA for ordinary desktop races when the build and runtime support it. If the GPU lacks support or the runtime is missing, the race uses SMAA. Advanced Settings → Multisampling off disables smoothing. An explicit `--aa` wins. | none |
| `[video]` | `look`, `track_grade`, `tint`, `bloom`, `vignette` | PC Settings > Graphics (picture.rs, rows 400-402; Q54). `look`: `enhanced` / `baseline` (absent: Enhanced in a desktop race, Base on phones, which always keep Base; the `--graphics` names). `track_grade`: `on` / `off` (absent: on in a race; `off` = `--no-type2`, which lets `tone_map` and `post_saturation` apply). `tint`, `bloom`, `vignette`: `on` (default) / `off` (`--no-tint`, `--no-bloom`, `--no-vignette`). Only an ordinary race reads them (captures, tools and probes keep their defaults); a command-line flag wins; they apply at the next race | none |
| `[video]` | `light_shafts` | PC Settings > Graphics, "Light shafts" (picture.rs): how dense the sun's rays in the air are in the Enhanced look. `original`, `0.25` (default), `0.5` or `1`; the menu shows Original, 1/4, 1/2 and 1 ([LIGHT_SHAFTS.md](LIGHT_SHAFTS.md) "Denser rays for the enhanced look"). It applies at once in a race. The Base look, phones and the garages always have the original's rays. An ordinary race reads the key; captures and tools take only the flag, else the default | `--light-shafts` |
| `[video]` | `mist` | PC Settings > Graphics, "Mist and spray": the same for the mist and the waterfall's spray, which only Mount Haruna has. The same values, default `original`; denser mist stays pale | `--mist` |
| `[video]` | `present_mode`, `refresh_hz`, `frame_latency` | `fifo` (default) / `auto_vsync` / `auto_no_vsync`; `system` (default) or 30..240 Hz (Android `ANativeWindow_setFrameRate` hint); 1..3 frames in flight (default wgpu's 2) ([ANDROID.md](ANDROID.md) "Frame rate") | none |
| `[camera]` | `cockpit_fov`, `bonnet_fov`, `chase_fov` | `original` or whole degrees −20..+40 added to the original's vertical FOV of the cockpit (head-cam and its look-back), bonnet/bumper and chase views; defaults +10, `original`, `original` (owner deviation, [CAMERA_VIEWS.md](CAMERA_VIEWS.md) "FOV setting"). Also PC Settings > Graphics | none |
| `[video]` | `shadows` | `off`, `low` (512), `medium` (1024), `high` (2048, the desktop default) or `ultra` (4096): the sun's shadow maps, in the original's layout of three maps (two world cascades and the player car's map; [SUN_SHADOWS.md](SUN_SHADOWS.md) 3.2). The original's options are off/low without shadows, medium 1024 and high 2048; low 512 and ultra 4096 are the owner's extensions (2026-10-30). Without a saved value the mobile preset (Android) takes low (owner, 2026-10-31). Spectators and officials cast sun shadows with `high` and `ultra` on a computer; with the lower levels, and on Android at any level, they do not (owner, 2026-12-25). Read at start-up; wins over `[graphics] shadows` | none |
| `[graphics]` | `detail`, `multisampling`, `shadows`, `particles`, `crowd`, `cloth`, `ground_cover`, `motion_blur`, `skidmarks`, `vehicle_drivers`, `vehicle_lod`, `trees` | the original's PC graphics options: `detail` = `ultralow`..`ultra` picks the preset of `system/hardware_settings_options.xml`, each other key overrides its option. No section (the default): the port's previous look. Levels that draw the same (`2xmsaa`..`8xmsaa`; `low`..`ultra` particles) are one step in the menu. Written by PC Settings > Graphics ([GRAPHICS_OPTIONS.md](GRAPHICS_OPTIONS.md), row 92) | `--aa`, `--ao` win |
| `[diagnostics]` | `free_look` | `yaw,pitch` | legacy `GRID_FREE_LOOK` |
| | `effects_camera` | `x,y,z,lx,ly,lz` | `GRID_EFFECTS_CAMERA` |
| | `ground_effects` | `on`/`off` | `GRID_GROUND_EFFECTS=0` |
| | `ground_trace` | `on`/`off` | `GRID_GROUND_TRACE` |
| | `autopilot` | `on`/`off` (scripted runs only) | `GRID_AUTOPILOT` |
| | `prop_script`, `prop_script_speed` | `TEMPLATE:INDEX`, m/s | `GRID_PROP_SCRIPT(_SPEED)` |
| | `look_back` | `on`/`off` | `GRID_LOOK_BACK` |
| | `damage_zones` | `on`/`off` | `GRID_DAMAGE_ZONES` |
| | `damage_camera` | `car,x,y,z[,tx,ty,tz]`, eye and target from the origin of the car's body; to match a mounted camera of the original, add car +0x1630 (its model origin) to both | `GRID_DAMAGE_CAMERA` |
| | `damage_force` | `part=state,...`: the player car's parts drawn `loose`/`detached` and windows `cracked`/`smashed` from the first tick; presentation only, the simulation is untouched ([COCKPIT.md](COCKPIT.md) "Glass on a damaged wing mirror") | `GRID_DAMAGE_FORCE` |
| | `texture_fallback` | `etc2`: private ETC2 cache; `rgba8` or `on`: CPU BC decode; `off`: automatic (BC, ETC2, RGBA8 by GPU support) (P8). A forced value also leaves `TEXTURE_COMPRESSION_BC` off the device, so the desktop rejects any BC texture as a phone without BC does (F603) | `GRID_TEXTURE_FALLBACK=1`, `rgba8` or `etc2` |
| | `device_profile` | `mali-g68-r32`: cut the graphics device down to the features and limits of a Mali-G68 phone, and build the mesh data on the CPU as Bevy does for its driver; `cpu-mesh`: the full device with only the mesh data built on the CPU; `off`. Finds what fails on such a phone without one ([ANDROID.md](ANDROID.md) "GPUs without GPU preprocessing"); it does not imitate the phone's driver or speed | `GRID_DEVICE_PROFILE=NAME` |
| | `replay_capture` | seconds: after a scripted drive (`--drive-ticks`), play an Instant Replay and delay `--render` until it has run this long (docs/REPLAY.md) | `GRID_REPLAY_CAPTURE=S` |
| | `replay_clip` | `A,B`: seconds of the `replay_full` replay to save as a clip (docs/REPLAY.md 3.4) |
| | `replay_full`, `replay_save` | the `replay_capture` replay is the whole race from its start, with the smoke computed for its own camera; it is also saved to `<data dir>/replays` (docs/REPLAY.md "Saved replays") | `GRID_REPLAY_FULL=1`, `GRID_REPLAY_SAVE=1` |
| | `flashback_capture` | seconds: in that Instant Replay, Jump In (Flashback) once it has run this long; the drive continues from the jump-in frame (docs/FLASHBACK.md). Use a value below `replay_capture` | `GRID_FLASHBACK_CAPTURE=S` |
| | `replay_slow` | on/off: every replay starts in slow motion, as after the Replay Slow Motion key (docs/REPLAY.md); for replay checks without key presses | `GRID_REPLAY_SLOW=1` |
| | `replay_terminal` | on/off: the `replay_capture` replay is the terminal-damage replay (TERMINAL cameras) of the player's crash, as from the wreck screen's Replay; with `replay_slow` as from its Slow Motion, with TerminalFX_02 (docs/REPLAY.md) | `GRID_REPLAY_TERMINAL=1` |
| | `max_ticks_per_frame` | interactive window only: at most this many 16 ms ticks per rendered frame, default 4, on a slow phone up to 8; a set value is a fixed limit; `0` restores Bevy's 250 ms clamp, for comparisons (docs/FRAME_STEPPING.md) | `GRID_MAX_TICKS_PER_FRAME=N` |
| | `ai_seed` | `0x5eed` or decimal: the base of the opponents' AI seeds (opponent i gets base + i + 1), fixed for re-simulations; `off` (default): a fresh base every race and every Restart Race, logged as `ai_seed base=0x... source=race`; scripted runs (`--drive-ticks`) use `0x5eed` (docs/START_FORMATION.md §4) | `GRID_AI_SEED=0x5eed` |
| | `results_continue` | seconds: a scripted run selects Continue on the stats and results screens by itself (docs/CAREER_SCREEN.md) | `GRID_RESULTS_CONTINUE=S` |
| | `wreck_restart` | count: with `results_continue`, the wreck screen of a scripted run takes Restart Race with the next AI base up to N times before it retires, so a bench drive reaches its tick count (row 414; `drive_wreck_restart` log line) | `GRID_WRECK_RESTART=N` |
| | `lose_wheel` | `tick[:wheel]`: the player's car loses that wheel (default 3, front right) after field tick `tick`, with its debris body, as a heavy hit would; a wheel lost this way makes a wreck, so `lose_wheel = 300` with `wreck_restart` drives the wreck restart path live (row 443; `drive_forced_wheel_loss` log line) | `GRID_LOSE_WHEEL=T[:W]` |
| | `drift_points` | points: added to the player's drift score when it is banked, so that an unattended career check can win a Drift GP match and reach the next one (row 1021) | `GRID_DRIFT_POINTS=N` |
| | `part_state` | `tick:part=state,...` with `loose` or `detached`: the player's car's body part goes to that state in the simulation after field tick `tick`, as a hit would do it (`600:bonnet=loose,900:door_fl=detached`); part names as in `loose_parts::PARTS`. Also `tyre_bl`, `tyre_br`, `tyre_fl` or `tyre_fr` = `flat` and `engine=LEVEL` (0 to 1, the radiator and the engine). For looking at the motion of loose parts and hearing the damage, in a race with opponents (`drive_forced_part` and `drive_forced_damage` log lines) | `GRID_PART_STATE=T:PART=STATE,...` |
| | `extra_sounds` | folder: its WAV files play in place of the built-in extra damage sounds, to try recordings without a build ([assets/sounds](../crates/grid-app/assets/sounds/README.md)) | `GRID_EXTRA_SOUNDS=DIR` |
| | `results_shot` | seconds: once the results screen shows its board (the front-end art loaded), save `window-shot-results.png` in the data directory (docs/RACE_HUD.md §6.7, `tools/results_window_check.py`) | `GRID_RESULTS_SHOT=S`; `GRID_RESULTS_SHOT_SCREEN=results`, `stats` or `scoreboard` selects a board; defaults to the first visible board. |
| | `results_art_off` | on/off, experimental: the results screen keeps the plain panel instead of the front-end art (before/after comparisons only) | `GRID_RESULTS_ART_OFF=1` |
| | `achievements_check` | on/off, validation only: a scripted (`--drive-ticks`, autopilot) race records achievements as a player race does, and after the `flashback_capture` jump-in the drive goes on until the race finishes; use a scratch `--data-dir`, as it writes `achievements/*.unlock` there (docs/ACHIEVEMENTS.md) | `GRID_ACHIEVEMENTS_CHECK=1` |
| | `livery_carousel_off` | on/off, experimental: the career Team Branding page keeps its text rows without the 3D pill carousel (before/after comparisons only, docs/LIVERY_CAROUSEL.md) | `GRID_LIVERY_CAROUSEL_OFF=1` |
| | `tick_delay_ms` | milliseconds slept in every vehicle tick: a forced slow tick for frame-rate checks (docs/FRAME_STEPPING.md) | `GRID_TICK_DELAY_MS=MS` |
| | `camera_fps` | frames per second of race time: the in-race views step by the original's per-frame rules at this rate (head-cam springs, look smoothing, follow damp, spin hold), for comparisons with the original at 60 or 165 fps; unset, one step per 16 ms tick (docs/CAMERA_VIEWS.md §3 "Camera clock") | `GRID_CAMERA_FPS=F` |
| | `tick_interpolation` | interactive window only: `on` (default) draws the cars, their parts and the camera between the last two 16 ms ticks; `off` draws the last tick, for comparisons (docs/FRAME_STEPPING.md §6) | `GRID_TICK_INTERPOLATION=0` |
| | `present_trace` | interactive window only: one `present_frame` line per drawn frame and one `present_done` line per presented frame (frame time, tick, drawn simulation time, view, car and camera), for frame-pacing checks; works on a phone through its settings file (docs/FRAME_STEPPING.md §6). Also one `present_cars` line per frame: where each opponent's batches are drawn against its shown pose (tools/present_cars_check.py) | `GRID_PRESENT_TRACE=1` |
| | `frame_stall` | interactive window only, research: `MS,EVERY` sleeps MS milliseconds at the end of every EVERY-th frame, a forced long frame for presentation checks (docs/FRAME_STEPPING.md §6) | `GRID_FRAME_STALL=MS,EVERY` |
| | `window_shots` | interactive window only: `S,S,...` seconds of real time after loading at which the window is saved, HUD included, as `<data dir>/window-shot-S.png`; for checks of what the screen shows (tools/hud_window_check.py, docs/RACE_HUD.md §6.3) | `GRID_WINDOW_SHOTS=S,S,...` |
| | `window_frames` | interactive window only: `START,SECONDS` of real time after loading over which every frame the window shows is appended, box-averaged by 8, to `<data dir>/window-frames.rgb`, and each capture prints `window_frame frame=N t_s=S`; for the blink detector (tools/blink_detect.py, backlog row 115). Reading every frame back slows the window | `GRID_WINDOW_FRAMES=START,SECONDS` |
| | `camera_presses` | `PERIOD,LOOK` seconds: the phone bench's camera presses on a PC (no touch screen): every PERIOD seconds of real time from the start, Change View (held 150 ms) and Look Back (held LOOK s) in turn, each logged as `camera_press`; tools/deck_estimate.ps1 uses `30,5` as tools/android_bench.ps1 (F927) | `GRID_CAMERA_PRESSES=30,5` |
| | `menu_presses` | `START,STEP,KEYS`: scripted menu presses from START seconds of real time, one key every STEP (≥ 0.15) seconds, held 100 ms: `u` `d` `l` `r` menu directions, `s` select, `b` back, `x` Undo, `y` reset to default, `p` pause, `.` wait, `g` wait and from there on show the gamepad's prompts; each logged as `menu_press`. For menu smoke runs and window screenshots (input.rs, row 423) | `GRID_MENU_PRESSES=6,0.6,dddds` |
| | `perf_test` | Performance test switches at start: `auto` (the Auto cycle, 16 steps of 20 s from race start) or a list of parts to turn off, such as `shadows,foliage` or `lighting,msaa2` (names as in the `perf_test=` label; docs/ANDROID_GPU.md section 7). The phone has no environment variables, so tools/android_bench.ps1 sets it in `bench.ini` | `GRID_PERF_TEST=auto` or `=PARTS` |
| | `pre_rotation` | Vulkan swapchain pre-rotation test switch, off by default: the swapchain takes the panel's orientation and the last (upscale) pass rotates the picture, so the phone's compositor does not rotate each frame (third_party/README.md, docs/ANDROID_GPU.md section 4). No effect on a display that is not rotated | `GRID_PRE_ROTATION=1` |
| | `sustained_performance` | Android test switch, off by default: at start-up the app calls `Window.setSustainedPerformanceMode(true)` and, on Android 13+, `GameManager.setGameState` (gameplay), and logs `android_sustained_performance on supported=… game_mode=…` (docs/ANDROID_GPU.md). No effect elsewhere | `GRID_SUSTAINED_PERFORMANCE=1` |
| | `display_mode_hz` | Android test switch, off by default: at start-up the app picks the supported display mode of the current panel size whose refresh rate is closest to this value and asks for it through its own window's `preferredDisplayModeId` (no device list); it logs `android_display_mode requested_hz=… mode_id=… hz=… supported=…` (docs/ANDROID_GPU.md). The system may still choose another mode; `android_display_hz` shows the rate it ran at. No effect elsewhere | `GRID_DISPLAY_MODE_HZ=30` |

Notes:

- `--assists-file` and `--assists` still **replace** the aids (and `--assists-file` the input settings) wholesale, as before; they do not merge with the settings files.
- The `GRID_*` diagnostic variables are still read on desktop as the base that `[diagnostics]` overrides, so the research commands recorded in other docs keep working. No runtime code reads environment variables any more except through `settings::Diagnostics::from_env` (tests still use `GRID_GAME_ROOT` and the private-file variables).
- `GRID_EXHAUST_FLAMES=1` (developer builds) shows the exhaust flames in runs without sound, such as `--render`, and prints the tick and car of every flame (AUDIO_RESEARCH.md §58).
- `GRID_DAMAGE_SMOKE=CAR,ENGINE,RADIATOR,TURBO[;…]` (developer builds) shows the smoke and steam of damaged parts at the given levels (0 to 1) instead of the cars' own, for pictures; the damage itself stays as it is ([DAMAGE_SMOKE.md](DAMAGE_SMOKE.md)).
- `GRID_HEAP_ARENAS=N` (developer builds, Linux) sets how many arenas glibc's allocator may use instead of 2; 0 leaves glibc's own limit. `GRID_HEAP_KEEP=1` (Windows and Linux) skips the return of free heap pages between races. Both exist to measure memory between races (row 566).
- The run log records `settings_file path=…` for every file read, `data_dir path=…`, `game_root path=…` and `drive_private_parameters kind=… source=file|derived-from-grid.exe|derived-from-mac-grid sha256=…`.

The pause menu (Escape/P, pad Start; [PAUSE_MENU.md](PAUSE_MENU.md)) starts from the `[sound]`, `[osd]` and `[input]` values. Since F480 it saves them in `<data dir>/settings.ini` whenever a settings screen is left, like the original's profile autosave. It writes `[sound] effects`, `speech`, `music` and `hrtf`, the `[osd]` Screen Setup keys, plus the `[input]` dead zones and saturations after the Advanced screen. The other options are in **PC Settings** (section "PC Settings pages" below).

### PC Settings pages

**PC Settings** (pc_settings.rs, rows 423-430; "Settings" on a phone) is the last button of the main menu's Options and of the pause menu's Options list, and is in Race Options before a race. Its pages:

| Page | Rows |
|---|---|
| Display | `[video] window`, `resolution`, `render_height` (two lines), `upscaler` (phones) or `metalfx` (macOS), `present_mode`, `refresh_hz`, `frame_latency` |
| Graphics | `[graphics]` detail and its options, `[video] anti_aliasing`, `look`, `track_grade`, `tint`, `bloom`, `vignette`, `light_shafts`, `mist`, `tone_map`, `post_saturation`, the three `[camera]` FOVs |
| Performance | `[osd] fps`, `[video] fps_limit`, `refresh_pacing`; on a phone also `heat_protection` |
| Audio | the Sound Setup's `[sound]` values |
| Controls | the driver aids; `[input] device`, `force_feedback`, `feedback_force`, `feedback_friction`, `feedback_effects`, the dead zones and saturations; on a phone also `touch` and the `tilt` keys |
| Buttons and keys | `[input] bind_*`: 22 driving actions for the keyboard, the gamepad and (Windows) the wheel |
| System | the Screen Setup's `[osd]` switches, the HUD size and margins, the drift meter's views, `[game] extra_content` (applies at the next start), version, the settings file's place, reset of everything |

- Leaving the hub saves the changed values in `<data dir>/settings.ini` and keeps the other keys and comments. The race's pause menu and these pages share one set of values.
- Undo (Ctrl / X) takes the open page back to what it was when it opened. Reset to default (Shift / Y, or the page's last row) asks first; the System page resets all pages.
- Most rows apply at once, with the window mode and size and, in a race, the tint, bloom, vignette, light shafts, mist, tone mapping and saturation. A row that waits for the next race has an asterisk right after its name (anti-aliasing, graphics detail, the look, the track grade, speakers, HRTF, the input device, touch controls on or off, driver aids once the race runs), and one line under the rows says "* Applies from the next race". Frame latency is the only row that waits for a restart of the game: `**`, "Applies when the game is started again" (owner, 26 December 2026; menu_panel.rs `Applies`).
- Leaving PC Settings or the Sound Setup in a loaded race names the changed rows that wait, once, in the strip of the questions ("Applies from the next race: Speakers."). A row that was put back to what the race runs with, or that is greyed, is not named. The main menu says nothing: its next race starts with the new values.
- Own keys (bindings.rs, row 406): choose an action, then press the key, button, stick or pedal within 6 seconds; Escape keeps the old one. While the question is up, and until everything is released again, the menu takes no input. The new key replaces the action's own ones on that device and is taken from every other driving action. Menu and replay keys do not change, and Escape always pauses. R, F, M and F9 cannot be used because DRIG reads them itself.
- In the file a binding is one item of `[input]`: `bind_key_accelerate=T`, `bind_pad_look_back=LeftStickDown`, `bind_wheel_brake=AxisRz-`. The action names are `accelerate`, `brake`, `steer_left`, `steer_right`, `handbrake`, `gear_up`, `gear_down`, `change_view`, `look_back`, `look_left`, `look_right`, `look_up`, `look_down`, `instant_replay`, `pause`, `gear1` to `gear6` and `gear_reverse`. After a wheel axis, `+` and `-` are a pedal that rises or falls when pressed, `>` and `<` the two directions of a centred axis.
- Mouse: pointing chooses a row, a left click uses it, a right click goes back, the wheel scrolls, a slider can be dragged and the prompts can be clicked. The prompts name the buttons of the last device used.
- Look (row 424): the settings pages, the pause menu and the Options lists share one style. The original's fonts are read from the player's installation when the app starts and turned into a font in memory (front_font.rs). A text with a character they lack uses the default font.
- Button pictures (row 424, button_art.rs): the prompts and Buttons and keys show pictures of the buttons and keys. The Xbox buttons, sticks, arrows and a few keys are the original's `controller_icons_*`, read from the player's installation; the D-pad, the other keys and the PlayStation symbols are DRIG's own drawings, which also stand in without an installation. A stick direction is the stick with an arrow. The help line names the chosen row's buttons in words, such as "Left Stick Left".
- PlayStation symbols are shown when the player's pad has Sony's USB vendor id or a Sony name. A program that presents such a pad as an Xbox one hides both, so Controls > Button pictures (`[input] button_pictures` = `auto`, `xbox`, `playstation`) can choose. It changes pictures and words only, never the names in the file.

Example `local/settings.ini`:

```ini
[game]
root = D:\SteamLibrary\steamapps\common\Grid
[assists]
tcs=off gearbox=manual
[input]
device=pad
```

## 2. Data dir

`--data-dir DIR` sets it. Otherwise (backlog row 129, portable by default; `settings::default_data_dir`):

1. RecompLauncher (desktop only): the folder in `RECOMPLAUNCHER_DATA` when it holds an absolute path, the launcher's `{data}` = `{install}/recompdata` ([RECOMPLAUNCHER.md](RECOMPLAUNCHER.md)); the log says `data_dir mode=recomplauncher`. The launcher sets it only for games it starts, so every other start is unchanged;
2. the owner's checkout: `local/` when the current folder has one (the launchers start in the repository root), so records stay at `local/playtest/time-trial-records.tsv` and renders under `local/` as before;
3. Android: the app's own storage (`AndroidApp::internal_data_path()` / `external_data_path()`, P9);
4. portable: `DRIG-data/` next to the executable. On macOS it goes next to `DRIG.app`, not inside the bundle; in a Linux AppImage it goes next to the `.AppImage` file (`$APPIMAGE`), since the program runs from a read-only mount. The first file written makes the folder. At start a probe file is written and removed to check that the folder (or, before it exists, its parent) takes files;
5. when that folder is not writable (for example under `C:\Program Files`), the per-user folder, and the log says `data_dir mode=per-user reason=not-writable`: Windows `%APPDATA%\GRID Reassembly`; macOS `~/Library/Application Support/GRID Reassembly`; Linux `$XDG_DATA_HOME/grid-reassembly` or `~/.local/share/grid-reassembly`.

Builds before v0.1.0 used the per-user folder of step 5 whenever there was no `local/`. Data there is not moved: copy `settings.ini` and `playtest/` into `DRIG-data/` to keep it, or start with `--data-dir` naming the old folder.

It holds `settings.ini`, the time-trial records (`playtest/time-trial-records.tsv`), `camera.ini` (the last in-race view, `current_camera = IDENT`, written by the app on exit like the original's profile key; [CAMERA_VIEWS.md](CAMERA_VIEWS.md)) and private files named by relative paths. `--render` output must be under it (it was `local/`). Run logs: a start without a terminal or redirect writes `playtest/drig-<UTC time>-<revision>.log` (section 6, "Run logs"); the owner's launchers redirect stdout to `local\playtest\manual-*.log` themselves; on Android see [ANDROID.md](ANDROID.md) "Errors and the log file".

## 3. Install discovery and case-insensitive index

`grid_tools::install` [V unit tests, V on this PC]:

- On macOS, after Steam, check `/Applications/GRID.app` and `~/Applications/GRID.app`. A Feral bundle and its `Contents/Resources/Data` folder resolve to the same asset root.
- `steam_roots()`: `%ProgramFiles(x86)%\Steam`, `%ProgramFiles%\Steam` on Windows; `~/.steam/steam`, `~/.local/share/Steam`, the Flatpak folder on Linux; `~/Library/Application Support/Steam` on macOS. The Windows registry (`SteamPath`) is not read.
- `library_folders(vdf)`: the libraries from `steamapps/libraryfolders.vdf`, both the current `"N" { "path" "…" }` form and the old `"N" "path"` form (KeyValues tokenizer with `\\` escapes and `//` comments).
- For each library, `steamapps/appmanifest_12750.acf` gives `installdir` (the owner's manifest: app 12750, name "GRID", installdir "Grid"; default "Grid"). A candidate is accepted when `cars/lac/lac.ned` exists in any casing.
- If no Steam library contains GRID, Windows reads the GOG product `1207659233`'s `path` value under `HKLM\SOFTWARE\GOG.com\Games`, checking the 32-bit and 64-bit registry views. GOG paths must pass the same marker check as Steam paths. Use an explicit folder for a copied installation, to select GOG on non-Windows platforms, or to choose GOG over Steam.
- `FileIndex::build(root)` lists the install once (no symlink following, depth 32) and maps lower-case `/`-separated relative paths to the real names; `resolve()` tries the exact path first. The parameter reader uses `resolve_case` for `grid.exe`.

`grid-app` without `--game-root` and without `[game] root` uses desktop discovery and logs `game_root path=…`. The asset test `install::tests::discovers_the_installed_game` checks that automatic discovery still prefers `GRID_GAME_ROOT` (the Steam fixture). Set `GRID_GOG_GAME_ROOT` in the test environment to additionally check the registered GOG fallback with Steam excluded from the search.

**Case-insensitive reads [V unit test] (backlog row 86, 10 December 2026).** Every reader goes through `grid_formats::game_fs` (the mods overlay of [MODS.md](MODS.md)). Its `resolve` now also covers case: on a filesystem that is not Windows', a path that does not exist as spelled resolves to the existing path whose missing components match ignoring ASCII case (`game_fs::case_variant`). The walk starts from the deepest existing ancestor and lists one directory per missing component. Several matches pick the exact spelling, else the byte-wise smallest name. So the readers need no per-call `FileIndex::resolve` or `resolve_case`, and a path that exists as spelled costs nothing extra. `game_fs::read_dir` lists a directory through the same lookup. Windows ignores case itself and never takes the branch. The test `game_fs::tests::case_variant_finds_the_spelling_on_disk` uses a case-changed fixture (`TRACKS/usa/washington/Route_0/track.pssg` against `tracks/usa/Washington/route_0/Track.PSSG`). On a case-sensitive system it also reads through `game_fs::read`. Still open, for P7 (the Linux run): the `std::fs::read_dir` listings of game folders in tests and tools (car and track scans) list folders that exist as spelled, and the run itself has not been made.

## 4. BP01, DF01 and CD01 from the user's grid.exe

`grid_tools::private_parameters` is a port of `tools/extract_body_impact_parameters.py` and `tools/extract_deformation_parameters.py`:

- Build selection uses the full SHA-256 of `grid.exe`: `dd7b0933…e48f` for Steam and `40350b08…6dc4` for GOG offline build `50950840988584044` (PE product version 1.3.0.0). Both readers reject unknown executables before applying any addresses.
- Steam uses the existing PE rules: BP01 reads file-backed words, and DF01 reads mapped ranges with zero-fill past file-backed bytes.
- GOG is UPX-packed. DRIG decodes the known NRV2E stream in memory and reads the equivalent data ranges, translating the relocated `.rdata` sources. No separate program, write to the installation, or execution of the original is required.
- [Feral GRID 1.0](MACOS.md#using-grid-for-mac) reads the verified i386 Mach-O as data. The recipe uses constant-pool words, a 64-byte deformation table and 41 contiguous direction vectors. It retains the signed zeroes for the first three axis vectors. This reproduces the DRIG parameter format without claiming that the original Mac physics ran identically. Set `GRID_MAC_APP` to the purchased app and run `cargo test --release -p grid-tools --lib feral_parameters_match_the_verified_pc_tables` to compare all three table digests.
- BP01 (28 bytes), DF01 (252 bytes) and CD01 (712 bytes) are byte-identical across the verified Steam, GOG and Feral executables. `GRID_GOG_GAME_ROOT` also enables this comparison in `private_parameters::tests::derived_parameters_equal_the_python_output`.

`settings::Private::Derive` (`body_events = derive`, `deformation = derive`, or `--body-events derive`) computes the bytes in memory at start-up; nothing is written. `grid-private-parameters GRID_EXE BP01_OUT DF01_OUT` writes the files (refuses to overwrite) for tools and tests.

Verified [V] on 2026-10-16 (evidence `local/p5-portability/` in the main checkout):

- Rust output vs the existing `local/body-impact-parameters.bin` and `local/deformation-parameters.bin`: byte-equal (`cmp`), SHA-256 `493380e1…946d` and `5d48e35d…3292`, the hashes the Python JSON records.
- A fresh Python 3.14.4 run of both extractors into `local/p5-portability/python/`: byte-equal to the Rust output.
- Asset test `private_parameters::tests::derived_parameters_equal_the_python_output` compares the derived bytes with `GRID_BODY_EVENT_PARAMETERS` / `GRID_DEFORMATION_PARAMETERS`.

CD01 is derived too since F359 (P6, docs/CONTACT_DIRECTIONS.md). `contact_directions` reads 119 `.rdata` words named by an address recipe that was traced once from the `C7DAE0` initializer. Its output is byte-identical to the prepared `local/body-contact-directions.bin`. The profiles say `body_contacts = derive`. `grid-private-parameters GRID_EXE BP01_OUT DF01_OUT [CD01_OUT]` writes all three files.

## 5. Launchers

`launchers/Play GRID.cmd [GAME_FOLDER]` runs `grid-app --menu`: the in-game event menu (Race Day, [EVENT_MENU.md](EVENT_MENU.md)); leaving a race returns to it. The launchers below start their event directly, as before.

`launchers/Play GRID Prototype.cmd [GAME_FOLDER] [PROFILE]` runs `grid-app --settings settings\PROFILE.ini` (default `practice`). The other launchers are thin wrappers that pass a profile; since F359 none needs a prepared private file:

| Launcher | Profile | Contents |
|---|---|---|
| launchers/Play GRID Prototype.cmd | `settings/practice.ini` | free practice |
| launchers/Play GRID Body Contacts.cmd | `settings/body-contacts.ini` | derived CD01/BP01/DF01 |
| launchers/Play GRID Time Trial.cmd | `settings/time-trial.ini` | as above, 3 laps |
| launchers/Play GRID Race.cmd | `settings/race.ini` | 3 laps, 11 opponents, back of the grid, AI characteristics when present |
| launchers/Play GRID Drift Battle.cmd | `settings/drift-battle.ini` | Drift Battle ([DISCIPLINES.md](DISCIPLINES.md)): Long Beach route_1, 2 laps, 7 BMW opponents |
| launchers/Play GRID Drift Battle Nurburgring.cmd | `settings/drift-battle-nurburgring.ini` | Drift Battle on Nürburgring route_1 (nurburgring_spr) |
| launchers/Play GRID Drift Battle Istanbul.cmd | `settings/drift-battle-istanbul.ini` | Drift Battle on Istanbul Park route_1 (istanbul_int) |
| launchers/Play GRID Drift Battle Jarama.cmd | `settings/drift-battle-jarama.ini` | Drift Battle on Jarama route_1 (jarama_r) |
| launchers/Play GRID Series Prototype.cmd | `settings/series-prototype.ini` | Prototype series, Istanbul Park GP (F457) |
| launchers/Play GRID Series Open Wheel.cmd | `settings/series-open-wheel.ini` | Open Wheel series, Donington GP (F457) |
| launchers/Play GRID Series GT Club.cmd | `settings/series-gt-club.ini` | GT Club series, Donington GP (F457) |
| launchers/Play GRID Series Prestige.cmd | `settings/series-prestige.ini` | Prestige series, Istanbul Park GP (F457) |
| launchers/Play GRID Drift Battle Jarama GP.cmd | `settings/drift-battle-jarama-gp.ini` | Drift Battle on Jarama route_0 (jarama_gp) |
| launchers/Play GRID Drift Battle Long Beach Reverse.cmd | `settings/drift-battle-long-beach-reverse.ini` | Drift Battle on Long Beach route_4 (longbeach_cl_r) |
| launchers/Play GRID Drift Battle Nurburgring Reverse.cmd | `settings/drift-battle-nurburgring-reverse.ini` | Drift Battle on Nürburgring route_3 (nurburgring_spr_r) |
| launchers/Play GRID Drift Battle Istanbul Reverse.cmd | `settings/drift-battle-istanbul-reverse.ini` | Drift Battle on Istanbul Park route_3 (istanbul_int_r) |

Changes in behaviour: BP01 and DF01 are now always derived from `grid.exe` instead of being used only when `local\*.bin` existed (the bytes are equal on this PC). The game folder argument is optional. `local\assists.txt`, `GRID_PLAY_ASSISTS`, `GRID_PLAY_INPUT`, `GRID_PLAY_OPPONENTS` and `GRID_PLAY_GRID` still work; the launcher turns them into command-line flags. Equivalent without any variables: `target\release\grid-app.exe --settings settings\race.ini`.

The launchers are the owner's test fixtures (backlog row 133). They stay in the repository and are not part of the player package (section 6).

## 6. Player flags and builds

### Player flags (backlog row 134)

These flags are the stable player command line. `--help` prints them, and third-party launchers may rely on them. With no flags, or with player flags only, the program opens the front end: the main menu (GRID World, Race Day, Exit; `front_end_host::run_main_menu`), as `launchers/Play GRID.cmd` does (`player::start`, crates/grid-app/src/player.rs). On Android, which has no career yet, Race Day is the first screen.

| Flag | Meaning | Settings key |
|---|---|---|
| `--game-root PATH` | the GRID game folder; default: discovered (section 3) | `[game] root` |
| `--data-dir DIR` | the data folder (section 2) | - |
| `--fullscreen` / `--windowed` | borderless full screen on the current display, or a window (default) | `[video] window = fullscreen \| windowed`; PC Settings > Display |
| `--resolution WxH` | window size (default 1280x800); in full screen the display's size is used | `[video] resolution = WxH`; PC Settings > Display |
| `--render-height H` | render resolution: `auto` (dynamic), `native`, `50%`-`100%` or 240-4320 rows | `[video] render_height` |
| `--quality Q` | quality preset `off \| low \| medium \| high \| ultra`; today it sets the shadow quality (default `high`) | `[video] shadows` |
| `--race` | skip the menus and start the event last chosen on Race Day (or the default event); leaving the race returns to Race Day, and Back there to the main menu | - |
| `--track ROUTE` | start a race on that route; a route path (`tracks/europe/donington/route_0`), a path part (`donington`, first route) or a venue name as `--list-tracks` prints it; implies `--race` | - |
| `--career` | open GRID World (the career) directly instead of the main menu | - |
| `--list-tracks` | print the menu's routes (`menu_route route=… venue=… events=…`) | - |
| `--skip-intro` | accepted for launchers; DRIG has no intro | - |
| `--light-shafts D` | the sun's rays in the Enhanced look: `original`, `0.25`, `0.5` or `1` | `[video] light_shafts` |
| `--mist D` | mist and spray in the Enhanced look, the same values | `[video] mist` |
| `--no-type2` | use the authored race display path instead of source Type2 | - |
| `--no-tint` | disable colour tint | - |
| `--no-bloom` | disable bloom | - |
| `--no-vignette` | disable vignette | - |
| `--version`, `--help` | print the version or the help | - |

The window, resolution, render-height and quality flags are applied after the settings files as an override layer (`player::overrides`, applied by `settings::load`). They therefore reach every screen and race the menu starts, and they are not written to `settings.ini`. `--race` and `--track` use the menu's normal start: the event menu presses Continue at once with the saved event and the route replaced. The race then writes `event-menu.ini` like a menu start, and leaving the race returns to the menu.

In a developer build any other flag selects the developer command line (`--menu`, `--route`, `--drive`, `--render`, the profiles, …), which `--help-dev` lists. The player build accepts only the flags above (row 133): any other argument, developer or unknown, or a flag without its value, stops it with exit code 2 and one line such as `DRIG: --menu is not a player flag. …` (in the run log when no terminal started it), so nothing takes a developer path silently. Its menu, career and races run in one process and pass no developer flags to themselves; the multi-process runners (`GRID_FRONT_END=processes`) exist only in developer builds. A `-psn_…` argument from older macOS Finder versions is ignored.

### Player build and developer build (backlog rows 130 and 132)

The `dev-tools` Cargo feature of grid-app is on by default. The owner's builds, the launchers, the APK scripts and `tools\prepush.ps1` therefore keep all tools. The Windows player build disables developer tools and enables NVIDIA reconstruction:

    cargo build --release --locked -p grid-app --bin grid-app --no-default-features --features names,dlaa

Every player build (Windows, Linux, macOS, the player APK) also enables `names`, so a panic in a player's log names the system and the resource that failed (row 514).

Video → Anti-aliasing saves manual choices, including SMAA, for the next race. Auto removes the key. Older versions also omitted the key for SMAA, so those profiles now use Auto. Select SMAA again to keep it on RTX. Controlled captures and diagnostic runs retain their existing defaults.

`tools/package_desktop.ps1` sets the SDK environment and uses `target/player` to preserve the developer executable. The default configuration is `local/dlaa/desktop-dlaa.json` in the main checkout. Override it with `-DesktopDlaaConfig` and an absolute path. The file uses the same keys as `tools/update_prototype.ps1`. Provide absolute paths for `sdk_root` (DLSS SDK 310.5.3), `vulkan_root`, `libclang_directory` and `license_text` plus `license_sha256` and `bindgen_extra_clang_args`. Keep this configuration and SDK files outside Git. To make an SDK-free package explicitly, use `-WithoutDlss` or `-WithoutPlayerDlss` in `tools/release_playable.ps1`. For `-NoBuild` use the same options as the original package build. The script checks the version, feature selection and executable hash against its build receipt.

The Windows job in `.github/workflows/release-packages.yml` checks out pinned NVIDIA DLSS and Vulkan-Headers commits, creates a temporary configuration and uses the same packager. It checks the standalone version and compares the executable, runtime and licence hashes after extracting the ZIP.

The Windows ZIP contains the EXE, `nvngx_dlss.dll`, `DLSS-LICENSE.txt`, [RecompLauncher metadata](RECOMPLAUNCHER.md) and `DRIG-vVERSION-LICENSES.txt`. The standalone EXE runs without the DLL. `SHA256SUMS.txt` covers both downloads. The ZIP is the recommended Windows package for RTX users. The [player notes](PLAYER_README.md) describe installation.

The player build differs from the developer build in four ways:

- It reads no diagnostic `GRID_*` environment variable (`dev::var`, crates/grid-app/src/dev.rs). The variables it still reads are the ones the program passes to its own child processes (`GRID_SERIES_EXPERIMENTAL`, the screen hand-off variables in transition.rs) and the smoke switches `GRID_MENU_AUTO` / `GRID_MENU_LOOPS` ([EVENT_MENU.md](EVENT_MENU.md)). Every run takes the default path.
- It ignores the `[diagnostics]` settings section and logs `settings_diagnostics ignored=N`.
- It accepts only the player flags and refuses every other argument (above).
- On Windows it is a GUI program, so starting it opens no console window. When a terminal starts it, `--help`, `--version` and `--list-tracks` print to that terminal.

`tools\release_playable.ps1` builds both variants: the developer prototype (`update_prototype.ps1`) and, in its `player` step, the player exe packaged into the release draft folder (`-NoPlayer` skips it). The APK scripts already build both: `build_android.ps1` the developer APKs, `package_android.ps1` the player APK.

Still in the player build: the code behind the developer flags (unreachable there, see above), the CPU lap timers behind the frame split (one `Instant` per lap), and the per-tick race log lines, which go to the run log.

### Run logs (backlog row 130, owner decision 2026-11-25: the same everywhere)

One mechanism for Windows, Linux and macOS, in both builds (`player::setup_output`, crates/grid-app/src/player.rs):

- When the program starts with no terminal and no redirect (Explorer, a desktop file, the AppImage from a file manager, Finder), stdout and stderr go to a new file `DATA_DIR/playtest/drig-<UTC yyyymmddTHHMMSSZ>-<revision>.log`. The revision is `GRID_BUILD_REVISION` (12 hex digits in every packaged build; letters, digits and `-` only, `unversioned` when unset). Its first line is `run_log path=…`.
- Two starts in the same second get `drig-STAMP-REV.2.log`, `.3.log`, …; the file is created with `create_new`, so two processes never share one.
- Only the newest 10 run logs stay (by time stamp, then clash number); each deleted one is logged as `run_log removed=…`. Only names of exactly this form are counted or deleted: `drig.log` and `drig.previous.log` of builds up to v0.1.0, `time-trial-records.tsv` and the owner's `manual-*.log` / `menu-*.log` in the same folder are never touched.
- A start from a terminal keeps its output there; a redirect to a file or pipe is kept (the owner's launchers, the smoke tools, the menu's child processes, which inherit their parent's log).
- The macOS launcher (tools/build_macos.py) only chooses the data folder and the game folder; it no longer redirects anything. It passes the same `--data-dir` to every launch unless the command line has its own.
- Android writes `Download/GRID-Reassembly/log-<UTC yyyyMMddTHHmmssZ>-<revision>.txt` through MediaStore with the same count of 10 (CrashLog.java, [ANDROID.md](ANDROID.md) "Errors and the log file").

### A start that hangs (backlog rows 526, 789, 887)

A start that waits for the graphics driver or the window system without an answer ends by itself (`crates/grid-app/src/start_watch.rs`, F1989):
- after 90 s for listing the graphics adapters or making a device;
- after 45 s in a row in which the whole process computes almost nothing, for the pipeline cache and a screen's first ten frames (compiling shaders does not count);
- on Windows after 60 s without a frame before the window shows; elsewhere this is only a `start_watch … event=no_answer` line.

The log gets a `start_hang` line and the state of the threads: on Windows the file `DATA_DIR/start-hang.dmp` (thread stacks; read it with `tools/dump_stacks.py`), on Linux one line per thread. The player build then starts the game once more. If that attempt hangs too, a message names the files (a message box when there is no terminal) and the game ends with exit code 31. Developer builds end at the first hang; `GRID_START_RETRY=1` gives them the second attempt, `GRID_START_LIMIT=SECONDS` sets every deadline and `GRID_SIMULATE_START_HANG=adapters|device|frame|loop` makes one hang.

### GPU device loss report (backlog row 198)

When the GPU device is lost, the game ends with exit code 30 and writes `DATA_DIR/gpu-device-lost.txt` (`gpu_recovery::write_report`, crates/grid-app/src/gpu_recovery.rs). The report holds the UTC time, the revision, `lost_backends=` (every backend lost so far in this revision), the run log path, the exit line and the adapter, driver, removal reason and DRED lines of the loss. A start from Explorer or a shortcut also shows a message box naming the report and the run log.

The next start of the same revision reads it before the renderer is built and logs one `gpu_recovery` line:
- `avoid=… use=…`: the game chose the backend (no `WGPU_BACKEND`), and another primary backend that was not lost has a GPU adapter; that backend is used.
- `safe_settings`: the player chose the backend with `WGPU_BACKEND`, or no other backend is left; the settings get `[video] shadows = off` and `[graphics] detail = low` on top of the files for this run. The files are not changed; the video menu shows these values, and saving that menu stores what it shows.

The backend choice applies to every GPU device the game makes, the race's and the menu and loading screens' (`texture_upload::device_policy`). A report of another revision is ignored (`gpu_recovery none`). Deleting the file returns to the normal choice. Developer builds write the report but apply it only with `GRID_GPU_RECOVERY=on`, so that a loss in a gate or soak run does not change later runs that share `local/`.

## Shared main-view display preferences (G360)

Desktop playable races use Enhanced scene rendering and source Type2 by
default. Enhanced chooses the scene's lighting and material paths; Type2
processes the resulting image. `--graphics baseline` remains an explicit
developer comparison, and the mobile performance preset retains its own
scene defaults. The source race/camera/timeline values control tint, bloom
and vignette. `--no-type2`
restores the authored display path. `--no-tint`, `--no-bloom` and
`--no-vignette` disable individual effects; tint and vignette controls also
apply to Flashback and terminal transitions. An explicit `--grade authored`
still selects the authored path. Diagnostic captures keep their explicit
display selection and can choose `--grade track` on either quality preset.

The working normal-display path accepts --tone-map agx|reinhard and
--post-saturation 0..2 without enabling the enhanced profile. Explicit baseline
display processing opts the main camera into HDR, preserving its existing
exposure, other grading fields, lighting, AA and prepass ownership. No overrides
preserve the preset's components. Enhanced retains its authored defaults;
these options do not reproduce original GRID grading or change probe/UI cameras.

Optional normal-game preferences:

```ini
[video]
tone_map = reinhard
post_saturation = 0.9
```

Each explicit CLI field wins independently and selects the authored path
unless `--grade track` is explicitly requested, in which case mixing the
two paths is rejected. Stored display preferences apply to ordinary interactive
driving on the authored path (`--no-type2`); captures, scripted/headless tools
and parsed research/probe contexts retain controlled defaults. Captures can
request the two CLI fields explicitly. Invalid settings syntax still errors.
Existing video-save operations retain these keys, and the shared menu/career
supervisor forwards both valued CLI options to the race. Since Q54 the Video
screen's Picture screen sets both, and its Track colour grade row turns the
grade off so that they apply (picture.rs).

The common automatic smoke selector remains unchanged, including HDR/MSAA4 and
DLAA/HDR1 attachment domains. Explicit native research profiles keep their own
narrow admission. Source-only policy/CPU controls do not establish GPU rendering
or visual equivalence: see G360 for actual gate and representative A/B outcomes.
Normal `launchers/Play GRID.cmd` and `launchers/Play GRID DLAA.cmd` do not
force Reinhard or a saturation override. The authored display controls remain
available for deliberate experiments; their settings alone do not reproduce
the older enhanced EV13 lighting/grade screenshot.
