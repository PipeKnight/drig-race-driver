# GRID World 3D scene (the garage) and the livery 3D preview

Static analysis from the master Ghidra project and the game files (F809, F1031); there was no live run. The port draws the livery carousel in original art, but the career pages are still text lists (CAREER_SCREEN.md).

This doc covers what draws behind the GRID World menus and the livery designer, and what the port needs to draw it. Tags: [V] verified in code, [O] observed in the files, [I] interpretation.

## The scene is a front-end track

- [O] There are three garage worlds, `tracks/frontend/garage_01`, `garage_02` and `garage_03`. Each is a track folder with the usual track files: land.pssg, objects.pssg, objectstextures.pssg, objecttypes.pssg, sky.pssg, trees.pssg, tracksplit.pssg, patchup_ot.pssg, lighting.xml, intro_sequence.xml, effects.xml, cloth.xml and the others.
- [O] Their routes have no race progress or AI data. There is no progress_track.xml, no ai_track.xml / ai_vehicle_track.xml, no routesplit.pssg, no boundarylines.cqtc and no replay_camera_config.xml in the surveyed source sets. Each route has grids.pssg, objects.ens, ornaments.bin, ornament_attributes.xml, crowd_standing.bin and clothFile.bin.
   - [O, F1033] The current Steam installation contains `track.jpk` and `track.vis` for all five routes: garage_01 0/1, garage_02 0, garage_03 0/1. This supersedes F809's file-list observation about garage_01 route 0. None of the five has progress_track.xml or ai_track.xml.
   - [O, F1055] All five layouts are `track_model` rows in the base database (`frontend`, `garage_0N`): route 0 models 44/94/95 for garages 01/02/03; route 1 models 119/120 for garages 01/03. All have zero race length and no night/time-of-day flags. Which state requests each variant is still open.
   - [V, F1056] `prepare_garage_track` (0x660600) walks `event_track_pool` rows of the garage event and selects `order_index == get_garage_prepare_phase() - 1`. The getter (0x468E80) returns the normal phase or a separate override at +0x4C if +0x58 is set. Event 65 (`garage`), tier 18 (`garage_tier`), career 2 (`garage_career`) has order 0–4 for model IDs 44, 119, 94, 95, 120 respectively. Resolve the row by order, not file or row order.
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
- [V, F1055/F1056] Before the garage-number lookup, the prepare path runs `select_garage_prepare_phase` (0x4DA570), which returns 1–5, and conditionally updates the mode with `set_garage_prepare_phase_if_allowed` (0x62A690). These are layout phases: the event pool can choose a different route in the same physical garage.
- [V] The normal phase selection uses the same profile licence countdown as `Career::licence_countdown`. `has_third_garage_licences` (0x4DA510) tests countdown < 4; in that branch phase is 4 or 5 according to whether total reputation reaches half the international threshold. `career_rank_threshold` (0x62C4D0) reads rank 3 from the same field that `state_rank` (0x639150) compares with total reputation. Otherwise `has_second_garage_licence` (0x4DA4B0) tests countdown < 7 and selects phase 3. With countdown 7, phase is 2 if the own team exists, 1 otherwise: the byte read by 0x628F20 is set to 1 by `found_team_grant_rookie` (0x66F640). The database gives the international threshold as 1,000,000 for this installation.
- [V, F1056] `StateLoadTrack` enters `load_track_resources` (0x6016C0) in its track-model branch. The loader calls the active game mode's virtual method at +0x8C for the model ID, reads `file_string`, `folder_string` and `route_string` from the row, and passes those strings to the track resource setup.
- [O] fe_paramcontrol.xml has a lighting group for each garage (`garage_01` from line 2, `garage_02` from 226, `garage_03` from 449). hud's fe3d `Lights::read` reads these groups.

## Navigation and camera dispatch (F1031)

- [O] `system/states.bin` defines 16 `StateGarageZone` IDs. `system/flow.bin` refers to 14 of them at 34 nodes. Flow nodes refer to the ID (e.g. `g_zone_career`), not to the class name. The ten destinations are Main 1, Career 2, Multiplayer 3, Options 4, Extras 5, Car Select 6, Le Mans 8, Podium 21, Liveries 22 and Cars 23. The entries for the same destination can differ: the forced career/livery/podium states declare `instant=true`, `g_zone_carselect_s` declares `smooth=true`, and some states set `thumbTweakInZone=false`.
- [O, F1033] Regular career destinations are siblings under `menus_career_presence_msg` in `flow.bin`; the livery and sponsor editors both have nested transitions back to zone 2, and the introductory presentations use the forced states. A zone therefore belongs to a branch of the flow; opening a child menu does not by itself imply a camera move.
- [O, F1055] PC Main (`g_main`, in `root_zone_main`) uses `menu_6_button`; its Career action goes through the first-race and saved-event decisions. `career_menu` uses `menu_4_button` and sends Back to `g_main`. In `persistentdatacommon.xml` both glyphs have their own placement but an empty camera suffix. Returning from a Career child screen to `career_menu` can stay within zone 2.
- [O] `feNonPersistentDatabase.pssg` and `fe_DLC_0.pssg` both contain static `camera=zone_NN` and `target=zone_NN` identifiers and `enter_NN`/`exit_NN` names for all ten zones. Both also contain eight directed-pair camera names of the form `camera=zone_AA-BB`: 01–02/03/04/05/21 and 02–21/22/23. This is a name census only: it does not establish run direction, reversal, or the fallback when an authored animation is missing. In the PSSGs, the camera/target names contain `=`; the runtime component paths below use `camerazone_`/`targetzone_`. Their binding still needs to be traced.
- [V] `find_garage_zone_manager` (0x4CE080) checks whether the named manager exists. Its current zone is the integer at +8. The assembly around 0x58158B compares the destination with this value, skips the dispatch if equal, and otherwise updates the value and sends `enter_NN` on `G`.
- [V] `register_garage_zone_factory` (0x5AFDC0) registers `create_garage_zone_state` (0x5AD6B0), which allocates 0x48 bytes and calls `init_garage_zone_state` (0x58F070). The constructor installs `garage_zone_state_vtable` (0xCDC4F8). Its parser `read_garage_zone_state` (0x581DD0) reads `zone` at +0x38, `instant` at +0x44, `smooth` at +0x45 and `thumbTweakInZone` at +0x46. Defaults are −1, false, false and true.
- [V] `enter_garage_zone_state` (0x586CF0) attaches a garage listener, reads the previous zone, writes the destination immediately, clears the pending flag and sets the countdown at +0x3C to 10. Only a changed destination calls `dispatch_garage_zone_transition` (0x589390). If `smooth` is set and the previous zone is nonnegative, the latter sends `zone_AA_BB_s`; otherwise it delegates to 0x586E70. `handle_garage_zone_message` (0x586DC0) consumes `complete` only when pending; its callback `finish_garage_zone_transition` (0x581E30) clears pending. `tick_garage_zone_transition` (0x57FC60) also clears pending once its float countdown goes below zero. A separate destination-number message calls `enable_garage_thumb_tweak` (0x581E40), where the thumb-tweak flag gates a camera-control message.
- [V] `dispatch_normal_garage_zone_event` (0x586E70) sends `enter_BB` for a negative previous zone and `zone_AA_BB` otherwise. Neither this function nor 0x589390 reads `instant`; the consumer of that flag remains open. [D, F1437] None of the 21 methods of `garage_zone_state_vtable` 0xCDC4F8 reads the byte at +0x44 besides the parser 0x581DD0 (the `[edx+0x44]` loads in 0x586CF0 and 0x586D80 are vtable calls), so the consumer is outside the zone state. Six other state parsers also read an `instant` attribute (string 0xCD8A40, pushed at 0x57ACC3, 0x57CE03, 0x57CFD3, 0x5976B2, 0x59DD33 and 0x5A2116). [O] The raw base nonpersistent package contains 45 pair-event names, including both `zone_01_02` and `zone_02_01` and one `_s` form, `zone_21_06_s`. This is a separate namespace from the eight camera names; an event may exist without a dedicated camera of the same pair name.
- [O, F1032] The nonpersistent and DLC packages contain a `setcamera` cue and a 1 s `FEPLAYTOTRIGGERS` step for `zone_01_02` (key 0 → 1), `zone_02_01` (1 → 0) and `zone_21_06_s` (0 → 1). Each sampled chain sends `complete` before its timed step and `zone_transition_complete` afterwards. Resolve the event in the active component/package: the persistent package also defines these names with different chains.
- [O, F1032] The nonpersistent `FEEVENTATTRIBUTE` payloads select `camera=zone_01-02`, `style=zone`, `reset=true` in **both** Main/Career directions. The smooth `zone_21_06_s` selects `zone_06`, `zonesmooth`, `reset=false`. The overlay-only `zone_02_03` uses a 0.5 s `fade_to_black_quick` cue before `setcamera(zone_03, instant)` and a `fade_to_clear_quick` cue at the end. The cue's `style=instant` and the state's XML `instant` field are separate inputs; their runtime relationship is unverified.
- [V, F1032/F1064] The camera manager registers `handle_fe_setcamera` (0x494EB0) under `setcamera` in 0x4AEF00. The callback resets only when `reset` is `true`: vtable +0x0C (`reset_fe_camera_blend`, 0x488E50) copies the last displayed pose into the base and clears the pending blends. It looks up `camera%s` and `target%s` by name below the cue's source (recursive `find_fe_child_by_name` (0x4807B0)), then calls `queue_fe_camera_target` (0x494D80) with both nodes and `style`. The queue requires a camera of the expected type and a nonnull target. `FeRender_Setup` registers 0x4C6DB0 for `overlay`; that receiver handles `moveto=on/off/fullyoff` and dispatches the `fade` event on `overlay_fade` separately.
- [O, F1032] `frontend/persistentdatarender.xml` defines a `<camera>` style clock separately from the event clock: `zone` `{0.5}`, `zonesmooth` `{1.0}`, and `instant` `0`. [V] `read_fe_camera_duration` (0x47F0A0) sets the in tangent to zero for a leading `{` and the out tangent to zero for a trailing `}`; each defaults to one. `update_fe_camera_blend` (0x48F400) samples active camera poses, advances each of up to eight queued blends, commits a zero-duration or finished blend directly, and otherwise applies the same cubic as the event player. `blend_fe_camera_pose` (0x471E70) mixes vector and scalar pose fields. [D] If the clocks start together, at 0.25 s the forward/reverse pair is at key 0.296875/0.703125, while the `zone` blend weight is 0.5. The style blend completes at 0.5 s; authored key playback still has 0.5 s left.
- [V, F1033] For timing a compound event, 0x4855F0 sums a positive duration override on each child, asks the child's duration callback at +0x28 when its override is zero, and adds zero for a negative override. For `FEPLAYTOTRIGGERS`, `measure_fe_play_to_span` (0x4787A0) updates the working frame to the target and returns the absolute span. The update at 0x485790 delegates zero override to the step's virtual runner and drains a negative override with a maximum-float budget. With a positive override it advances the child by the difference in eased budgets at the two times and preserves excess time for the next command.
- [O, F1055] The shared PSSG sampler reads attributes and nested clocks. The installed base and DLC tests verify the two Main/Career directions, the smooth path and the overlay-only switch. The sampler returns the key and reached cues; attaching them to a live garage camera and its separate style clock is open.
- [O, F1055] Both packages link each `garage_0N_root` through `USERDATA.object` to a `NEANIMSET` and then through `NEANIMATIONREF.animation` to that garage's animation. For garages 01/02/03 the base animation IDs are `Anim`, `Anim!265`, `Anim!266`; DLC uses `Anim!0`, `Anim!1`, `Anim!2`. All six source banks contain the same Main/Career pair cues. Each bank has camera translation, FOV and look-at channels and target translation/rotation channels for the pair; bind by following the root references and resolving names within the active subtree, rather than choosing an animation by global order.
- [O, F1055] For all three garage roots in both packages, `zone_01-02` key 0 matches the static `zone_01` camera/target positions and FOV, and key 1 matches `zone_02`. This was checked in the PSSG root's coordinate space, before the runtime's 1:100 placement transform.
- [O, F1056] The same animation's scalar `lookAt` track starts at −1°, 0° and −5° in radians for garages 01/02/03 and ends at zero. The static Main matrices tilt their up vectors 1°, 0° and 5° toward camera-right, and the static Career matrices have zero tilt. This is an asset-level roll correspondence; the native channel receiver is untraced.
- [V] `save_garage_zone` (0x580D00) copies the current zone into the state at +0x98. `restore_garage_zone` (0x580E20) restores a nonnegative saved zone when +0x9D is set and sends `enter_NN` on `G`. A separate garage-exit path at 0x59FAB0 sends `exit_NN` for a positive current zone.
- [V] The shared screen hooks at 0x5105B0 and 0x5106C0 use `attach_garage_screen` (0x4CF220) and `detach_garage_screen` (0x4CF2B0). Attach names the screen slot `l0` or `l1`, emits a message on `G.targetzone_NN.m{0,1}.<screen component>`, returns the zone and slot for teardown, and toggles the slot. Detach uses the saved zone and slot, even if the manager's current zone changed.
- [V] `garage_fill_target_zones` (0x4CC8E0) builds the magnet aliases for those paths. For each `dynamic_screen_list` item, use an existing raw-name magnet if present. Otherwise try the `screen_placement` mapping in the destination's `magnets`, then the same mapped name (or raw name when unmapped) in **zone 1's** `magnets`. The fallback at 0x4CCA61 loads the first element of the target list (`[esp+0x40]` before pushing the name), not the active zone. It clones the found magnet under the destination's own `magnets` and renames it to the raw screen component; the original then names and duplicates the two lists as `m0`/`m1`. This explains the empty saved Career magnet group: `menu_4_button` borrows `button_4` from Main while retaining the different Career `magnets` transform. Main maps `menu_6_button` to `button_6`. All six source banks have the same fallback arrangement.
- [V] The attach message is `SetMagnet` (token 0xDAAC9C). `dispatch_set_glyph_magnet` (0x490140) calls virtual +0x40, resolving to `set_glyph_magnet` (0x481910). It drops the old reference, resolves the supplied path from the FE root, and copies the new magnet's matrix. The `mN` path receives the screen hook while the `lN` path identifies the screen to reattach. A runtime check of instance reparenting and the menu identity transforms is still open.
- [O] `states.bin` gives the PC item order and header strings via `itemflow`, `IBSelectableSimple` and `IBTextStatic`. `menu_6_button` and `menu_4_button` each use a root-bound 0.4 s `enter` event (ends at frame 1) and 0.4 s `exit` (ends at frame 2). Their `gadget/main_menu_button` instances expand to the persistent package's `text=header` using `microgramma1` and `fe3d_genericGD`. The title uses `microgramma2` and the same shader family. The `subheader` bindings exist in the state definitions but the persistent button glyph has no saved `text=subheader`; its live consumer has not been traced.
- [V, F1055/F1056] `set_garage_screen_camera` (0x510630) resolves the `camera` suffix from `screen_placement` using the active screen's glyph (0x477A60), then calls `send_garage_camera_target` (0x4CF310). Its `SetCamera` message (vtable 0xCC0F8C) carries `G.camerazone_NN<suffix>`, `G.targetzone_NN<suffix>` and the blend style. The 0x510690 and 0x5123A0 callers pass `subzone`; 0x510FC0 passes `zone`. The FE renderer routes the message to `receive_fe_set_camera` (0x4DC8A0), which selects the active world by the camera path prefix, resolves both paths and their target behaviour, and queues the same camera blend as the lowercase event cue. Changing the screen can therefore change the camera suffix while staying in the same zone.
- **Race Day placement** [D]: `free_race`, `pre_event_options` and `options_driver_aids`
  map to the `free_race`, `preevent_options` and `opt_5` magnets respectively, all in
  zone 01 and present in every shipped garage room. All three request `_sub`, which
  resolves to the distinct `camera=zone_01_sub` / `target=zone_01_sub` pair in each room.
  The shipped lens is 58.71551° in all three and `subzone` has a 3 s style. The existing
  same-zone camera blend and the original magnets are the shared path for these pages.
  See the [asset verification](../log/F1246.md).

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
  - [V] The receiver is `apply_placement_matrix` (0x489FD0), dispatched by the shared glyph message handler at 0x48FDFD using token 0xDAACDC. It reads the receiver's current transform through its ancestors (0x472F80), then sends the composed matrix to the glyph-local setter (0x480A00). The drift-GP sender addresses `C.pre_race_info_N`; it is a placement request for that pre-race glyph.

## The livery designer's 3D preview

- [O] `livery_editor_root` in `frontend/feNonPersistentDatabase.pssg` has no car. It holds `rotation` → `pitch` → `component/livery_carousel_pills` and `component/livery_carousel_main`:
  - the pills are `colour_pills`, `pattern_pills` and `number_pills`, with t = (0, −14.441, 0);
  - main is `main`.
  - The garage_01/02/03_root nodes in the same database are empty (bounds 0).
- [O] The pills' materials are fe3d effects (hud's `fe3d` module: GENERIC, GD, GPD, I, GMPD). The pills, their ring and their colours are in docs/LIVERY_CAROUSEL.md; the port draws them since F816, without this garage scene behind them.
- [I] The car that shows the livery is the garage world's car at `grid_start_standing_0`. It is seen through the garage zone camera of StateEditGarageCarLivery, not through a model in the front-end database.

## Light and lens (F1806)

- [O] Most of a garage is drawn with two programs of its own: `fe_garage.fx` (226 to 301 uses in `objects.pssg`) and `fe_garage_floor.fx` (9 to 12). Their main pass has no sun or ambient diffuse term. With `o = 1 + s (TOcclusionMap - 1)`, `s = ambientOcclusionScales.z`:
  - the baked light is `max(2 o.rgb + 0.2 n.z, 0)`, where `n.z` is the blue channel of the normal map, a relief term. The baked map uses the second UV set;
  - where the shadow mask is dark it becomes `2 o.rgb interiorAmbientShadow`; the baked alpha times `s` cancels the mask;
  - reflection: cube `(R.x, R.y, -R.z)` times `EnvironmentColour` times `4 saturate(gloss - 0.5)`;
  - two highlights of power 1.8, times `2 gloss`: `specularColour` along the sun and `fe_back_SpecColour` along the sun with x and z negated;
  - fog from 30 m. The floor also multiplies by the cars' contact shadow. All values are display values, without decoding.
- [O] `object_projected.fx` (12 props in each garage, also used by eight race tracks) is the plain sun, back light and ambient formula with `ambientOcclusionScales.w` on the fill.
- [V] The front-end camera's lens is set in 0x48F080: `tan(fov/2)` times 0.954, times `0.9 / (1 - DEAD_ZONE)` (DEAD_ZONE is 0.1, so one), and beyond 14:9 also times `(14/9) / min(aspect, 2)`. Pictures of the original at 1280x1024 and 2560x1440 agree within the 2 % they can be read to.
- [O] The picture effect behind the menus is not the one of the garage's `effects.xml`. The `postfx` cues of the front-end events (`feNonPersistentDatabase.pssg`, 232 of them) name it: every `enter_NN` and every settled zone move ends on `fenoblur` (id 13 of `postprocess/effects.xml`), and a travelling camera uses `feblur` (id 15), which differs only in its motion blur (15 against 3 pixels). A move starts with `feblur` at once and blends to `fenoblur` over the cue's 0.3 s. No event names `Effect_0000`; the podium alone uses `FE_pyrbeam`.
  - [V static] The trigger's handler (0x604DB0) looks the effect up by name; `$(last_effect)` returns to the previous one. A time of 0 sets it at once (0x5E8AB0), otherwise it blends (0x5F9960).
  - [V static] A track's effect file changes the global effect of the same id and name in place, group by group (0x8AC320: slots +0x44 and +0x48 only take and release a reference). Garages 2 and 3 name the groups `ToneMap` and `Bloom`, which no effect chain uses.
  - [O] The menu words are drawn before this effect: in the original's own frames their lit parts glow into the room. The black bars and the button hints ("SELECT") come after it.
- [O] The frame is in display values, so the dust beams (`god_rays.fx`, [LIGHT_SHAFTS.md](LIGHT_SHAFTS.md)) blend there. The same opacity in a linear target is far too bright over a dark wall: a 20 % white beam over 0.1 gives 0.49 instead of 0.28. In garages the port therefore uses `display_blend` (`display_blend.wgsl`, exact over the display values 0.1 and 0.9).

## The cars in the garage (F1806)

- [O] Frames of the original (a new profile, all five layouts): garage 1 shows one car on `slot_00`; garages 2 and 3 show two, with the numbers 07 and 08. All are the Boss 302 in plain orange.
- [O] The car is `career_global_settings.initial_vehicle_id` (43, `bos`). The `event_driver` row of the garage's event 65 names a GTO, which these frames do not show.
- [O] The paint is `<default_livery>` in `frontend/persistentdataupdate.xml`: number id 18 ("07"), pattern 53 (`blank.pssg`), colours 48 (217, 145, 38), 61 and 65. [V static] 0x5F6250 builds the livery from the profile values of the same names.
- [I] The team-mate's number is the next entry of `livery_number`; the code that picks it was not traced. Which of several owned cars the original shows was not traced either: the port takes the newest.
- Port: `garage_cars.rs` puts the player's team car on `slot_00` and the same model with the next number on `slot_01`, where the garage has one. The middle of the car's hull lies on the middle of the slot's rectangle, mode 2 of 0x915270 ([START_FORMATION.md](START_FORMATION.md) section 2). [O] All four parked places in the original's frames agree with it to about 0.1 m; mode 1, which races use, is 0.3 to 0.6 m off in three of them.
- The parked cars take the original's paint program on every graphics preset, as the garage's surfaces do. The generic paint of the `baseline` preset leaves out the body's occlusion map (`<car>_main_m1`, green), so the doors were flat and about 1.5 times too bright.
- The floor (`fe_garage_floor.fx`) takes the parked car's contact shadow (`GroundAo::parked`).
- The car's environment cube (docs/CAR_REFLECTIONS.md) is centred on the car that is driven. In the garage nobody drives, so `install_car_reflections` gives it the parked car's place (`parked`). Without a centre the cube chose no scenery and held only the sky, and every panel facing up reflected white. The packed cube of the race tracks (`packed_far.rs`) draws only their source families, not the garage's surfaces, so the garages sample the working cube. [authored] Nothing the cube shows moves here, so it draws one face a frame and, 240 frames after the start, one face every 30 frames, which still takes in what finishes loading late (`GRID_CAR_REFLECTIONS_STILL=0`: a face every frame).
- Models other than the player's are spawned at their placed position when nothing is driven (`scene_setup.rs`).

## People (row 692)

- [O] Each garage layout has its own `crowd_standing.bin`, the race tracks' format, with standing people and walkers on closed paths:

  | layout | walking | standing |
  |---|---|---|
  | garage 1, route 0 | 1 mechanic | 1 at (0.00, 0.13, -6.62) |
  | garage 1, route 1 | 1 mechanic | 1 at the bench (-1.19, 0.13, 7.67) |
  | garage 2 | driver, mechanic | 1 standing, 1 seated at the computer |
  | garage 3, route 0 | 8 | 4 |
  | garage 3, route 1 | 8 | 5 |

- [O] The original's garage 1 shows a mechanic at the bench on one of two starts because the two starts are the two routes. Only route 1 places its mechanic where the Options camera looks.
- [O] Six models, `anims/RDGrid_frontend_{mechanic_01..04,driver_01,secretary_01}.pssg`: 75 joints, 13 000 to 17 000 indices, two to four meshes. Their `skinData` has `renderInstancesAreLODs="0"`, so all meshes are drawn together as one body. A spectator's meshes are detail levels.
- [O] The clips are in `anims/fe_anims.pssg` (58, packets L4 and S4; the `FE_mec_walk_02*` clips also move Bezier helper joints, which carry no skin). The selector's "Player Performance" default draws uniformly from its list; a clip named twice is twice as likely. No garage clip declares a transition, so the next clip starts without a blend (`0x0076CB90`). A selector without `timeScale` walks at 1 (`0x00759B10`).
- [O] Coat and head are drawn with the racing driver's programs, `character_instanced.cg` `fp_new_body` and `fp_new_head`; glasses and visor with `character_visor_rd4.fx`. The crowd's colour set gives three tints a person.
- [D] The definitions' `userColour` is parsed (+0x6D), but no reader was found in the crowd module. [I] The colours are used as authored: with a new profile the original's seated mechanic in garage 2 wears the authored yellow. A profile with other team colours was not compared.
- [D] The original submits people to the sun shadow maps in the garage's shadow mode only (`0x005CD2F8`).
- Port: `crowd_billboards/whole_body.rs`. The rule is the data flag above, not a garage. Placement, walking paths, colours and the selector are the crowd's; the material is the driver's (`exterior_driver/body`), the skinning is on the GPU, and no pass is added. They stay out of the car's environment cube. On a computer they cast sun shadows in a garage; the phone never does. `GRID_WHOLE_BODY_PEOPLE=0` leaves them out and `GRID_CROWD_SHADOWS=0` stops the casting.
- Not ported: the random height and width of up to 5 % (`randomHeightScale`), and the head's and visor's reflection of the environment cube (row 757).

## What the port needs

These steps are shared by all three garages and every car:

1. A scene-only route. The race pipeline opens race files unconditionally: routesplit.pssg is already optional (main.rs), while progress_track.xml, the AI files and track.jpk are not.
   - Observed: `grid-app --route tracks/frontend/garage_02/route_0 --render …` stops with "The system cannot find the file specified" (local/livery-3d/garage-probe/run2.log; the same for garage_01).
   - Needed: a loader for land/objects/sky/lighting with the cars at the original standing-grid slots and no race systems.
2. The garage cameras: the intro approach spline and the zone cameras. F1064 connects the shared PSSG event sampler and independent camera style blend in `grid-app --garage-preview PHASE` (diagnostic). Keys 1/2 test Main and Career, 3 tests the overlay-only switch from Career, P then 6 tests the smooth Podium→Car Select switch, and Tab in Career requests its same-zone `_sub` camera. The approach spline and consumer of the state's `instant` flag remain open.
3. The front-end look: fe_paramcontrol `garage_0N` lights and the `ref_garage_*` cubes (mode 1) through hud's fe3d module. Do not make a second copy of its shaders.
4. The desktop `--career` host uses the same scene, camera controller and Main/GRID World glyphs as the garage preview (F1058). The scene is selected from the current save's licence count, team flag and reputation through the original phase rules and the database track pool. Activate Main's GRID World item and use Back from its home screen to travel in either direction without rebuilding the app. The authored GRID World links route to the existing Events, Driver Offers, My Team and View Cars pages. Those child pages still use their current layouts; returning from one can stay in zone 2. A pending race result enters the career page directly so rewards can be collected as before. Race Day uses the host's existing event selector. Multiplayer, Options, Extras, original focus colours and subtitles remain open.

What is still open in the garage's look is in [FIDELITY_BACKLOG.md](FIDELITY_BACKLOG.md) row 165; L12 of [LEFTOVER_AUDIT_2026-12-02.md](LEFTOVER_AUDIT_2026-12-02.md). The track renderer supplies the current world, while the menu glyphs use their front-end materials.

The scene's template bank is read only when `objects.ens` contains a `TEMPLATEENTITYINSTANCE`.
Phases 1–3 have no instances and ship an empty XML-exported `objecttypes.pssg` (the type
name still appears in the binary placement schema). Phases 4–5 each use 29 instances and
keep their normal binary template bank. The first release offscreen run rendered phases
4–5 and stopped at the unused XML bank in phases 1–3; the correction was checked against
all five placement files, and still needs the replacement rendered captures.
