# Track readers: every shipped route (F399)

Status: 2026-10-18, Claude Code. Goal: make more of GRID's tracks load in the
port, priority Yokohama (freestyle arenas, Drift Battle), Detroit (Demolition
Derby, street races), Spa, Haruna. Result: Yokohama, Spa, Milan, Shibuya, San
Francisco and Detroit now pass every headless reader; Yokohama route 0 is the
sixth circuit ([YOKOHAMA.md](YOKOHAMA.md)). Existing tracks are unchanged (solo
lap times identical before and after, section 4).

Evidence (ignored, this worktree's `local/track-readers/`): `survey-before/`
(today's main, before any change), `survey-readers2/` (after), the stage and
stream outputs below, `jpk` scan notes.

Tags: [V] observed in the files, the executable or a run; [I] interpretation;
AUTHORED: a port choice with no original counterpart.

## 1. Tools

- `tools/route_survey.sh EXE OUT [TICKS] [GLOB]`: the solo-AI survey
  (`grid-opponent-race --route R ROOT CD01 BP01 1 16000 ai`) over every shipped
  route but the front-end garages; one line per route.
- `grid-route-readers` (grid-probes, read-only):
  - `stages ROOT ROUTE` runs each reader of the headless race and the app on its
    own file (collision archive, boundary, grid, progress, AI line, start
    lights, entities, ornaments, objects, props, tracksplit, land, trees, sky)
    and prints `ok` or the error, so a failure names its file;
  - `streams FILE` lists every render stream kind/format and the sources with
    nonfinite half2 ST words;
  - `nodes FILE ELEMENT [N]` prints PSSG nodes of one element with attributes.

## 2. Survey before (main 2393a9e, solo AI, 16000 ticks)

`local/track-readers/survey-before.txt` [V]. The error is what grid-opponent-race
printed; the file is from `grid-route-readers stages`.

| Track (routes) | Error | File |
|---|---|---|
| spa_francorchamps (0-3) | `nonfinite half UV` (before: `VCQTC packed count limit exceeded`) | `objects.pssg`; `route_N/track.jpk` chunk `qt_11_11_10_01_11` (9 materials) |
| milan (0-5) | `unsupported collision primitive` | `objecttypes.pssg` (`TEMPLATESHAPESPHERE`) |
| usa/detroit (0-7) | `unsupported collision primitive` | `objecttypes.pssg` (spheres) |
| usa/detroit (8-9) | `unsupported mesh stream kind/format` | `objects.pssg` (`Normal/half4`) |
| japan/haruna (all) | `collision archive entry count unsupported` | `route_N/track.jpk` (532 chunks) |
| japan/okutama (all) | `expected one typed entity child` | `route_N/objects.ens` |
| japan/shibuya, usa/san_fran, usa/washington (all) | `unsupported mesh stream kind/format` | `objects.pssg` |
| japan/yokohama_docks (all) | `nonfinite half UV` | `objects.pssg` |

Since F350's survey, Donington routes 1-3 and Nürburgring route 3 lap (the lap
timing was generalised in between).

## 3. Reader changes

### 3.1 Half-float texture coordinates may be NaN [V]

`grid-route-readers streams` on `objects.pssg` [V]: Yokohama has 10 sources
whose ST/half2 stream holds 0xFFFF words (one source: the first 567 of 1487
vertices are all FFFF,FFFF); Spa 3 sources with 0x7FFF/0xFFFF words; Detroit 1;
Haruna's `tracksplit.pssg` too. Both words are binary16 NaN. The reader rejected
the whole file. Now `mesh::read_meshes` decodes them exactly (NaN kept, as the
normals already were) and counts the vertices in `Mesh::nonfinite_texcoords`.
[I] The original uploads the halves to the GPU unchanged, so these vertices
sample undefined texels; whether they are referenced by drawn triangles was not
checked. No app fallback was added (rendering is Codex's area): the Yokohama
start renders without visible defects.

### 3.2 `Normal/half4` [V]

Detroit's interleaved 48-byte objects (`!WOB`, `!LOB`, …; offset 20 within the
stride) store normals as four halves. The reader takes x, y, z. Tangent/Binormal
`half4` were already skipped by the existing "other encodings" rule.

### 3.3 Sphere collision shapes [V]

`TEMPLATESHAPESPHERE` with `radius`, `shell` 0.02, `props physparams.xml#sBalloon`
(Milan 9 nodes: `col_sphere_low/med/top_shape`, radius 0.36-0.91; Detroit 2,
radius 1.64 and 2.24). `entities::Primitive::Sphere { radius }`. The collision
catalogue retains both spheres and cylinders (F462, BOX_CONTACTS.md "Cylinders
and spheres"). `entities collision_spheres=N` counts shapes, not enabled
contacts; see [finite initial bodies](#finite-initial-bodies).

### 3.4 Sixteen VCQTC materials; sheet mask is a dword [V]

The packed triangle's material is `b & 15`, so a chunk can name 16 keys; Spa's
`qt_11_11_10_01_11` has 9. The authored limit was 8. The original tests the
sheet flag as `test dword [shape+0x290], 1 << (b1 & 15)` at 0xAEAFE5 (Capstone
5.0.6 on `local/compatibility/grid-unpacked.exe`: `movzx ecx, byte [ecx+1]; and
ecx, 0xf; shl edx, cl; test [ebx+0x290], edx`). `packed_contacts::Settings::
sheet_mask` is now `u32` (was `u8`); `Track` allows 16 keys per chunk. Values for
≤ 8 materials are unchanged.

### 3.5 More than 512 collision chunks

Haruna's `track.jpk` has 532 entries (`jpk` scan [V]); `Track::read` and
`grid_population::build` allowed 512 (an inspector bound, not an original
limit). Now 4096. The population grid's own cell bound (1024 × 1024) still
applies.

### 3.6 Group barrier prototypes (AUTHORED stand-in)

Detroit's `concrete_block_long_01` and Washington's `chnfen_e_group1` are one
ornament placement each (identity, Detroit y offset -0.06) of a mesh laid out
in world space over 146 m and 540 m [V]. The F357 barrier stand-in made one box
of the whole extent and failed its 100 m check. When the whole extent fails and
the prototype has one placement, each connected part (1 mm weld) of at most
10 m horizontally becomes its own box; longer or flat parts stay non-solid.
Every prototype of the five earlier circuits passes the old check, so their
boxes are unchanged. Washington then had more than 8192 route boxes and failed
`unsupported entity collision box count` on routes 0, 2, 5 and 7. Since F520 the bound is the
original's 10,000 fixed objects, and single placements wider than 10 m both ways
(`chnfen_e_group3b`, `group4`) get the part rule too ([CAREER_LOCATIONS.md](CAREER_LOCATIONS.md) §3).

### 3.7 Breakables standing on a cylinder

Yokohama's `gg_barrel.max` (77) breaks, but its intact shape is a cylinder,
which is not a static route box, so `Catalog::read` failed with "breakable
entity without a collision box". Such templates are now counted in
`Catalog::unported` (kept static, as armco), like other templates the port
cannot break. Since row 20 (F462) cylinders are route shapes, so the 77
barrels break.

### 3.8 A template without an initial behaviour [V]

Okutama's `objecttypes.pssg` has one `TEMPLATEENTITY`,
`armco_02_end_right.max`, with two subentities and a constraint but no direct
`TEMPLATEBEHAVIOUR` (its behaviour types exist but nothing selects them). It is
placed 4 times on route 0 and twice on each of routes 1-5. The reader asked for
exactly one behaviour and stopped with `expected one typed entity child`, so
no Okutama route loaded. (The backlog's "more than one typed child" was a
misreading of that message; no Okutama node has a duplicate typed child.)

In the original [D, decompiled through `tools/re/grid_re.py`]:

- the template check `0x7C0F20`, run per template at level load by `0x7D7B00`,
  prints `[WARN] Error - no initial behaviour for %s` and goes on; any failed
  check also clears the template's initial behaviour (+0x38);
- the load pass `0x7D6BA0` resets every instance with `0x7D6760(0,0)`, which
  follows instance +0x90, then template +0x2C, then the initial behaviour
  +0x38. When that is null it returns without calling `break_entity`
  (`0x7D5180`), so no component is added. The other two per-instance steps
  (`0x7C52C0`, `0x7BD860`) only place lights and cloth from components.

So such an instance exists (its id, transform and links stay) but has no
renderable, body, shape or cloth. Since F663 `entities::read` does the
same; two or more direct behaviours are still an error. Tests:
`a_template_without_initial_behaviour_places_an_entity_with_no_components` and
`purchased_okutama_routes_read_their_entities`. The other failures of
`0x7C0F20` are listed in section 3.9.

### 3.9 All checks of the template check `0x7C0F20` [D, survey O]

Every check that fails prints a `[WARN]`, sets a fail flag and goes on; at the
end any failure clears the template's initial behaviour (+0x38), so every
instance of it is placed without components as in section 3.8. No check stops
the level load. The checks, in order:

1. template +0x38 (initial behaviour) null: `Error - no initial behaviour for %s`;
2. the initial behaviour's properties (+0x38) null: `initial behaviour for %s
   has no valid properties`;
3. for each subentity (list +0x30, next +0x38): its rigid body (+0x34) has no
   resolved props (+0x44): `rigid body %s in %s has no valid properties`;
4. for each shape of that body (list body +0x2C, next +0x74): shape template
   props (+0x70 -> +0x34) null: `shape %s in %s has invalid properties`;
5. for each behaviour on a shape (list shape +0x7C, next +0x34): its properties
   (+0x38) null;
6. for each constraint (template +0x3C, next +0x34): +0x148 (props) null:
   `constraint %s in %s has invalid properties`;
7. for each component change of the initial behaviour's type (+0x38 -> +0x30
   -> +0x34, next +0x30) whose target (+0x34) is a `TEMPLATESUBENTITY`
   (0xE7A770) and whose operation is `add` (+0x2C; set by the reader 0x7CF1B0
   when `operation == "add"`): fails when that subentity's body has
   `infMass` 0 (+0x41) and its props do not set `defaultAlwaysAllowed` (props
   +0xA4, written by 0x7D0F40; +0x48 is the resolved props pointer, read by the
   rigid-body reader 0x7D0DD0 from the `props` attribute into +0x44):
   `initial behaviour for %s has a non infinite mass default state`.

Survey of all 16 shipped `objecttypes.pssg` with the `raceload.jpk`
`physparams.xml` tables (18 shape, 15 rigid-body, 9 behaviour and 22
constraint props; `local/r254/template-check-survey.txt`) [O]:

- checks 2-6 never fail: every props reference resolves;
- check 1 fails once: Okutama `armco_02_end_right.max` (section 3.8);
- check 7 **passes** for the five finite-mass templates with 11 bodies: Milan
  `gg_misc_balloons_01_a/b/c.max` and Detroit `gg_ad_inf_01_a/b.max`. Their
  initial behaviour adds three (balloons) or one (inflatables) subentities whose
  bodies have `infMass = 0` and `props = physparams.xml#rbDefault`, which has no
  `defaultAlwaysAllowed`. That is the **default** at +0x44, not the
  **active** props at +0x48. The original survey missed a shape override.

#### Finite initial bodies

[D, O] At `0x7D7B00`, `0x7B85A0` runs **before** `0x7C0F20`. The latter
reads +0x48, then byte +0xA4. See [body overrides](JOINTS_RESEARCH.md).
All eleven sphere templates use `sBalloon`, which specifies
`bodyOverride="#_rbBalloon"`, `collisionDetection="0"` and mass source 1.
`_rbBalloon` sets `defaultAlwaysAllowed="1"`, `gravityScale="-0.1"`,
`windResistance="0.02"` and `turnOffTime="+inf"`. Thus the finite-mass
exception is used even though no body names those properties directly.
There are 60 Milan placements over six routes and 57 Detroit placements
over eight. The earlier count conflated template references with instances.

[O] Milan route 0, original race, 505 consecutive presentation intervals:
match the unique (vertex span, triangle count) pairs of the component
meshes to the object bank, then the submitted world transforms to the
13 placements of the matching type. Each placement has **three** component
draws per pass per interval. Colour and shadow registers 0–3 and velocity
registers 68–71 agree for all 19,695 component samples. All three parts
move for four placements, with up to 5.82 m translation from the first
sample. The other nine keep constant matrices. This proves submission and
selective motion; it does not prove pixel visibility, collision response,
the activation rule or the behaviour of Detroit in a live race.

[O] The four moving sets change on precisely the same 444 of 504
successive intervals. With eyes recovered on 481 frames, their placement
origins stay within 88.27 m of the eye, and the nine stationary ones
remain at least 191.39 m away. A submitted car passes within 9.38 m of
a stationary placement; another moving placement never gets closer than
47.93 m to a submitted car. Thus a simple current nearest-drawn-car
radius cannot explain the split. These views cannot distinguish a
player-centred volume from a camera-centred one or an initial decision.

The tethers are measurable without guessing from the movement of a mesh
origin. Join each `TEMPLATETRANSFORMABLE.sid` to the parent of the
component draw and remove its authored draw transform from the submitted
matrix. All 39 recovered component matrices then start within 0.001 per
element of their placement. Transform each `TEMPLATELINKPOINT` by its
own component. Segment zero goes from the placement origin to `ropeend0`;
subsequent segments go from `ropestartN` on one body to `ropeendN` on
the next (ignore the exporter suffix after `_link`). Across the four
moving sets the ratio to the authored length ranges from 0.99990 to
1.01500, median of the twelve segment medians 1.00042. The largest
**sphere centre** displacement is 3.69 m. Detroit supplies one end per
template versus five link points for each three-part Milan template.
These distances support a tether constraint, not a prescribed animation
of the mesh origin or any particular force law.

[D] `0x7B8380` counts nonnegative `ropeend%d` link indices for the
template at +0x60. During behaviour application `0x7D5180` calls
`0x7BDA30` after component creation. This searches **other active bodies
on the entity** for a matching `ropestart%d`, caching parsed indices at
link +0x78 (start) and +0x7C (end). Any unmatched end goes to the world
at the placement translation (+0x70); index zero is not a special case.
It sets the point flag (+0x170) on a fresh joint request and passes the
two points to `0xA74670`. This is the one-row tension-only point branch
already covered in [the joint study](JOINTS_RESEARCH.md). The optional
render side is separate: `0x7BAFF0` uses the manager at +0xBCA4,
`0x826790` resolves the rope root and shader, and `0x80C210` prepares
the index source. Rendering a cord would not itself supply its forces.

[D] The **rope count** also controls the parking radius. `0x7C1DD0`
first copies active properties (`0x7B8F40`: radius 50). `defaultAlwaysAllowed`
sets request +0x134 even for an initial body. Independently, if body
+0x3C → component +0x3C → template +0x60 is positive, `0x7C1E22`
overwrites request +0xE8 with **100** (`0xCAFBDC`). `0xA742E0` maps
these fields to constructor +0x131 and +0xEC; `0xB11F40` links an
initially active body and squares the radius into +0x3FC.

The world end supplies a one-body item: `0x7BDA30` sets the second
body to null and the fixed flag to one. In `0xB7B850` the check for
item +0x0C set **or** +8 null precedes the contact/joint split at
+0x0F. It enables [parking](BODY_SLEEPING.md) for the island even
without collisions. If all physical centres are farther than the radius
from the **player body**, status 2 parks the island (`0xB24DF0`, zero
linear and angular velocities). Any centre back in range wakes it
(`0xAD6480`, `0xB106E0`); equality is in range. The port's later
settle-first policy for falling debris is unsuitable for buoyant bodies
with infinite turn-off time.

[O, I] On all 481 Milan frames with an eye, consider every submitted
car centre within 12 m of that eye as a possible chase target (1,301
samples, including duplicates). Using the nearest initial sphere of each
island gives at most 95.30 m for the four moving placements and at least
179.48 m for the other nine. This supports the code path without
identifying the physical player position from a draw. This sequence
contains no observed crossing of the boundary.

[O] A placement references an ENS alias, not the template name directly.
Resolving those aliases and applying the initial component changes across
the installed banks finds three templates with a repeated renderable.
Each has three bodies sharing one root, with one render stream under
each distinct `sid`. Reading the entire subtree for every component gives
nine draws per placement instead of three. Across Milan's six layouts
this counts 540 rather than 180 placed draws, independent of visibility.

[D] `collisionDetection="0"` disables contact, **not** inertia. Only
`sBalloon` specifies this among the 18 shape property records in the
race bank. `0x7B9433` tests props +0x30, writing the boolean at +0x84
in the common request. For a sphere `0x7C6A98` passes this subrecord
16 bytes into the outer request. `0xA73588` tests outer +0x94 and
`0xA735B0` writes descriptor byte +0x79. `0xA75960` constructs a
kind-3 sphere (`0xB4A560`, radius at +0x240), despite the tentative
FixedJoint label in the objdiff pilot. The constructor passes the
descriptor at +0x10 to `0xABC7D0`: common +0x69 becomes shape +0x15
at `0xABC96F`. Both shapes need this byte set for a contact
([pair gates](JOINTS_RESEARCH.md)). The sphere still supplies mass
and bounds, unlike a missing shape.

The port applies this flag independently of drawing and simulation.
Dropping initial components would contradict these draws. Checks 2-6
are not ported either: a missing props reference
makes the reader or the dynamic-props catalogue return an error instead of
placing the entity without components. No shipped file trips them.
FIDELITY_BACKLOG rows 362 (check 7) and 363 (checks 2-6).

#### Wind on rigid bodies

[D] The job after the post update in [frame order](JOINTS_RESEARCH.md)
is `0x7BB150`. It needs a wind provider and a positive step count
(`0xA71BD0`). It traverses the selected physics body's list
(`0xA71D70`, `0xA692B0`), checks that the live entity component owns
that body and tests `windResistance` on the **active** properties.
Only `_rbBalloon` specifies this attribute in the race physics file.

- `0xA69B30` wraps `0xB147E0`. Merge the shapes' body-space bounds
  (`0xAD37D0`, `0xAD35C0`). From the centre take a quarter of the
  **full** span in either direction on each local axis, six points
  in total. Transform each by the body's published matrix. Neither
  a single query at the mesh origin nor six corners give these points.
- At each point request [wind](SOURCE_VEGETATION.md#vehicle-wake-exposure)
  in nonzero mode with scale **0.3**. In `0x7E0EA0` this scales the
  directed ambient term, leaves the vortex alone and scales the local
  contribution by **sqrt(0.3)**. Below one, the exponent passed to
  `pow` at `0x7E0FB4` is the double 0.5 at `0xCBC4F8`; at or above one
  the local multiplier is one. This distinction was immaterial to trees
  (1) and cloth (1.5).
- Subtract the body's **point** velocity (`0xA697C0`). For relative speed
  `s > 0.0001`, apply force along the relative flow with magnitude
  `min(windResistance * s², mass * s / (6 * dt))`. The second term uses
  `0xA69370` and the input delta, not the adjusted substep. `0xA695F0`
  forwards to `0xB0FC30`: accumulate the force and the torque of its
  lever arm about the physical centre. This is post-step work, not an
  extra position displacement during rendering.

[O, I] Test the combined angular momentum of all three parts about the
world tether. Ideal internal tensions cancel, and the world tether has
no moment about its fixed end. This permits testing the external forces
without estimating any tension. Use successive recovered sphere centres
and rotation axes, mass 1 per shape, solid-sphere inertia with the shell,
and upwards gravity of 0.981 m/s². Use only adjacent moving intervals
with clock samples, rejecting the stationary stretch and gaps. Compare
the observed change minus the gravity contribution with the integrated
predicted torque over 15 steps. No fitted coefficient or phase. The
414 windows per placement overlap; they are not independent trials.

| Milan placement | RMS without drag | Six forces sampled at centre | Six distinct points | With vehicle wakes |
|---|---:|---:|---:|---:|
| a02 | 2.484 | 0.234 | 0.055 | 0.055 |
| b01 | 1.041 | 0.428 | 0.417 | 0.071 |
| c03 | 2.666 | 0.342 | 0.055 | 0.055 |
| c05 | 2.295 | 0.337 | 0.054 | 0.054 |

Units are kg m²/s. The six-point estimate beats zero drag in all
1,656 windows. Only b01 has predicted wake exposure. Reconstructing
trajectories from successive submitted cars, including shadow-only
submissions, reduces error on all 28 exposed windows (end frames
4194–4221): RMS 1.602 without wakes, 0.983 scaling them by 0.3,
**0.261** with the square root and 1.774 at unit gain. Hidden cars,
the exact wake history and numerical differentiation remain sources of
error. This checks a force law with observed poses, not a forward
simulation or the initial activation rule. In particular, do not infer
a universal activation radius from the four moving placements.

**Forward check [I].** Start with authored placements, local centres,
radii, link points and zero velocities. Integrate translation and rotation
with buoyancy, six-point wind and a projected impulse solve at each taut
link. The experiment uses a 0.2 error reduction and 15 solver iterations;
these are test settings. Use the 444 moving steps (19.262 s) as a common
clock, retaining state across the stationary interval. Compare to the
recovered centres only after integration. Over all twelve spheres the
position RMS is 1.632 m static, 1.203 m with buoyancy and tethers,
0.092 m adding wind and **0.030 m** also adding vehicle wakes from the
previous sample. Sampling the next instant gives 0.034 m, one solver
pass gives 0.057 m. The wake case's 90th percentile rotation error is
still 18.5°, so centre agreement is not full orientation parity.

Separate stability exercise: all 117 placements on 14 layouts reduce to
13 distinct template/transform pairs in Milan and 11 in Detroit.
Twenty seconds at 16 ms, ten iterations, no cars, all active: maximum
length/rest 1.00776 and 1.00001 respectively. These Detroit numbers
are predictions only.

#### Tethered scenery in the renderer

An entity contributes one instance of each intact renderable root,
even when multiple rigid components refer to that root. Each component
still contributes its own shapes and link points. The active shape
properties control contact generation independently of the damage
switch: turning off contacts keeps the index, mass and bounds. Of 15
installed rigid body records only `_rbBalloon` has positive wind
resistance. `sBalloon` is the only one of 18 shape records to request
both a body override and disabled contacts.

All 4,405 shape nodes in the installed object libraries resolve to
13 distinct property references. Eleven of those nodes request
`sBalloon`: nine in Milan and two in Detroit. These are counts of
template shapes, before placing instances on a layout.

`grid-app/src/tethered` accepts connected, world-anchored assemblies
of non-contact single-sphere bodies with indexed ends. It matches
starts and ends by index, using the placement as the fixed end when
there is no matching start. Rest length is measured between the
transformed points, not between sphere centres. Each body controls
its own draw subtree, including its reflection. The transform subtracts
the local sphere centre before applying the moving centre and attitude.
The physical positions are placement-relative for precision.

Keep the binding on a separate draw even when its material, vertex
layout and spatial cell match a static batch. The startup merge bakes
the initial transform into vertices and removes the source entity.
This can leave the entire simulation running with no visible motion:
the first Milan and Detroit tests passed the solver and placement
checks but both tracked surfaces held still for all 199 frame pairs.
Disabling the merge on the same binary restored motion in all 398
pairs. The shared batch filter excludes bound parts at both cell sizes.

The offset is visible. Projecting the surface of the upper coloured
balloon in one Milan assembly at rest puts its centre near (902, 233)
in a 1280 × 800 view. Its sphere centre projects to (903, 179).
In a Detroit view the corresponding projections are (644, 444) and
(643, 351). The difference follows from the model-space bounds and
shape transform, not a screen correction. A screen-space motion check
must rotate this offset with the body.

The scene solves translation and rotation at 16 ms driving ticks.
It uses the six-point forces above, previous completed wake, 15
projected impulse iterations, 0.2 error reduction and the 100 m
player-centred island rule. The iteration settings are approximations.
For multi-tick frames the focus and wake are frame samples. A large
time jump runs at most the last 32 steps at that focus. The viewer
has no physical player and advances all islands.

Presentation interpolates the last two live states or reads the replay
time without advancing the simulation. Each body retains 16,384 recent
samples with momentum and at most 8,192 older samples (one per eight
ticks plus gap boundaries). Long parked spans require only endpoints.
Time before the retained window shows the authored rest pose. A cut
discards the future. Only the dense window guarantees exact momentum;
an interpolated older pose has no saved velocity. Restart clears both.

**Rope visibility [O].** Across the complete Milan07, SF08 and SF12
captures, each trace created 797 vertex shader objects. Exactly one
matched the rope program in each, with identical bytecode across all
three. None of the 1,501,371 shader binds or 4,829,024 draws used it.
This includes the later shader creations missing from the initial
loading-screen inventory. It supports enforcing lengths without
adding visible lines. It does not rule out a different program or
an unobserved view rendering a line.

## 4. Survey after

`local/track-readers/survey-readers2.txt` [V] (before the barrel change, which
only affects the breakable catalog):

| Track | Loads | Solo laps (2 requested) |
|---|---|---|
| donington 0-3, nurburgring 0-3, istanbul_park 0-3, long_beach 0-5, jarama 0-1 | yes | the 22 output files (laps, state hashes, contacts) byte-identical to the survey before |
| **yokohama_docks** 0, 1, 7, 8, 9 | yes | 2 valid (route 0: 72.320 / 71.185 s); route 2 one valid |
| yokohama_docks 3-6 | progress: 3-gate placeholders of the freestyle arenas, not timed | — |
| shibuya 0-7 | yes | 2 valid on every route |
| milan 0, 2, 4, 5 | yes | 2 valid (route 0: 122.747 / 120.058 s); route 1 DNF after 1 lap; route 3 progress `start` split |
| **usa/detroit** 1-7 | yes | 2 valid (route 1: 91.590 / 89.295 s) |
| usa/detroit 0 | yes | wrecked, 0 laps |
| usa/detroit 8-9 (stadium) | yes | 1 valid of 2 |
| usa/san_fran 0, 1, 6 | yes | 2 valid; 2, 5 DNF; 4 wrecked |
| usa/washington 1, 4, 6, 9 | yes | 2 valid; 3, 8 wrecked; 0, 2, 5, 7 box bound (all 2 valid since F520/F523, [CAREER_LOCATIONS.md](CAREER_LOCATIONS.md) §7) |
| spa_francorchamps 0-3 | yes | retired, 0 laps (AI, not a reader; open) |
| le_mans 0-1, jarama 0 | yes | wrecked, 0 laps (as before) |
| haruna 0-9 | no | `grids.pssg` `expected unique grid marker`; progress `point_to_point`; AI `links do not form one loop`; `tracksplit.pssg` NaN UVs now read |
| okutama 0-5 | yes (F663, §3.8) | every route finishes 2 laps solo (routes 2 and 5 count 1 valid lap of 2 on F653) and runs a 12-car race to a winner |

The table is the state of this reader work. The current survey of every layout
(2026-12-22, 94 of 101 runs finish) is in [LONG_BEACH.md](LONG_BEACH.md) §6.

12-car AI races, 2 laps, DF01 and the characteristics [V]
(`local/track-readers/detroit{1,8}-12car.txt`):

- Detroit route 8 (`detroit_stad_L`, the Demolition Derby stadium): 11 cars 2
  valid laps, car 11 one; winner 1:37.136, last +35.792; 15057 car-contact
  records.
- Detroit route 1 (`detroit_v1`): 9 cars retire with terminal damage between
  ticks 6480 and 12830, most near (-45..-84, 553..562) at about 1.95 laps;
  only car 7 finishes (4:36.208). Not a reader fault; open.

## 5. Open

- ~~Point-to-point progress, the `start` split, Haruna's subroute grids and
  open AI line~~: done in F407 ([TOUGE.md](TOUGE.md)); Haruna routes 0-8 and
  Milan 3 now lap, the Yokohama arenas run Freestyle in the app.
- ~~Okutama `objects.ens`: an entity with more than one typed child~~: a template without an initial behaviour, §3.8 (F663).
- ~~Spa: the solo AI retires~~: the packed-contact material check still stopped
  at 8 keys; fixed in F425 ([SPA.md](SPA.md)). Spa, Milan, Shibuya and San
  Francisco route 0 race ([STREET_CIRCUITS.md](STREET_CIRCUITS.md)).
- Detroit route 0; Detroit stadium laps. (~~Washington wrecks~~: every route laps solo since F517/F520, CAREER_LOCATIONS §7.)
- ~~Washington's route box count after the group parts (section 3.6)~~: F520.
- ~~Static cylinders and spheres are not route collision~~: route shapes since
  F462 (BOX_CONTACTS.md "Cylinders and spheres").
