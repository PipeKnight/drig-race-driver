# Ordinary graphics reference acceptance

The owner accepted the F1164 result on 7 December 2026 after examining the
matched crops and per-region figures. **56 of 59** regions meet the original
numeric criterion: an absolute relative error no greater than 10% in each
of luma, contrast and saturation. The decision accepts the three documented
exceptions for integration; the numeric gate and the three masks remain
unchanged.

The fixed images use registered Le Mans, Istanbul and Jarama cameras,
vehicle poses and settings. The score is **17/17, 18/19, 21/23** respectively.
Luma is the median Rec. 709-weighted RGB8 code. Contrast is the difference
between the 90th and 10th luma percentiles. Saturation is the median of
`100 × (max(R,G,B) − min(R,G,B)) / max(1,max(R,G,B))`. Errors below are
relative to the corresponding original statistic. Crops may be magnified
for review; measurements always use the original pixel coordinates.

| Venue and registered region | Mask pixels | Median luma, original → port | Contrast, original → port | Median saturation, original → port |
|---|---:|---:|---:|---:|
| Istanbul, background through fence (`wire-common-background`) | 5,274 | 24.1404 → 24.8596 (+2.979%) | 15.9920 → 16.9174 (+5.787%) | 11.1111% → 9.0909% (**−18.182%**) |
| Jarama, left grandstand (`crowd-left`) | 6,500 | 50.7032 → 48.6350 (−4.079%) | 52.4340 → 44.1112 (**−15.873%**) | 15.2174% → 15.3846% (+1.099%) |
| Jarama, yellow flag (`yellow-flag`) | 1,431 | 177.9988 → 114.8616 (**−35.471%**) | 149.5424 → 154.8908 (+3.577%) | 45.1613% → 45.5645% (+0.893%) |

## Istanbul: background through fence

- **What the name means:** `wire-common-background` is a fixed set of
  samples within the fence rectangle at `(18,464)` (254 × 43). The
  original fence draw and the port's fence-hide and wire-marker controls
  exclude the wire itself. The 5,274 remaining coordinates include
  spectators behind the fence, as well as dark pit scenery. They are
  neither a mask of the fence material nor a mask of spectators alone.
- **What differs:** Median saturation is 11.111% in the original and
  9.091% in the port. The absolute difference is about two percentage
  points in a dark, low-saturation region. The previous renderer had
  +22.271% contrast error and +35.000% saturation error. With the shared
  placement correction, the larger contrast error enters tolerance.
- **Known cause already corrected:** The port was multiplying the
  authored placed-ornament basis by a local LOD node matrix. On the
  diagnostic fence it adds 90° about X and leaves a horizontal fence.
  The original instanced and individual-slot render paths use the
  placed record. Three captured instances match 27/27 native packed
  basis words; the corrected basis intersects 14/14 projected sample
  sites instead of 0/14. The engine now uses the authored basis
  throughout the placed ornament LODs, separately from entity and
  damage hierarchies. See [Track scenery LOD](TRACK_LOD.md).
- **What remains to establish:** The unresolved median shift is spread
  through the backing, not established as one fence shader problem.
  F1164 changes 4,387 pixels in the final mask; 260 go below the lower
  saturation bound despite meeting it in both native and the prior
  port image. 224 of those overlap the native pit draw bracket, but
  substituting native final pixels for the *entire* pit bracket in an
  offline control leaves the saturation error unchanged at −18.182%.
  The complementary hold reaches −3.571%. The original fence draw
  changes support texels outside the common-background mask; a final
  mask pixel can still depend on that support through Swig.
- **Actual F1164 stores:** A RenderDoc transfer matches the registered
  PNG exactly. Grouping by the maximum number of active cutout-span
  lanes in each pixel's four scene taps gives 1,807 / 3,291 / 176 pixels
  for 0 / 1 / 2 lanes. Their pre-Type2 RGB10 mean absolute errors are
  5.045 / 12.525 / 19.769 codes; after Swig they are 6.688 / 15.909 /
  21.288. The one-lane group contains 431 of the 554 pixels which meet
  the saturation lower bound in the original but miss it in F1164.
  At `(95,482)` the port span writes neither lane, so that pixel
  still stores `(17,23,32)` even though a neighboring port tap writes.
  The activity join localizes the largest cohort before Swig, while
  the 77 losses without a nearby span write still require a backing
  and neighborhood comparison.
- **Where to continue:** Match actual two-sample fence/pit color and
  depth ahead of the resolve, then the pre-Type2 RGB10, exposed Swig
  and final store at the same coordinates. Keep depth/coverage distinct
  from emitted color and the later neighborhood mix. For example, at
  `(95,482)` the original after the pit draw stores RGB10 `(82,80,87)`;
  isolated half-contributions are `(73,68,71)` and `(8,11,16)`. The
  earlier port's opaque samples were both `(17,23,32)`. D24 comparison
  with installed geometry identifies 8/14 tested original lanes at the
  pit plane. For S0 the actual Istanbul fence uses wrap/trilinear 1×;
  the Le Mans slat uses 4× anisotropic minification. Recover the
  material/variant rule before changing the sampler. Preserve the
  shared 1× SSAO/Day input and ordered 2× object and pane spans, and run
  the Istanbul roof and Le Mans slat regression checks after changes.

## Spectator lighting across the three views

F1583 still passes **56/59**. Compared with the historical F1164 table,
the Jarama crowd contrast is now 43.858 (−16.356%) and flag luma 121.261
(−31.875%). Istanbul background saturation is unchanged. The separate
Shibuya night view is useful for tracing the renderer but is not one
of the 59 regions.

On Shibuya the G428 spectator draws share one set of light inputs.
Both the standing meshes and the distant cards use the clothing mask
and three palette colours before lighting. The shade factor attenuates
direct light, not ambient or back light. The route's light direction,
packed colours, shadow strength (0.61) and fog law agree with the inputs
used by the port. Fog starts at 30 m and reaches its 0.2 cap after
another 100 m. The original interpolates fog from the vertices; the
port evaluates distance at the fragment. Matching the constants does
not verify pose, normals, per-person shade, palette or overlap.

**Which pixels depend on spectators?** In three fixed Vulkan views the
unmodified F1572 binary reproduced all three saved frames pixel for
pixel. In separate diagnostic runs, replace only the final standing
mesh or billboard RGB with a constant, retaining coverage and depth.
Count a response when either run moves any final channel by more than
40 RGB8 codes. These are sensitivity counts, not a segmentation mask:
neighbouring samples, reflections and postprocessing also contribute.

| Region | Mesh response | Card response | Either | Total |
|---|---:|---:|---:|---:|
| Istanbul `wire-common-background` | 982 | 443 | 1,356 | 5,274 |
| Jarama `crowd-left` | 2,154 | 4,356 | 5,550 | 6,500 |
| Shibuya right barrier, x=[670,1280), y=[423,492) | 18,416 | 7,909 | 20,939 | 42,090 |

Two negative controls rule out simple changes to the common renderer:

- Ignoring the spectator shade grid matches Istanbul's saturation but
  raises contrast to 23.846 versus 15.992 in the original (+49.11%).
  It visibly lights people under the pit roof. Jarama contrast remains
  outside tolerance (−13.93%). At the Shibuya barrier only 70 pixels
  change by more than 12 codes; missing grid shade cannot explain a
  broad difference there.
- Removing the clothing tint brings Jarama contrast into range but
  shifts luma to +28.47% and saturation to −31.16%. It also raises
  Shibuya barrier luma by 27%. The material is sensitive to palette
  choice; this does not establish a palette error for a given actor.

To separate appearance from lighting, compare the same placement,
clothing page, pose and surface normal before grading. For Jarama,
separate the flash from the clothing sample first. No probe replaces
the ordinary renderer or counts as a new passing region.

### Washington: light on spectators and shadows on the ground

The owner's F1638 film is a useful stress test for a change of sun angle.
The three takes (`lap4k`, `lapnew`, `crash4k`) override only Washington's
`lighting.xml`, changing height/rotation from 154.3/56.1 to 69/54 degrees.
The route still supplies the same `route.clm`. Separate two questions:

1. **Which spectators see the sun?** `install_card_lighting` samples the
   static grid once at each placement's XZ. The standing mesh carries
   the result in tag bit 22 and the card in its vertex data. Both ordinary
   paths in `crowd_preview.wgsl` use the current light direction but this
   fixed visibility. With Washington's `shadow_strength=0.850`, a shaded
   placement retains 15% of the direct term. Ambient, back light, the
   normal, clothing and fog still matter. The shader does not test the
   live street shadow at the person.
2. **Does a spectator cast a shadow?** At the time of this film both the
   standing actor and the card batch had `NotShadowCaster`. Changing the CLM lookup cannot
   produce a silhouette on a pavement, seat or wall. A view-facing
   rectangle is not a suitable opaque caster.

At 39.000 s (frame 2340, zero based), the left pavement is sunlit and
the opposite side dark. Within 40 m horizontally of the stopped player
at tick 920, **325/325** ordinary placements are marked shaded, on both
sides of the road (215 and 110). They are `m_cr`/`f_cr`, not grandstand
rows. The same test near the impact aftermath at tick 160 gives 327/327.
The route total is 7,669/22,328, matching the renderer after excluding
the five officials. The actual elevated stands on approach are different:
within 50 m of the car at frame 675 (11.250 s, nearest tick 7241), only
10/574 `m_gr`/`f_gr` placements are marked shaded. Neither radius counts
visible pixels. A stale shade flag explains why opposite pavements can
get the same attenuation, not every dark shirt in the elevated stands.

**Did the original draw crowd shadows?** A plugin lookup in
[Sun shadows](SUN_SHADOWS.md) and a packaged `crowd.cg.vp_shadow` are
not proof of a draw. The SF08 and Milan07 D3D9 captures contain 13,476
and 23,313 indexed crowd body draws, plus 360 and 481 card draws.
Neither trace interval uses the identified crowd shadow variant. As a
second check, bracket three presentations per route by render target,
depth surface and viewport. SF08 frames 3971/4061/4151 have 1,060
draws in the two 1024² world maps; Milan07 frames 4155/4275/4395 have
984. No identified crowd program appears in those maps or in the 72
focus-map draws. The same six colour passes include 275 crowd-family
draws, including props. Shared generic depth programs can have many
material names. This does not exclude other geometry, settings or
routes. In particular it does not establish a Washington reference
silhouette. Treat adding one as a visual improvement request until
there is direct evidence for it in the original.

**What the port does now** (rows 490 and 491). The stored flag was made for
one sun position. While the current sun is within 2 degrees of the route's
own sun, the flag decides as before, so authored lighting is unchanged.
From 2 to 8 degrees away the flag gives way to the live sun-shadow map
(`live_shade` in `crowd_billboards.rs`), sampled once per person by
`crowd_sun_visibility` in `crowd_preview.wgsl`: 2.3 m above a body's origin
or 1 m above a card's fragment. A person's own shadow therefore does not
darken them. The shader looks for the light that casts shadows: Bevy sorts
lights without shadows first, so in the baseline look the fill light, not the
sun, has index 0. `crowd_card_shade live=` in the log prints the share: 0.000 on
Washington, Milan, Donington and Shibuya with their own lighting, 0.176 on
Le Mans, 1.000 with the moved Washington sun above.

Near bodies and officials also cast sun shadows; cards still do not. The
original's races never submit people to the shadow maps ([Sun
shadows](SUN_SHADOWS.md#people-in-race-shadow-passes)), so this part is an
addition, not parity. It follows `[video] shadows`: on with high and ultra on a
computer, off below that and always off on the phone (owner, 2026-12-25).
`GRID_CROWD_SHADOWS=0` or `1` overrides it for tests.

For comparison, hold camera, pose, palette and exposure fixed, vary only
the sun, and check both the people and what they stand on. Use the
authored sun as the reference for original parity. Test a second route,
both levels of detail, transitions and shadows off. Keep the existing
grid as a control: globally dropping its attenuation failed the earlier
comparison. This is separate from loss of the whole shadow mask during
reflection preparation (F1616).

### Shibuya: shaded rows at the first left turn

The right barrier in G428 cannot answer how spectators look under
a grandstand roof. For that question use the original G453 drive on
route 0, looking across the yellow turn arrows at stand 1317. The
roof, the spectator rows behind the catch fence and the advertising
panels below it are separate references. All 172 `m_gr`/`f_gr`
placements in the ten rows are marked shaded in `route.clm`. That
flag attenuates direct light; it does not measure illumination from
the fixtures around the stand.

The 800 × 600 original is a moving, compressed recording. The F1572
comparison uses static cameras estimated from the chevrons, roof and
background signs. Use the paired views at 1:1 for visual inspection.
They do not match motion blur, traffic, exposure history or individual
poses and cannot extend the 59-region score.

The shaded rows look darker in the port, especially on approach.
Mean Rec. 709 luma in RGB8 codes, without enhancing either image:

| Original frame | Row strip, half-open x, y | Original | Port | Port ignoring spectator CLM | Panels below, original → port |
|---|---|---:|---:|---:|---:|
| 265 | 113–267, 185–202 | 85.25 | 60.51 | 61.62 | 92.84 → 64.90 |
| 275 | 304–503, 157–181 | 70.42 | 60.19 | 61.18 | 84.18 → 64.15 |
| 281 | 407–543, 127–155 | 65.59 | 57.77 | 58.63 | 89.35 → 68.10 |

Moving the row strips up or down by two or four pixels preserves the
direction of the difference. For context the G428 right-barrier mean
was 73.40 → 70.39, but the two original recordings have different
capture conditions. The row strips also contain fence and background.
Suppressing spectator CLM changes their mean by at most 1.11 codes;
the larger difference extends to the panels. Keep the shading.
Compare the same turn with matched camera motion and exposure history,
including the facade and panels, before attributing the difference
to a particular material or to grading.

## Jarama: contrast of the left grandstand

- **What differs:** Its P90−P10 luma range is 52.434 native versus
  44.111 in the port. Median luma and saturation are already within
  tolerance. At several of the brightest native pixels the late
  camera-flash draw is a larger effect than the early card color.
- **What is measured:** At native draw `61303400`, two camera-flash
  quads contribute as much as roughly 200 RGB8 codes per channel at the
  largest sampled discrepancies. The post-flash bracket agrees with
  the retained raw pre-Type2 store within one RGB8 code over the
  registered grandstand's adjacent four-tap footprint. The flash
  footprint reaches 162 of the 650 brightest native pixels. Holding
  those final colors offline would give −7.513% contrast error; this
  is an attribution control, not an ordinary pass.
- **Separate early error:** Eight exact port pixel-history queries on
  the paired crowd renderer yielded 15/16 card lanes. Thirteen match
  the native model's exact card anchor; none of those thirteen has the
  same palette. Two others use different anchors. Binary16 truncation
  is proven for the original card UV and lower corner, but the
  isolated port change improved neither grandstand: Jarama contrast
  went to −16.251% and Istanbul right-crowd saturation moved from
  +8.943% to +10.288%. That change is not part of this release.
- **Where to continue:** The fixed comparison has no `Driving` resource;
  the existing flash clock only advances from `Driving`, so the
  reference view lacks live flash events. A separate scene-time trial
  starts stationary events (first at 0.116667 s) and changes 995
  Jarama pixels, none in the locked masks. It loses the Le Mans left
  grandstand on contrast (+6.732% → +13.509%) and scores 55/59 on its
  F1162 base; it is excluded from delivery. Recover the source event
  clock, original random stream consumption, camera-eligible cell and
  actor ordering, animated attachments, and the encoded additive
  blend with the installed clamp/linear flash texture. Compare the
  rendered contributions at pre-Type2 and at the final view. Retain
  the separately measured card coverage, material variants and CRT
  appearance issue on the unflashed bright pixels. See
  [Camera flash material and timing](CROWD_ANIMATION_RESEARCH.md#camera-flash-runtime-material).

## Jarama: luma of the yellow flag

- **What differs:** Median luma in the fixed mask is 177.999 native,
  114.862 before the scene-clock change and 121.261 after it. Shape,
  fold lighting and silhouette vary. Contrast and
  saturation are already within tolerance. The packaged flag moves
  and publishes both sides with solved positions, pre-integration
  normals calculated after attachment updates, and separate authored UVs.
  It does not use a recorded flag pose.
- **What is measured:** 959 of 1,431 mask pixels are changed by the
  original flag draw and survive through the original scene boundary.
  A RenderDoc replay of the identical Jarama PNG from F1162 confirms
  the authored cloth shader supplies all eight median-band port taps.
  The RGB10 mean absolute error is 199.716 codes over the 959 native
  flag pixels before Swig. For example, at `(928,207)` the original
  pre-Type2 store is `(1023,695,134)` and the port is `(265,243,69)`.
  At those eight taps, projected normal dot sunlight ranges from
  −0.261 to +0.087 in the port versus +0.368 to +0.642 in the original.
  The unshadowed CPU colour model using port inputs gives 85.811 RGB8
  MAE; substituting the original normal gives 49.187, and substituting
  original normal and diffuse together gives 8.461. This is an operand
  comparison with approximate mip filtering, not a held-pose render.
  In the exact ordinary one-step Rust solver comparison, the authored
  one extension pass beats 0/2/3/5 passes on 1,405 Jarama and 923 Le Mans
  observed steps, including the high-residual subsets.
  Native sampled wind fields fit different world-initialization
  histories; a newly constructed fixed view starts its own field
  at generation one. The observed original generation is not a
  route parameter.
- **Startup versus registered pose:** The registered draw's first
  42-vertex span matches all three attachment positions exactly in
  an independent Jarama live run. Across that run's 1,575 observed
  epochs, mean free-vertex displacement from the registered draw is
  991.222 mm at the first pose and at least 139.452 mm thereafter.
  The earlier original uploads also differ substantially despite
  coincident pins. This identifies the actor across runs without
  establishing the registered solver epoch or permitting pose reuse.
- **Temporal control:** Keep the registered pose, lens, scene, lighting,
  60 Hz delta and 27 × 53 mask fixed. Delay the capture by requesting
  1, 16, …, 166 frames after the same 240-frame benchmark warm-up.
  The twelve mask medians span 113.84–176.53 (median 145.10). The number
  of warm pixels (R − B > 30, a coverage proxy only) spans 789–1,028,
  compared with 930 in the reference. At normal scale both the extent
  of the lit fold and the amount of sky in the rectangle change. See
  [the matched solver inputs](CROWD_ANIMATION_RESEARCH.md#from-cached-geometry-to-changing-fold-light).
  Retain the original 56/59 score: these frames are neither a new gate
  nor evidence that a selected later frame matches the reference time.
- **Same-fold check:** The five consecutive native frames centred on
  the registered image are now available. The replay of merge 61304019
  matches the entire reference PNG in RGB. On each frame, keep only
  pixels in the original rectangle that changed at one of the two cloth
  draws and retained that RGB through the scene store. All 4,822 such
  samples are covered by the isolated Vulkan draw. All belong to the
  back pass and have full Day visibility. The diagnostic uses the stored
  positions and camera, reconstructs the normals from the preceding
  positions with current pins (maximum component error 1.79e−7), and
  runs the port's fog and colour equations with the same light, BC1
  texture and projected Day input. The first seven mip levels match the
  draw's texture byte for byte. The Day lookup uses the projected clip Y,
  not the PNG row directly, and adds 0.9 texel on both axes.

  | Merge | Flag pixels | Final mask Y′ | Scene Y′, native / port | RGB MAE, old / corrected UV | Current-pose normals | Reversed normals |
  |---:|---:|---:|---:|---:|---:|---:|
  | 61268795 | 946 | 180.85 | 92.44 / 93.93 | 2.77 / 1.91 | 3.80 | 61.87 |
  | 61286410 | 955 | 180.86 | 89.71 / 90.11 | 2.70 / 1.89 | 3.63 | 61.89 |
  | 61304019 | 959 | 178.00 | 86.58 / 87.37 | 2.51 / 1.67 | 3.25 | 62.15 |
  | 61321623 | 977 | 177.57 | 82.55 / 83.75 | 2.55 / 1.77 | 3.23 | 62.47 |
  | 61339227 | 985 | 176.36 | 81.26 / 82.37 | 2.37 / 1.64 | 3.12 | 62.83 |

  Y′ values are medians. Final mask includes the background and Type2;
  scene numbers compare only the surviving flag before postprocessing.
  The last two columns are RGB8 MAE controls using the corrected UVs.
  Signed mean Y′ error is +0.08 to +0.12 codes on the matched inputs.
  There is no evidence for a large brightness correction. Different
  folds and coverage can change the fixed-mask score substantially.
  This experiment does not synchronize two independently running games
  or test the port's shadow producer on a shaded flag.
- **Which face:** Shader creation calls 486, 487 and 582 match the
  installed back vertex, shared pixel and front vertex programs by
  SHA-256. The back draw culls clockwise triangles, negates the stored
  normal and uses UV1. The front draw culls counterclockwise triangles,
  keeps the stored normal and uses UV0. The stored normal is already
  opposite the solver triangle cross product. Therefore use the back
  material and UV1 on the original index order in Bevy, and the front
  material and UV0 on the reversed mesh. Preserve the normal signs.
  This applies to paired `#cloth_front.fx` / `#cloth_back.fx` bindings;
  108 pools across 16 installed route banks use that pair.
- **Remaining uncertainty:** A direct fixed view skips the garage.
  [Run 55](CROWD_ANIMATION_RESEARCH.md#jarama-one-process-from-a-fresh-publication-to-the-moving-frame)
  now joins two moving jobs to two uploads and presentations in one
  process. [Field age and scene history](CROWD_ANIMATION_RESEARCH.md#field-age-scene-history-and-presentation)
  explain why an identical camera is insufficient to identify a fold.
  The registered draw's epoch and the writer of the initial wind reset
  are still unknown.

## Validation and evidence

The accepted pre-integration F1164 release is Rust 1.99.0/Bevy 0.19.1,
EXE SHA-256 `66c7cfa6256fd83504fdd8849a5fd6d3fe509895fd0b640e8553fe2f5036cca7`.
It completes 10 focused ornament tests, three ordinary same-EXE drives
at 270/270/650 ticks, 6/6 crowd pass activation checks and a one-window
cloth update after GO. Gate receipt SHA-256
`725ecb794d0a5db0591a2bc3459c57857600002bdf4167aa832d7d6b45e0c64b`;
independent unchanged-input PNG verifier SHA-256
`e7d014eadb0f0a946e23bf607dd031b06cfe07fd776cf6ea568471930bb1581a`.
The original threshold was retained: this gate exits 1 with all 59
masks evaluated and three misses.

The delivery build on the `fa7357f7` receiving base reproduced all 59
metric triples and the same **56/59**, with no added or lost regions.
It completed the same three drives, 6/6 crowd and near-world Day
activation checks, and cloth updates after GO in a single window.
Delivery EXE SHA-256
`7b5fe2bd615ebbdc31a0d83818708575a1b6a4216dc7df604dc8c01a645f0b6e`;
acceptance receipt `69a909fb296c78eef39a3b63f5d759ae8e43e24992f3353a76b4d4f81bde46f7`;
independent PNG verification `a44ce134f9454edb196dbe388c171c355bc90b530719a340b1d1fcb2dea85b50`.
The full project gate passed 2,084 workspace tests, all four simulation
identity checks, the Washington render smoke, and all 24 quick
soak scenarios.

Matched original and port PNGs, captures and the owner review are
private evidence. The review entry is `local/f1164-review/index.html`
in the graphics research worktree. Residual evidence is indexed in
`D:\Grid-render-scratch\near-world-f1152`: `f1164-wire-saturation01.json`,
`f1161-wire-native-pit-samples01/validation.json`,
`f1164-wire-gpu-cohorts01.json` (SHA-256
`e8c58247679c2b068dbffc55d16293f28b90ebd140ca7b186e1cdd80d523daba`),
`f1165-jarama-flash-bright-tail01.json`,
`f1166-stationary-flash-result01.json` (SHA-256
`1a375c9f9e757440edd1bf3dcb866a9ff738973fafe34cb2a4e89773da5e4c0e`),
`crowd-paired-coverage-01-gpu01/jarama-bright-cards01/colour-basis.json`,
`f1165-cloth-extension-iterations01.json`,
`f1162-jarama-flag-gpu01/flag-pretype2.json` (SHA-256
`596fcacc2a4bf1200946daf1efbda980af0a26cf7e212613cb4ff9bad73518e2`),
`f1162-jarama-flag-operands01.json` (SHA-256
`382bfb764453c06a84eae245f30adf780ae40cacd082da16404bb43db6c3a0cf`), and
`f1164-native-jarama-registered-pose01.json` (SHA-256
`a32db05250e5193c495324897c7ff18cf300168b3eea06fab159bbe4b0c78f79`).
No proprietary images, assets or binary captures are distributed.
