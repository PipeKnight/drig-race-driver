# Cockpit: mirror, steering wheel, gauges and driver (camera session, 27 October 2026)

The head-cam draws the car's interior file `int_<stem>.pssg` (F618, [CAMERA_VIEWS.md](CAMERA_VIEWS.md) "Own car per view"). This document covers the parts that move or render on their own: the rear-view mirror, the steering wheel, the dash gauges and displays, and the driver with the hands. All of it is presentation only and never feeds the simulation.

Evidence tags: [D] decompiled through the master Ghidra project (`tools/re/grid_re.py`, `grid-unpacked.exe` SHA-256 `aac46a64…4514`); [V] shipped data or a test; [I] interpretation; AUTHORED = port choice. The October investigation did not launch the original. The later Lacetti comparisons use native client captures. Private October notes, scripts and shader disassembly are in worktree camera-dynamics-11a55d `local/cam/cockpit/{mirror,gauges,driver}/`.

Code: `crates/grid-app/src/cockpit.rs`.

## Rear body in the wide head-cam

### Current coverage and lighting

The authored opaque cockpit takes priority where it covers the view.
`cockpit/ownership.rs` uses the camera's current projection and the
driver's current pose, so moving hands and arms do not leave a stationary
hole in the lining. The same coverage decision applies to depth and
colour. Sunlight can enter through the glass. The roof, pillars, frames
and other opaque body panels can shadow the cockpit.

Where the cockpit ends, `cockpit/lining.rs` draws the inward faces of
the player's opaque body panels. Cabin trim uses its own texture
coordinates. Paint, matte and metal sections use the coarsest Cabin
colour because their UVs address the outside of the car. A folded edge
can also supply a short connecting strip. It follows the same damage
transform as its panel. These inward faces do not cast additional
shadows or appear in the mirror or exterior cameras.

The [wide-view tests](SUN_SHADOWS.md#wide-view-gaps-distinguish-a-missing-face-from-an-incorrect-owner)
separate mesh coverage from final brightness. On the Charger the
bright upper strip fell from 4,202 pixels to one at the same camera
and pose. The remaining bright pixel has the expected metal depth.
The installed-content survey covers 44 cars at two detail levels;
matched side images cover Charger, Lacetti and Supra. The historical
`sides`, `variants`, `transition` and `procedural_camera` checks still
fail. Their original masks and thresholds are retained.

### Parts, programs and loose pieces (rows 710, 711, 752, 753)

- [D] `interior_nozclear.fx` has the programs and passes of `interior.fx`. It holds the outer parts
  seen from the seat ("matt clipping shader", "shiny clipping shader") of bos, cre, df3, fmj, r10
  and zon. The port draws them with the same material; they keep their depth against the bodywork
  instead of the cockpit's own depth.
- [D] `interior_netting.fx` is the window net of gtr: texture × (ambient light + shadow × |N·L|),
  lit from both sides, with an alpha test at 0.1 and alpha to coverage (`surface::Face::Net`). The
  texture first moves towards `DustColour` by the green of `TDustMap` × `_DustAmount`. This layer is
  most of what one sees: the texture is nearly black (mean 7 of 255), the weave is in the dust map.
- [D] `cockpit_glass_publish_dust_and_cracks` (0x9FE020) sets the dust only for the panes
  `int_window_f`, `_fl`, `_fr`, `_bl` and `_br`; the net's node is `int_window`. Its registers
  therefore keep what an earlier draw left there, where other programs hold `PhongColour` and
  `FresnelMin` [I]. The port takes white and the amount 1 (`NET_DUST`): on the San Francisco grid
  the net is then 13.6 of 255 on average, 15 in a recording of the original [V], 5 without
  the layer. The crack map is not ported.
- **Mirror glass.** Some cars have the plate of the outer mirror's housing in the glass's own plane
  (both mirrors of 787 and sal, the left one of gtr), in spk 0.9 mm before it. The original draws
  the cockpit in a depth range of its own, so the glass always wins there [D]. In the port the plate
  won and the mirror was a flat grey; the glass now has a depth bias of about 1 mm at arm's length
  (`MIRROR_BIAS`, AUTHORED).
- [D] Leather and shiny plastic of bos and sal bind an occlusion map but neither a normal nor a
  specular map. 0x61AC00 gives them the first program that holds all their maps; without a specular
  map nothing is reflected. The port draws them as a normal-mapped surface with a flat normal [I].
- **Loose pieces of the outer body.** The port adds the exterior shell to the cockpit, so that wide
  and turned views have no holes; the original never draws it there. Some shells also hold small
  separate pieces: the 'Cuda's mirror housing and the Corolla's wiper arms. The interior file has
  its own copy of both at its own place, so the cockpit showed two. `cockpit/standing.rs` splits
  every connected piece with a diagonal under 1 m (AUTHORED) that reaches into the authored
  head-cam's picture off the shell. The cockpit leaves these pieces out; every other view keeps
  them. Lamps and wheels are never split. The start prints `cockpit_standing`.

### Earlier visibility and shadow experiments

The original's `active_nodes` (for example Lacetti's bonnet, front doors, front wings, mirrors,
engine and front underbody) were selected for the authored head-cam range. The port allows a wider
FOV and up to 90 degrees of mouse head look on top of the original look actions. The camera can
then see into areas where that original visibility list omitted the exterior shell and rear parts.

The shared cockpit selection keeps the original list and extends it with the loaded exterior
`main_body`, rear joints (the assets' `b`, `bl`, `br`, `bm` ends with optional numeric suffixes)
and the centre exhaust. The shell and rear selection stay active through the entire turn
and use the existing paint, glass, wheel and damage systems. A cockpit-supplied rear pane takes
precedence over the equivalent exterior pane. The low-detail exterior cabin and steering wheel
do not replace the authored cockpit. The mirror's mesh list excludes the supplemental exterior
draws, their child overlays and wheel hulls; it keeps the source active-node selection for the
player car. This extension follows the port's wider camera range.

The installed-content census saw `main_body` and separate rear draws in all **44** high packages
at both LOD0 and LOD1. It does not show that the exterior files contain detailed reverse faces or
interior trim behind the range of the original cockpit, and it is not an image comparison.

A controlled visual check on the installed `431ef74b` executable used a private overlay of the
cockpit's active-node list to isolate the visibility change. With the same Lacetti, Donington
pose, 90-degree turns and default +10-degree cockpit FOV, the authored list shows 9 exterior
nodes, and the extended list shows 39. The left pillar edge and lower body contour gain
coverage. Looking right, the shell closes the opening above and behind the seat, retaining
the view through the rear side glass. The Supra right turn gains less coverage in the sampled
pose. The forward Lacetti comparison also showed that the added geometry alone can block
part of the rear-view mirror. That comparison motivated the independent mirror filter above.
These same-EXE checks isolate the visibility rule. The compiled follow-up repeats both Lacetti
turns and the straight-ahead view, then checks Supra, C65 and C6R. Lacetti's rear quarter stays
covered, the two forward mirror pictures are unobstructed, and the chase control is pixel-identical
to the installed build. The ordinary Lacetti window also rendered and advanced through tick 150
with the scripted side look.

The narrow bright strip above Lacetti's rear side window is a separate
coverage issue from the large opening corrected by F1240. On the exact
same pose the strip stays when the rear glass is omitted. Removing
`main_body` exposes much more exterior, and reversing just its triangle
winding makes different roof surfaces visible along the strip. Simply
adding the low-detail exterior `main_interior` introduces a crossing cabin
member but leaves the strip. This isolates an orientation-sensitive shell
region; it does not yet distinguish individual back-facing roof triangles
from an opening between separate authored surfaces. The probe changes
private asset copies only. See
[F1253](../log/F1253.md).

The second bright strip, on the front pillar and above the front door in
the owner's marked comparison, comes from the `Cabin` material section of
the newly admitted exterior `main_body`. In the same Lacetti right-look
frame, omitting only this section returns median Y′ from **156.96 to
22.28** over the selected 391 bright pillar pixels (22.28 before F1240).
Omitting the painted shell section or the matte/metal trim leaves the
pillar bright. The rear roof rail also needs the `Cabin` section: omitting
it reveals the outside above the rear side glass. The correction must
retain that rear coverage while keeping the overlapping exterior
front section behind the authored cockpit. Neither a whole-section
exclusion nor changing the window material satisfies both views. A private
Lacetti probe omitting only triangles wholly ahead of the front pane's
trailing edge restored the pillar luma and preserved the rear coverage.
This is a geometry witness; 14 high model/LOD slots with `Cabin` have no
separate front pane from which to derive that boundary. See
[F1255](../log/F1255.md).

An independent knockout also removes the opaque `interior.fx` sections
while leaving the other cockpit draws in place. In the Lacetti right
view all **392** selected front-strip pixels respond to that second
knockout. In the **3,187**-pixel bright rear opening cohort, **1,609**
have no such response. The Dodge Charger's right-view response confirms
the overlap can be tested without a separate front side pane. A visible
colour difference can include indirect shading, so this test does not
give the final per-pixel owner. The rear needs both a coverage fallback
and a separate diagnosis of the bright fallback surface; a mask
inferred from the colour difference retains bright gaps. See
[opaque coverage follow-up](../log/F1284.md).

The exact 640×360 Lacetti right-look replay resolves the colour owners
before Type2. The three front-strip witnesses are written by exterior
`Cabin` at draw **7489**; omitting it exposes authored opaque cockpit
draw **7451** at all three. Two of three rear-strip witnesses use
the same exterior draw; the third belongs to authored cockpit draw
**7455** in both images. Of the three marked rear fallback points
that did not respond to the opaque-interior knockout, all three are
written by draw **7489**. Omitting it exposes bright exterior at two
and a more complex resolve at the third. The comparisons use exact
held PNGs and pin `--car-reflections original`. The front overlap
and rear fallback therefore need separate coverage and lighting
decisions, and a replay result at one point cannot stand for the
whole rear strip.

Fragment replay of two exterior `Cabin` witnesses from each cohort
isolates the light before Type2. The two rear-strip witnesses receive
**0.8254/0.8165** encoded red incident from direct sun, against
**0.1985/0.2144** from backlight plus ambient. Neither has a measurable
specular term or fog. One protected rear opening is also sunlit; the
other has a downward normal and receives only backlight and ambient.
This argues for a separate interior light policy for the retained shell,
with no uniform dimming of the scene or inference from a glass boundary.
The opaque-cockpit-owned rear witness remains a separate check.

The confirmed rear opaque writer and two front interior replacements
execute the same fragment program. Rear red direct irradiance is
**1.7503** at Day-mixed visibility **0.9740** and AO **0.4584**.
The front uses direct **0.6261/0.6265**, visibility **0.5511/0.5288**,
and AO **0.0627/0.1869**. The strong direct term at the rear remains
even without changing its colour owner. Darkening only the replacement
exterior shell cannot remove this part of the strip.

The held Day receiver has the same D32 value as the actual opaque
fragment at all three witnesses. The rear point `(444,49)` passes
all eight car-layer depth comparisons, and its filtered Day red is
**0.9740**. The two front controls pass **5/8** and **6/8**. An
offline ray from the rear point, transformed using the held cockpit
matrix, intersects the installed `main_body` paint **38.0 mm** toward
the sun in both LOD0 and LOD1. LOD0 also intersects a matte section
**16.0 mm** away. At the rear witness the correct receiver is present
and the central Day sample is fully lit; the remaining question is
why the exterior geometry does not win the corresponding car-shadow
texels. The installed-geometry ray is a rest-joint control, not a
replay of the live shadow raster.

The central atlas texel `(1809,729)` is in fact written by the
same roof triangle: live caster draw **4914**, primitive **2194**,
matches the installed LOD0 paint geometry. Its hardware depth is
**0.98768115** and its paired signed depth is **0.98757786**. The
receiver's **55 mm** shift moves it to **0.98774995**, past the roof.
Removing just the receiver shift in an offline comparison leaves
**1/8** rear taps lit instead of **8/8**, and **3/8** and **5/8**
instead of **5/8** and **6/8** at the front. That is a diagnostic
of close-range bias, not evidence that removing the shift everywhere
would be correct. The original does have a separate cockpit cascade
mode; the documented car bias there is **51.25 mm**, and the disc
extension is **0.8 m** instead of **3.75 m**.

On the held port depth maps, substituting both mode-1 values leaves the
rear witness **8/8 lit** (filtered car visibility **1.000**, versus
**0.974** with the current port inputs). The smaller disc concentrates
the taps on the leaking roof. At that radius an unshifted receiver gives
**0/8** rear taps; the filtered result is **0.444** against signed
caster depth and **0.000** against geometric D32. The two front controls
also darken under an unshifted comparison. This rules out the mode-1
constants as a standalone correction in the existing port atlas and
motivates separating the shell comparison from interior self-shadowing.
It does not establish how the original populates its cockpit caster map.

Shadow pixel histories identify all eight of the tighter rear taps as
the same exterior paint draw. One front point has eight
`interior_windscreen` winners; the other has four exterior paint,
three windscreen, and one mirror. The draw triangles match the
installed source positions exactly. Using a geometric-depth comparison
only on the observed exterior paint winners and leaving the other
winners biased gives **0/6/7** lit taps, compared with **8/6/8** for
the cockpit constants alone. This is a fixed-winner diagnostic;
independent shell depth would also account for an exterior caster
whose depth was overwritten by a pane or interior draw.

The original shaderpack has an `interior_pre_pass` bit (`0x100`, registered
by `0x007421D0`). Only `mirror` and the `int_di_nm_sp_oc_am` /
`int_di_nm_sp_oc_en_am` packed variants explicitly declare it. The plain
`interior` and `interior_alpha` groups do not. This metadata establishes a
source depth-write pass for those variants, but does not establish an
opaque-interior priority rule for the port's extended head-cam.

## Mirror

### What the original does [D]

Setup, `renderer_create_race_passes` (0x602400):
- The pass "rear view mirror" (`rear_view_mirror_pass_ctor` (0x5F73F0), pass code 0x403, vtable `rear_view_mirror_pass_vtable` (0xCE3788)) renders into its own render texture "rearmirror".
- The size is the hardware settings' `<mirrors width height>`, 512 × 128 by default and in every shipped preset [V]. It does not depend on the screen resolution.
- MSAA is `<multisampling><rear_view_mirror level>`, read by `hardware_settings_read_graphics` (0x601B30): 0 in every option [V].
- `<mirrors enabled>` is never read: only the options menu (0x553D40) refers to the category. So the mirror is built and rendered at every preset, "off" included [D, static; the live check is in [CAMERA_VIEWS.md](CAMERA_VIEWS.md) §4].
- `<mirrors forceBilinear>` is stored at pass +0x2F0, but nothing reads it.

Mirror slots: `rear_view_mirror_attach_interior` (0x5FB990) walks the interior, and `rear_view_mirror_register_slot` (0x5F9F80) binds `int_reflection_l`, `int_reflection_r` and `int_reflection_m` (table `rear_view_mirror_slot_nodes` (0xCE51E0); nodes found by `interior_find_nodes` (0x99D490)). Each slot keeps:
- the node's matrix up to the interior root;
- the AABB of its vertices;
- its own shader instance, with `TReflectionMap` bound to the target.

The camera, every rendered frame (`renderer_frame_cameras` (0x5FBC10) → `rear_view_mirror_camera_update` (0x5FA440)):
- **When it renders.** The pass becomes active (+0x6B0) only while the interior is shown (head-cam, replay_driver1/2) and at least one mirror's oriented box is inside the main camera's frustum. Otherwise the target keeps its last picture.
- **Where it looks from.** One camera serves all mirrors. The eye is the mean of the mirrors' world AABB centres, moved 0.5 m forward along the car's +Z, so the near plane (0.5 m) passes through that mean.
- **Where it looks.** It looks back along the car (interior root frame), with the car's up. It does not follow the head-cam eye, the head look or the driver.
- **Projection.** Vertical field of view 15° (`REAR_VIEW_MIRROR_FOV` (0xCE5204)), aspect of the target (4), near 0.5 m. Far is 1000 m for drawing; visibility is culled at 500 m.
- **Not a mirrored camera.** Its picture is a plain rear view: the car's left is on the image's right.
- **Update rate.** Once per rendered frame, with no frame skipping (0x608940 → 0x5FBC10, and `renderer_frame_render` (0x5FAD10) → `rear_view_mirror_render` (0x5F33A0)).

What it draws, per `rear_view_mirror_collect` (0x5EA6A0) and `rear_view_mirror_draw` (0x5EA9C0):
- the world, with an object-size cull threshold 15 times the main view's (0x5FAD10);
- cars, through `vehicle_pass_submit` (0x9CB5B0) with code 0x403: only cars within 200 m of the mirror camera, at their coarsest LOD only, the player's own included (seen from inside, so its faces are culled [I]);
- in-car characters (0x85CC80), trees and ornaments.

It does not draw particles, cascade shadows, the cockpit interior or post-processing. The clear colour is the base pass default (0.14, 0.11, 0.06, 1) from `render_pass_base_ctor` (0x64BCD0).

How the glass shows it, per the `mirror.fx` vertex and fragment programs:
- The reflection is sampled at (1 − u, v) of the mesh's first UV set. This flip makes the mirror mirror-correct.
- The shipped UVs split the target between the mirrors [V]. For Lacetti after the flip: left mirror 0.55–0.98, right 0.02–0.43, centre 0.14–0.86 (the middle half of the height).
- The colour is the reflection blended toward a tint: out = refl + tint.w · (tint.rgb · combi.b − refl).
- `rear_view_mirror_set_colour_tint` (0x5F33F0) sets the tint from VehicleManager +0x4C..+0x58: black with w 0.5 for all three mirrors (VehicleManager ctor 0xA135C0). A clean mirror therefore shows the reflection at half brightness.
- Cracks come from window_fl/fr damage at scale 0.7 (`rear_view_mirror_set_crack` (0x5EA610)), and dust from the mud colour (`rear_view_mirror_set_dust` (0x5EA5E0)). Both are fed by 0x9FE020.

Corrections:
- 0x5FA440 is the mirror camera, not "the race camera path" that [TYRE_SMOKE_RESEARCH.md](TYRE_SMOKE_RESEARCH.md) "Camera rows are unit" calls it.
- 0x9CB5B0 was named `shadow_body`. It submits a car for every pass code (0x400 colour, 0x401 shadow, 0x403 mirror, 0x404), so it is renamed `vehicle_pass_submit`. The shadow use (F339, F600) is unchanged.

### The port

| Original | Port | Tag |
|---|---|---|
| target "rearmirror" 512 × 128, no MSAA | `Image::new_target_texture(512, 128, Rgba8UnormSrgb)`, `Msaa::Off` | [D] size; format [I] |
| one camera at mean(mirror centres) + 0.5 · F, looking −F with up U; fov 15° vertical, aspect 4, near 0.5, far 1000 | `MirrorCamera`, placed by `place_mirror` after `damage_parts::Presented` from the body pose and the cockpit's anchor | [D] |
| active only with the interior shown and a mirror in the main frustum; keeps the last image otherwise | `Camera::is_active` from `camera::own_car(...) == Interior` and `Frustum::intersects_obb` of each glass | [D] |
| every frame | every frame (`GRID_MIRROR` can lower it for measurements) | [D] |
| draws world, cars, characters, trees, ornaments; no interior | the camera takes render layer 0 only; the cockpit's parts are on `cockpit::LAYER` (28), which the driving camera and the sun also take | [D] |
| visibility list built with far 500 m, drawn with far 1000 m | `cull_mirror` replaces the camera's `Frustum` with one ending at 500 m after Bevy's frustum update | [D] |
| no cascade shadow pass for the mirror | Bevy gives every active camera the sun's cascades; `no_mirror_shadows` makes the mirror's cascade frusta reject every caster, so its shadow maps stay empty: sun-lit, no shadows, no shadow draws | [D] |
| clear (0.14, 0.11, 0.06, 1) | `ClearColorConfig::Custom(Color::srgb(0.14, 0.11, 0.06))` | [D] values; sRGB reading [I] |
| reflection UV (1 − u, v); out = 0.5 · refl | the glass UVs are flipped at load; an unlit `StandardMaterial` with base colour 0.5 (linear) and the target as its texture | [D] |

The mirror camera copies the driving camera's `Exposure`, `Tonemapping` and `Hdr`, so both pictures go through the same exposure. AUTHORED: the original's mirror has no post-processing, and the port's exposure is itself an authored stand-in for the original's tonemapping.

Known differences, all AUTHORED or [I]:
- Cars are drawn at the level of detail the main view chose, with no 200 m limit, and the world has no extra size cull. The original draws other cars at their coarsest LOD only.
- Particles (smoke, debris) are not excluded from the mirror.
- Cracks and dust are not ported, so the glass is always clean.
- `<mirrors enabled>` has no switch, as in the original.

Orientation check [V, 27 October 2026]: the camera's image right is U × F, which is the car's left in Bevy's right-handed frame. After the (1 − u) flip the left glass samples the target's right half, so each wing mirror shows its own side and text reads reversed. The head-cam render (`local/cam/render/mirror/head-cam.png`) shows the outer wall on the outer side of the left mirror.

### Glass on a damaged wing mirror (F1223) and broken windows (F1227)

What the original does [D] (`interior_follow_exterior_parts` (0x9E99B0), called with the interior object while interior +0x50 is set):
- Every frame it copies the node matrix of an exterior part (from 0x8F55C0) onto a cockpit node: `int_door_fl` takes door 0x18, `int_door_fr` door 0x19, `int_reflection_l` wing mirror 0x58 and `int_reflection_r` wing mirror 0x59.
- It hides `int_reflection_l`/`_r` while its wing mirror is detached (damage record state 4 or 5).
- It hides these cockpit nodes while their window's state is 2:
  - `int_rearview_mirror`, `int_wiper_fl`, `int_wiper_fr` and `int_window_f` on window_f 0x51;
  - `int_window_fl` on 0x52, `int_window_fr` on 0x53, `int_window_bl` on 0x4F and `int_window_br` on 0x50.
  - `int_rearview_mirror` also hides while 0x51's damage record is detached (state 4 or 5).
  - `int_reflection_m` has no rule of its own.
- The window state comes from 0x8F5680. That function searches a window table in the car-damage object: the count is at +0x38BC, and 12-byte entries {part, state, counter} start at +0x38C0. It returns the part's state, or 0 when the part is not in the table.
  - 0x8F8E70 fills the table with parts 0x4E..0x53 (window b, bl, br, f, fl, fr; the port's `loose_parts::WINDOWS` order), each in state 3.
  - 0x9001C0 changes a state and 0x900120 broadcasts it as a message of type 0/1/2. Types 1 and 2 are the cracked and smashed glass sounds (AUDIO_RESEARCH 17.2), so state 2 is smashed [I].
  - The wing mirrors 0x58/0x59 are not in the table, so their glass hides only on detach.
- `interior_find_nodes` (0x99D490) finds the nodes by their exact id: 0xBAF310 walks the subtree depth-first through 0xBAFF10, and 0xBAEB90 compares ids of equal length. `int_wiper`, `int_wiper_l` or `int_window_f_PIVOT` are not found.
- Hiding a node hides its whole subtree. In 43 cockpits the slot nodes are the render nodes that hold the draws. In n12, the fallback cockpit (used by `tra`, which has no interior of its own), most slots are parents of a `*_PIVOT` render node, and `int_rearview_mirror` also holds `int_reflection_m`.

The port:
- The cockpit doors and windows already carry their exterior part's joint name (`int_door_fl` → `door_fl`), so `damage_parts::present` poses them with the exterior part.
- The side glass is named `reflection_l`/`_r`, which is no damage part. Before this change it stayed at its rest place when the door was loose or the wing mirror was off: the glass looked detached and shifted from its housing (owner report, Lacetti at Milan).
- `damage_parts::followed` now maps the cockpit glass to `wing_mirror_l`/`_r` when it is posed. It follows the mirror's hinge and its ride on a loose door, and it is hidden while the mirror is detached. The joint name itself is unchanged, so the part layout, hinges and debris are as before. The damage model is unchanged: mirrors still come off.
- `place_mirror` runs after `damage_parts::Presented`, so the mirror camera takes the glass where it is drawn in that frame.
- The glass also takes its housing's body dents (row 178, reopened after F1223). The port dents exterior parts on the CPU by projecting the deformation field onto their vertices ([BODY_DEFORMATION_PRESENTATION.md](BODY_DEFORMATION_PRESENTATION.md)), and until this change every cockpit draw was left out. A crash moved a wing mirror housing by 2 to 6 cm (Lacetti, scripted barrier hits) while its glass stayed at its rest shape, so the glass stood off its housing. Later hits changed the offset, which is why another crash could bring it almost back.
  - `damage_parts::takes_exterior_dents` selects the cockpit draws that `followed` maps to an exterior part: today only the side glass. Scene setup gives them a `DeformingPart`, the same as an exterior part, so the own car's dent update and the replay project the same field onto them.
  - Every other cockpit draw (doors, windows, dash, centre mirror) keeps its rest shape. This is a port rule [AUTHORED]. The original copies the mirror's node matrix onto the glass every frame (`0x9E99B0`), so the glass has the housing's hinge pose, but its dents move only the vertices of the exterior model's parts (`0x9EA560` → `0x9D1CF0`/`0x9D2810`, over the part list that `0x9D6340` builds from the names at 0xE4EF20) [D, static]: a dented housing leaves the glass behind there. In the port the two stay within 0.2 mm of each other at the rim in a drive that dents the housings by 5 and 10 cm.
  - The mirror camera's eye comes from the glass bounds, which the dent update keeps current, so the reflected view moves with the dented glass.
- `cockpit::append` records, for each cockpit joint, the slots on its node and on every node above it (`cockpit::Slots`, by exact id as 0x99D490 finds them). Scene setup attaches them to the cockpit's entities.
- `damage_parts::cockpit_hidden` applies the rules. It hides a mirror glass whose wing mirror is detached, and any draw whose slot's window is smashed. So a smashed windscreen also takes the centre mirror (n12: with its glass), both wipers and the windscreen. A smashed side or rear window takes only its own pane.
- The exterior keeps its own rule: a smashed window hides its glass. The exterior wipers (`wiper_fl`, `wiper_fr`) come off as pieces with the windscreen (VISUAL_DAMAGE_PARTS_RESEARCH.md section 2).
- The port has no detached window state, so the rearview mirror's "0x51 detached" test maps to nothing.
- The cockpit windows still crack only by their joint name. So n12's nested pivot windows do not take the cracked material.

Diagnostic switch: `[diagnostics] damage_force` or `GRID_DAMAGE_FORCE` (developer builds; [SETTINGS.md](SETTINGS.md)) forces the player car's parts and windows into a damage state from the first tick, as `part=state` pairs separated by commas: `loose`/`detached` for parts and `cracked`/`smashed` for windows (`wing_mirror_l=detached,window_f=smashed`). It replaces only what `damage_parts` reads from the simulation, so every presentation rule runs as for real damage; the simulation is untouched. A forced detached part flies off along the authored debris path.

Checks: in the cockpits of 43 cars, each glass is nearest its own wing mirror (at most 0.15 m from its centre). gto has a left mirror only, ply and stk have no side glass, and n12 is the fallback cockpit with no car model. The before/after images are listed in the log entry.

### Image proof (F625)

Fixed-step renders (`render.ps1`, `--render-fixed-step --drive --drive-ticks 300`) compared with `compare.py` against the F618 renders: chase_close, chase_far, bonnet and bumper are 0 pixels different. The head-cam shows the reflections. The log gives `cockpit_mirror size=512x128 every=1 fov_deg=15 near=0.5 far=1000 glass=3` for Lacetti.

### Cost at the phone's resolution

Measured on the desktop (RTX 4070, release build), 27 October 2026. Setup:
- the phone's screen of 2308 × 1080 with the mobile preset, so the 3D view renders 1539 × 720;
- head-cam, Lacetti at Donington with 11 opponents behind (grid position 1), `GRID_AUTOPILOT=1` driving;
- `[video] present_mode = auto_no_vsync` (uncapped), `GRID_MIRROR` to switch the mirror;
- the mean of the per-second `frame_stats` lines after the first 15 s, 40–50 s per run.

Tool: worktree camera-dynamics-11a55d `local/cam/mirror_cost/bench2.ps1` and `summary.py`; runs `ab1` (before the trims) and `ab3` (after).

| Mirror | Frame ms (two runs) | Cost |
|---|---|---|
| off | 6.11, 6.11 | – |
| 512 × 128 every frame (the original) | 7.53, 7.50 | +1.41 ms |
| 512 × 128 every second frame | 7.71, 7.73 | +1.61 ms |
| 256 × 64 every frame | 7.51, 7.47 | +1.38 ms |

`ab3` ran under the build lock, so no cargo job shared the PC.

Before the two trims (`cull_mirror`, `no_mirror_shadows`), `ab1` measured about +3.7 ms: off 6.60/6.37/7.06 ms, on 11.01/9.71 ms. That run shared the PC with other builds (its sixth run, at 26.8 ms, is left out), and it had `GRID_GPU_PASSES=1`, under which the mirror view drew 1.07 M triangles in five views (the camera and four sun cascades).

Interpretation:
- **The cost is CPU work.** The per-pass GPU time stayed about 1.1 ms with and without the mirror. The extra view needs its own visibility, extraction, queueing and batching every frame. A smaller target saves nothing.
- **Skipping frames is dearer.** Rendering every second frame cost more, because a camera that is turned back on rebuilds its view state [I].
- So the cheaper settings the owner allowed for the phone ("Mirror reflections can usually be rendered at a lower resolution or frame rate, so there are ways to reduce their cost" (translated)) would not lower the cost.
- **The phone keeps the original's 512 × 128 every frame.**
- [I, not measured] The phone's CPU is about 3–4 times slower per frame (F380), so the mirror would cost about 4–6 ms of a head-cam frame there.
- Only the head-cam pays this cost: the mirror is off in every other view.

To measure it on the phone, the Performance test's Auto cycle has a step `off:mirror` (perf_test `mirror`), which stops the mirror's updates. It only shows a difference while driving in the head-cam.

The phone-resolution frame of the mirror is `local/cam/render/phone/head-cam.png` (1539 × 720, fixed-step render after 300 ticks; private: it shows the original's assets).

## Tyre smoke behind the windscreen

The original draws the world with its smoke first, clears depth and then draws the cockpit
([TYRE_SMOKE_RESEARCH.md](TYRE_SMOKE_RESEARCH.md) section 7.4). DRIG's windscreen panes write
depth in the main transparent pass (`encoded_lamp_owner.rs`), and the reduced smoke buffer was
composed after that pass against the same depth. Every particle outside the car lay behind the
pane and was rejected, so the head-cam showed no tyre smoke at all while the chase view did.

The first pane now opens a span of its own, and `smoke_boundary::draw_before_panes` composes the
prepared smoke just before it. The replay after the pass finds the frame's smoke finished and does
nothing. Views without a pane (chase, bonnet, bumper, replays, a smashed windscreen) keep the late
replay. The rule is about the pane layer, so it holds for every car, track and platform.

## Steering wheel

### What the original does [D]

The cockpit's wheel is not turned by a computed angle. It is an animation clip sampled by the steering command.

- Node [V]: `int_<stem>.pssg` Scene Root / steer_master / steering_wheel. Its children are the render node int_steering_wheel and the hand dummies D_Lhand_Dummy and D_Rhand_Dummy. steer_master's local Z is the steering column, tilted 13.4° down in the Lacetti; steering_wheel's bind is a 90° turn about that axis.
- Clip [V]: set 0 of `int_<stem>_anims.pssg` (Steering, accel, Brake, Clutch, change_up, change_down, HandBrake_on, HandBrake_off). "Steering" lasts 4.0 s, with 121 keys at 1/30 s. It keys rotation and translation of steering_wheel and of both hand dummies; every off-axis quaternion component is 0.
- The interior controls animator (`incar_interior_controls_ctor` (0x84C5F0)) finds the clip; `incar_interior_find_nodes` (0x85C380) finds the nodes.
- Every frame `incar_feed_driver_inputs` (0x85F8F0) reads s = −(vehicle +0xE30), so +1 is full right.
  - For the human driver, `incar_driver_steer_human` (0x858C20) passes s straight to `incar_driver_set_steer` (0x851730), with no smoothing.
  - The AI path, `incar_driver_steer_ai` (0x858B20), is rate-limited.
- `incar_interior_set_steer` (0x84CA10) sets the timer to t = (s + 1) · 0.5 · duration.
- `incar_interior_update` (0x859FC0) samples the clip at t. The key replaces the nodes' local transforms; the slot writer (0xAC67A0) normalises the quaternion.
- Lacetti, relative to the bind at s = −1, −0.5, 0, +0.5, +1: −90°, −58.1°, −1.52°, +54.4°, +89.95° [V].
  - The centre key is one frame late (t = 61/30 s), so straight ahead shows −1.52°, as in the original.
  - Lock to lock is 180° in 31 cockpits; others differ (b05 120°, df3 ±45°, cre −60..+50°; private `local/cam/cockpit/driver/wheel_table.txt`).
- The exterior car's wheel (part 0x47, "SteeringDummy") is turned by the same clip in the non-cockpit scene indices (0x84C820). Which index each view uses was not traced [I].

### The port

- `grid_formats::neanim` reads NeAnim sets (`NeAnimPacketData_L4_KA` keys shared by channels, interpolated linearly; `B1` one-component Bezier). `pssg::read_tree` keeps `NeAnimPacketData_*` nodes as raw data. Every shipped interior and character animation file decodes [V, test `shipped_animation_files_decode`].
- `cockpit::append` finds steering_wheel and the "Steering" clip; each cockpit part under the node keeps its frame relative to the node (Lacetti: 6 parts).
- `turn_wheel` (F627; `animate_interior` since the pedals step), before `drive_present`: s from `cockpit::steering` (below; F627 used −(vehicle +0xE30)), t = (s + 1) / 2 · 4 s; the part's rest = anchor · parent world · T(t) R(t) · its frame. The interior animator is described under "Pedals". The quaternion convention is pinned by the test `shipped_lacetti_steering_clip`: the centre key is the file's bind matrix.
- Deliberate deviation (owner's request, FIDELITY_BACKLOG row 94): the original's wheel follows the raw command, so with the keyboard (+0xE30 is 0 or ±1) it snaps to a full lock. The port's s is the steering the simulation applies to the front wheels instead, whatever the device:
  - each front wheel's (cos, sin) at wheel +0x20/+0x24 (the pair the renderer turns), its toe and rotation offset taken off (`steering_coefficients::update` applies them last);
  - the centre angle a from the two wheels: the geometry gives each wheel cot(a) ∓ track / (2 · wheelbase), so tan a = 2 t₁t₂ / (t₁ + t₂), the harmonic mean of their tangents (the arithmetic mean of the angles if they turn opposite ways);
  - s = −a / (vehicle +0xE54), clamped to ±1; −(+0xE30) when the lock is 0.
  - With the keyboard and the pad (assisted steering) the wheel turns at the front wheels' slewed rate and shows the assist's angle; with a wheel device (unassisted) a = +0xE30 · +0xE54 and s is the raw command.
  - The driver's steering poses and hand targets use the same s.
  - CAMERA_VIEWS §4 item 8 (a capture of the original's wheel) is still open; the RE shows no smoothing for the human driver, so the change stays recorded as a deviation.
- Second deviation (owner's request of 2026-11-02, FIDELITY_BACKLOG row 105: the cockpit wheel still turned "very sharply" on the keyboard):
  - The front wheels follow the original's rate. The original has no ramp for digital keys (PLATFORMS_AND_INPUT_RESEARCH §4); the only softening is the assisted steering's slew, which the port has. Lacetti at rest, full left from tick 0 (`GRID_TRACE_WHEEL`): the applied s reaches 0.96 after 9 ticks and full lock after 10, about 0.16 s.
  - `cockpit::Wheel` therefore limits the shown s to `WHEEL_RATE` = 3 per second while the steering is assisted (vehicle +0xE6C = 1: keyboard and pad): centre to full lock in 0.33 s. F687 had 2 (0.5 s); the owner found it too slow and chose 3 on 2026-11-27 from head-cam comparison GIFs of 2, 3, 4 and no limit. With a wheel device, or while the AI drives the car (+0xE6C = 0, F1696), the shown s is the applied one.
  - The wheel clip, the cockpit driver's arms and hands (`driver::pose`) and the exterior driver's steering pose all take the shown s, so the hands stay on the rim; the front wheels and the simulation are unchanged, so the wheel can lag the car by up to about 0.17 s on the keyboard.
  - It advances by simulation time (committed ticks, so pause holds it) and snaps to the applied s after a reset. `GRID_TRACE_WHEEL=1` prints `cockpit_wheel tick=.. applied=.. shown=..` per tick.
- Not ported:
  - the hand dummies (no driver model yet);
  - the exterior wheel in the other views (left as in F618, so those views stay unchanged);
  - the AI path.

Image proof (fixed-step renders against F625's):
- chase_far, bonnet and bumper are 0 px different. chase_close is 0 px on a rerun; its first run differed in one pixel by 6, which the rerun showed to be run-to-run noise.
- In the head-cam, `--steering 1` (the port's controls: positive to the left) turns the wheel 90° counter-clockwise and `--steering -1` 90° clockwise. Renders: `local/cam/render/wheel`, `wheel_s-1`, `wheel_s1`.

## Pedals

### What the original does [D]

- The interior set's "accel" and "Brake" clips (0.333 s, 2 keys) each key all three pedal dummies (`D_accelerator_Dummy`, `D_brake_Dummy`, `D_clutch_Dummy`) and `D_Rfoot_Dummy`: each pose has one pedal pressed (about 10° on the Lacetti) and the foot on it. "Clutch" keys the clutch and `D_Lfoot_Dummy`; nothing plays it.
- Feed (0x85F8F0, human driver): p = throttle (`0x9961D0(1)`, vehicle +0xE1C) when it is at least the brake (`0x9961D0(2)`, +0xE20), else −brake. `0x9961D0(i)` reads +0xE18 + 4i and negates index 6 (the steering).
- 0x84CC40(p): the pedal crossfade switches at once to source 0 ("accel", p ≥ 0) or 1 ("Brake", p < 0); the accel timer is set to its length · max(p, 0), the Brake timer to its length · max(−p, 0).
- 0x859FC0 samples the sources with weight > 0 through the pedal binding (scene index 0 only), so one clip at a time poses the pedals and the right foot; the right leg's IK follows `D_Rfoot_Dummy` (0x852EC0).

### The port

- `interior_anim::Interior` holds the whole interior set on the nodes it keys (parents first). Each frame a node's local transform is the weighted sum of the playing clips that key it, the quaternion normalised, else the file's. Parts below a keyed node follow it (`AnimatedPart`). The steering wheel and its hand dummies use the same path.
- `cockpit::play` gives the clips each frame: "Steering" from s, and "accel" or "Brake" from p as above. `animate_interior` stores the posed nodes (`InteriorPose`); the driver's four IK targets are those nodes (the left foot stays at its file pose).
- Checks: `driver::tests::lacetti_hands_reach_the_wheel_dummies` also presses full throttle and full brake. Each pedal turns (0.167 and 0.175 rad) and the right foot stays within 1 mm of `D_Rfoot_Dummy`.

## Gear and handbrake

Private notes: worktree camera-dynamics-11a55d `local/cam/cockpit/driver/gear_handbrake.txt` (the full reading, with the per-car table `vehicle_interior_table.txt` and the node scan `interior_gear_nodes_scan.txt`).

### What the original does [D]

Per car:
- The car's `vehicle_interior` row (database.bin, through `vehicle.vehicle_interior_id`) chooses the clips (0x60E310 → 0x860AC0 → 0x861C50):
  - `drive`: left-hand drive reaches with the right arm and the LHD clips, right-hand drive with the left arm;
  - `gearstick_placement`, `gearstick`, `handbrake_placement` and `handbrake_type` (`set_01`..) choose the reach, change and hand-on-handbrake clips of `characters/anims/driver_anims.pssg`;
  - `small_cockpit` rows use `small_cockpit_anims.pssg` instead, with the same indices (the steering poses too);
  - `h_pattern_type` (none, 4speed, 5speed, 6speed) makes the lever an H-pattern knob.
- The gear part needs `LHD_SEQ_GearStick_Dummy` and `sequential_gear_Dummy01` in the interior, and the handbrake part needs `LHD_HandBrake_Dummy` and `handbrake_Dummy01` (0x84CD40). Without them that part does nothing. The five paddle cars (b05, b06, cre, df3, r10) have no gear nodes; b06, cre, r10, bos, c65, fmj, lc7 and spk have no handbrake nodes.

Requests, every frame (0x85F8F0):
- A change of the gear word (+0x196C) asks for a reach: up, or down to a lower gear or into reverse.
- The hand stays on the lever (no return) within 1 s of a shift (+0x1974), at more than 0.9 throttle within 9 m/s of the gear's up-shift speed (+0x191C), or at more than 0.95 brake (manager constants, 0x8613D0).
- The handbrake byte (+0xE38) asks for the handbrake; releasing it asks to let go.

The driver (0x851B20, 0x8573E0):
- States: 0 steering; 1 reach for the lever (the reach clip, 0.5 s); 3 on the lever while the lever clip plays (sequential) or 4 while the knob moves (H-pattern); 2 back to the wheel (the reach clip backwards).
- Handbrake: 5 reach, 7 pull and hold (the hand-on-handbrake clip, the lever's HandBrake_on clip, 0.2 s); on release the lever goes down, then 6 back to the wheel.
- The reach clips are additive. Five variants, from neutral, left, right, to left and to right of the rim, are mixed by where the hand left the wheel (driver_steeringother_wc). They are faded in over the steering poses by the state crossfade (0.05 s).
- Each arm crossfades between its FK pose, the wheel IK, the gear-lever IK and the handbrake IK. The reach is FK for its first 40 % (gear) or 50 % (handbrake), then IK on the lever's dummy; the return is the reverse (`int_*_anim.xml` blend 0.6 / 0.5; arm fades 0.1 s, the right arm's FK 0.3 s).
- The driver's change_up / change_down clips only move the fingers of the hand on the wheel, which the mask zeroes, so they are invisible; only their lengths time state 3.

The interior (0x859FC0, before the driver):
- Sequential: change_up / change_down flick `sequential_gear_Dummy01` about 5° and back (0.267 s).
- H-pattern: a code-made HPatternDummy above the lever carries it. On a shift the lever leaves its gate (second half of its clip), the knob slides to the new gear's `Gear_pos_0N` at 0.6 m/s, and the lever goes into the gear (first half at half speed, held). Gates per kind: 0x85CC41.
- HandBrake_on turns `handbrake_Dummy01` about 16° over 0.2 s; it plays backwards on release.

### The port (`reach.rs`)

- `Setup::read` reads the row and the clip indices; `Lever::load` finds the lever nodes, clips and H-pattern gates; `State::update` runs the feed, the lever and the driver's state machine once per frame with the simulation time since the last frame (0 while paused; a reset starts over).
- `animate_interior` adds the lever clips and the knob (`Interior::worlds_with`). `Driver::pose` adds the reach clips and blends each arm's sources (quaternion sum, normalised; one source is used as solved).
- The original's state 7 also checks "lever down" while the handbrake is still held. Its interior timer has then advanced only one frame, so at 100 fps or more the hand left the raised lever at once. The port goes back only after the release has started (frame-rate dependent, not ported).
- Not ported, or [I]:
  - the knob's rotation interpolation (the port slerps by the same fraction as the translation; the original uses an approximation not decoded);
  - HPatternPointlessDummy's frame (taken as the inverse of the lever's rest frame);
  - car +0x198D (the feed skips gear requests while it is set; meaning unknown, read as is). Car setup sets it to 1 (`standard_car.rs`); the first gear change writes `+0x1970 && !+0x1972` there (0 for the manual and automatic gearboxes), and only the automatic low-speed selection of first gear or reverse clears it otherwise. The feed seeds its previous gear with the first gear it sees after the byte clears, as 0x85F8F0 does. So a standing start in first gear makes no reach at the 1→2 shift; every later shift reaches (2026-11-30 desktop check: lac, s15, bmw, nsx);
  - LOD: the original accepts gear requests only at driver LOD < 2; the port runs them in every view (the driver is drawn only in the head-cam).
- A limb whose interior lacks its dummy keeps its FK pose [I]. Before, a missing `D_Lfoot_Dummy` failed the whole cockpit, so b05, b06, c65 and lc7 had no head-cam interior (since F631).
- Checks:
  - `reach::tests` (state machine, timers, crossfades, steeringother, sequential and H-pattern shifts, handbrake).
  - `driver::tests::lacetti_right_hand_reaches_the_levers` (ignored, GRID_GAME_ROOT): the row, and the right hand within 1 mm of each lever dummy while holding it and back on the wheel after.
  - `driver::tests::every_cockpit_reaches_its_levers`: all 42 cockpits with a row. A hand holding a lever is within 1 µm of its dummy, except nsx and sup (H-pattern, gear 2): the knob is 0.533–0.535 m from the shoulder with a 0.532 m arm, so the solver straightens the arm 2–5 mm short, as the original's does.
  - Renders: the other views and the head-cam at rest are 0 px; at full throttle the right hand leaves the rim about 0.4 s after the 1→2 shift and returns (the lever is below the head-cam's view). The F664 renders showed a reach at the 1→2 shift; on main of 2026-11-30 the first reach is at 2→3 (lac tick 204, s15 101), with the same `reach.rs` and +0x198D writes, cause of the difference not found [I]. Open: the hand makes no reach at the 1→2 shift (F1005; L12 of [LEFTOVER_AUDIT_2026-12-02.md](LEFTOVER_AUDIT_2026-12-02.md)). Per shift the hand is off the rim about 1.5 s (reach 0.5 s, lever about 0.5 s, return 0.5 s; longer under the stay rule). In the head-cam the hand drops below the frame or behind the HUD dial, and the lever is not in view, so the shift is easy to miss.

## Lean

Private notes: worktree camera-dynamics-11a55d `local/cam/cockpit/driver/lean.txt` (with `lean_anchor.txt`, `lean_clips.txt`, `lean_sim.txt`, `dis_857F20.txt`, `dis_860100.txt`). This corrects findings §2.5: the lean reads no car word.

### What the original does [D]

- `incar_driver_glean` (0x857F20, driver LOD < 2) tracks two points rigid with the driver model frame (x left, y up, z forward):
  - the low point (x, 0.75, 0), where x is the interior's D_Lhand_Dummy x (post-init 0x860100);
  - the high point 0.35 m above it.
- Each point's world velocity, by finite differences (0x840710), drives a head-cam spring (Spring S, 0x83E6D0; docs/CAMERA_VIEWS.md):
  - high: damping 13, inertia 10, centering 10, max 1;
  - low: damping 20, inertia 1, centering 3, max 1, no vertical freedom.
  - The constants are in code (0x84E9A0, 0x860100); no file carries them.
- Each offset / max is scaled (high (2, 2, 0.5), low (1, ·, 0.5)), clamped to ±1 and squared with its sign. Each sign of each axis sets one weight directly every frame (0x851CA0, 0x851DC0, 0x851EE0): no crossfade, no rate limit.
- `incar_driver_blend_lean` (0x852660) adds driver clips 5..16 (`d_control_expose_low_*` / `_high_*`, additive static poses) at t = 0 with those weights, in every state.
  - Braking moves clips 8 and 14 (head up to 10 cm forward); throttle 7 and 13; a left turn 5 and 11; a right turn 6 and 12.
  - The high spring moves from about 0.13 g of point acceleration and gives a lateral weight of about 0.06–0.15 at 1 g. The low spring needs about 2 g (kerbs, landings, hits).
- A low-spring magnitude of 0.9 or more starts the blink clip (0x84B4D0). It only blends at LOD < 1, which the head-cam (headless `_x2` body) never shows.

### The port (`lean.rs`)

- `Lean::update` steps both springs once per physics tick with the camera's `spring_step`, as the head-cam (F320). The input is each point's rigid-body velocity v + ω × r, from the runtime's body velocity and angular velocity, interpolated across the frame's ticks. The original finite-differences the points once per rendered frame; this gives no spike on an auto-reset teleport.
- `Driver::pose` adds the twelve clips with weight > 0.01 after the steering, reach and handbrake poses.
- Deviations: the original's post-init seeds the springs' last input with the anchor position, a possible start-up jolt; the port starts from the first velocity (lean.txt §2.5). The blink is not ported (not visible in the head-cam).
- [I]: whether the original reads this frame's or last frame's driver matrix; the respawn reset (vehicle +0x8C) is replaced by the camera's reset rule (new segment or fewer ticks).
- Checks:
  - `lean::tests::lean_clips_follow_the_acceleration`: nothing at rest; braking weights the forward clips (14, and 8 past 2 g); a 1 g left turn weights clip 11 but not the low spring's clip 5; clips 9 and 10 never weigh.
  - `driver::tests::lacetti_hands_reach_the_wheel_dummies`: the anchor x is 0.4846 (lean.txt); full weight on clip 8 moves the head 0.102 m forward, and the hands stay on the wheel.
  - Renders: the other views, the head-cam at rest and at full throttle (tick 200, about 0.4 g, weights under 0.01) are 0 px against the reach build. Full throttle with full left lock (tick 300, about 70 km/h) moves the right shoulder and forearm a little (`local/cam/render/r_lean_turn/pair.png`).

## Gauges

### What the original does [D]

Private notes: worktree camera-dynamics-11a55d `local/cam/cockpit/gauges/findings.txt` (with the motec, lcd and interior shader disassembly).

Files and parser:
- The `<displays type=…>` blocks of `int_<stem>.xml` are read by `interior_xml_parse` (0xA13AC0).
- Types: `analog` (0xA124E0), `analog_dummy` (0xA12A50), `digital` (0xA12770), `indicator_light` (0xA12BF0) and `motec` (0xA12E90). A display whose node is missing is not created.
- Across 43 cockpits: digital 38, indicator 33, motec 23, analog 18, analog_dummy 19. n12, the fallback cockpit, has no xml and no displays.

Updates:
- Every frame `interior_update` (0x9FDE40) updates the displays while the interior is shown.
- The race update feeds them through `interior_feed_displays` (0xA04DB0), but only when the frame's dt is not 0 (no feed while paused).

The values:
- tach = car +0x17A4 (the limiter, rad/s) × the engine audio's displayed ratio (0x414C70).
- speed = car +0x1648 m/s × 0.62137121, so the xml factor 3.6 gives mph.
- gear = car +0x196C as an integer (0 = N, 9 = R).
- boost = the turbo model's value; drift_angle and drift_peak come from the drift scorer.

Digital readouts (0x9E9DE0, 0x99DAC0, 0x9D07F0):
- n = trunc(v · factor), and the gear goes in as an integer directly.
- The text is itoa(n), cut to the leftmost `num_chars` characters and right-aligned over leading zeros; '-' and any other character draw glyph 0.
- The glyphs come from a simple font: `simplefonts/<font>_font.xml` and a 32 × 320 strip in `simple_fonts.pssg`. The strip is stored bottom-up; read upright, glyph 0 is at the top, and the gear fonts read N, 1–8, R.
- The texture is double-buffered (`digital_display_update` (0x99DAE0) uploads the other one), so a readout shows the previous feed.
- The LCD fragment program takes alpha and emission from the same texture. Its other input is a specular map. It has no diffuse lighting term or cube sampler. The emission scale is not always zero by day. Some gears instead use an emissive interior.fx variant: TEmissiveMap × EmissiveMapScale 1.0 × EmissiveFactor.

Motec bars (`motec_set_value` (0x99DDC0), motec.fx):
- AlphaRef = (v − min_value) · ((max_alpha − min_alpha) / 255) / (max_value − min_value) · factor + min_alpha / 255.
- Every texel whose TAlphaMaskMap value is at most AlphaRef shows the "_2" maps, the lit bars.

Indicator lights (`indicator_light_set_value` (0x99DC90)):
- x = factor · v; ScrollU = shift (default 0.5) when cond_min ≤ x ≤ cond_max, else 0.
- ScrollU moves every texture lookup, so the light shows the other half of its maps. The glow is that half of the emissive map; the diffuse halves are nearly alike [V].

Needles:
- `analog_needle_set_value` (0x9D03D0) turns the node about its local Z by clamp(factor · v · sweep / (max − min), 0, sweep), where sweep = acos(Y · Y_max) of the node and its `_max` node, or 2π minus that with `long_way`.
- `analog_dummy_update` (0x9D0920) rests at the `_max` pose and wobbles by 2π · deviation · sin(2π · speed · t).

Backlight (`interior_set_backlight` (0x9FE6A0)):
- The shaders listed in `backlight_shaders` get EmissiveMapScale 0.3 while the player's headlights are on, and their file value (0 for Lacetti) otherwise.
  One shader is an exception: the pass that records the file values (0xA12010) sets "digital drift gauge" (0xD199D8) to 1.0 first, so the drift cars' angle display glows by day (row 754; `dash::DRIFT_GAUGE`).
- 0.3 applies whenever `emissive_scale` is present, whatever its text; without it the default is 0.15.
- All 43 cockpits list the three dial shaders, and most also list their digital speedometer or tachometer display; every file has `emissive_scale` (0.3 or 1.5 in the text, so 0.3) [V].
- When it switches (private notes `local/cam/cockpit/backlight_spec.txt`, static analysis):
  - at race start 0x596440 passes the track's `vehicle_lights_on` to every car (0xA08DA0 → 0x9FE6A0) unless the route is a headlights route: on at Shibuya, Yokohama Docks and the Haruna day routes, off elsewhere;
  - on a forced-night or day/night route the night-lights pass (0x736020, only while the light fade F is above 0) sets each car's lights to (F − d_i)·4 > 0 with no delay for the focus car, and the fade's end turns them all off (0x735BD0): on the Haruna night routes from the first frame; at Le Mans while the headlights' fade is up;
  - 0x602FE0 passes the lighting file's `headlights`, which is 0 on all 23 shipped files [V], at load only.

EmissiveFactor is never set by the code. Its constant-table default is 2.7 [I: whether that default is uploaded].

Which program draws an instrument (0x61AC00 for `interior.fx`, 0x61AF70 for `interior_alpha.fx`) [D]:
- Each bound map gives one bit: diffuse 1, normal 2, specular 4, occlusion 8, emissive 0x10, environment cube 0x20, ambient cube 0x40. The table is searched in the order `int_em` 0x10, `int_sp_em_en` 0x34, `int_di_nm_sp_oc_en_am` 0x6F, `int_di_nm_sp_oc_am` 0x4F, `int_di_sp_em_en_am` 0x75, `int_di_sp_em` 0x15: an exact match, else the first entry that holds every bound map.
- Dial faces, shift lights and gear readouts end at `int_di_sp_em_en_am` (or `int_sp_em_en` without a diffuse map). Its colour is
  diffuse × (sun · sat(N·L) · visible + (back · ½(1 − N·L) + ambient) · ambientOcclusionScales.w)
  + emissive · EmissiveColour · EmissiveMapScale · EmissiveFactor
  + (cube · EnvironmentColour + Phong · specularColour · visible) · fresnel · specular.g.
  It reads neither a normal map nor an occlusion map, and ambientOcclusionScales.w is `fixedao_scale` of the track's lighting file (0.47 to 0.9).
- So a face is nearly black by day: the reflection is small, tinted by EnvironmentColour and scaled by the green specular channel. There is no separate glass.
- `interior_alpha.fx` uses the same programs, blends with SRC_ALPHA and still writes depth.
- ScrollU moves all maps of the face.

### The port (`dash.rs`)

- `grid_formats::interior` reads the displays, the backlight list and simple fonts.
- `pssg::read_tree` keeps `TEXTUREIMAGE` as raw data: `simple_fonts.pssg` uses that older layout. A sample of 120 shipped PSSG files had no other TEXTUREIMAGE node.
- The cockpit now draws its lcd_text.fx and motec.fx draws. Lacetti: 49 parts, none skipped.
- `dash::prepare` (at load) finds each display's parts, decodes the motec maps, the light's emissive map and the font strips.
  - A display's scene subtree can contain other displays. Of 334 resolved display nodes, one bar subtree (`b06`) contains two `lcd_text.fx` draws for gear and speed before its own `motec.fx` draw. Select the bar shader's draws before reading the bindings or assigning parts. Selecting the first descendant lost one tachometer; assigning the whole subtree would replace both LCDs.
  - All 19 tachometers have the same two emission chains through 1×1. Each 256×128 BC1 chain uses 21,864 of 22,112 bytes. Four allocations have nonzero bytes in the last 248 bytes; the corresponding mip data matches the zero-padded copies exactly. `packed_display_dds` bounds the chain using the packed 2:1 vehicle layout before validating the levels. The original lighting and glass bank path still stops at 8×4.
- A few vertices of the shipped cabins hold NaN normals or tangents (29 parts, `bos`, `ccg`, `vip` among them). `vertex_basis.rs` repairs those vertices only; until 27 December 2026 one of them cost the whole part its program and left it too light.
- `cockpit/surface.rs` draws the instrument faces with the program above (`Face::Dial`): the same cabin light, shadow mask, cube and `materials.xml` overrides as the normal-mapped surfaces. Until 25 December 2026 every `interior.fx` material with an emissive map and every `interior_alpha.fx` one took Bevy's `StandardMaterial`, whose dielectric reflectance laid a grey-blue veil over the dials of all cockpits (row 699).
  - Dials without an emissive map take the original's normal-mapped program with no normal map bound; the port keeps the material's own normal there [I].
- `attach` gives each display its own material:
  - LCD: alpha-blended live glyphs with their own emission colour and scale. The surface highlight uses the green specular channel, Phong colour and power, maximum Fresnel weight and the scene's specular light. The standard material is the fallback when the lighting or panel inputs are unavailable. A backlight switch must keep the display's live image bound;
  - gear: the instrument program with the readout as its emissive map;
  - motec: the cockpit light and shadow receivers, with a threshold mask selecting between two face maps and two emission maps. The mask and each map use their own mip chains. When the light or a required input is unavailable, the CPU bar composite remains the base texture;
  - lights: the instrument program; ScrollU moves all its maps, as in the original.
- `feed`, before `drive_present`, runs only while the cockpit is shown and the race runs:
  - digital readouts one feed late; a fractional threshold for the bar display (the fallback composite changes on integer mask levels); ScrollU as `uv_transform`;
  - needle and dummy parts rebuilt like the steering wheel.
- Values:
  - speed and gear as the original;
  - tach from car +0x1894 [I], the engine speed the HUD also shows, because 0x414C70 (the audio's displayed speed) is not ported;
  - boost, drift_angle and drift_peak are fed 0 (not ported).
- Backlight (`dash::backlight`): on a change of the rule above (`Mode::ForcedNight`, the Le Mans `Headlights::intensity` > 0, else `Environment::vehicle_lights`), the instrument faces in the backlight list get the scale as their EmissiveMapScale (a face that kept a standard material: TEmissiveMap × the scale × 2.7); unlit, the file value. Shaders without an emissive map stay dark.
  - The bar display uses its saved emission colour and the switched scale, with the same mask decision for colour and emission. Its threshold and backlight share a per-display buffer, separate from the cockpit light. Of the 19 tachometers and four boost displays, 22 are in the backlight list. The four boost displays also use the interior reflection cube. The [stationary window comparison](SUN_SHADOWS.md#display-material-and-the-direct-light-discrepancy) confirms the direct-light correction both in replay and in a new daytime render. The separate LCD speed digits in batch07 have lower contrast than in the native client. The night controls below cover the bar display only.
  - The file value is 0 in 33 cockpits, so by day nothing changes there; 10 cockpits (911, c6r, ccg, ccx, cre, df3, fmj, je4, spk, stk) save 1 on some backlight shaders and fmj also 10, so those glow by day and dim to 0.3 when lit, as 0x9FE6A0 sets them [D; a capture of the original is open].
  - The system starts once the race runs and skips the first state when it is off and every file value is 0 (the constructor's state, as drawn).

Checks (the older F627 and F672 comparisons predate the bar material change):
- An independent installed-asset check matched one indexed display mesh to its XML node in each of the 23 cars. The 19 tachometer masks have ten R8 levels each, the four boost masks eight each. All 222 levels fit their data blocks. Trailing allocation padding, when present, was 255 zero bytes. This checks the inputs, not GPU filtering or visibility.
- The batch07 installed-asset test also passed through the application's loader: 19 tachometers and four boost gauges, each with a nonempty set of parts disjoint from the digital readouts. It checked the prepared image chains and independent uniform updates. This covers the nested speed and gear case that failed in batch06.
- Of 81 resolved digital draws, 66 use the LCD material and 15 use `interior.fx`. Counting **readouts** rather than shader instances, the LCDs split 24/12 unswitched and 21/9 switched at saved scales 0/1 respectively. The two digital strips have zero RGB and varying alpha; the third strip has opaque alpha and 2,058 nonblack texels. All 66 LCD specular maps have eight levels (10,936 BC1 bytes). The batch12 application test verified the uploaded levels, linear formats, live image handle and glyph bytes, and the return to each saved scale after switching backlight.
- On the Supra LOD1 frame, the same six indexed positions occurred once in ownership and once in the new bar material. The live threshold was 205/255 with zero emission. The seven 128×128 inputs included a six-face environment map. This tests the static boost display, not a changing boost signal.
- `dash::tests::readouts_follow_0x9d07f0`: leading zeros, overflow and '-'.
- `shipped_needles_sweep_to_their_max_nodes`: on 350, cam, gto, ply, rx7, s15 and sky, the turned Y axis reaches the `_max` node's within 2e-3.
- `interior::tests::displays_backlight_and_fonts_are_read`.
- Renders (Lacetti):
  - at rest: gear "1" in red, "000", the idle bars;
  - after 600 ticks at full throttle: gear "5", "133" (the HUD shows 214 km/h = 133 mph), the bars at about three quarters, shift lights 1–3 lit and the limit light off.
  - chase_close, chase_far, bonnet and bumper: 0 px against F627.
- Render (Nissan 350Z, `--car 350`, 10 displays: 2 analog, 8 analog_dummy): at rest the speed needle is at 0 and the tach at idle; after 500 ticks at full throttle the speedometer reads about 140 mph (HUD 225 km/h) and the tach about 6 krpm.

- Backlight renders (`--hidden`, against F672): Lacetti by day: head-cam, chase_far and bumper 0 px, chase_close and bonnet 1 px each (the system leaves Lacetti untouched by day, so this is the single-pixel drift F672 also saw [I]); Lacetti on Haruna route 1 (night) head-cam: only the dash display changes (6004 px, lit cyan); fmj by day head-cam: 1112 px, only the small lower displays (file scale 10 against 0 before).
- `dash::tests::every_cockpit_backlight` (ignored, needs GRID_GAME_ROOT): all 43 cockpits have at least one backlight shader with an emissive map and parts.
- Batch07 rendered the 19 tachometers and four boost gauges in daylight, plus a moving Lacetti, three forced-night views and a full light switch on Le Mans. The latter needed 1,280 ticks: at tick 1,100 the accelerated clock had reached daytime but the real-time fade was still running. The light reached zero at the tick-1,255 observation and the backlight switched off. All 21 events in the shorter capture remained identical.
- Seven matched GPU captures each contain one indexed bar draw on the scene colour target. The Lacetti threshold rises from 0.815306 at idle to 0.889589 at full throttle. At night the idle threshold stays at 0.815306 and the emission scale increases from zero to 0.3. The two boost controls share the same 205/255 threshold, but only the switched material lights up. These checks cover the bar shader; the separate LCD shader postdates batch07.
- Batch12 rendered 35 daytime cockpits, a moving Lacetti, five forced-night views and the 1,280-tick Le Mans switch. All 42 runs reported the expected display counts (330 instances in total). The first 21 lighting events on Le Mans match the shorter batch07 capture exactly. The backlight switched off after headlight intensity reached zero at the tick-1,255 observation. The `b06` load reports all eight displays, including both digital readouts and the tachometer.
- On the stationary Lacetti the four sampled face regions have a mean absolute error of 1.85 RGB8 against the native client, down from 60.01. All 588 comparisons within ±3 pixels improve; 13 of 6,348 at ±11 do not. This comparison concerns the face, not the glyphs. The separate speed draw uses `000` with emission scale zero by day and 0.3 at night. The moving control reads `057`.
- The day/night LCD captures distinguish a switch from a saved scale. On `spk`, speed changes from 0 to 0.3 and gear from 1 to 0.3. On `fmj`, revs change from 1 to 0.3 but the unswitched gear stays at 1. Each of these four readouts uses identical glyph bytes in both views. The two RX-7 drift readouts have separate images even when both read `00`. These observations check rendering and switching, not the missing drift or boost feeds.
- All 22 indexed LCD draws in 12 captures matched their mesh, glyph, specular mip and uniform inputs. The separate whole-frame PNG check matched **11/12** after repeating `b06`. Both daytime `fmj` captures differed from the fleet frame above the instruments, by one RGB8 level at 42 and 33 pixels respectively. The two captures agreed exactly before and after the LCD draws at all 12 rev and four gear pixels, and all three final images agreed at those pixels. The whole-frame check remains negative.

The Murcielago's cabin at midnight at Le Mans looks like the original's picture from the same car: the display, the gear digit and the warning lights have the same colour and strength, and the Supra's lit dials in Shibuya agree within three levels (pods 73 63 59 in the original, 71 60 56 here). Both confirm the backlight scale 0.3 and EmissiveFactor 2.7 [V].

Not verified: the digit orientation against the original's screen (font strip order [I]).

## Driver

### What the original does [D]

- Model: `characters/models/driver_model.pssg`, one SKINNODE `body_x4` on 75 skin joints (a 3ds Max biped, `Bip01`, with fingers, roll bones, face bones and belt dummies) plus five plain NODEs in the joint tree: the IK hints `LA_hint`, `RA_hint`, `LL_hint`, `RL_hint` and `Bip01 Footsteps`. Its 16 `skinTransformLocal` instances (body, helmet and visor shaders) are named `_x1`..`_x6`.
  - 0x85D960 sorts them into six level-of-detail slots, numbered by the digit after `_x` minus one (0x84A9D0).
  - 0x85D310 picks the slot per driver. For the player it uses slot 1 whenever the view sets DisableDriverHead (driver node +0x170, from view +0xFD by 0x84E440).
  - Slot 1 holds only `_x2`: the body without helmet and visor. So the head-cam shows arms, hands and torso, and no head. The same slot puts the player's animation LOD at 1 (no face clips).
- Seat: 0x861C50 places the model on the interior's `D_bip_position` (the identity in every cockpit). The cockpit clip "Neutral" (`int_<stem>_driver_anims.pssg`, weight 1, 0x84BA20) seats the skeleton.
- Steering poses (0x851730, 0x852030):
  - with L = max(−s, 0) and R = max(s, 0), the clips 1..4 of `characters/anims/driver_anims.pssg` (`d_lhd_steer_toleft`, `_left`, `_toright`, `_right`) are added with weights min(2L, 1), max(2L − 1, 0), min(2R, 1) and max(2R − 1, 0);
  - a clip below 0.01 is skipped;
  - these clips are differences [V]: zero quaternions for bones they leave alone, small deltas elsewhere.
- Blend: the evaluator (0xACD760, 0xACD500) adds weight × value per slot with no weight normalisation; the slot writer normalises each quaternion (0xAC67A0). So a rotation is Neutral plus the weighted deltas, normalised, and a translation is the plain sum.
- IK (0x852EC0 legs, then 0x852FD0 arms; the arms weighted by the steering source of their crossfades, 1 in the steady state):
  - targets: `D_Lfoot_Dummy` and `D_Rfoot_Dummy`, then `D_Lhand_Dummy` and `D_Rhand_Dummy` (children of `steering_wheel`, keyed by the interior "Steering" clip);
  - the solver is NeAnimIKLimb (0xB00000) with the constructor's flags (0xAFF960): rotate the end, do not invert the bend.
  - With p0 the upper bone's world position, L1 and L2 the lengths of the lower and end local offsets, and d = target − p0:
    - the bend-plane normal is n = dir × (hint − p0), normalised, and u = n × dir;
    - beyond reach the limb points straight at the target;
    - otherwise c = (D² + L1² − L2²) / (2·L1·D), and the elbow is p0 + along·dir + perp·u, with perp = sin(acos c)·L1 in double precision and along = ±√(L1² − perp²) with the sign of c;
    - with |c| > 1 the limb folds along dir.
  - The upper and lower bones get frames with X along the bone and Y = n; their old twist is discarded. The end takes the target's rotation. Translations stay.
  - The description was checked by emulating every instruction of 0xB00000–0xB01ADC against a Python model: 150 random cases (in reach, out of reach, too close, with random flags) agreed, quaternion signs included (private `local/cam/cockpit/driver/ik_emu/`).

### The port (`driver.rs`)

- `grid_formats::scene::read_skin` reads the skin's joints, inverse bind matrices and instances. `mesh::read_object_meshes` now also keeps each vertex's four joints and weights (`Mesh::skin_weights`).
- The `_x2` instance is drawn as `car0/interior/driver/body`, as a Bevy `SkinnedMesh`. It is an interior part, so it shows in the head-cam only. NoFrustumCulling, because the bind-pose bounds do not follow the seated pose.
- Lighting follow-up (7 December): the installed `_body_x2` has 1,162 vertices and 1,738 triangles and references `character_body_rd4.fx`, with diffuse, normal, specular and tint mask textures. Two Jarama head-cam draws match those counts and use creation 710, `character.cg.fp_new_body`, with the screen light mask at S3 and independent suit tints. The head-cam binds the source body material already used by the exterior driver to the same skinned instance, initializing its light even with the launcher defaults that do not enable track grading. It uses the original unbaked maps; the baked tint remains the standard-material fallback. The matched Lacetti/Le Mans and Supra/Jarama port frames verify material admission and darker sleeves and gloves. All seven driver tests and the unchanged **56/59** regional gate pass (see [the verification entry](../log/F1182.md)).
- Each frame, before `drive_present`:
  - `s` as for the wheel (`cockpit::steering`; the original: −(vehicle +0xE30));
  - the Neutral and steering poses are blended as above;
  - the legs, then the arms, are solved (`ik::reach`) with this frame's FK;
  - the joints are written as children of the body part.
- Not ported:
  - breathing: `driver_breathcf_wc` (four sources, 0.7/0.7/0.7/0 s) advances every frame, but what feeds it was not traced (private `findings.txt` §2);
  - face clips: no effect in the port's configuration. 0x85DA80 plays the blink (clip 141, every U(4, 7) s) and the second face clip (142, every U(7, 15) s) only at animation level 0 [D]. On the medium set no driver reaches level 0 (its cap is 0), the head-cam driver is at level 1, and its `_x2` model has no head; only ultra (characterQuality 4) and the replay set give the focus driver level 0 in views without DisableDriverHead (F684);
  - the suit tint: ported, see "Suit tint";
  - the drivers seen through the windows and in the opponents' cars: ported, see "Drivers outside the head-cam".

Checks:
- `driver::tests::level_of_detail_slot_reads_the_digit_after_x`.
- `lacetti_hands_reach_the_wheel_dummies` (ignored, GRID_GAME_ROOT): one drawn part (`_x2`), 80 joints and 75 skin joints. At s = −1, −0.5, 0, 0.5 and 1 both hands are within 1 mm and 1e-3 rad of their dummies.
- Renders (Lacetti, `local/cam/render/driver*`): gloved hands on the rim at rest and following it to both locks (`driver/turns.png`). Chase_close, chase_far, bonnet and bumper: 0 px against F630.

Not verified: the suit colours and the arm shape against a capture of the original.

## Drivers outside the head-cam

The original switches a driver's meshes within one frame. The port fades an opponent driver's level change over 0.4 s like the car's (F708, CAR_LOD "Fades"); the player's driver switches at once.

Private notes: worktree camera-dynamics-11a55d `local/cam/cockpit/driver/exterior_drivers.txt` (static analysis; the original was not launched).

### What the original does [D unless marked]

- **Placement** (0x861C50 player, 0x862300 opponents, from 0x862850): the car's `D_bip_position` node is moved under the car root and the driver model under it.
  - That node comes from `cars/<stem>/<stem>_anim_dummies.pssg`, cloned into each car LOD root (0x8FA030). It is the identity in all 43 files [V].
  - So every driver sits in the car frame, seated by its car type's "Neutral" clip (`int_<stem>_driver_anims.pssg`), and is drawn wherever the car is.
  - The player's driver in the exterior views is the same model and seat as in the head-cam.
- **Level of detail** (0x85D310, every frame after the camera):
  - each driver's distance is d = |car root − camera| · tan(fov/2) / tan(0.47996554) (the 55° reference of the car LOD); the focus car's is 0;
  - desired level = clamp(⌊d / 10⌋, 0, 5), at most 4;
  - drivers are served nearest first; each takes the first level at or above its desired one whose cap is not used up; none left hides it.
- **Caps** (`raceload.jpk#characterlodsettings.xml`, parser 0x848E50 [V]), levels 0..4:

  | set | 0 | 1 | 2 | 3 | 4 |
  |---|---|---|---|---|---|
  | low | 0 | 0 | 1 | 3 | 99 |
  | medium (default) | 0 | 0 | 1 | 5 | 99 |
  | high | 0 | 0 | 2 | 5 | 99 |
  | ultra | 1 | 0 | 2 | 8 | 99 |
  | replay | 1 | 0 | 2 | 4 | 99 |
  | FE | 0 | 0 | 0 | 0 | 0 |

  - The set follows the "vehicleDrivers" option, characterQuality 1..4 (default 2, `system/hardware_settings_config.xml` [V]); replays use set 5 and the front end set 6 (0x607BC0).
  - characterQuality 0 ("off") loads no driver at all, the player's included (0x8F2A60).
- **Meshes** (0x84A930): level 0 and 1 draw `_x1` (with helmet and visor, 3300 triangles), 2 `_x3` (1082), 3 `_x4` (484), 4 `_x5` (200); `_x6` never.
  - A view with DisableDriverHead draws the focus driver's headless `_x2` instead. cameras.xml sets it for the head-cam, bonnet, bumper and the replay wing and rear views of every car [V]; the chase views have no driver parameter, so the head shows.
- **Result on medium:**
  - the player takes the one level-2 slot (`_x3`);
  - the five nearest opponents get level 3 (`_x4`), the rest level 4 (`_x5`).
  - An opponent whose desired level is 4 (beyond 40 FOV-scaled metres) takes level 4 even when level 3 has room.
- **Animation** (0x85DA80): at level 2 and coarser, no IK, no lean, no reaches, no face clips; the player's steering poses still run (animation flag +0x2C = 0).
  - The opponents' animators find no steering, gear, handbrake or pedal nodes, so they hold the Neutral pose [D; I: rests on the attach order, a live check is open].
- **Passes** (0x84A810): the player's driver draws in the colour, shadow and reflection passes; the opponents' in the colour pass only.
  - In the exterior views the player's driver follows the body's damage deformation (0x8494C0); the opponents' never do.
- **Tints:** every driver's suit and helmet, the player's included, are tinted from its livery's suit (see "Suit tint").

### The port (`exterior_driver.rs`)

- `exterior_driver::prepare` (at load) reads the model (`driver::Model`, all six slots), the medium caps and each opponent car type's Neutral pose.
- `spawn` (first frame) creates:
  - the player's exterior driver: the cockpit driver's skeleton, skinned, every slot 0..4 under one root;
  - each opponent's driver: its Neutral pose baked into static meshes once per car type (no joints), with NotShadowCaster.
  - Materials follow the car material path's rule for the head-cam driver: the diffuse map, roughness 0.7, opaque; the visor too [I: its shader is not decoded].
- `present`, after `drive_present`, each frame:
  - places each root at its car's drawn pose (`replay::drawn_pose`: the replayed one in a replay) · model offset (the player: `Driver::root`, as the cockpit);
  - in a replay, shows the player's driver whole whatever view the race is driven in (`camera::own_car`), its hands at the angle of the recorded front wheels (`cockpit::steering_with`);
  - computes the levels with `levels` from the driving camera, the vertical FOV as for the car LOD [I];
  - shows one slot per driver, `_x2` for the player in a DisableDriverHead view;
  - hides the player's exterior driver in the head-cam (the cockpit draws its own) and the bumper views;
  - poses the player's skeleton with `Driver::exterior_pose`: Neutral and the steering poses for the wheel's s.
- The car reflection cube (F670, off by default) leaves out the player's exterior driver like the player's car (`exterior_driver::PlayerDriver`); the opponents' drivers are drawn in it with their cars (docs/CAR_REFLECTIONS.md 4.1).
- `GRID_EXTERIOR_DRIVERS=0` leaves them out (comparisons).
- Not ported:
  - the vehicleDrivers option (the port uses medium), the replay and front-end sets, and ultra's level-0 animation (lean and leg IK);
  - the player driver's damage deformation;
  - the cars without a driver (vehicle +0x3910, meaning open).

Checks:
- `exterior_driver::tests`: the level rule on the medium and ultra caps (the focus car first, five opponents at level 3, a far opponent at level 4 with level 3 free, the front-end set hides all), the slot rule (never slot 1 by level), and the shipped caps (GRID_GAME_ROOT: medium (0, 0, 1, 5, 99), ultra (1, 0, 2, 8, 99)).
- `driver::tests` (all three cockpit tests) pass on the refactored `driver::Model`.
- Renders (Lacetti, Donington, 300 ticks; worktree camera-dynamics-11a55d `local/cam/render/`, private), against the F666 build:
  - with the drivers: the head-cam and bumper 0 px, the bonnet 1 px; chase_close and chase_far change only inside the car's rear window (`r_ext`);
  - `GRID_EXTERIOR_DRIVERS=0`: chase_close, chase_far, bonnet and bumper 0 px; the head-cam 2 px with a channel difference of 1, repeatable and not explained (0 px with the drivers on);
  - chase_close turned 69° to the side (free look): the driver seated behind the cage, helmet under the roof (`r_ext_side_zoom.png`);
  - twelve cars from grid slot 12, tick 30: the changed pixels lie only in the cabins of the player's car and the cars ahead (`r_ext_opp30_mask.png`); log `exterior_drivers ... opponents=11 posed=11`, `seats=12`.
- Not measured: the frame cost (twelve drivers of 200 to 1082 triangles; the opponents' are static meshes without joints).

## Suit tint

Private notes: worktree camera-dynamics-11a55d `local/cam/cockpit/driver/suit_tint.txt` and `suit_tint/` (static analysis by a subagent, the shader programs disassembled with `tools/disassemble_packed_grid_shader.py`; the original was not launched).

### What the original does

- **Shader** [D]: the body pass `character.cg.fp_new_body` and the helmet passes `fp_new_head` / `fp_new_head_cheap` compute, with m = TTintColourMask.rgb at the mesh UV,
  albedo = diffuse.rgb · saturate(tintColour1 · m.r + tintColour2 · m.g + tintColour3 · m.b + saturate(1 − (m.r + m.g + m.b))).
  - So red mask texels take tint 1, green tint 2, blue tint 3, black ones keep the diffuse; alpha is the diffuse alpha. Specular and fog come after, untinted. The multiply is in gamma space.
  - Registers: body c17..c19 (mask s4), head c19/c21/c23 (s5), head_cheap c16..c18 (s2).
  - [V] The masks' R, G and B regions do not overlap (body: 29 % R, 6 % G, 32 % B, 34 % black). The visor shares the helmet's mask, but every visor triangle lies on black.
- **Data** [V]: `driver_suit` (database.bin, 23 rows): `id`, `name`, `tint1..3` as "R,G,B" in 0..255 (0x5F5240 parses and scales by 1/255). `vehicle_livery.driver_suit_id` picks the suit: 224 of 343 liveries use 0 (white), the ten `_hero` liveries 1. Lacetti `lac_00` wears 5 "nevada" (201,0,44 / 0,0,0 / 0,0,0).
- **Code** [D]: the race loader 0x6138D0 builds each car's DriverInfo in 0x60E310 (tints by 0x84D260); 0x860AC0 keeps them in the driver record (+0x40/+0x50/+0x60); 0x861C50 (player) and 0x862300 (opponents) set tintColour1..3 (w = 1) on the body and head shader groups through 0x84E610. The player has no separate rule: a `_user` livery with the car descriptor's flag +0x1A4 takes the three packed custom colours (+0x198..+0x1A0), the same words the car's livery colours use [I: the team colours]; a `_user` livery without it gets suit 0.

### The port (`suit.rs`)

- `suit::read` finds each car's livery `file_string` (`<stem>_NN`: the player's 00, the opponents' as their livery textures, `opponent_livery` in main.rs) in `vehicle_livery` and returns its suit; a livery not in the database keeps the untinted diffuse.
- `suit::tinted_dds` bakes the formula into the diffuse once per suit, every mip level (the mask's level of the same size, else its base at the nearest texel), as a BGRA8 DDS. Baking the 8-bit gamma-space diffuse is the original's gamma-space multiply; filtering the product instead of its factors differs only at mask edges [I].
- The head-cam's driver gets the player's suit (`driver::append`); the exterior drivers one material per shader and suit (`exterior_driver::spawn`).
- Not ported: the `_user` custom colours (the port has no `_user` livery).

Checks: `suit::tests` (the formula; the shipped suits with GRID_GAME_ROOT); renders against F682: bonnet and bumper 0 px, the chase views only inside the rear window, the head-cam only on the arms (red and black for Lacetti livery 00), twelve cars only in the cabins (F684).
