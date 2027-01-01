# Front-end flow: menu, loading, race, results

9 November 2026, Claude Code. How the original moves between the front end, the loading screen
and the race, so the port can rebuild the loading screen and its transitions. Static research
only: shipped data, and a time-boxed look at the executable. Related: [EVENT_MENU.md](EVENT_MENU.md)
(the port's menu and process model), [PAUSE_MENU.md](PAUSE_MENU.md) (pause Restart and Retire),
[RACE_HUD.md](RACE_HUD.md) ("Post-race", the results screens).

Labels: **[D]** read from shipped data; **[V]** verified in the executable (disassembly);
**[I]** interpretation; **AUTHORED** a choice of this port.

## Evidence

| Source | What it gives |
|---|---|
| `system/states.bin` (decoded: main checkout `local/pause-menu/states.xml`) | state and screen classes with their parameters |
| `system/flow.bin` (decoded: `local/pause-menu/flow.xml`) | nested node graph; a node's parents stay active; `link` = transition. Prefixes `f_` free race, `c_` career, `t_` test drive, `m_` multiplayer |
| `frontend/persistentdatacommon.xml` | named FE durations, `loading_stats` timing |
| `frontend/persistentdatarender.xml`, `fe_paramcontrol.xml` | loading camera styles and tweaks, fade styles, lighting of the loading world |
| `frontend/fePersistentDatabase.pssg` (tree dump: worktree `local/front-end-flow/fePersistent-tree.txt`) | the `loading` world, `loading_stats` glyph, spinner |
| `postprocess/effects.xml` | post effect `fe_loading_world` |
| `language/language_eng.lng` (dump: `local/front-end-flow/eng.tsv`) | loading strings and the `fact_*` family |
| `grid-unpacked.exe` via `tools/re/grid_re.py dis/xrefs` | class vtables, selection rule, timing reader |

The master Ghidra project was locked by another session during this work, so no pseudocode was
produced. The [V] statements come from capstone disassembly only.

## 1. State graph (free race)

The original has no separate loading "mode". Loading is a set of states nested under
`state_limbo`, and the FE renderer keeps drawing a 3D loading world while they run.

**Menu → race** [D flow.xml]
1. `f_m_selectrace` → `f_m_event_options` (Race Options) → `go_to_free_race` → `leave_to_free_race`
   (inside `garage_exit_preload`, releases garage audio) → `f_enter` → `start_current_event`.
2. `loading_enable_post_effect`: post effect switches to `fe_loading_world`, both durations 0.0 [D].
3. `race_load_coordinator` (`StateRaceLoadCoordinator`) inside `state_limbo` > `state_loading_race`
   (`StateLoading type=to_race`) > `load_race`. It links to `load_audio` (load=race), `load_cars`,
   `load_track` and `state_start_download`, each of which links back to the coordinator. Then
   `wait_for_load` (`StateWaitForLoadRace`).
4. `select_loading_screen` (`StateLoadingScreenSelect`) has two links: `standings` →
   `driver_event_standings` → team standings → hall of fame → sponsors/teammate → `loading_stat_screen`;
   `stats` → `loading_stat_screen` directly (`ScreenLoadingStats`, glyph `loading_stats`, inside
   `l_zone_loading_stats`, zone 9).
5. `f_enter_finished_loading` → `f_pre_enter_race` (`enter_race` inside `ingame`) →
   `decision_maker` → `prerace` → … race intro (RACE_HUD.md).
   The installed `cutscene/prerace.xml` is a short control/OSD setup: at time zero it disables
   camera changes, enables throttle only, hides the race OSD and resets the lights; its last key
   is 0.1 s later. The camera presentation belongs to the subsequent flow's `StateRaceIntro` /
   `StateRaceIntroDrift` variants and `pan_to_vehicle` (`osd_on_time=1.8`, `fade_off_time=0.1`).
   After the pan, all four career event kinds enter `startseq`. Its `cutscene/startsequence.xml`
   advances vehicle state, enables camera changes and throttle only, shows race OSD, waits for
   the network gate, waits 1.0 s, starts replay recording and lights (`immediate=false`), then
   blocks on `WaitForLights`. Test-drive and spectator start paths have their own files with
   immediate lights; spectator also mutes them. These are asset observations, not port timing.

**Results → menu** (Continue, or Exit → Yes) [D]
1. `overlay_fade_on_hh` darkens the results → `end_race_prepare_finish_race` (or
   `end_race_prepare_exit_event`) → `end_race` → `post_race_exit`. Its links are `user_exit` and
   `skip_to_garage` → `loading_world_enter`; `next_race` → `nr_loading_world_enter`;
   `end_of_event` → `loading_world_enter`; `next_leg` → `restart_leg`.
2. The unload path: `set_audio_paused` → `hide_overlay_info` → `enable_loading_renderer`
   (`StateChangeActiveRenderer target=loading`, entry fade `fade_to_black_quickest`, waits for
   it) → `enter_loading_from_race` (`ScreenUnloadRace`, glyph `press_start`, zone 8
   `l_zone_unloading_race`) → `loading_enable_post_effect` → overlay fade off → network upload,
   autosave, best lap and ghost save → `start_loading_spinner` (`StateTriggerLoadingSpinner`) →
   `race_audio_release` → `exit_to_garage` → `wait_for_deregister_race` → `skipfe`.
3. `skipfe` → `f_exit_garage_prepare` (`state_limbo` > `state_loading_fe`
   (`StateLoading type=to_garage`) > `garage_loader`) → `garage_load_coordinator` (load audio
   load=fe, cars, track, patch-up) → `select_loading_screen` again → `stats`: rewards screens, or
   `loading_stat_screen` → `f_exit_finished_loading` → `f_exit` → `f_m_enter_menu` → `f_m_selectrace`.

**Restart** (results Restart Race → Yes, or pause Restart) [D]: `overlay_fade_on_hh` →
`f_pre_restart_race` / `closed_shutters_restart` (`restart_race`) → `decision_maker` →
`prerace` (pause path: `prerace_restart`, then the pan to the vehicle). No loading states, no
loading screen: the race restarts in place.

**Next race** (championship) [D]: the Career `next_race` outcome runs the loading-world overlay,
autosave and unload path, then links to `c_exit_next_race` → `wait_for_deregister_race` →
`race_load_coordinator` → `select_loading_screen`. The installed links bypass both the garage and
the normal `StateLoading(to_race)` entry. In the ordinary `StatePostRaceExit` branch (`0x584D18`
inside `0x584AF0`), the current event's virtual `+0x1C` (`0x67CEF0`) reads its active byte `+0x30`:
true returns `next_race`, false returns `end_of_event`. There is no direct test of the player's
finish status in that branch. Whether accepting a normal retirement keeps the event active through
all handlers still needs an original-game check.

## 2. Loading screen content

**It is a 3D scene, not an image.** [D pssg] The `loading` ROOTNODE is a small world: a tarmac
floor with a logo plane (shaders `tarmac_d`, `tarmac_logo`), barriers, a building and a gantry
(shader `barrier`), a sky and a test particle emitter. Cameras: `load_cam` (FOV 55.4, animated
position), `zone_03`, `zone_04`, `tree_cam`. Anchors for the FE panels that appear on it:
`loading_stats`, `driver_standings`, `team_standings`, `hall_of_fame`, `press_start`, `sponsors`,
`bank_account`, `race_licence`, `comp_tree`, `profile_select` and others.
- The camera moves to `load_cam` with style `start_to_load_cam` or `profile_to_load_cam`, 1.0 s
  each [D persistentdatarender.xml]. While loading, the camera has slow noise rotation (one cycle
  in about 15 s by the file's own comment) and a spring the player can push with the stick
  (limits 0.35, final scale 0.25) [D].
- The scene is lit by the `loading` parameter group in `fe_paramcontrol.xml` (ambient 5/20/36,
  one directional light). Zone 9 has its own light values [D]. A floor reflection fades from grey
  30 to 5 over 30 units of height (`loading_reflection`) [D].
- Post effect `fe_loading_world` (id 19, chain Type4): see "The loading world's light and
  picture" below.
- **The drawn meshes and their shader (F784).** Below `loading_root` six nodes carry meshes, all
  with effect `fe3d_tracksurface.fx`, `DiffuseColour` (1, 1, 1), `FresnelMax` 0.2, one-sided:
  `building`, `barriers`, `gantry` (material `barrier`, texture `extra_text`, Emmisive 0.5),
  `sky` (`sky`, Emmisive 0.75), and under `floor` the `tarmac_plane` and `logo_plane`
  (`tarmac_d`, `tarmac_logo`, Emmisive 0.5) [D pssg, `grid-fe-anim --under=loading_root`]. The
  `screen/…` nodes have no meshes of their own but are glyph instances (see "Screens placed in the
  world" below). The shaderpack's pixel program
  `fe3d_tracksurface.cg.fp` computes colour = texture × v2 × (ambient + Emmisive × (1 − ambient))
  plus a box-projected cube reflection (`r_min`/`r_max`, raised to `r_gamma`, × `r_scale`) times
  a Fresnel term of at most `FresnelMax` and the texture's alpha; alpha = v2's. Its vertex
  program `.vp_instanced` sets v2 from a per-instance colour and passes no light, so the
  group's directional lights do not reach these surfaces [D, private disassembly in the main
  checkout's `local/front-end-flow/shaders/`].
- **Textures come from the bundle.** In `fePersistentDatabase.pssg` all four textures are
  4 × 4 DXT1 stubs (drawn, they give a black screen: F784's first build). The boot dataset
  `system/render_persistent_data.xml` loads that package as the `FE::DatabaseHandler`
  "database" and `frontend/b_persistent.pssg` as its "bundle"; the bundle holds the same ids at
  512 × 512 (`extra_text`, `tarmac_d`, `tarmac_logo` with 9 further mip levels, `sky` with
  none) [D]. That the bundle's copy replaces the stub is [I] (same ids, the stubs are
  unusable); the other `b_*.pssg` (garage, DLC) presumably pair with their databases the same way.
- **`load_cam`'s path.** `camera=load_cam` looks at `target=load_cam` (the saved matrix's view
  axis points at the target with no roll) [D]. `Anim!0` (18.333 s) moves the camera from
  (−104.96, −80.00, 169.71) at 1.0 s to (−148.68, −85.16, 144.59) and the target from
  (−44.25, −54.22, −17.12) to (−51.83, −63.96, −16.85) [D]: a slow drift and turn.
- **Port (F784, `fe_world.rs`).** The loading screen draws these meshes from the install,
  each texture from the bundle where it has one (`Spec::bundle`), lit as below since F2023
  (before that unlit, about half as bright), no back-face culling [D, `feir3d_*`]. The camera follows the two `Translation` channels by the screen's own clock (held before
  1.0 s and after 18.333 s), vertical FOV 55.4 [I]. The same `fe_world::Spec` takes any other
  root, camera and lighting group. Open: the floor reflection (`loading_reflection`). The noise rotation, the stick spring, the cube reflection and
  the stat panel are ported (next items); the particle emitter draws nothing (below).
  F1033 shares the parsed database, bundle, lighting XML and localization between the world
  and its stat panel. They borrow the data during app construction.
- **The loading world's light and picture (F2023).**
  - The original does not draw the materials with the effects their files name.
    `frontend/fe_shadersetup.xml` maps every `fe3d_*` effect to an instanced one, by one of seven
    lists (registered at 0x4D75E0: `instanced`, `instancedDepth`, `ingame`, `ingameDepth`,
    `pregarage`, `overlay`, `overlay_aa`) [D]. The loading world wears the list `pregarage`: the
    `feir3d_*` groups, whose pixel programs are `*.cg.fp_reflection`. [V] by brightness: the
    original's pictures fit only these programs (table at the end of this item); which code picks the list was not
    traced. Whether a garage screen uses this list is open.
  - `feir3d_tracksurface` [D, shaderpack disassembly]: light = ambient + 6 × overhead + 3 × spot,
    then light + Emmisive × (1 − light); colour = sat(texture × v2 × light + the overhead light's
    highlight × texture alpha). It has no cube reflection.
  - `feir3d_generic*`, the letters and boards: the arithmetic of `feig3d_*` plus 1 × spot [D].
  - Spot [D, 0x4DFC00 and the programs]: it stands at `camera=lightsource` (−306.2, 201.4, 334.9)
    and points at `target=lightsource` (−34.5, −105.3, −25.4). Colour `s1_colour` 74/68/60,
    `s1_falloff` the full cone in degrees (150), `s1_size` its reach (3000), `s1_intensity` 1.5.
    The loading world is drawn at the scale 0.01 (0x4CD600 opens `loading` with it), but the lamp's place
    and reach stay in the file's units [O: the constants of the recording below]. So the lamp stands
    hundreds of metres away, its light is even over the whole street, and its reach of 3000 m
    ends before the sky, which begins farther out.
    Its share is N·L × cone × (sat(1 − distance / reach) × intensity)², cone = the cosine's way
    from the cone's edge to its axis.
  - The overhead light is `d3_colour` along bearing 0.25, elevation 0.4222 (`d3_locked`).
  - Lights 1 and 2 are locked: the constructor 0x4CFA70 starts them so, and only
    the `loading` group leaves the value out (garages and `ingame` name it). Locked does not mean
    to the camera [D]: 0x4CFE40 turns them with the node linked at the library's +0x124, and only
    the `material` cue links one (0x4DCCE0): the node its `glyph` names, or with an empty name
    the glyph that plays the cue. Here that is `loading_root` (`enter_09`, zone 9, `glyph` empty),
    which is not turned, so both lights stand still in the world. In the garages they stand in the
    room as well (F1912 [M]).
  - **Each page has a zone, and the zone sets the light and the camera** [D flow.bin, states.bin,
    pssg]. The facts sit in `l_zone_loading_stats` (zone 9); the driver and team standings and the
    Hall of Fame in `l_zone_straight_view` (4); the two sponsor pages in `l_zone_screen` (2). The
    states' entry 0x586CF0 plays `enter_NN` for the first zone and `zone_AA_BB` from one zone to the
    next. Zone 4 has a still camera of its own, `camera=zone_04`, that sees the tables straight on;
    2 and 9 use `load_cam`. A change moves the camera by the style `zone` (0.5 s, eased) and the
    light after 0.25 s over 0.5 s (the `material` cue's defaults). Port: `fe_world::zone_views`,
    `LoadingBoard::zone`. [I] A page comes in while the camera still moves. The world's own
    surfaces keep the first page's light: the zones differ for them only by 2 % of a highlight.
  - Picture effect `fe_loading_world` [D effects.xml]: Type2 with the colours of `fenoblur`, and
    a depth blur around the camera's target (`useSystemFocusDistance`, falloff 10.4, amount 0.9).
  - The camera's lens is the garage's (0x48F080, docs/GARAGE_WORLD.md). The strips of the menus
    stay, and "LOADING, PLEASE WAIT" with its circle stands in capitals at the picture's lower
    right (docs/SCREEN_FLOW.md 2.6).
  - **How the original fills the mask here** [O: a recording of the original, three loading scenes of one
    session, the same constants in each]. The loading world draws shadows of its own, in the shadow
    system's mode 3 (docs/SUN_SHADOWS.md 2.5). The light is the world's spotlight, taken as a parallel light
    along its axis (0.498, -0.562, -0.661). All six meshes of the world, the sky too, and every letter and
    board on the page go into two maps, reaching 2.5 m and 18 m from the eye. A place reads four points on
    a disc of 0.1 m (near map) or 0.2 m (far map) and is dark where the map is more than about 0.06 m
    nearer to the light. With `d` the distance to the eye in metres: up to 2.5 m the near map, blended into
    the far one from 2.35 m on; then `V + (1 - V) * sat(0.00314 d² - 0.0173)`; past 18 m the mask is 1. So a
    shadow fades with the square of the distance.
  - With the lamp far away the mask is nearly 1 in most of the picture and 0.81 to 0.82 on the ground close to the
    eye, which there shades itself on its own roughness; the letters' shadows lie on rails, wall and
    road [O]. An earlier reading, 0.25 to 0.55 near the camera, came from pictures and from a lamp
    taken 100 times too near.
  - Port of the shadows: `fe_shadow.rs` draws every piece of the world and of the page a second time, seen from
    the lamp, into one picture with both maps; `fe_spot.wgsl` reads it. A place counts as dark from
    6 cm (near map) and 12 cm (far map) behind the nearest surface. Phones and `GRID_LOADING_SHADOWS=off` have no maps: there the mask is 0.82
    up to 2.35 m from the eye and rises to 1 with the original's fade.
  - The strips above and below the picture (`scroller_bg`, 85 % black) keep 15 % of the picture's
    display value [M: 12.4 of 98 above, 4.4 of 29 below]. The port blends light, so
    `transition::STRIP_COLOUR` is fitted to both.
  - A space has an advance in the fonts' `NEGLYPHMETRICS` (code 32: 0.245 em in `microgramma*`,
    0.263 in `swiss_black*`) but no shape [D]. `osd::read_font` keeps it as a glyph without a shape, for
    every screen, so a line fitted to its box has the original's size (2.5 % larger than before).
  - Port: `fe_world.wgsl`, `fe_spot.wgsl`, `fe3d::Spot`, `fe_world::lights`,
    `loading_screen::install_picture`, `track_grade/depth_blur.rs`, `fe_shadow.rs`. Phones keep their
    multisampling and go without the depth blur and the shadows.
- **Cube reflection (F813, static analysis; no longer drawn since F2023).** This program
  belongs to the list `instanced`, which the loading world does not wear; the quad below was the
  port's own.  `fe3d_tracksurface.cg.fp` in full [D, shaderpack
  disassembly]: V = normalize(eye − pos), N = normalize(normal), f = sat((1 − N·V)^FresnelPower);
  R = N(−2 N·V) + V; ray = normalize(−R / (r_max − r_min)); d = 2·ray (1e-5 on an axis at zero);
  p = sat((pos − r_min)/(r_max − r_min)); q = p + d·min((sat(p + d) − p)/d) (where the ray leaves
  the box); cube direction (2q − 1)·(−1, 1, −1); reflection = cube^r_gamma × r_scale ×
  sat(lerp(FresnelMin, FresnelMax, f)) × texture alpha; colour = sat(texture × v2 × light +
  reflection), all on stored (sRGB) values. The parameters come from the lighting group:
  `r_min`/`r_gamma` fill `_refMinGamma`, `r_max`/`r_scale` `_refMaxScale` (the area of the
  group reader 0x4D7140 that reads r_gamma +0x1A0, r_scale +0x1A4, r_min +0x10, r_max +0x20);
  the vector reader 0x4C9A70 stores valueX, valueY, valueZ as x, y, z (and valueY again as w),
  so the file's own "max Z" comment on the third value does not change the axis [D]. The
  `loading` group: r_gamma 1.5, r_scale 0.8, r_min (−5.139, 0.132, −7.832), r_max (3.737, 4.235,
  9.674); its `zone_09` (`l_zone_loading_stats`, the loading screen's zone) sets r_gamma 1 and
  r_scale 1 and no ambient [D]; that a zone's value replaces the group's and the rest falls back
  to the group is [I]. The cube: `b_persistent.pssg` holds one CUBEMAPTEXTURE,
  `reflection_load.dds` (128², DXT1, six faces, no mips), the default cube that 0x4E2750 loads
  and 0x4DCFA0 selects; that `fe3d_tracksurface`'s cube sampler gets this default is [I]. The
  camera sits far outside the box (x ≈ −105…−149 against −5…4), and so does every loading-world
  surface (the floor is at y −120, the box at y 0.1…4.2), so p is clamped to a face. Where the
  ray points away from the box on a clamped axis, that axis's exit is 0, q = p and the lookup
  collapses to the nearest box corner; where it points back, q moves along the ray. The switch
  happens where an axis of the ray changes sign (a line through the point under the camera) and
  where p stops being clamped (a box plane, for example z = r_min.z). On the floor this leaves a
  hard-edged quad: inside it, the lookup reaches the cube's bright upper half, and outside it, the
  corner's dark lower half. A debug render measured this: texture alpha 1 everywhere, a smooth
  Fresnel term, and the cube's green jumping from 34 to 213 at the edge. The barrier shows a
  smaller rectangle of the same kind. This follows from the [D] formula once pos is world space.
  The space was traced in F819 [D unless marked], and no world-to-box transform was found:
  - The constant builder 0x4DFC00 (0x4E031F–0x4E0393) only inserts w into `_refMinGamma` and
    `_refMaxScale` (r_gamma, r_scale, with andps/orps masks). The box xyz go to the shader as
    the vector reader stored them. Nothing else in the uniform table 0xDAB000 (14 names,
    registered by 0x4D0960) carries a box transform.
  - The pixel program's eye constant is declared `float3 EyePositionWS` (c0). The vertex program
    writes the position as Model × instance rows × pos and the normal through the instance rows
    only. V = eye − pos is consistent only if pos is world space as well.
  - The `loading` group's box, together with its "valueX - max X" note, is a verbatim copy of
    `garage_01`'s. garage_02 (−7.711…6.138, 0.008…4.772, −8.576…8.503) and garage_03 have their
    own boxes, each of car size about the origin.
  - `loading_root` (fePersistentDatabase.pssg) is laid out hundreds of units away: logo_plane
    and tarmac_plane at y −120.34, load_cam's target at (−44.25, −54.22, −17.12), the screens at
    x −160…−105.
  - The only code that names `Model`/`ModelViewProj` (0xB0B600) builds them from the object's
    own matrices. It is a separate draw path; [I] the general mesh path binds the same names
    through the shader's parameter list, not traced.
  So, as far as static analysis reaches, the loading floor's lookup uses a garage box that does
  not enclose it, and the quad is the original's own result [I, strong]. A grid.exe capture
  would settle it. The port keeps the formula literal.
  Port: `fe_world.wgsl` (a `Material` with the formula above, sRGB re-encoded after sampling and
  decoded for the linear target), `fe_world::Surface`; the zone is `Spec::zone`, the cube
  `Spec::reflection`, read through `grid_formats::osd::read_cubemaps`.
  Cube sources (F824): `osd_scene::cubes` returns fe3d's raw cubes from the first package of a
  list that holds all the named ids (the livery carousel: `b_garage_01` ref_garage_soft/sharp,
  then `Osd/dial2` env_soft/env_sharp). [D] `frontend/b_persistent.pssg` holds one cube,
  `reflection_load.dds`; `reflection_soft/sharp.dds` (named by the results art's `TR1`) appear
  only as names in the three front-end packages, and no `.pssg` of the install holds their data,
  so the results art's dial2 cubes are the only source the install offers.
- **Camera noise (static analysis of the unpacked exe).** The `<noise_tweaks>` of a
  `<camera_tweaks>` block (`default`, `pause`, `loading`, `in_game_cameras`) are read by
  0x47EBA0 into a noise object (constructor 0x487D00, vtable 0xCBA8D8; defaults x/y 1.2, z 1.01,
  rate 1.066, dampen 1 s). Its update 0x47ECB0 (camera, dt) [D]:
  - Two generators (vtable 0xCB8570, evaluate 0x476720) each sum three octaves at
    frequencies 1, 2, 4 with weights 1, ½, ¼ and divide by 1.75. An octave (constructor
    0x484640, evaluate 0x484780) keeps four values of the integer noise
    1 − hash(n)/2³⁰ (`n = (n<<13)^n`, `(n(n²·15731 + 789221) + 1376312589) & 0x7fffffff`) from a
    start index `rand() % 100`. Each call advances t by its step; past 1 it shifts in the next
    value. It returns the cubic P t³ + Q t² + R t + S with P = (v3 − v2) − (v0 − v1),
    Q = (v0 − v1) − P, R = v2 − v0 and S = v1.
  - The step is `rotation_rate × dt`, so `rotation_rate` is lattice steps per second (0.066:
    about 15 s each, as the file's comment says).
  - Angles: `noise_rotation_x` × first generator and `noise_rotation_y` × second, times
    clamp(2f² − f³), f = 1 − dampen share. The share moves at ±dt/`dampen_to_zero` in a direction
    that is 0 by default; at 1 both generators reset. `noise_rotation_z` is read but unused here.
  - 0x47C7F0 orbits the camera position about its target by these two angles in radians: the
    first about the camera's side axis (row 0 of the frame from 0x47C2E0, side = up × (eye −
    target), rolled by the camera's roll), the second about its up axis (row 1). Another path
    (0x47D100, flag byte +0x190) is off by default and used by the race intros (below). Order and signs [E, F820: 0x47C7F0 run in
    Unicorn 2.1.4 on a camera object with up +Y and roll 0, three mixed angle pairs]: the
    result is the second angle about the camera's up axis, then the first about its original
    side axis; a positive first angle lowers an eye in front of a level target, a positive second
    angle turns +Z towards +X. `camera_noise::orbit` matches within 4e-7 (pitch-then-yaw is off
    by 0.36–0.76).
  - The wiring to the loading camera goes through component tables (0x490410 from 0x4CD3B0,
    0x48FBA0); that the loading world uses the `loading` block is [I] by the name.
  - Port (`camera_noise.rs`, any block by name; `fe_world::Spec::tweaks`): the same octaves, the
    MSVC `rand` from its default seed 1 for the start indices (the original seed is unknown [I]),
    the dampen share kept at 0 (no setter found on this path [I]), and the orbit with world up,
    yaw then pitch (as emulated, above). With the `loading` values (0.1, 0.1, rate 0.066) the
    camera turns up to about 0.1 rad about its target.
  - **Race intros (static analysis) [D].** Message `0xDAADD4` (receiver 0x47F020) sets which
    paths run: +0x191 the orbit, +0x190 the turn, +0x192 the turn's length. StateRaceIntro
    (0x59DDFD) and StateRaceIntroDrift (0x5A2225, the staged intros and results) send 0, 1, 1;
    their exits (0x58BCF4, 0x598375) send 1, 0, 0. The turn 0x47D100 computes the same rotation R
    as the orbit and moves the target to target − k·R(eye − target), k = 100 with +0x192: the eye
    stays and the whole view turns. With `in_game_cameras` (0.07 rad, rate 0.45) the picture sways
    by a few degrees within seconds. The `noisedampen` cue (0x471E00) sets the dampen share: 0.5 in
    the staged clips (0.375 of the angles is left), none in `intro_reveal`; `revert_damping`
    clears it. In the chain of 0x4AF060 the noise follows the height lock and the look and
    precedes the spring and the zoom.
  - Port: `Reveal::swayed` turns every intro and staged results view with `camera_noise::turn`,
    from a start index drawn anew for each race.
- **Stick spring (F820, static analysis; orbit emulated).** The `<spring_tweaks>` of the same
  `<camera_tweaks>` block tune a spring component (constructor 0x47E770, vtable 0xCB9B9C) that
  holds a four-lane spring object (constructor 0x47B250, reader 0x47B570) [D]:
  - Defaults: centering tension 11, damping 12; user tension 15, damping 11; thresholds and
    limits 10.1; final scale 1; `dampen_to_zero` 1 s. The `loading` block: 1, 2, 5, 1;
    thresholds 0.1; limits 0.35; final scale 0.25; dampen 0.5 s.
  - Input: the controller update 0x4A9FF0 calls 0x47F660 unless its target name is `none`. It
    reads the actions 0x2B..0x2E (`Fe View Tweak Left/Right/Up/Down`; pad preset 4: the right
    stick; keyboard preset: unmapped) and sends x = Right − Left, y = Up − Down in a message
    (vtable 0xCB96C0, type 0xDAACC4) to the camera, then once more with a second name (0xCB9C4C,
    purpose [I]).
  - The component's handler (0x47EB80 → 0x47EAE0) clamps each to ±limit and scales it by −0.5;
    0x47B7E0 makes that the user target and sets an axis' weight to 1 while |target| >
    threshold, else 0. The z and w lanes get 0.
  - Step 0x47B970: sub-steps h ≤ 0.1 s; per lane v += ((ku(target − x) − cu v) w + kc(0 − x) −
    cc v) h, x += h v.
  - Update 0x47E890: a dampen share like the noise's (the direction is 0 and no setter is known,
    so the weight stays 1 [I]); the angles are (`final_scale_y` x₁, `final_scale_x` x₀) through
    0x47C7F0 (so the first is the pitch); it also sends weight × v as message 0xCB849C (purpose
    [I], not ported).
  - With the loading values the full stick gives a target of ∓0.175 and settles at 5/6 of it,
    about 0.036 rad; stick right turns the eye towards −X of a +Z view (negative yaw).
  - Port (`camera_spring.rs`, `input::Actions::fe_view_tweak`, `fe_world::WorldCamera`): the two
    live lanes, the spring orbit after the noise orbit about the same target (their order within
    a frame is [I]), and the loading-screen app now installs the player's input
    (`loading_screen::app`). Which controller drives the loading camera is [I] by the block name,
    as for the noise.
- **Screens placed in the world (F791).** `loading_root`'s 16 `screen/<glyph>=…` nodes are
  instances (F787, `grid_formats::osd_glyph`): grafted, they add 2434 meshes, nearly all of
  the `fe3d_generic` family (generic, G, GD, GMPD, GPD, I), `fe3d_particle` and `fe3d_ramp`, from
  `bank_account`, `comp_tree`, `driver_offer_update`, the three leaderboards, `loading_stats`,
  `profile_select`, `new_sponsors`, the options screens, `press_start`, `race_licence` and the two
  sponsor screens [D, census in the worktree's `local/front-end-flow/loading-world/census.txt`].
  Several lie in `load_cam`'s view (`race_licence` spans x −136 … 1809 at z ≈ 0), so drawing all
  of them would stack every panel at once. A screen owns its instance (`ScreenLoadingStats` looks
  up `loading_stats` by name [D]); that it is drawn only while its screen is active is [I].
  `loading_stats` itself is three 4-vertex quads (`text=1..3` under `anim_top/mid/bot`, materials
  `load_top/middle/bottom`, `fe3d_genericGPD`): the text is built at run time. **Port:**
  `fe_world::drawn` grafts every instance below the root except `screen/` ones, which are left to
  the screen that shows them; on `loading_root` that is still the six meshes above.
- No per-track loading art and no progress bar were found. `raceload.jpk` is race data (physics
  and material parameters, docs/BINARY_XML.md), not loading art [D].

**Loading stat panel** (`loading_stats` glyph) [D pssg]: three extruded 3D text lines on
animated helpers `anim_top`, `anim_mid` and `anim_bot`:

| Line | Font, height, depth | Material | Text |
|---|---|---|---|
| top | microgramma, 5.8, 25, upper case | `load_top` (fe3d generic shader; `title_paint_pattern_13.tga`, `dirt_map_01.tga`, `reflection_sharp.dds`) | fact header |
| middle | microgramma, 11, 25 | `load_middle` | fact body (the value) |
| bottom | swiss black, 3.7, 4 | `load_bottom` | fact details |

- The text is a profile statistic, the `fact_*` family [D language table]: 79 English keys, 35 of
  them `_header`, the rest `_body` and `_details` with `[VALUE]`, `[TOTAL]`, `[REGION]` and `[TYPE]`
  placeholders (distance raced, win streaks, speed records, career results …). There is no tip or
  hint family. `loading` ("Loading, please wait") and `Loading_short` ("Loading...") also exist.
- [V] FUN_004EA770 (one caller, FUN_004FF470) fills a table of 38 fact slots of 0xC4 bytes, three
  0x40-byte string ids each (header, body, details), with 114 calls to the same string setter.
  The executable also names `fact_top_friend_*`, which the English table lacks.
- **Which fact is shown** [D static, F821]. Each slot carries a mode mask (first dword of the
  slot, set by 0x4EA770): 1 for slots 0–2, 5, 9, 10, 21, 22, 32 (biggest rep, top speed, total
  distance, career results, instant replays, favourite discipline, driver offers, win streak,
   biggest drift); 2 for the career slots 3, 4, 6–8, 11–15, 24, 25, 28, 29, 33; 4 for the drift
  slots 16–20; 8 touge speed (23); 0x10 Le Mans (30, 31); 0x20 online (26, 27); 0x40 the awards
   34–37. The collector 0x4EF1A0 builds the current mask with 0x4D6D40: 1 always; 2 requires
   the flag returned by `loading_fact_profile_flag` (0x628F20) and success of
   `read_profile_team_name` (0x5E8980), which rejects an absent or empty `Player_TeamName`
   (F1033). The flag is "the team is founded" (0x66F640, docs/AI_DRIVER_PORT.md), so the career's facts
   appear once the team is founded and named; the port does the same.
   The remaining bits include 4 when the profile's drift statistic is above 0, 8 for touge, 0x10 from profile stat
  0x6A1B10, 0x80/0x100/0x200 online; it never sets 0x20 or 0x40, so the online and award slots
  never show. For each slot whose mask meets it, the builder 0x4E4ED0 (a 38-case switch) fills
  the three texts and says whether the slot is valid: some cases always are (5 career results),
  others need a statistic above zero or a database row (3 dirtiest car: `vehicle_livery`).
  `[VALUE]` is replaced by FUN_0049D0F0. The valid slots are shuffled with MSVC
  `random_shuffle` (0x4F4510, `rand() & 0x7FFF` steps) and the cursor starts at the count, so
  the first "next" (0x4DFAD0) wraps to the first shuffled fact.
- The values come from a profile statistics object (getters 0x6A1850 … 0x6A1B10, e.g. 0x6A1920
  returns career wins at +0x44 and podiums at +0x48 of the object at +0xC; 0x6A1A50 events
   entered/finished at +0x3C/+0x40) [D]. The port has no such object.
- **Distance Raced (slot 2)** [D/O]: the native loading fact reads a distance double
  at profile history `+0xE0` and a lap-count dword at `+0xA8` (`0x6A1AB0`).
  Race Day footage shows both, even at zero (`0 miles`, `0 laps`, F1114).
  DRIG reuses the shared race-progress odometer and the player's unit setting.
  The details line uses `total_laps` from the same progress file. Older saves
  without that field start at zero. [D] The native history writer adds distance at
  `0x60FBAD` and adds the player's completed laps at `0x60FBD9`, via the
  race-end recorder (`0x610CB0`). Its virtual slot `+0x14` is `0x90EF10`
  in the class used for race entries (`0xD0E898`): it reads the completed-lap
  counter at `+0x18`, without a lap fraction. Race finalisation does not
  add estimated laps to an unfinished human entry. `StatePostRace::enter`
  (`0x583B00`, vtable `0xCD99A8`) calls the recorder before the Results options;
  `StateRetireRace::enter` (`0x585E00`) finalises without calling it directly.
  The offline retirement decision (`f_post_retire_discipline_decision`) is
  outside the post-race subtree, but its Results destinations are inside it.
  [I] DRIG commits `Trial::state.completed_laps()` once per segment on
  entering the post-race screens, including retirement. Pause Restart
  discards the attempt, whereas Results Restart retains the saved count.
  The first Pro Touge leg switches grids directly, so it records the outgoing
  trial before reset. A timed finish alone contributes no laps. Verify
  native save deltas after accepted circuit and point-to-point completions;
  retirement with no completed laps does not settle those cases.
- **Event History (slot 7)**: the installed English `fact_event_results_*` strings show
  **Event History**, `[VALUE] entered` and `[VALUE] finished`. [D] `StateCurrentEventStart`
  update (`0x59E470`) calls the entered writer (`0x5E94A0`) for a fresh own-team event.
  `StateEndRace::enter` (`0x58E930`) calls `0x587870`, which reaches the finished writer
  in `race_history_record_event` (`0x60A960`, write at `0x60AD17`). Confirmed whole-event
  retirement takes `StateRetireEvent::enter` (`0x58DE30`). [O] In an isolated Bay Bridge
  Trophy save, fresh entry changed Event History from 1 entered / 1 finished to 2 / 1;
  confirming **Retire from Event** on round one left it at 2 / 1 on return. In the separate
  Resume trace, cold Main and Resume round two both read 2 / 1; Continue after the final DNF
  changed that to 2 / 2. Neither DNF earned points. DRIG's best placement per distinct event
  cannot reconstruct these lifetime counters. See [retirement trace](../log/F1229.md)
  and [Resume trace](../log/F1140.md).
- **Last Licence (slot 29)** [V]: `0x6AF460` supplies the latest licence rank, region and
  progression countdown from Career profile offsets `+0x168C/+0x1690/+0x1694`.
  The rank check (`0x62C370`) accepts 0–3 and `0x4E634E` rejects countdowns above 7.
  The builder uses `license_<rank>` for Rookie and International and
  `license_<rank>_<region>` for Pro and Expert. It fills `fact_license_details` with
  `10 − countdown` and `10` (`0x4E63E3–0x4E6468`). [O] A newly founded team in
  Bay Bridge Trophy showed **Rookie, Licences: 3 / 10**. DRIG records the latest
  regional promotion on awarding reputation. Saves without that field show the fact
  when the last licence is recoverable; multiple promoted regions alone do not give
  their order.
- Animations [D pssg, F821/F1032]: the glyph's `Anim!1` (14.67 s; translation and rotation of the
  three helpers, `load_top#DiffuseColour`) is a strip of segments. Each `loading_N_in` FEEVENT jumps
  to a frame, triggers `parameters` and runs a `FEPLAYTOTRIGGERS` step 1.333 key seconds further
  over 1.3 s (tangents 1/0). Each `loading_N_out` jumps and runs its corresponding step over
  0.8 s (tangents 0/1). A `stat_complete` trigger follows either play step:

  | N | in (from → to) | out (from → to) |
  |---|---|---|
  | 1 | 6 → 7.333 | 4.333 → 5.667 |
  | 2 | 3 → 4.333 | 7.333 → 8.667 |
  | 3 | 6 → 7.333 | 10.333 → 11.667 |
  | 4 | 9 → 10.333 | 7.333 → 8.667 |
  | 5 | 12 → 13.333 | 13.333 → 14.667 |

  The keys move each line in from ±250 units and out to ±250 (or up to 200) on its own axis.
  F1032: the hosted loading screen now plays these events through the shared PSSG event reader
  and sampler. The stock wrappers have zero duration: the duration and easing belong to their
  single timed child. The shared reader uses that child's clock for this event shape. Key times
  and timing come from the installed package;
  `definedanimations` still controls the number of choices. The table above describes the stock
  files. The cubic used by the shared sampler matches the polynomial in 0x485790 [V static].
  Trigger side effects and load-estimate timing are separate.
- [V static] The registration for `FEPLAYTOTRIGGERS` at 0xC6DDA3 points to
  `create_fe_play_to_triggers` (0x4BA1C0), which constructs a 0x64-byte object through
  `init_fe_play_to_triggers` (0x497500). Its `fe_play_to_triggers_vtable` (0xCBB458) dispatches
  `advance_fe_play_to_triggers` (0x485AF0) at +0x30. That method consumes the frame budget up to
  the target in either direction and advances its own child trigger list. The flat sampler used
  for loading pose does not run those child trigger side effects.

**Timing of the stat panel**
- [D persistentdatacommon.xml] `loading_stats definedanimations=5`; `on_time minimum=0.8 desired=1.5`;
  `off_time minimum=0 desired=0 maximum=0.95`. Durations `loading_stat_play_in` 1.3 s,
  `loading_stat_play_out` 0.8 s, `loading_screen_to_stats_transition` 1.5 s,
  `stats_to_loading_screen_transition` 1.0 s, `time_before_end_to_play_in_stat` 1.45 s,
  `loading_stats_to_rewards_transition` 0.45 s, `load_world_fade_up` 0.5 s, `press_start_in` 0.2 s;
  sound `audio_loading_stats_in/out` 1.3/0.8 s. Fade styles `loading_stat_in/out` 0.2 s
  [D persistentdatarender.xml].
- [V] `ScreenLoadingStats` (vtable 0xCCDBE0, GetType 0x55FD80): its parse method 0x504700 looks
  up `loading_stats` through FUN_00477B80 and reads exactly these keys (`definedanimations` to
  +0x228, `on_time` min/desired to +0x1F4/+0x1F8, `off_time` min/desired/max to
  +0x200/+0x204/+0x208) and the durations `loading_stat_play_in/out`. Its per-frame update
  0x52B970 (takes the frame time) calls FUN_005048D0. That function calls `range` (0xA683E0)
  with (1, definedanimations+1) and stores the result at +0x22C.
- **The cycle** [D static, F821]: flags at +0x20C, tested in this order by 0x52B970: bit 4 busy
  (an animation plays; nothing else happens), bit 1 refresh (0x5048D0: next fact, set the three
  texts, pick N = `range(1, definedanimations+1)`), bit 2 shown. Shown: 0x515180 adds the frame
  time to the on timer (+0x220) and plays out at `on_time desired`; hidden: 0x5152A0 adds it to
  the off timer (+0x224) and plays in at `off_time desired`. Play-in 0x504A30 starts
  `loading_%d_in`, sets bits 2 and 4 and clears the on timer; play-out 0x504AC0 starts
  `loading_%d_out` with the same N, sets bits 1 and 4, clears bit 2 and the off timer. With a load
  estimate (manager +0xC, 0x4C9950/0x4C9960) the timers are fitted into the time left (+0x218)
  between the minimum and maximum times instead [D]; the port has no estimate and takes the
  desired times. [V, F1032] `handle_loading_stat_trigger` (0x5153B0) consumes `stat_complete`
  and clears bit 4. The port clears busy when the sampled event ends. [I] The cycle starts with
  bit 1 set.
- [V, F1032] Estimate branch details for a future port: 0x52B970 decrements `remaining` (+0x218)
  every update while the first flag is set, or replaces it with 1000 s when the second flag is set.
  The shown timer reserves `2*out + off_min + in + on_min` plus the unelapsed minimum/desired
  hold. When there is no room for another cycle it waits for `remaining <= out` and the minimum
  hold, then starts the final out. The hidden timer checks the remaining budget for the in,
  out, and min/desired hold; if it cannot start another panel and `remaining + off_elapsed`
  fits within `off_max`, it marks the final state. The original source of the initial estimate
  and the meaning of the two flags outside this screen are still open.
- [I] `on_time` is how long a stat stays up (at least 0.8 s, 1.5 s wanted) and `off_time` the gap
  between stats (none wanted, at most 0.95 s): stats cycle while the load runs. The `minimum` is
  the nearest thing to a minimum display time found. No minimum time for the whole loading
  screen was found. `minscreentime` 4.0 belongs to save/profile screens, not loading [D].
- [I] Braces in the time values (`{1.5}`, `0.5}`, `{0.8`) look like ease-in/ease-out markers.

**Particle emitter** [F821, static analysis]. `pfx=testEmitter` in `loading_root` (and
`pfx=particles` in two pre-race screens) is a plain `NODE` with a transform and nothing else [D
pssg]. The `pfx` prefix makes the node a `GlyphParticleSystem` [D: the node-type table 0x4B09B0
registers `pfx` with factory 0x4BFB10, which allocates 0xE0 bytes on the base glyph constructor
0x4A1DC0 and sets vtable 0xCBCB28, followed by its class name]. Against the base glyph vtable
0xCBC630 it overrides only the clone (0x4C1C60), the message handler (0x490370: the base
handler, then a check for message type 0xDAAC6C, the channel connect request built by 0x4AB6C0)
and the dirty marking (0x4903D0) [D]; it has no emission or effect lookup of its own. No data
names an effect for it: `testEmitter` occurs only in the database, and the three front-end
systems that `effects/pfx_fe_data_set.xml` loads (`FE_Dry_Ice`, `FE_Beam_Sparks`,
`FE_Spark_Transition`) are named by no other file of the install and by no string in the
executable; `pfx_frontend_data_set.xml` lists ten `F_*.xml` files that do not exist [D]. [I] An
effect reaches a `pfx` glyph only when game code connects one to it, and nothing does for the
loading world, so it shows no particles; the port draws none. Not verified at run time (no
grid.exe runs).

**Spinner** [D pssg]: the `load_overlay` root holds `load_circle_anim` (ramp shader with animated
RampMin/RampMax, i.e. a rotating sweep) and `load_circle_anim_disk` (flat colour). It is started
by `start_loading_spinner` on the unload path. Fade styles `savecirclefadein/out` are 0.4 s [D].
Other screens set `show_load_circle="true"` (profile enumeration, garage car load, network) [D].

**Fades** [D persistentdatacommon.xml]: `fade_to_black` and `fade_to_clear` 1.0 s;
`fade_to_black_quickest`, `fade_to_clear_quickest`, `_quick` 0.5 s; `screenfadein/out` 0.2 s,
`_slow` 0.4 s; `screen_transition_in/out` 0.4 s; `pausefadein/out` 0.5 s. The race → loading
switch uses `fade_to_black_quickest` (0.5 s) and waits for it [D states.xml]. The
`overlay_fade_on_hh` / `overlay_fade_off*` states take their time from glyph animations
(`anim_suffix` quick/quickest) [D]; those clip lengths were not read.

## 3. Executable findings

- [V] `StateInGamePanToVehicle` uses vtable `0xCDB184`. `read_pan_timers` (`0x57A980`) reads
  `osd_on_time` and `fade_off_time`; `enter_pan_to_vehicle` (`0x589CA0`) sends `pauseenter`
  and `pan_to_car` to the pause world. `update_pan_to_vehicle` (`0x582340`) maintains its own
  elapsed time for the OSD and fade requests. On entry, `0x589CA0` sets the retry byte at
  `+0x45`; the first `pan_complete` seen by `0x5823F0` clears the byte and sends `pan_to_car`
  again, and the next cue sets the completion byte at `+0x44`. The pause root's
  `pauseenter` only emits `material` and `setcamera`; the timing of the native repeat still
  needs a live trace. The camera setup (`0x57A840`) can temporarily choose `chase_close`
  if a `head-cam` view reaches the pan state.
- [O] The persistent `pause_root` animation binds `pan_to_car` to a 2.5 s playback from
  13.333 s to 15.0 s ending with `pan_complete`. The eye and target share the `camera1`
  pair. The translation keys move the image. The eye goes
  from roughly `(0,39.83,-187.12)` to zero; its authored FOV is 42.65°. The pair hangs under
  `helper=anim!3`, whose matrix scales by 4 [D]: a unit is 4 cm, so the flight starts 7.5 m ahead of the driving view
  and 1.6 m above it [M: two recordings]. The race camera keeps its own lens (`0x4EDA90`). The separate
  `StateRaceIntro` (`0xCDB6E8`) loads speed, zoom and look parameters at `0x57D9B0`, and
  `0x59BE60` handles reveal/trigger-distance events and route overrides. The pan clip and
  the preceding slow-motion reveal are distinct.
- [D] Both `c_pre` and `f_pre` route intro completion through the frame delay to
  `StateIngameHeadcamDecision`. Its `head_cam` link runs `osd_play_on` then
  `overlay_fade_off` before the start-sequence decision; `NEXT` runs `pan_to_vehicle`.
  Regular Career and Le Mans can enter `race_intro`; the offline free-race discipline
  decision takes no reveal for these two disciplines. See F1070.
- [D] The native reveal's camera path (`0x5854D0`) joins the route's `glyph_root`,
  `camera_track` and `camera_name`, defaulting to `C.straight.straight_dolly.straight_cam`
  (`0x585280`, `0x585320`, `0x5853B0`). The persistent in-game camera bank's `Anim!176`
  supplies `intro_reveal` and `shibuya_intro_reveal` (2.4 s, including `reveal_end`)
  and `race_intro` (1.5 s, emits `end`). Spa 1 selects `spa_1.spa_1_dolly.spa_1_cam`
  from the same bank. On `reveal_end`, `0x59BE60` sends `race_intro` and reads route
  zoom overrides. The named event constructor is `0x4F2300`. The distance cue dispatch
  (`0x597E30`) and look/speech update
  (`0x597FB0`) continue separately. `0x58BF40` converts the input position to centimetres
  and adds the route's `stop_distance_modifier` to all three authored distance thresholds
  (start slowing, trigger the look, finish slowing) before dispatching the camera update.
  The cue payload constructor (`0x55A040`) receives the same camera path with the
  `.camerapre_race` receiver suffix (`0x585530`). Resolving the hierarchy by authored
  names found seven distinct camera paths for all 93 numbered route records in the
  installed metadata. The `millan_0` group is a `null=` node, so a `glyph=`-only
  lookup loses two routes. The lens nodes are `object/prerace_camera=` instances.
- [D] `StateRaceIntro` setup (`0x59DC10`) sends `SetCamera` with two receivers
  under the same route camera instance: `.camerapre_race` (`0x585530`) and
  `.targetpre_race` (`0x585590`), with the `instant` style. The shared glyph
  expander resolves those names to `camera=pre_race` and `target=pre_race`
  inside `prerace_camera_root`; the dolly moves both.
  The state returns `complete` (`0x57DB70`) only after the exit flag at `+0xA4`
  and both transition counters clear.
- [D] `0x59C550` places the generic scene via `RenderGarageWorld`. Setup
  calls it only when the route has no `glyph_root` override (`0x57DC20`).
  It finds occupied grid records through slot IDs (`0x9117F0`), including
  front cars 0/1 and the rear pair. With marker corners A/B/C, the origin is
  `(B1 + A0)/2` and the rear aim is `(B − A + C + C_last)/2` with A, B, C of
  the last car but one (`count − 2`): the middle of the last row. Where that
  car or the last is missing, cars 1 and 0 stand in. (F1063 read A, B, C as
  car 1's, which turned the scene by 2 to 9 degrees.) From the
  normalized direction `forward` and `right = forward × world_up`, it moves
  `scene_backwards_offset` along `−forward` and `scene_sideways_offset` along
  `right` (authored −40 cm). An upward ground ray at that X/Z sets the
  height, then `scene_upwards_offset * up.y` is added. The placement axes
  are `(right, up, −forward)`; PSSG translation is in centimetres.
  Custom glyphs already carry their world transform. Later `trigger_distance`
  and `start_look_at` refer to a selected vehicle's body position via
  `0x4E1030` and `0xA69630`, separately from the opening target node.
- [D] `start_look_at` sends the body point in a look-magnet message (`0x5A3150`).
  Type `0xDAADCC` reaches `0x47DCA0` → `0x471A00`, which saves the point,
  strength, timing and previous offset. On its first frame, `0x47DCC0`
  reprojects the point onto the sphere defined by the camera's current
  eye-to-target distance. It eases the authored target toward that point
  and independently fades the preceding offset. The message carries a
  position snapshot rather than a vehicle handle. See F1073.
- [D] The distance message is type `0xDAACCC`; the `GlyphAnchorAnimated`
  dispatcher (`0x4A7390`) stores it via `0x48B140`. Its update (`0x4A7140`)
  divides frame delta by the authored accuracy and applies `0x48AEA0`'s
  multiplier to each animation step. The function measures camera-to-target
  distance in centimetres. Between `slow_start_distance` and
  `slow_finish_distance` it linearly blends speed from 1 to `slow_motion_fraction`,
  latching `trigger_distance` at the inner threshold; below the finish threshold
  it holds the slow speed. Leaving the outer threshold restores speed over
  `full_speed_revert_time`. The next glyph update emits the latched cue. This
  clock scales front-end animation progress; it should not advance the start
  lights or be used as the physics clock. See F1071.
- [D] `0x6B9AD0` assembles speech records that nominate a car by grid slot.
  `0x6AD730` tests eligibility, including the player's class in endurance.
  `0x6B6120` searches the grid in slot order and skips already nominated cars;
  `0x6AEB50` limits the standard queue to one distinct car, samples the
  candidates and applies special offer/final-race selections. `0x597E30`
  uses the selected slot parity and the route's `inverted_grid` flag to
  choose the side. `0x58D220` dispatches the `center_left`/`center_right`
  family in the `prerace_camera_root` animation (`Anim!179`); these events
  move the target's local translation independently of the dolly (F1066). They
  also turn the camera node by 0.1746 rad (10 degrees) to either side, and that
  turn is never seen: `0x47F170` copies the eye and the target as points
  and reads the up axis from the camera node's parent (`[node+0x18]`,
  0x47F21E, into `0x47BAA0`). The recorded picture is level as well.
- [D] `lock_camera_height` sends type `0xDAAE44`. `0x48F380` forwards it
  to `0x487A80`, which captures the eye and target's separate heights
  above the surface. While locked, `0x47E140` sets each point's Y from
  the ground at its current X/Z plus the saved height. Both use `0x47E080`,
  whose terrain query calls `0x96B7F0`. `0x4AF060` appends height lock before
  the target magnet in the camera effects list. The distance cue still
  reads the underlying camera glyph transform.

**Race-intro shot rules (F1442, rows 224 and 380–381)** [D static unless marked].
- **Variant choice (flow.bin).** `c_pre_in_network_game` true skips the intro.
  Otherwise `skip_race_intro` (`StateRaceIntroSkip`, vtable `0xCD9B78`, GetType
  `0x5A4990`) runs; its link getter `0x57DCB0` always returns `no_skip`, so its
  `skip` branch is dead in retail. `no_skip` branches on the event type:
  - career → discipline decision: free drift and drift battle take no intro;
    Drift GP goes through `state_drift_gp_pre_results` into the drift intro
    (`StateRaceIntroDrift`, DISCIPLINES.md); demolition derby takes `race_intro_dd`;
    touge round 1 and midnight touge take the drift intro and round 2 none;
    regular races and Le Mans take `race_intro`;
  - driver offer → `driver_offer_decision_maker`: position, beat-team and
    finish-competition offers use the discipline decision; top-speed and
    time-trial offers take the intro; an invalid offer takes none;
  - head-to-head → the drift intro (`StateRaceIntroDrift` with the player and the rival staged on
    the type-5 pair, 0x5A1F22 → 0x5C54D0; in the port since F1766); intro mode → the race
    without the camera.
  `race_intro` links `complete` → `pan_frame_delay`, `loop` → `restart_race`, and
  `force_exit`.
- **Which car, and why** (`0x6B9AD0`, `0x6AEB50`) [D]. A race fills up to 14
  records, each a car with a speech event (names at `0xDB4F70`, events at
  `0xDB4FA8`):

  | # | record | event | car |
  |---|---|---|---|
  | 0 | KeyTeamDriver | `AIgridQuick` | last car of a `key` team |
  | 1 | DriverInPole | `AIgridExpectation` | slot 0 |
  | 2 | LastRaceWinner | `AIgridPrevious` | winner of the race before |
  | 3 | EventLeader | `AIgridLeader` | most points, not in the first race |
  | 4 | EventChallenger | `AIgridPreviousGood` | last race only: second behind a sole leader who cannot be shown |
  | 5 | LastSeasonChampion | `AIgridChamp` | any unnamed car, from a random start |
  | 6–8 | CircuitFavourite, OnForm, ReturnToForm | `AIgridCircuit`, `AIgridOnForm`, `AIgridReturnForm` | first unnamed cars from the front |
  | 9 | Underperformer | `AIgridUnderAch` | first unnamed car from the back |
  | 10 | DriverOfferRival | `AIgridDriverOfferRival` | the offer's objective team |
  | 11, 12 | DriverOfferPlayerNoDamage, -Position | `PlayergridDriverOfferNoDamage`, `PlayergridDriverOfferPosition` | the player |
  | 13 | KeyRavenWestDriver | `Ravenwest_intro` | first race only: last car of the `primary_key` team |

  A car can be shown (`0x6AD730`) when the AI drives it, it is not the team mate, it is
  of the player's class (Endurance only) and it was not the car shown before the
  previous race (the last race ignores this). The order of choice: record 13; in a
  driver offer the record of its objective, else nobody; in the last race of an event
  record 3, then 4; otherwise a random one of the distinct cars.
  **The queue length is always 1** (`0x6AEB66`, the only write besides the
  constructor's 0), so an intro shows one car.
- **Shot walker `0x5977B0`.** Dead in retail: it acts only for 0 < i < the queue
  length. For entry i it would take d = slot(i) − slot(i−1):

  | d | shot |
  |---|---|
  | < 1 | the sequence ends |
  | 1 | side toggle through `0x58D220(3)`, `raceintro_cam_move_1shot` |
  | 2 | direct magnet look at the car, no dolly restart |
  | 3 | dolly restart plus `left_right_slow` (side 0) or `right_left_slow` (side 1) |
  | 4 | dolly restart plus `left_feint` (side 0) or `right_feint` (side 1); stores the feint target in +0x58 |
  | ≥ 5 | dolly restart only |

  A dolly restart stops the slow and fast loops, plays `raceintro_cam_move_fast`,
  sends the `race_intro` event and plays `raceintro_cam_move_1shot`. On a centre
  side (state 2) the feint and slow-pan branches are skipped. At i = 0 with no
  pending speech the walker recentres with `0x58D220(2)`. Side state at +0xA8:
  0 left, 1 right, 2 centre.
- **Cue handler `0x59BE60`.** `trigger_distance` calls `0x597E30` (plays
  `raceintro_cam_move_slow`; side = slot parity XOR the route's `inverted_grid`),
  queues the speech and advances the index. `reveal_end` sends `race_intro`,
  plays the cue samples, runs the distance setup `0x58BF40(0)` and sends the zoom
  message (below) with the route overrides. `lock_camera_height` sends the height
  lock (above). `start_look_at` sets the car's look state to 3 and sends the
  magnet unless the state at +0xD8 is 4. `stop_look_at` and `end` close the look
  and the sequence.
- **Look and speech update `0x597FB0`.** A look advances to the next entry when
  (the speech has finished or 3 s have passed) and the look has lasted longer than
  `minimum_look_duration`. A pending speech starts once its bank is loaded
  (otherwise it logs "speech not loaded yet" and waits). `min_time_between_looks`
  is never read. With one car the look ends the intro (+0xA4): after more than
  `minimum_look_duration` (3 s) and the end of the line. The 3 s limit (+0x64) counts
  only while a speech is pending, and a line counts as over after 10 s (+0xE0). The
  dolly's own `end` cue ends the intro too. The camera never recentres.
- **Parameters `0x57D9B0`** (`StateRaceIntro` fields): +0x5C `locked_timestep`,
  +0x60 `slow_motion_fraction`, +0x68 glyph height, +0x70 `minimum_look_duration`,
  +0x74/+0x78 max/min zoom, +0x7C `random_zoom_rate`, +0x80 `zoom_speed`,
  +0x84/+0x88/+0x8C magnet speed, max fraction and revert time, +0x90/+0x94/+0x98
  slow-start, slow-finish and look-trigger distances, +0x9C accuracy, +0xA0
  `full_speed_revert_time`, +0xAC..+0xB4 scene offsets, +0xBC
  `audio_woosh_fade_time`, +0xC0 `momentum_transfer_multiplier`, +0xCC
  `smoke_emitter_rate`, +0xD0 `fake_car_speed`.
- **Zoom effect** (vtable `0xCB8618`, constructor `0x471AB0`, message receiver
  `0x471BE0`, per-frame update `0x47E600`). Messages: `0xDAADDC` sets max, min,
  rate and speed and starts the timer at `rate` (rate 0 zeroes the current and
  target zoom); `0xDAACEC` sets a direct target with start and end speeds;
  `0xDAACF4` resets everything. Each frame, when rate > 0, every `rate` seconds the
  target becomes min + (max − min)·u, u from the LCG seed·0x4E6D + 0x4C0F (top
  16 bits / 65536, seed from `0x4B1E20`). The current value moves toward the
  target at lerp(start speed, end speed, progress)·dt and stops at the target.
  The camera's field +0x34 [I: the FOV] is divided by 2^current.
  State defaults: max 0.3, min 0.1, `random_zoom_rate` 5.0, `zoom_speed` 0.06.
  [O] Every installed route override in `frontend/persistentdatacommon.xml` sets
  `max_zoom_value` = `min_zoom_value` (0.6–1.0), `zoom_speed` 2.0 and `zoom_rate`
  100.0; some routes set none and keep the defaults. [I] With an override the zoom
  is one step that narrows the FOV by 2^0.6–2^1.0 at 2.0 units/s; without one it
  wanders between 0.1 and 0.3 every 5 s.
- **Hand-over `0x58BAF0`**, in order: cancel the sequence, stop the intro sounds,
  revert the car materials, release the height lock, stop the look, reset the zoom
  (`0xCD79A0`), switch to `C.in_game_cameras`, call the speech hook `0x996200`, run
  the Shibuya case `0x644E10`, and stop the stop-flag voices (`0x470EA0`,
  AUDIO_RESEARCH §51).
- **Port ([F1709](../log/F1709.md)).** The career screen chooses
  the car (`career::intro::choose`) and writes it to the race profile as
  `career_introduces = CAR EVENT`; the grid intro looks at that car, speaks the line as
  the look begins and hands over by the rules above. Every race's draw follows from the
  event's drawn field, so the car of the race before is known without saving it.
  `reveal/zoom.rs` narrows the view from `reveal_end` to the hand-over. The staged intros send the same message
  with their own state's values (`0x59D615`) [D]: a drift, touge or head-to-head intro widens slowly (−50 at
  0.04 per second), a test offer narrows by 0.5 in a sixth of a second, a derby stays. [I] The car list
  is taken to be in grid order (it matters for ties and records 0 and 13).

**The title and the introduced car's panel (rows 613 and 580)** [D static, V recorded 23 December 2026 on
Detroit: an ordinary race and a derby].
- **Everything stands in the scene from the first frame.** `0x59DC10` writes the panel of the introduced car
  (`0x58C150`) and the title (`0x58CC00`) before it sends `intro_reveal`; `0x5A1BD0` calls `0x5A0CC0` for
  the staged intros. No clip moves the letters: the derby's title "rises" because the camera does.
- **Title nodes.** Three texts of `prerace_info_track` under the route's camera group:
  `<glyph_root>.<track_info_glyph>.round`, `.track_name`, `.track_type` (route attributes in
  `persistentdatacommon.xml`, defaults `straight` and `straight_info`); the staged intros use
  `drift_gp.drift_gp_info`.
- **Lines.** `track_name` is the place (`track.name_string_id`, not the layout). `track_type` is the
  discipline of the career event, in Race Day of the chosen kind of race. The recorded `OPEN WHEEL` is the
  first row of the `discipline` table, read without a career event [I]. The first line:

  | Intro | Race | Text |
  |---|---|---|
  | grid | any | `race_intro_round`, `Round 0[ROUND]`, counted from 1 |
  | staged | Race Day (mode 5) | `race_intro_single_race` |
  | staged | Drift GP and both touges (`0x4D11B0`) | the round; the last two are `comp_tree_semifinal_title` and `comp_tree_final_title` (4 rounds for 16 entrants, 3 for 8, else 1, `0x672970`) |
  | staged | test offer | `test_offer_test_intro_title` |
  | staged | derby | the round |
  | staged | the rest | `cpodium_h2h_title` |

- **A driver's test offer** (a lap time or a top speed, driven alone; rows 925 and 928) [D, V recorded 29 December 2026:
  offer 16, Nürburgring, 13 pictures over 6 s: the words, the target, the path, the zoom and the length]. `driver_offer_decision_maker`
  in `flow.bin` sends `top_speed` and `time_trial` to `race_intro_driver_offer`, a StateRaceIntroDrift with
  `driver_offer_sequence`; the other offers get their discipline's own intro. What differs from the drift intro:
  - the opening is the drift intro's; `reveal_end` then starts `driver_offer_intro` (`0x59D5A8`);
  - the one car stays on its own slot, and `0x5986F0` takes that slot for both records of the pair;
  - its clip fires `1st_driver` only. That cue means the rival (`0x59D754` passes 1), and `0x599650` returns at once for
    a rival in a test offer, so `target_magnet_speed` and `target_magnet_max_fraction` of the state have no effect: the
    camera glides past the car without a turn;
  - only `pre_race_info_1.left` is filled (`0x58D440`): `name` holds the target, a speed in the player's units
    (`0x4C8360`, `%d mph` or `%d kph`) or a lap time (`0x908860`, `MM:SS.cc`), and `team` the task
    (`race_intro_top_speed_title`, `race_intro_time_trial_title`). The target follows the difficulty;
  - the line is the offer's own `race_intro_speech`, else `DriverOfferTopSpeed` or `DriverOfferFastLap` (`0x5A2364`).
  Port: the career writes `career_test_offer = speed MPH` or `lap SECONDS` to the race profile;
  `race_start/test_offer.rs`, `Intro::TestOffer`. The start that follows, the pan and the lights, is the ordinary one.
- **Alignment changes nothing.** Both writers send `SetRelativePosition` (`0x489940`) to the shorter lines:
  the grid intro to the left edge of the longest line, the staged one to the right edge. It moves the text
  boxes, which already share both edges, so the lines stay centred on each other as recorded.
- **Panel.** `pre_race_info_1.left` or `.right`: an even grid slot takes the right one, an odd slot the left,
  swapped where the route has `inverted_grid`. The texts do not match the node names: `team` holds the first
  name, `name` the surname, `car` the team, `grid` the place on the grid. The panel takes the axes of the
  car's body, stands `info_glyph_height` (1.1725 m) above the ground under the slot and an eighth of the
  slot's front edge to its side.
- **The names are always whole** [AUTHORED, owner's decision of 29 December 2026: "better show the driver's
  name whole"]. A deliberate difference: in the original the camera's sway, and on some tracks the shot
  itself, cut the lines beside the cars at the upper bar or at a side. The port knows the camera's whole way
  before it starts, so `race_start/name_fit.rs` finds one place for the first name, surname and team for the
  whole intro: down and sideways by the least that keeps them between the bars with 1.2 per cent of the
  height to spare, and smaller only where no place is large enough. Nothing moves during the shot. A pair of
  drivers keeps one height and one size, and neither name crosses the middle between them. The big grid number stands on the
  ground, so it shrinks where the lines need its room. Moved lines are drawn in front of the car beside
  them: their depth counts as nearer, their picture and light stay (`MeshTag` 1 in `fe3d.wgsl`). The camera
  and lines that already fit stay as in the original. The staged results follow the same rule. It holds for
  every track, grid slot, kind of intro and window shape.
- **Light.** A race's letters mirror the track's own environment map (reflection mode 3 of `0x4DCFA0`). In
  zones with `d3_locked=false` (`race_intro`, `race_intro_shibuya`, `race_intro_drift`) the third light follows
  the race's sun: `0x4DFC00` reads the track lighting's height (+0x278) and rotation (+0x27C), each divided by
  360, and passes them to `0x4CFE40`. All three lights are turned by one node, not by the camera: the `glyph`
  of the clip's `material` cue (0x4DCCE0 finds it with 0x480800 and links it at the library's +0x124 with
  0x480BD0; `0x4CFE40` reads its world matrix with 0x472F80) [D]. The grid and staged clips name
  `pre_race_info_1`, the introduced car's or first driver's panel, the derby's `drift_gp_info`. So a front
  face keeps its light while the camera moves. The programs multiply the third light's diffuse part by the scene's shadow
  mask (`TShadowMask`) [D]: a title in the shade, as in Milan, has dark edges [M]. Port: `scene_shadow` in
  `fe3d.wgsl`. The map's texels hold the light divided by its peak (kept in
  alpha) where that passes 1; the cars and the water multiply it back, the letters' programs do not [D]. The
  dirt and the scratches are scaled in centimetres and lie on each letter for itself: the vertex program
  (`feig3d_genericGPD…vp_instanced`) takes the letter's own file coordinates times the lengths of its
  instance's rows [D].
- **Picture.** `flow.bin` runs two states before every intro [V data, D code]. `*_copy_game_pps` (0x5A03E0) copies the
  tone map, bloom, final mix and colour balance of the running effect `Effect_0000` into `fepause_race_intro` or
  `fepause_drift_intro` of `postprocess/effects.xml` (their motion blur stays: at most 30 and 15.7922 pixels), then 0x4CD6C0 lays an
  override of `frontend/persistentdatarender.xml` over it. `*_enable_blur` shows the effect at once. The in-game view names
  `Effect_0000` again every frame (0x607BC0).

  | Intro | Override | What it sets |
  |---|---|---|
  | grid | `intro_post_process` | bloom 0.4, no vignette, eye adaptation 0 to 1 at rate 1 |
  | grid, route with `use_track_tone_map` (0x58E5D0) | `intro_post_process_no_tonemap` | bloom 0.4, no vignette |
  | drift, touge, head-to-head, derby, driver offer | `drift_intro_post_process` | bloom 0.4, vignette 0.5 |

  The three staged results (Drift GP, head-to-head, touge) take the drift line too: `flow.bin` runs
  `drift_intro_copy_game_pps` and `drift_intro_enable_blur` before each [D]. Port: `DriftScene::picture`
  ([F2107](../log/F2107.md)).
  **Haruna is left out of all this**: 0x58E5D0 returns at once for the track name `haruna`, so nothing is copied and no
  override is laid, and the effects stand as the files have them [D]. Its files bring their own for that: `effects.xml` has
  `fepause_drift_intro` (21) for the day, and the five night routes a darker one with half of the race's tint. No other
  track has effects 16, 17, 18 or 21 [V]. The same state pair runs before the staged scenes after a race (flow.bin
  `c_post_h2h_results_copy_game_pps`, `c_post_drift_results_enable_pps`, `c_post_touge_round_2_results_enable_pps`), so
  those have the picture of the staged intro.

  Port: `race_postprocess::intro_effects`, chosen by `Presentation::intro_picture` ([F2025](../log/F2025.md)). [M] Milan, the title shot against
  the original's back buffer: median error 1.3 to 1.8 of 255 levels, 9 to 29 before.
- **Smoke of the standing cars** (row 616). 0x64FCF0 holds the particle system `V_Exhaust_Smoke` for every car of the
  race [D]. Port: `exhaust_smoke.rs`, on while `Presentation::cars_smoke` ([F2129](../log/F2129.md)).
  - **When.** On every grid intro but Shibuya's from the end of its setup (0x59E3EA), and of the staged intros in the
    derby's only (0x59D11A asks for discipline 2). The intro's exit sets the birth rate to 0 (0x644E10 from 0x58BAF0 and
    0x598180); 0x584DF0 stops the systems later. What is in the air lives on.
  - **Where.** One system a car (0x645440), placed once: midway between the rear wheels (parts 0x2E and 0x2F). Only the
    player's car (+0x6C = 0) first looks for `exhaust_emmitter` (0x20) and `exhaust` (0x1F). No shipped car has the
    first, and only r10 and sky have the second [V data].
  - **What** [V data]. Puffs, 24 a second for 1.4 s, and hanging smoke, 4 a second for 8 s in a box 1 x 3 x 3 m. Both
    leave backwards and are `smokeHalf`, drawn with the tyre smoke.
  - **Which side** [D, V]. The emitters' own offsets (0, 0, -0.6 and 0, 0.5, -2 m) are added in the world's axes, not the
    car's: 0x898C9A adds them unturned, and nothing renews this system afterwards, as the wheels' update renews theirs. So the
    smoke stands beside or behind a car as its grid heads. In Detroit (grid along +X) that is to the left: in the recorded
    countdown the haze lies over the left half of the picture and the player's boot is clear.
  - `smoke_emitter_rate` (0x57DB47) is read and never used [D]. `fake_car_speed` arrives as the system's upward velocity,
    which only emitters with `inheritemitter` take on; these two have none [D].
  - **Through the black.** The start comes 0.8 s sooner than the original's (next point). The smoke lives those 0.8 s in one
    frame while the picture is black (`BLACK_LEFT_OUT`), so the haze is as thin at the lights as in the original.
- **Black between the intro and the start** (row 963). In the original the picture is black for 1.2 s, of which the ends of the two
  fades are 0.4 s [M]. The port fades out over 1 s after every intro and in again over the flight, and is black for the 0.4 s only:
  a deliberate difference, the owner's decision of 30 December 2026. Grid, derby and duel intros share it; a restart has no
  intro and no black. The bars leave under the black, as in the original.
- **Lens.** The last step of the chain 0x4AF060 is the front end's lens 0x48F080 (vtable 0xCB85A0): the
  intro and the staged results show 0.954 of the authored view, and beyond 14:9 still less (0.835 at 16:9)
  [D]. [M] On the recorded derby (1280x1024) the skyline is 1.05 times as large as the authored lens gives,
  1 / 0.954 = 1.048. Port: `camera::front_end_scene`; a window narrower than 5:4 keeps the width of 5:4
  [authored].
- **Bars.** They rest at the middle key of their clip (frame 0.3333: 10.7 and 11.3 per cent of the height
  at 5:4), where the overlay's event `transition_off` leaves them [D the event, M both recorded intros];
  the garages show them at frame 0. Port: `transition::Borders::over_scene`.
- **Port.** `race_start/letters.rs` on the shared lettering `scene_letters.rs`, which also draws the staged
  drivers' panels and the staged results. [I] A driver's alias and the player's own name stand whole on the
  surname's line, because the port keeps one name where the original's profile has two.

- [V] `StateLoadingScreenSelect` (vtable 0xCD8DE0, GetType 0x5A3FE0). Its enter method 0x57BCC0
  chooses the link. `standings` (string 0xCD8E1C) is chosen only when the **previous loading phase**
  at game+0xBA8 (read by `0x4C9930` on game+0xBA0) equals 1 and `0x4CA6A0` on
  game+0xA0 permits it. Otherwise it is `stats` (0xCD8E14). The link getter is 0x57BD20.
  `0x4C9910` moves the current phase into the previous slot before storing a new one.
  `StateLoading` writes garage 0 / race 1; `ScreenPressStart` writes 2.
  [O] The Bay Bridge Trophy trace below observed `1/0` on initial entry, `1/1`
  on direct next round, and `0/1` on final return. [D] The direct route in the
  installed graph bypasses `StateLoading(to_race)` and `StateNextRace` does not
  directly write the phase. The trace establishes the effective phases at selection;
  the writer responsible for the direct leg's previous phase is still unidentified.
  [V, F1033] `can_show_loading_standings` (0x4CA6A0) requires a nonzero
  first field, a zero dword at +0xC and clear bytes at +0x1C and +0x1F; if +0x11 is set it also
  requires `u32(+0x14) <= u32(+0x18)`. `populate_loading_event` (0x4EF3B0) resets the state,
  saves the game reference in the first field, stores the active mode ID in +0x0C (career ID 0
  inside that mode object), sets +0x1C for event kinds 1/2 (driver offers), and sets +0x1F from
  `event_is_head_to_head` (0x637930). It enables the count comparison for competition formats 3,
  5 and 6 (Drift GP, pro touge, midnight touge); `collect_loading_bracket` (0x4EC4C0) assigns 3/4
  stages for 8/16 entrants and counts the longest contiguous populated stage prefix. The counts
  are for bracket standings and are not the `InProgress.results` race count.
- [D, F1033] Joining state IDs in the shipped `flow.bin` and `states.bin` yields 24 selectors.
  The career race-entry standings path shows driver and team standings, optional Hall of Fame
  and sponsor/teammate pages and then `ScreenLoadingStats`. On career race exit the corresponding
  standings path instead joins the rewards entry; the other (`stats`) link goes directly there.
  A shared selector can therefore return a link, but the next screen still depends on the caller's
  flow node.
- **Loading standings extras (rows 226, 382–383)** [D static].
  - Flow: after `select_loading_screen` picks `standings`, the chain is
    `driver_event_standings` → `team_event_standings` → `hof_decision`
    (`view` → `hof_reward` → `sponsors_decision`; `bypass` → `sponsors_decision`) →
    `sponsors_decision` (`exists` → `player_sponsor_update` → `teammate_decision`;
    `none` → `loading_stat_screen`) → `teammate_decision` (`exists` →
    `teammate_sponsor_update` → `loading_stat_screen`; `none` → `loading_stat_screen`).
    The `stats` link goes straight to `loading_stat_screen`, so the three extra pages
    only follow the standings. The garage entries (`initial_*` and `skip_initial_*`)
    match, and so does the race-entry copy (`c_enter_race_*`). `c_exit_fe_*` ends in
    `c_exit_rewards_enter` instead of `loading_stat_screen`.
  - Screens (states.bin): `hof_reward` is `ScreenHallOfFame` (glyph `hall_of_fame`);
    `player_sponsor_update` and `teammate_sponsor_update` are
    `ScreenSponsorObjectivesUpdate` (glyphs `sponsors_objective` and
    `teammate_sponsors`, `spin_pause_time` 0.4, `player_objectives` true and false).
  - `hof_decision` (`StateRewardsDecisionHoF`, vtable `0xCDB844`, link getter
    `0x57EAA0`): `view` when the predicate `0x585F70` holds, else `bypass`. When both
    `0x585F70` and the second predicate `0x6BF990` (always 1) hold it first clears
    byte +0x68 of the object `0x476880` works on. `0x585F70` holds when byte
    game+0x131 is set, or when all of these hold: the loading event's first record
    (+0x54 vector, 32-byte entries) has a non-zero first field and a zero second
    field; the career event handle at game+0x128 resolves (`0x4D1DB0`) to a record
    whose +0x10 is 1 (`0x4CB270` → `0x5F63C0`); that handle's state +0x78 is not 4
    (`0x4CAF90`); and its byte +0x81 is set (`0x4CAFB0`).
  - Hall of Fame record [D]: the event record's vector (+0x10..+0x14, entries of 0x14
    bytes: id, first name, surname, wins, flag; at most 6) lists the event's legends.
    `0x611290` fills it from `event_legend` (`driver_id`, `event_id`, `event_wins`; five
    rows for each of 51 events, none for head-to-heads and the four Le Mans series
    events). Flag 1 is the player's own entry, added at the first win (`0x6111B0`,
    `0x60B550`). `0x611580`, called by the reward routines of own events when the player
    won, sorts by wins with the player first among equals (`0x622910`), takes the
    player's place (`0x5F9B40`), adds the win, sorts again and sets +0x81 when the place
    changed. So the page shows after a win that moved the player, and always after the
    first one. State 4 is the Le Mans tier. The save keeps the player's wins per event
    (`0x601330`, `0x611690`).
  - Hall of Fame rows (`0x5136F0`) [D]: the first five entries with position, flag,
    driver, team and wins (in the `points` column). The player at place six is not shown.
  - Sponsor pages (fill `0x54E580`, update `0x53EB80`) [D]: the last race's report
    (`0x4EC9A0`) holds, for each placed sponsor, the major flag, whether the player and
    the team mate met the objective, and the reward (`0x642570`, doubled for the major
    slot). Each of the eight gadgets shows the logo `<sponsor.file_string>_%d`, the money
    or `sponsor_objective_failed_report`, a tick or a cross, and `pill` (met) or `pill01`
    (missed). The gadgets turn up in the order 0, 2, 4, 6, 1, 3, 5, 7 (`0xCC3CF4`), each
    after a pause of `spin_pause_time`, with `show_reward_passed` or `_failed` (0.2 s).
    Near its end (frame 0.6333 of 0.6667) that event shakes the camera (`driver_offer_vibrate`) and
    plays `postrace_driveroffer_whack` and `postrace_bank_whooshes`; its last cue,
    `spin_complete_passed` or `_failed`, makes `0x53EE30` send `explode_green` or `explode_red` to
    the gadget's `explosion` (glyph `sponsor_objective_dust`, eleven particles, 1 s) and, for an
    objective that was met, aims the total at the new sum at 50,000 a second. Select first ends a
    running count (`0x4A0F50`) and leaves with the next press, after the last gadget. The
    enter and exit events are `enter_%d_line` and `exit_%d_line` with the number of
    sponsors rounded up to pairs (`0x523080`).
  - `sponsors_decision` (`StateSponsorsDecision`, vtable `0xCDB370`, link getter
    `0x597020`): `exists` unless the event is a career driver offer (`0x4CA640`
    and byte +0x1C), unless `0x58A080` finds the player's vehicle in
    `vehicle_livery` with its `award` flag set (`0x5F2450`), and only when the
    sponsor record at `0x4DBE00()`+0x40 (`0x4E20C0` on game+0xB74) is non-zero.
    [I] Award cars carry a fixed livery and no sponsor objectives.
  - `teammate_decision` (`StateTeamMateDecision`, vtable `0xCDB3A4`, link getter
    `0x57BB80`): `exists` when the loading event is a career event (`0x4CA640`:
    non-zero first field, +0xC = 0) and its byte +0x10 is set. `populate_loading_event`
    clears +0x10 (`0x4E86D0`), and the driver-standings fill `0x4EC080` ORs in
    `is_team_mate` (`0x4D6300`) for every standings entry: the entry's driver id
    equals the `driver` field of the player's team record (`0x6494D0(0)`). So the
    page shows only when the driver standings include the player's teammate.
  - Bracket predicate (Drift GP, pro touge, midnight touge): `0x4EF3B0` calls the
    driver-standings fill `0x4EC080` when `0x4CA6A0` holds, or when the bracket is
    enabled and the stage count (+0x14) is at most the longest populated prefix
    (+0x18); the team fill `0x4EC220` runs only when `0x4CA6A0` holds.
    `0x4EC4C0` sets +0x14 to 4 for 16 entrants and 3 for 8, and +0x18 to the longest
    contiguous run of non-zero stage results over all entrants; it is skipped when
    the vector at +0x74 (0x60-byte entries) is non-empty. [I] The bracket standings
    show only once every stage has a result, that is after the final.
- [D] Main's saved-event prompt (`load_event_confirm`) sends Yes through
  `go_to_career_race` → `leave_to_career_race` → `c_enter` → `start_current_event`.
  This uses `c_enter_state_loading_race` (`StateLoading type=to_race`) and the same
  `c_enter_race_enter_load` selector as ordinary Career entry. The direct next-round
  path stays under `c_ingame` and uses a separate route. The saved classification
  alone therefore does not identify the native Resume page: the selector also
  depends on the runtime phase before `StateLoading(to_race)`.
- [O] In Bay Bridge Trophy, after advancing to round two, **Quit to Garage**
  returned to Main (`0/1 → stats`). GRID World opened **Unfinished Event**;
  accepting its default Yes chose `1/0 → stats` and relaunched round two in the
  same process. Direct Continue from round one had chosen `1/1 → standings`.
  A new process loading a copy of that saved event also chose `1/0 → stats`
  and relaunched round two.
- [O] `driver_event_standings` and `team_event_standings` are `ScreenLimboBase` screens backed by
  `screen/leaderboards=driver_standings` and `screen/leaderboards=team_standings` in the
  persistent database. They share the `leaderboards` glyph. Each has a vertical list with
  12 visible rows and a Select→`NEXT` link. The static column headers are the `event_standings`
  library object (position, driver, team, car, points) and `team_event` (position, team, points);
  the respective `IBDriverEventStandings` / `IBTeamEventStandings` behaviors supply the list rows.
  The authored header strings, `Continue` hint and hidden logo are explicit in `states.bin`.
  The persistent glyph supplies its own slide events and row spacing; these are shared with the
  post-race art, but the placements here belong to the loading world and use its camera.
- [V] `StateLoading` (vtable 0xCD8D60, GetType 0x5A3FD0):
  - its parse method 0x57BA80 maps `type` to_garage → 0 and to_race → 1 at +0x3C;
  - its enter method 0x582C90 registers with the `limbo` component, passes the type to the
    game (FUN_004C9910 on game+0xBA0), sets a counter at +0x40 to 1 and posts a
    `vehicle_reload_id` job;
  - its update method 0x57BAE0 decrements the counter and finishes once it drops below 0, so the
    state itself only lasts a couple of frames;
  - its exit method 0x57BB00 sends `exit` and sets a busy flag at +0x38;
  - its message handler 0x582D20 clears the flag on a `complete` message.
  [I] loading is event-driven. The FE keeps ticking while the coordinator's load states run.
- [V] The string `FileStreamThreadHighPriorityHack` is registered by FUN_004EFE40, beside
  `raceEntry`, `raceExit`, `raceRestart`, `vehicle_load_request` and `[fe_update]`. The import
  table has `CreateThread` and `SetThreadPriority`. [I] file streaming runs on its own thread
  and gets high priority while loading. The race load does not block the renderer.
- Registrars and class names [V]:

  | Class | Name string |
  |---|---|
  | `ScreenLoadingStats` | 0xCD61F4 |
  | `StateLoadingScreenSelect` | 0xCDDDEC |
  | `StateLoading` | 0xCDDD4C |
  | `StateTriggerLoadingSpinner` | 0xCD71D0 (vtable 0xCC6EA0) |
  | `ScreenUnloadRace` | 0xCD71BC |
  | `StateRaceLoadCoordinator` | 0xCDDD10 |

### First Career entry

- [V] Main's `career` link enters `StateIsFirstCareerRace`. Its factory `0x5A8C10`
  installs vtable `0xCD8BBC`; the handler `0x57B660` calls `0x4C7250`, which reads
  the profile value `done_first_career_race`. A missing or zero value takes `yes`
  to `leave_to_career_race`. A nonzero value takes `no` to `has_saved_event`,
  whose `no` branch enters `career_entry`.
- [V] The native setter `0x4C72C0` stores 1 in `done_first_career_race`.
  [O] Founding an own team through the native wallet routine alone did not set
  that value on the isolated Rookie profile: selecting GRID World still launched
  the intro race (`current=1 previous=0`, `stats`).

### Driver-offer entry and return

- [O] With the first-race gate completed, the Hudson Tech offer (Quikshift DC
  Challenge, Washington Park Circuit, Chevrolet Lacetti) goes from offer list
  to event details, then Race Options. `Go to Race` selected `current=1 previous=0`
  and `stats`. The visible card was **Driver Offers — 0 Completed — Earnings: $0**,
  followed by the exterior race introduction and player reveal.
- [O] Retire → Race Results → Continue selected `current=0 previous=1` and `stats`.
  The spinner led to **Offer Update** (failed payment, failed bonus, total $0),
  then **Bank Account** on the next Continue. These observations are from a
  disposable profile seeded with the native team-founding and first-race routines;
  they do not establish the selector behavior of an own-team event.

### Own-team event: first entry, next round and final return

- [O] The Lucas Oil Bay Bridge Trophy card under ARL Rookie Badge lists two
  races and accepts the starter Mustang Boss 302. From the garage Race Options,
  `Go to Race` selected `current=1 previous=0 → stats`. The loading world showed
  **Event History** (1 entered, 0 finished), then **Favourite Discipline**
  (Pro Muscle, 1 race), followed by the San Francisco race introduction.
- [O] In round one, the Retire dialog distinguishes **Retire from Race** from
  **Retire from Event**. Choosing the former and confirming produced a DNF
  worth zero points and left the event active. Results → Continue selected
  `current=1 previous=1 → standings`: Event Standings Drivers → Teams → round
  two, in the same process, with no garage. Standings include the retired player.
- [O] The final round's Retire dialog offered only **Retire from Race**.
  Results → Continue selected `current=0 previous=1 → standings`: cumulative
  Drivers → Teams → Bank Account (total $0) → GRID World garage. Both rounds
  used confirmed race retirement; a normally finished classification and the
  separate **Retire from Event** branch were not exercised in this capture.
- [D] The alternate pause choice goes through `retire_event_confirm` to
  `StateRetireEvent::enter` (`0x58DE30`). It calls the Career dispatcher
  `0x67B910` with its first argument set to 1 (the normal end-of-event
  caller passes 0), then clears the runtime event's active byte through
  `0x65D0D0`. The ordinary payout routine's flag branch at `0x677A53`
  bypasses placement rewards and rejoins the sponsor and flashback totals.
- [D] The native Results points column writes `0` at `0x540452` when
  the result is not finished (`0x4E1930` reads the row's `+0x11`) and
  the discipline is not Stock Car (`0x4C88A7` returns discipline value 2).
  Championship scoring is separate: the fold at `0x6702A5` counts an
  unfinished row only in a derby (format index 1) and in a knockout, whose
  class `0xCE93F0` answers yes at its virtual `+0x7C`; the ordinary class
  `0xCE9320` answers no [V, recorded for a drift battle, a derby and a
  Drift GP]. The fold reads a raw points-table index; the ordinary payout at
  `0x677B18` checks the accumulated race count. [O] In Bay Bridge Trophy,
  both DNF rows held index `0x0B`, but neither entered the scoring branch.
  The player stayed in the final standings at zero points with zero
  counted races and $0 in Bank Account. DRIG's ordinary circuit standings
  keep such rows without adding points or counting the round, so an earlier
  finish still contributes and an all-DNF entry has no placement reward.

### The reputation page after an event

`ScreenReputationReward` (`c_exit_rep_reward`) is the last page over the loading world, after the
standings, the Hall of Fame and the sponsors and before the bank [V, recorded 27 December 2026]. Its
panel is `screen/race_licence` below `loading_root`; its camera is the panel's own,
`camera=race_licence`, lit by the `loading` group's zone 3 (`l_zone_rewards`) [D].

| Seconds | What happens [D 0x520000, 0x521050, 0x537740, 0x52F740 unless marked] |
| --- | --- |
| 0 | `enter` (0.7 s: the bars fly in, a whoosh and the shake `rep_point_vibrate`), `fade_in` of the number, `initial_cam_pan` (7 s) |
| 0.5 | `initial_pause` is over: `N_digit_lines` (0.6 s) draws the line from the orb to the event's bar; `_itl` with the lines to the total for a region without licences (0x4CAF50) |
| 1.1 | The count: 2.5 s below 1,000 points, 3.5 s below 10,000, else 4.5 s, in the big number, the region's bar and the total; the orb empties in the same time |
| the end | `N_digit_lines_off`; the number stays with all its digits (`00000`); Select opens Race Licence, the second part |

Select during the count ends it at once (`empty_anim_uber_fast`), but not while a licence is being won.

**Towards a licence** the count does more (0x520BB0) [D]. The bar trembles above 0.95 of its limit
(`jitter`: an `FEEVENTPLAYTOFRAC`, whose frame is `min` + (`max` − `min`) × (1 − share) / 0.05, here
from 3.33 to 6.67 at the limit). If these points win the licence, time slows down: with
f = (1 − share) / (1 − start) and the starts 0.954 (Pro), 0.98 (Expert) and 0.994 (International, by
the total), the page runs at the speed f once f is below 0.1. The least speed is 0.4 below 1,000
points, 0.08 below 10,000 and 0.001 above. At the limit:

- The count stops, the bar's 56 fragments fly (`explode_usa`, `_eur`, `_jpn`; the total has its own 17),
  12 pieces of dust glow over the bar (`fe3d_particle`: added light), the licence's name slides in,
  stays and leaves (`new_licence_text_on`, 1.6 s) and the
  camera shakes (`licence_box_explode`).
- All of it runs at a tenth of the speed until `explode_timer` (0.66 s) is over: 6.6 s for the player.
- In the same frame the guide announces the licence (0x537740 calls 0x5209B0 right after it starts the
  burst; F2108): `New_licence_euro_b` and `_euro_a`, `New_licence_arl_pro` and `_arl_national`,
  `New_licence_super_two` and `_super_one`, or `New_licence_international`. The recordings last 5 to 9 s
  and run at normal speed.
- Then the speed is normal again (0x521630) and the rest of the points runs on; only after that does
  Select work.

The recording of the Pro licence of Europe (18,000 points from 79,500) agrees: 441 points left one
second after the first picture, 62 at 2.5 s, 14 at 4 s, 2 at 6 s, the burst before 7 s. The port's count is
within 11 points of it from the first second on (`career::reputation`, tested).

**Port.** `career_reputation` draws the panel on the glyph rig it shares with the podium (`fe_graft`)
and runs this course; the numbers come from `grid_tools::career::reputation`. The loading screen pays
the event on a copy of the career for them, and the career screen then leaves its text page out. The
text page stays for a driver offer, whose own update comes before it (row 781), on Android, and
when the panel cannot be read. The loading screen has the guide's voice only
for a won licence; the guide's other two lines for this page (`speech_little_rep_remains`,
`speech_license_unlocks`, in the original just before it opens) are spoken with the next page
(row 927). `GRID_CAREER_RETURN=1` with `--career` opens the pages of a result
that waits in the data folder.

**Race Licence, the second part** [D 0x5382A2, 0x52F740, 0x5303E0, 0x521460, 0x5207F0; V, recorded 29
December 2026]. Select after the count always leads here, with or without a new licence: in the recorded runs the
page took two Enters after ordinary events too.

| Seconds | What happens |
| --- | --- |
| 0 | The orb, the number and the bars' texts fade out; `race_licence_transform` and `cam_transform`, or their `_no_global` forms (0.5 s), with `new_license_cam_move`. The cue `expand_boxes` opens the bars into frames (`transform`) |
| 0.5 | `cam_transform_complete`: `licence_cam_pan` (4 s). With a new licence its card comes into sight (`region_licence_reveal_0` or `global_licence_reveal`) with `new_license_insert` |
| 1.4 | `reveal_complete`: the card goes into its box in 0.3 s (`generic_reward_item_in`, a magnet to `licence_trans`), braking at the end |
| 1.6 | `vibrate`: the camera shakes (`new_licence_shake_pro`, `_expert`, `_global`) and dust in the region's colour flashes over a region's card |
| Select | `exit_license` (0.4 s) with `new_license_disappear`, then the bank |

- The boxes are `rb_0` to `rb_8`: United States, Europe and Japan, each with Expert, Pro and rookie from the
  top. The box `g` with the International licence is there once a region's rank is International.
- A box shows the card `licence_logos_<arl|euro|jspeed>_<3 − rank>`, or the points of its licence in grey. The new
  licence's box shows its points until the card is there.
- The page's camera looks almost straight down and stands still: three recorded runs keep it within 0.2 degrees
  for 6 s [V]. So the loading world's camera noise does not reach a page's own camera; how the original keeps it
  off is not traced [I].
- `fill_rep_box` and `empty_anim_*` are `FEEVENTPLAYTOFRAC`s from 0 to their `max`, 3.33 and 6.67; their `frame` is the middle [D].
- Only the licence after the region's rank fills its box with colour, by the share of the way from the licence
  before; the International one fills by the total.

**The points in a box** are there twice: grey (`points_grey`), and over them in the region's colour (`points_eur`,
`rep_icon_eur`, layer 17) behind a mask (`replay_mask`, layer 16) that covers the box from its top down to where the fill
begins [D]. The port cuts the coloured set at that height instead (`fe_graft::cut`). In the recording LI the International
box is full once its licence is won, and its `1,000,000` light, until the card covers it 1.5 s after Select [V].

**Open.** The post effect `fe_rep_explosion` (0.1 s in, 0.5 s out) is missing (row 926): in LI the whole picture is brighter while the pieces fly.

## 4. Open

- Which fact is shown (random, rotating, eligibility by profile data) and how many per load.
- Whether loading has a minimum overall display time. The only minimum found is per stat
  (`on_time minimum` 0.8 s).
- Lengths of the glyph clips: `overlay_fade_*`, `loading_stat_in`, `loading_N_in`,
  `load_cam` path. They are in the PSSG animation data and were not decoded.
- What the game modes at game+0xBA0 mean, and what the predicate at game+0xA0 tests.
- When the spinner shows on the way into a race. `start_loading_spinner` was only seen on the
  unload path.

## 5. Port state machine (AUTHORED)

`grid-app --menu` on the desktop (`launchers/Play GRID.cmd`) runs the event menu, the loading screen and
the race in one process and one window (`crates/grid-app/src/front_end_host.rs`, F-entry
"One-window front end").

```
Starting ─▶ Loading ─▶ Menu ──Continue──▶ Loading ──ready, ≥0.8 s──▶ Race
              ▲                                                       │  ▲
              └──────────── Back to menu (results / pause Exit) ◀─────┘  └─ Restart (in place)
```

**Why a host app.** winit allows one event loop per process, and the race set-up is one long
function (`race_app` in main.rs) that builds a whole Bevy app. Rather than turn the set-up into
staged systems inside one world, every screen stays its own Bevy app, and a small host app owns
the window:

- **Host** (outer app): the window, the event loop and the `FrontEnd` state
  (`Starting, Menu, Loading, Race`), for the main-menu shell to build on. Its plugins are only
  the window, winit, input, the gamepad backend, time, task pools, log, states and the assets the
  cursor needs: no renderer and no audio (a renderer without a GPU backend logs errors).
- **Screens** (inner apps): the event menu (`event_menu::screen_app`), the loading screen
  (`loading_screen::app`) and the race (`race_app`), built with `hosted()` plugins (no winit, no
  log subscriber). Each is built on a background thread, `front-end-build`, up to its plugins'
  `finish`: plugins built, render device made, assets queued.
- **Main thread executor.** Bevy runs the systems that must stay on the main thread (those with
  `NonSendMarker`, such as `tick_global_task_pools` in `Last`) on `MainThreadExecutor`, which is
  the executor of the thread that created it and is ticked only there. Made on the build thread,
  it is never ticked, and the screen's first update waits for ever (observed: the loading screen
  attached and the host hung). So `attach` replaces it with the main thread's executor and only
  then runs the plugins' `cleanup`, which copies it into the render world and starts the render
  thread.
- **Attach:** the host gives the screen's primary window the outer window's raw handle; its
  renderer makes its own surface on the same OS window. Only one surface may exist per window,
  so the shown screen is dropped first. The menu and the race request their size (1280x800 and
  `[graphics]` width/height); the host applies it unless the user resized the window since the
  host last set it. The loading screen keeps the size.
- **Every frame:** the host forwards the window's input and window messages with the window
  entity remapped, copies size, scale factor, focus and cursor to the screen, runs the screen's
  `update()`, and copies its title back. When a left press follows a cursor move in the same
  batch, the inner window uses the position at the press for that update. A subsequent move
  or exit from the window cannot redirect or erase the press. The next update follows the
  outer cursor again.
- **Gamepads:** the host has the process's one gamepad backend (`GilrsPlugin`); screens are built
  without it. Each gilrs instance starts a force-feedback thread that never ends (gilrs 0.11.2
  `ff/server.rs`: its loop ignores the closed channel), so a backend per screen left two threads
  and about 37 handles behind per race (thread census, F767). The host forwards each pad's
  connection, button and axis messages, raw and typed as `bevy_gilrs` writes them, with the pad
  as an entity of the screen's world; a screen attached while a pad is connected first gets its
  connection, as gilrs reports the pads present at start. Held buttons are not replayed, as at a
  gilrs start.
- **GPU devices:** one render device per kind of screen, `Gpu::Ui` (menu, loading screen) and
  `Gpu::Race`, made by the first screen of that kind and handed to the later ones
  (`RenderCreation::Manual`). The NVIDIA Vulkan driver (621.01, RTX 4070) leaves kernel objects
  behind for every device destroyed (2 mutants, 2 sections, a semaphore and a timer each, the
  rest of the ~35 handles per race; handle census, F767), so a device per screen grew without
  bound. Whenever the host drops a screen it waits on the kept devices (`reclaim_devices`): wgpu
  frees the resources of dropped apps only when their device is polled.
- **Leaving a screen** drops its whole app: world, entities, assets, GPU resources (the device
  stays), the audio output, its render thread. Nothing carries over between races. The pipeline
  warm-up (F726) runs inside each race app as before.
- **Exit codes** stay as in the multi-process supervisor: the menu ends with `MENU_GO` (20, build
  the race) or success (quit); the race with `BACK_TO_MENU` (21, build the menu) or any other
  code, which ends the process with that code. An exited screen stays on the window, frozen,
  until the loading screen replaces it. Closing the window sends the shown screen `AppExit` and
  one last update, so its exit systems run (camera save, force feedback stop).

**Loading screen.** On each change of screen the host builds the loading screen and the next
screen at the same time. The loading screen attaches as soon as it is ready; the next screen
attaches when it is ready and the loading screen has been up for 0.8 s (the stat panel's
`on_time minimum`, section 2), so a fast load does not flash. The loading screen fades up from
black over 0.5 s (`load_world_fade_up`), draws the 3D loading world (section 2, F784) and shows the `loading` string with the overlay's
load circle at the bottom right, where the leaving screen's overlay showed them (transition.rs,
F779). The `fact_*` panel also plays here (F821, F1032); its values are limited to counters
available in the career save. The fade to
black before leaving the menu or the race, and the race's fade in, are F756's overlay fade
(`transition.rs`, docs/SCREEN_FLOW.md): each screen app plays it itself, so the host shows
menu → black → loading screen → race fading in from black.

**Races started without the menu (F-entry "Race start in the one-window host").**
`front_end_host::hosts_race` decides. A desktop `--settings FILE` race (the
`launchers/Play GRID *.cmd` race launchers) and every Android race start open the host at
Loading → Race (`run_race`): the race is the first screen built, with the start's own
arguments, and the window and the event loop run while it builds. On Android this is the fix
for the start hang (F1020): GameActivity's `surfaceCreated` waits, without a timeout, until the
native side has taken the window, and a race built before its own event loop held that wait
for the whole load (about 7 s, MIUI `APP_SCOUT_HANG`). When a hosted desktop race leaves to the
menu, the host opens the menu with the launcher's menu flags (`launcher_menu_flags`), in the
same window. Not hosted: `--render`, `--headless`, `--help`, `--help-dev`, `--geometry-ray`,
`--menu-screen` and `--career-screen` runs, dev `--drive`/`--route` starts without
`--settings` on the desktop, `GRID_FRONT_END=processes`, and a race the older supervisor
starts (`GRID_HANDOFF_*` set). The hosted window opens at the player's window settings and
takes the race's `[graphics]` size when the race attaches.

On Android the menu opens in the host too (`hosts_menu`, F1025): the app's `--menu-screen`
start runs `front_end_host::run`, so the menu, Loading and the races it starts are apps the
host attaches in the one `MainActivity`, window and process, and Continue and Back to menu
switch them as on the desktop. Until F1025 the menu was its own activity start and Continue and
Back restarted the process through `RelaunchActivity` (F1019). `MainActivity` is `singleTask`,
so a second launcher start brings the running game forward instead of opening a second game
activity, which would block in the native library.

On Android the host reads no window settings (the window is the activity's surface; the host
follows its size and density, `android_display::follow`), has no gilrs backend (pads come
through `android_pad.rs`), and passes the native window on: Android drops it on suspend and
makes a new one on resume, bevy_winit removes and re-inserts the outer `RawHandleWrapper`, and
`follow_handle` removes and re-inserts the attached app's, so its renderer drops the old surface
before it makes the new one (`front_end version=1 event=window_handle present=..`).

### Race Day first

Owner priority (2026-12-09): finish the original standalone Race Day experience before
resuming Career-specific restoration. Work in this order:

1. Loading and menus: verify Main → Race Day → setup → loading and the return paths.
   Restore the observed loading facts and menu behaviour through the normal player entry.
2. Race starts: match the cameras, fades and lights in conventional and special disciplines.
3. Race finishes: match Results and replay transitions, including finish, retirement and return.
4. Garage: verify camera views, lighting and reflections across cars and garage variants.
5. Career: resume Event History, sponsor objectives and the other Career-specific screens once
   Race Day works end to end. Keep fixes used by both modes in the shared path.

Camera shake (Q21, backlog row 160) is assigned to a separate agent as of 2026-12-11.

**Main menu.** The desktop player start without flags (`run_main_menu`, F1091 leftover) and
`--career` (`run_career`) use the same host as Race Day, with Career as the home screen: the
career screen's garage zone 1 is the original's main menu (`g_main`: GRID World, Race Day,
Exit; the other links say "unavailable"), GRID World is zone 2. Race Day (`CAREER_RACE_DAY`,
23) attaches the event menu; under the main menu (`event_menu::UNDER_MAIN_MENU`) its Back
leaves with success at once, without Exit Game, and the host rebuilds the main menu. A
quick start (`--race`, `--track`) opens Race Day first, which takes it; its race returns to
Race Day. The main menu runs the in-app update's health report, daily check and question
(docs/UPDATES.md); a found update shows as a note and installs from Race Day's row.
`--menu` (launchers' leave-to-menu, loop smokes) and Android keep Race Day as home and the top
screen, whose Back asks Exit Game. `tools/career_loop_smoke.ps1` (default `-Entry menu`) starts
without flags and checks main menu → GRID World → race → rewards → quit.

**Menu subtitles [D].** The purchased PC `states.bin` declares five `subheader` text bindings
for `g_main` and four for `career_menu`. Expanding the corresponding roots in
`feNonPersistentDatabase.pssg` with `fePersistentDatabase.pssg` supplies six and four button
headers respectively, plus one title each, but no `text=subheader` in either expanded tree.
Other glyph roots do contain `text=subheader`; the shared `main_menu_button_root` focus
animation targets the header's translation and the menu material's colour/glow. These
resource observations do not establish whether the running PC menu presents the subtitle
through another path or leaves those bindings unused. The retained PC recording shows
Race Day highlighted at 27.000 s, with no subtitle even though that item has a binding;
the bottom strip shows only Select. This confirms that focus state, not the inner GRID
World screen. The port displays the bound headers and titles.

**Career.** The desktop `--career` entry uses the same host as Race Day, with
Career as the home screen. `CAREER_GO` (22) opens Loading then the race whose
profile was written by GRID World; `BACK_TO_MENU` (21) opens Loading then
rebuilds Career. The result is collected by the existing Career app on
construction. The outer window owns the size and fullscreen mode throughout.

Career race entry from the garage or an accepted Resume prompt opens the animated loading facts.
For eligible own-team points events, a direct next round presents the installed `leaderboards`
placements using the accepted classification: drivers, then teams, each with a 12-row viewport
and Select to continue. It then proceeds through facts into the race. Race exit adds the pending
classification to a read-only standings snapshot before Career consumes it; after the tables it does not repeat the driver list
in the rewards. Race Day, driver offers and head-to-heads skip the standings. A
Drift GP or touge event has them after its final only (CAREER_RESEARCH.md 17.3).

After the two tables follow, on both routes, the pages of §3 ("Loading standings extras"): the Hall of
Fame when this win ended the event and moved the player in its list, the sponsors' verdict on the last
race, and the same for the team mate when they raced. The career save counts the player's wins per event
(`event_win EVENT WINS`); older saves start at none, so the first win after an update counts as the first.
The sponsor pages use the authored gadgets, enter and exit events, reveal order and timing
(`results_art.rs`), and their dust, camera shake, sounds and running total (`sponsor_effects.rs`). What is
paid does not depend on the page. `career_loading page=` in the
log names each page.

What the tables show (`LoadingStandings::boards`, `results_art`) follows pictures of the original after
career races [M] and its sorts [D] (F2033):

- Every row has its own place, and places and points have two digits ("01", "00"), also at equal points.
- At equal points the player stands first and the others keep the order in which they first came in:
  0x66FF70 sorts with 0x4FDB10, which for up to 32 rows is the stable insertion sort 0x4F9CE0. Driver
  type 2 (+0x1C) is the player (0x649C60, 0x649E90, 0x585B20), 1 the hired team mate. The prize goes by
  the shared rank of 0x6478E0, not by the place on show.
- Teams: 0x4EC220 makes the rows in the drivers' order and sorts with 0x4FD9C0 / 0x4F8230: the player's
  team first at equal points, the others as their drivers stand.
- A flag before every driver's name; the player's is the globe (`image_flag_f_earth`).
- Every row has the bar of the cursor in its dark state (`deactivate`), the player's row the light one.
- The panel is as high as its rows. With more than twelve a scroll bar stands at the right edge, and the
  panel is `component/leaderboard_scroll`, else `component/leaderboard_noscroll`. The bar's
  length is the share of the rows in view, and a row moves it by its share of the track [I]: no picture
  shows an original table scrolled down.
- The title and table keep their middle: each missing row moves the title down by half a row. The hidden
  line above the title lifts nothing here, unlike on the results after a race.
- [M] The loading world's camera sways here in the original too: between six pictures of the tables the
  background moved by up to 36 pixels at 1920x1080, while the title stood still within 1. So the
  camera swings around its target, which is at the table.
- The pages wait for Select: its key and "Continue" stand at the lower left in the strip, and LOADING,
  PLEASE WAIT is not there.
- The bracket events have no tables: `competition_format.id` 4, 6 and 7 (Drift GP, Pro Touge, Midnight
  Touge), which the code numbers 3, 5 and 6 from 0 (0x4EF3B0).

Non-final ordinary events offer both **Retire from Race** and **Retire from
Event**. The first classifies the current round as a DNF, and Results Continue
accepts it before building the successor. The second tags the current event
and round for settlement and returns through Career without submitting a race
result. Career pays earned sponsor and flashback bonuses from collected races
without assigning a championship position. Results Exit still preserves the
unfinished round for Resume.

**Grid start.** Desktop Career and Race Day conventional grid races play the installed
`prerace` wait, `pause_root` camera pan and `startsequence` lead-in before decrementing the
route's own start-light timer (F1065). The HUD is hidden
until the pan's authored OSD time, the bars slide off as the driving camera takes over, and
the car remains on the grid with throttle-only input. Replay recording starts with the
lights. The camera event supplies positions and easing, 4 cm a unit; its last key is the live
rig. The lens is the driving view's from the start (F2042). A saved bumper view uses chase during
the pan; a saved `head-cam` now stays in the cockpit, bypasses the pan and waits for the
loading fade to finish before the full pre-light hold
(F1070). Conventional desktop Career races
first play the 2.4 s shipped `intro_reveal`, or the installed route variant, on
the grid/route basis described above (F1063).
`reveal_end` hands off to the `race_intro` dolly clock. The port uses the
frontmost eligible opponent (same class for a classed series), its live body
point for distance and the authored left/right receiver clip. On `start_look_at`
it captures the body point at the current eye-to-target radius and applies
the look blend. At the shipped `lock_camera_height` cue, the port saves
separate eye and target clearances from the resident track. The camera frame
follows the surface at both points before the look blend, leaving the dolly
clock on the authored glyph path (F1061).
The authored minimum hold and speed recovery lead into the
pan or saved head-cam, retaining the full light lead-in
(F1066). The rest of the original speech
selection, audio/zoom cues, extra pan request, and special start
variants remain open.
There is no change to offscreen/headless driving or the ordinary Race Day
branch, which skips the reveal.

**Special offline starts** (F1078).
The installed `c_pre` and `f_pre` graphs share the frame delay, head-cam
decision, optional pan and the non-immediate start-light timeline. They
choose different lead-ins:

| Discipline | Installed lead-in before the common hand-off |
|---|---|
| Career head-to-head | `race_intro_drift` over the player and the rival on the drift intro grid, with the line `Ravenwest_H2H`. |
| Drift Battle | Ordinary offline branch skips the intro; Career head-to-head can branch earlier to the drift scene. |
| Drift GP | `StateDriftGPPreResults` stages a separate pair on `grid_drift_intro` before `race_intro_drift`, then restores the standing grid. |
| Touge | Pro round 1 uses `race_intro_drift` over the occupied standing pair; Pro round 2 skips it. Midnight also uses `race_intro_drift`, with its own reveal selection. |
| Demolition Derby | Career uses `race_intro_dd`; Race Day skips the intro. |
| Le Mans 24 Hours | Career uses the ordinary grid reveal and Race Day skips it. Identify endurance by the event data, since Le Mans Series is a lap race. |

Pause Restart bypasses the intro selector. The port admits Race Day Drift
Battle and Derby to the common no-reveal start, with their own Results
paths. The [F1087 Windows checks](../log/F1087.md) covered Yokohama Docks
and both Detroit layouts, with exterior and saved head-cam, including
Pause Restart. The [timed Le Mans window checks](../log/F1367.md)
covered a 720-second clock and 312 Lights-to-Go ticks on the first start
and Pause Restart in both saved views.

**Drift-style camera starts.** The original's `0x5986F0` places
`C.drift_gp` from the two occupied grid records, the camera offsets in
`states.bin` and an upward ground ray. `0x5A1BD0` binds the eye and target
under `drift_gp_dolly.drift_gp_cam`. The PSSG reveal emits `reveal_end`,
then `0x59D4F0` starts `drift_intro`. The `end` cue arms the 1.1-second
pre-fade hold. `0x59D220` requests the exit once the hold has elapsed and
the cue subsystem is idle or has spent over 10 seconds busy (`0x57DFC0`).
`0x57DF40` waits for the transition to clear before reporting `complete`.
Both `complete` and `force_exit` join the two-frame delay, head-cam/pan
decision and start lights.

- **Drift GP:** `0x58B460` selects the displayed rival from the event;
  `0x5C54D0` uses the type-5 grid at subroute 0, with a standing fallback.
  The local player goes in slot 0 and the selected loaded rival in slot 1.
  `0x5BF7E0` restores the standing race grid at teardown. Of 92 shipped
  race grid packages, 84 have the dedicated pair and eight have a fallback
  with both slots. `0x913630` selects the smallest excess above the loaded
  field's maximum body width and length, or the largest group if none fits;
  shipped race packages have only one matching group for this request.
  Race Day uses the free-race field's last rival with its model and livery.
  Both cars use the shared wheel-contact placement for the intro. The
  stage gives the player a temporary rendered pose and keeps the rival
  outside the live solo field. The first handoff frame restores the
  player's standing-grid view and hides the staged rival. Pause Restart
  joins the common pan/head-cam countdown without staging the pair again.
  The [hosted checks](../log/F1385.md)
  cover the two-car Long Beach pool and eight-car Okutama pool, with both
  saved camera branches and a restart in each window. After the finish
  the port stages the same pair again for the `drift_results_sequence`
  scene after Stats, then opens Full Replay and the personal scoreboard.
  Retirement skips Stats. Both paths return to the garage on Continue
  ([discipline details](DISCIPLINES.md)).
- **Pro Touge:** `0x57AC40` routes the first round through intro audio and
  the drift PPS chain, then the drift scene. The second runs the common
  intro audio and an immediate overlay-off, then joins the usual handoff.
  The camera's first-round placement uses the standing pair, without
  Drift GP staging. Pro Touge's `0xF` discipline and index 0 select
  `drift_intro_reveal` even on Haruna; the `haruna_drift_intro_reveal`
  variant also needs the Midnight discipline or its direction index.
  The port uses this authored camera on the first start and the common
  pan/head-cam countdown on the reverse start and Pause Restart.
  See [Touge round and grid rules](TOUGE.md#7-pro-touge-f412) and the
  [verification](../log/F1366.md).
- **Midnight Touge:** Race Day resolves one direction before loading and
  stages the two entered drivers for the Midnight reveal. The player starts
  in slot 0 of that direction's standing grid. Only race time appears in
  the lap stack. An accepted run opens Stats, Full Replay and a single
  field table; retirement goes straight to the table. Continue returns
  to the garage without a reverse leg or combined scene.

**Kept outside the host:**

- A launcher race started by the older supervisor, or a dev start without `--settings`, runs
  in its own app as before. When such a race leaves to the menu, it starts `grid-app --menu` as
  a new process (docs/SCREEN_FLOW.md section 2.3), which runs the host. The host keeps the
  hand-off contract: with `GRID_HANDOFF_OUTER_READY` set, its window opens hidden at
  `GRID_WINDOW_AT`, shows after the shown screen's third update and then writes the race's
  ready marker (`front_end version=1 event=handoff_ready`), so the race exits with no desktop
  between them.
- `GRID_FRONT_END=processes` keeps the older supervisor: one process per screen
  (`event_menu::supervise`, EVENT_MENU.md "Processes").
- `--career-screen` and `GRID_FRONT_END=processes` keep the standalone career
  screen / process supervisor (`career_screen.rs`).
- Their windows follow the player's window preferences like the host's (backlog row 147):
  `settings::window_shape` turns `[video] window`/`resolution` and `--fullscreen`/`--windowed`/
  `--resolution` into the window mode and size (1280x800 when no size is set) for the host, the
  standalone `--career-screen` and `--menu-screen` windows and a race their supervisor starts
  (`--from-menu` outside the host; other developer races keep their `[graphics]` size). The
  supervisors and a launcher race's leave-to-menu pass the flags on (`settings::window_flags`).
  They stay as diagnostic paths: the process-per-screen fade and hand-off are what the
  launcher smokes compare the host against.
- Restart stays in place inside the race (PAUSE_MENU.md). Career "next race": since F1102, Continue on the Results of a
  non-final round submits it and loads the next round directly (Race → Loading → Race) through the
  desktop host loader or the process supervisor; the final round still returns through the garage.

**Diagnostics.** `GRID_MENU_LOOPS=N` with `GRID_MENU_AUTO=TICKS` (`tools/front_end_loops.ps1`):
each race ends at the tick limit and goes back to the menu. At each menu the host prints
`front_end_loops version=1 event=menu` with private MB, handles, threads and its entity count;
after N races (8 by default in the tool; the build gate runs it as `front-end-loops`) it prints
the verdict. The limits are AUTHORED: 48 MB and 40 handles of growth per race, measured from the
middle menu to the last, because the first races fill process-wide caches and the kept devices'
allocators (F767: 1.47 to 1.79 GB over races 1-6, then 1.74 to 1.91 GB up to race 12); the thread
count may not exceed the middle menu's by more than two (a pool or driver thread may still be
ending). The host's entity count must not change, and at least five menus must be sampled. The sample line also names the threads by count (`names=`), which is how the gilrs
threads were found, and counts the process's handles by kernel object type (`handle_types=`,
Windows only), which is how the per-device driver residue was found.
