# GRID World 3D scene (the garage) and the livery 3D preview

Static analysis from the master Ghidra project and the game files (F809, F1031); there was no live run. The port draws the livery carousel in original art, but the career pages are still text lists (CAREER_SCREEN.md).

This doc covers what draws behind the GRID World menus and the livery designer, and what the port needs to draw it. Tags: [V] verified in code, [O] observed in the files, [I] interpretation.

## The scene is a front-end track

- [O] There are three garage worlds, `tracks/frontend/garage_01`, `garage_02` and `garage_03`. Each is a track folder with the usual track files: land.pssg, objects.pssg, objectstextures.pssg, objecttypes.pssg, sky.pssg, trees.pssg, tracksplit.pssg, patchup_ot.pssg, lighting.xml, intro_sequence.xml, effects.xml, cloth.xml and the others.
- [O] Their routes have no race progress or AI data. There is no progress_track.xml, no ai_track.xml / ai_vehicle_track.xml, no routesplit.pssg, no boundarylines.cqtc and no replay_camera_config.xml in the surveyed source sets. Each route has grids.pssg, objects.ens, ornaments.bin, ornament_attributes.xml, crowd_standing.bin and clothFile.bin.
   - [O, F1033] The current Steam installation contains `track.jpk` and `track.vis` for all five routes: garage_01 0/1, garage_02 0, garage_03 0/1. This supersedes F809's file-list observation about garage_01 route 0. None of the five has progress_track.xml or ai_track.xml.
   - [O, F1055] All five layouts are `track_model` rows in the base database (`frontend`, `garage_0N`): route 0 models 44/94/95 for garages 01/02/03; route 1 models 119/120 for garages 01/03. All have zero race length and no night/time-of-day flags. Which state requests each variant is still open.
- [O, F1033] Each `grids.pssg` has the standing-grid group `grid_start_standing_0`. Garage 01 has `slot_00`; garages 02/03 have `slot_00` and `slot_01`. The group translations differ by garage, and the two routes of the same garage have byte-identical grid files. The shared `grid-formats::grid` reader already accepts their RENDERNODE slots. Which slot is filled for the player, teammate and livery preview remains to be verified.
- [O] Each intro_sequence.xml has a `point2point` "approach" timeline. It uses `approachCam`, 2.5 s with a 1.5 s select, a linear transition in direction −x, FOV 60 and a bezier path. In garage_01 the path ends near (801.4, 463.2, −321.8).
- [V] The world for garage N loads in 0x4CD100 (it switches on the "garage on" byte +0x6D):
  - It formats `garage_%02d` from the message's garage number and passes it with `"garage"` and scale `0.01` to 0x4A7B70.
  - It runs 0x4CC8E0.
  - It sets the front-end mode +0xD4→+4 to 1 and the +0x1C8→+0xDD8 mode to 2.
  - It turns the MipVis cameras "Main Cam Near" and "Main Cam Far" off and "Main Cam FE" on.
  - Off reverses all of this (`garage`, mode 2/0, Near/Far on, FE off).
  - [V, F1055] 0x4A7B70 opens a named FE instance; its initializer `init_fe_world_instance` (0x4A0A70) writes the scale onto all three diagonal entries of the `feWRN` root transform. It leaves translation at zero. This places FE asset coordinates into track-world units using a uniform 1:100 root scale. The instance is separate from loading the track meshes, and `_open` is sent after it is created.
- [V] 0x4CCD80 loads the garage bundle `frontend/b_garage_%02d.pssg` once, when its flags allow it (+4/+5/+6 clear, +7 set), and then clears +7.
  - [O] The three bundles are the same size (999,645 bytes). Each holds the CUBEMAPTEXTUREs `ref_garage_sharp.dds` (DXT1 512) and `ref_garage_soft.dds` (DXT1 256).
  - [O] The generic `frontend/b_garage.pssg` is 28.9 MB with 1100 textures: the 52 livery pattern pictures `liv_pattern_pattern_N` (docs/LIVERY_CAROUSEL.md) and the `car_free_race_*` pictures among them; the rest is not surveyed.
- [V] 0x4CC8E0 checks `targetzone_01..99` for `magnets` and populates the corresponding magnet lists with matching items from `dynamic_screen_list`. It checks the raw item name and the garage-specific name from 0x477940.
- [V] The reflection cube follows a mode in 0x4DCFA0 (called from 0x4E30C0 and the message handler 0x4ED780):
  - 1: the garage's `ref_garage_sharp.dds` and `ref_garage_soft.dds`.
  - 2: one texture from +0x1CC→+0x138.
  - 3: the TrackManagerPlugin's environment map (+0x164 → +0x3F20).
  - any other value: the default (+0x1E4 → +0xC).
  - Both reflection slots +0x1DC and +0x1E0 are set by 0x487680.
- [O] How many garages are open: 1 at first, 2 after the first licence, 3 after the fourth (0x4DA640, `career::state::garages`, already in the port).
- [O] The flow.xml loader states are garage_prepare, garage_load_coordinator, garage_load_audio, garage_load_cars, garage_load_track, garage_load_patch_up and garage_wait_for_load (FRONT_END_FLOW.md).
- [V, F1033] `enter_garage_prepare` (0x58EFB0, `StateGaragePrepare` vtable 0xCD8560) sends one request to `non_persistent_database` (`LoadGarageSpecificNonPersistentDatabase`) and one to `non_persistent_bundle` (`LoadGarageGenericNonPersistentDatabase`); the garage selector is carried in the message. `pick_garage_load_step` (0x582A70, `StateGarageLoadCoordinator` vtable 0xCDB270) waits while the load owner reports busy, then consumes pending flags in order: optional download, audio, cars, track, a second audio stage, patch-up, and finally `wait_for_load`. This separates front-end database loading from track/cars rather than treating the garage PSSG as a race route.
- [V, F1055] Before the garage-number lookup, the prepare path runs `select_garage_prepare_phase` (0x4DA570), which can return 1–5, and conditionally updates the mode with `set_garage_prepare_phase_if_allowed` (0x62A690). No link from that separate field to a physical track-model ID has been established.
- [O] fe_paramcontrol.xml has a lighting group for each garage (`garage_01` from line 2, `garage_02` from 226, `garage_03` from 449). hud's fe3d `Lights::read` reads these groups.

## Navigation and camera dispatch (F1031)

- [O] `system/states.bin` defines 16 `StateGarageZone` IDs. `system/flow.bin` refers to 14 of them at 34 nodes. Flow nodes refer to the ID (e.g. `g_zone_career`), not to the class name. The ten destinations are Main 1, Career 2, Multiplayer 3, Options 4, Extras 5, Car Select 6, Le Mans 8, Podium 21, Liveries 22 and Cars 23. The entries for the same destination can differ: the forced career/livery/podium states declare `instant=true`, `g_zone_carselect_s` declares `smooth=true`, and some states set `thumbTweakInZone=false`.
- [O, F1033] Regular career destinations are siblings under `menus_career_presence_msg` in `flow.bin`; the livery and sponsor editors both have nested transitions back to zone 2, and the introductory presentations use the forced states. A zone therefore belongs to a branch of the flow; opening a child menu does not by itself imply a camera move.
- [O, F1055] PC Main (`g_main`, in `root_zone_main`) uses `menu_6_button`; its Career action goes through the first-race and saved-event decisions. `career_menu` uses `menu_4_button` and sends Back to `g_main`. In `persistentdatacommon.xml` both glyphs have their own placement but an empty camera suffix. Returning from a Career child screen to `career_menu` can stay within zone 2.
- [O] `feNonPersistentDatabase.pssg` and `fe_DLC_0.pssg` both contain static `camera=zone_NN` and `target=zone_NN` identifiers and `enter_NN`/`exit_NN` names for all ten zones. Both also contain eight directed-pair camera names of the form `camera=zone_AA-BB`: 01–02/03/04/05/21 and 02–21/22/23. This is a name census only: it does not establish run direction, reversal, or the fallback when an authored animation is missing. In the PSSGs, the camera/target names contain `=`; the runtime component paths below use `camerazone_`/`targetzone_`. Their binding still needs to be traced.
- [V] `find_garage_zone_manager` (0x4CE080) checks whether the named manager exists. Its current zone is the integer at +8. The assembly around 0x58158B compares the destination with this value, skips the dispatch if equal, and otherwise updates the value and sends `enter_NN` on `G`.
- [V] `register_garage_zone_factory` (0x5AFDC0) registers `create_garage_zone_state` (0x5AD6B0), which allocates 0x48 bytes and calls `init_garage_zone_state` (0x58F070). The constructor installs `garage_zone_state_vtable` (0xCDC4F8). Its parser `read_garage_zone_state` (0x581DD0) reads `zone` at +0x38, `instant` at +0x44, `smooth` at +0x45 and `thumbTweakInZone` at +0x46. Defaults are −1, false, false and true.
- [V] `enter_garage_zone_state` (0x586CF0) attaches a garage listener, reads the previous zone, writes the destination immediately, clears the pending flag and sets the countdown at +0x3C to 10. Only a changed destination calls `dispatch_garage_zone_transition` (0x589390). If `smooth` is set and the previous zone is nonnegative, the latter sends `zone_AA_BB_s`; otherwise it delegates to 0x586E70. `handle_garage_zone_message` (0x586DC0) consumes `complete` only when pending; its callback `finish_garage_zone_transition` (0x581E30) clears pending. `tick_garage_zone_transition` (0x57FC60) also clears pending once its float countdown goes below zero. A separate destination-number message calls `enable_garage_thumb_tweak` (0x581E40), where the thumb-tweak flag gates a camera-control message.
- [V] `dispatch_normal_garage_zone_event` (0x586E70) sends `enter_BB` for a negative previous zone and `zone_AA_BB` otherwise. Neither this function nor 0x589390 reads `instant`; the consumer of that flag remains open. [O] The raw base nonpersistent package contains 45 pair-event names, including both `zone_01_02` and `zone_02_01` and one `_s` form, `zone_21_06_s`. This is a separate namespace from the eight camera names; an event may exist without a dedicated camera of the same pair name.
- [O, F1032] The nonpersistent and DLC packages contain a `setcamera` cue and a 1 s `FEPLAYTOTRIGGERS` step for `zone_01_02` (key 0 → 1), `zone_02_01` (1 → 0) and `zone_21_06_s` (0 → 1). Each sampled chain sends `complete` before its timed step and `zone_transition_complete` afterwards. Resolve the event in the active component/package: the persistent package also defines these names with different chains.
- [O, F1032] The nonpersistent `FEEVENTATTRIBUTE` payloads select `camera=zone_01-02`, `style=zone`, `reset=true` in **both** Main/Career directions. The smooth `zone_21_06_s` selects `zone_06`, `zonesmooth`, `reset=false`. The overlay-only `zone_02_03` uses a 0.5 s `fade_to_black_quick` cue before `setcamera(zone_03, instant)` and a `fade_to_clear_quick` cue at the end. The cue's `style=instant` and the state's XML `instant` field are separate inputs; their runtime relationship is unverified.
- [V, F1032] The camera manager registers `handle_fe_setcamera` (0x494EB0) under `setcamera` in 0x4AEF00. The callback resets via its virtual method only when `reset` is `true`; it looks up `camera%s` and `target%s` by name below the cue's source (recursive `find_fe_child_by_name` (0x4807B0)), then calls `queue_fe_camera_target` (0x494D80) with both nodes and `style`. The queue requires a camera of the expected type and a nonnull target. `FeRender_Setup` registers 0x4C6DB0 for `overlay`; that receiver handles `moveto=on/off/fullyoff` and dispatches the `fade` event on `overlay_fade` separately.
- [O, F1032] `frontend/persistentdatarender.xml` defines a `<camera>` style clock separately from the event clock: `zone` `{0.5}`, `zonesmooth` `{1.0}`, and `instant` `0`. [V] `read_fe_camera_duration` (0x47F0A0) sets the in tangent to zero for a leading `{` and the out tangent to zero for a trailing `}`; each defaults to one. `update_fe_camera_blend` (0x48F400) samples active camera poses, advances each of up to eight queued blends, commits a zero-duration or finished blend directly, and otherwise applies the same cubic as the event player. `blend_fe_camera_pose` (0x471E70) mixes vector and scalar pose fields. [D] If the clocks start together, at 0.25 s the forward/reverse pair is at key 0.296875/0.703125, while the `zone` blend weight is 0.5. The style blend completes at 0.5 s; authored key playback still has 0.5 s left.
- [V, F1033] For timing a compound event, 0x4855F0 sums a positive duration override on each child, asks the child's duration callback at +0x28 when its override is zero, and adds zero for a negative override. For `FEPLAYTOTRIGGERS`, `measure_fe_play_to_span` (0x4787A0) updates the working frame to the target and returns the absolute span. The update at 0x485790 delegates zero override to the step's virtual runner and drains a negative override with a maximum-float budget. With a positive override it advances the child by the difference in eased budgets at the two times and preserves excess time for the next command.
- [O, F1055] The shared PSSG sampler reads attributes and nested clocks. The installed base and DLC tests verify the two Main/Career directions, the smooth path and the overlay-only switch. The sampler returns the key and reached cues; attaching them to a live garage camera and its separate style clock is open.
- [O, F1055] Both packages link each `garage_0N_root` through `USERDATA.object` to a `NEANIMSET` and then through `NEANIMATIONREF.animation` to that garage's animation. For garages 01/02/03 the base animation IDs are `Anim`, `Anim!265`, `Anim!266`; DLC uses `Anim!0`, `Anim!1`, `Anim!2`. All six source banks contain the same Main/Career pair cues. Each bank has camera translation, FOV and look-at channels and target translation/rotation channels for the pair; bind by following the root references and resolving names within the active subtree, rather than choosing an animation by global order.
- [O, F1055] For all three garage roots in both packages, `zone_01-02` key 0 matches the static `zone_01` camera/target positions and FOV, and key 1 matches `zone_02`. This was checked in the PSSG root's coordinate space, before the runtime's 1:100 placement transform.
- [V] `save_garage_zone` (0x580D00) copies the current zone into the state at +0x98. `restore_garage_zone` (0x580E20) restores a nonnegative saved zone when +0x9D is set and sends `enter_NN` on `G`. A separate garage-exit path at 0x59FAB0 sends `exit_NN` for a positive current zone.
- [V] The shared screen hooks at 0x5105B0 and 0x5106C0 use `attach_garage_screen` (0x4CF220) and `detach_garage_screen` (0x4CF2B0). Attach names the screen slot `l0` or `l1`, emits a message on `G.targetzone_NN.m{0,1}.<screen component>`, returns the zone and slot for teardown, and toggles the slot. Detach uses the saved zone and slot, even if the manager's current zone changed.
- [V, F1055] `set_garage_screen_camera` (0x510630) resolves the `camera` suffix from `screen_placement` using the active screen's glyph (0x477A60), then calls `send_garage_camera_target` (0x4CF310). Its `SetCamera` message (vtable 0xCC0F8C) carries `G.camerazone_NN<suffix>`, `G.targetzone_NN<suffix>` and the blend style. The 0x510690 and 0x5123A0 callers pass `subzone`; 0x510FC0 passes `zone`. This screen-specific camera request is distinct from a zone-event dispatch: changing the screen can change the camera suffix even while the zone remains the same. The `SetCamera` message receiver is still open.

## Remaining code references

| String | String VA | Referenced at |
|---|---|---|
| `GarageLocationManager` | 0xCC34F8 | 0xC6E720 |
| `garage_zone_manager` | 0xCC1350 | 0x5882F7, 0x58EE83, 0x5AD4D0 |
| `StateEditGarageCarLivery` | 0xCDD720 | 0xC734B0, 0xC734D0 (registrars) |
| `StateGarageZone` | 0xCDD9D4 | 0xC73BD0, 0xC73BF0 (registrars) |
| `pregarage` | 0xCC1D0C | 0x4D75E0 |

- [V] `RenderGarageWorld` (0xCD7A1C) is a message class, not a renderer:
  - 0x5A30E0 returns its name;
  - its constructor 0x5A3020 sets vtable 0xCD7970 and copies four 16-byte rows from its argument (+0x10..+0x4F).
  - The pre-race info screens send it: 0x58C150, 0x5986F0, 0x5991C0 and 0x59C550 (`C.pre_race_info_%d`, the drift GP page).
  - At 0x5991C0 the first row is a position scaled by 100 with w = 1.
  - [I] It places something in the garage world (the event's car or a marker) for a 2D panel; its receiver is not found yet.

## The livery designer's 3D preview

- [O] `livery_editor_root` in `frontend/feNonPersistentDatabase.pssg` has no car. It holds `rotation` → `pitch` → `component/livery_carousel_pills` and `component/livery_carousel_main`:
  - the pills are `colour_pills`, `pattern_pills` and `number_pills`, with t = (0, −14.441, 0);
  - main is `main`.
  - The garage_01/02/03_root nodes in the same database are empty (bounds 0).
- [O] The pills' materials are fe3d effects (hud's `fe3d` module: GENERIC, GD, GPD, I, GMPD). The pills, their ring and their colours are in docs/LIVERY_CAROUSEL.md; the port draws them since F816, without this garage scene behind them.
- [I] The car that shows the livery is the garage world's car at `grid_start_standing_0`. It is seen through the garage zone camera of StateEditGarageCarLivery, not through a model in the front-end database.

## What the port needs

These steps are shared by all three garages and every car:

1. A scene-only route. The race pipeline opens race files unconditionally: routesplit.pssg is already optional (main.rs), while progress_track.xml, the AI files and track.jpk are not.
   - Observed: `grid-app --route tracks/frontend/garage_02/route_0 --render …` stops with "The system cannot find the file specified" (local/livery-3d/garage-probe/run2.log; the same for garage_01).
   - Needed: a loader for land/objects/sky/lighting with the cars at the original standing-grid slots and no race systems.
2. The garage cameras: the intro approach spline and the zone cameras. Wire the shared `grid-formats::osd` event sampler to the independent camera style blend. The consumer of the state's `instant` flag remains open. Check both directions of an authored pair, a pair with no dedicated camera, and same-zone screen replacement in the window.
3. The front-end look: fe_paramcontrol `garage_0N` lights and the `ref_garage_*` cubes (mode 1) through hud's fe3d module. Do not make a second copy of its shaders.
4. The career screen draws the menus over that scene instead of over its plain background. The livery pages then also show the car with the edited livery (the livery textures are F799's).

The garage renderer and screen bindings are still open. Record matched before/after images once the scene can be viewed.
