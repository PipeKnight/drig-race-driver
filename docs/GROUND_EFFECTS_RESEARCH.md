# Ground effects: skid marks, wheel kick-up and ground cover

Recorded 15 October 2026 (F306). Static research of the original only: shipped data from the
purchased installation plus read-only Ghidra 12.1.4 decompilation of `grid-unpacked.exe`
(`-noanalysis -readOnly` on private copies of the phase3 project) and the hash-pinned analysis
image. No runtime capture was made. Private evidence lives in the main checkout under
`local/ground-effects/` (`skidmarks/`, `kickup/`, `grass/` with their scripts, decompiled
functions and dumps; `runs/` with validation logs and renders).

Labels: **[V]** verified in shipped data or disassembly; **[D]** read from decompiled code;
**[I]** inference. Port choices that were not recovered are marked **AUTHORED**.

Tyre smoke is a separate presentation (docs/TYRE_SMOKE_RESEARCH.md). Kick-up emitters that use one
of its `grid_tools::tyre_smoke::SMOKE_TEXTURES` (`SM33`, `SM33_dark`, `SM38`, `Wisps08_32`,
`Wheel_spin`) are drawn there and skipped here, so the two cover complementary emitters.

## 1. Skid marks

### Data

- [V] `skidmarks/{classic,drift,road,slick}_tm.xml` are byte-identical: root `offset="0.04"`
  and 35 `SURFACE` records of 24 attributes. Only the `.pssg` atlases differ. `test_tm.xml`
  differs (`offset="0.01"`, other fade values) and is unused.
- [V] The Lacetti row of `database.bin` has `vehicle_skid_type_id=4` = **road**, so it uses
  `road_tm`. Fleet totals: 32 road, 11 slick, 7 drift, 2 classic. [D] `6138D0` builds the
  name as type + `_tm`; the profile is global to the plugin.
- [V] Each record has three layers — `tread`, `skid`, `sideSkid`. Each layer has an atlas U
  range, NormalDepth and Fade lower/upper bounds and a width scale; there is also
  `wetLightingScale`.
  - Hard surfaces (CONC, STDR, STDM, STWT, DTDR, RTDR, RTDM, RTWT, RMBL, SHTR, SHRT, SHTC,
    MKNG, COBL): `skid=1`, `tread=0`, skid width scale 1.1, side-skid width scale 0.6 (0.9 on
    COBL).
  - Soft surfaces: sand, the gravels (LPDR, LGDR, HGDR, MGDR, MPDR, HPDR, DGDR), grass (GRAS,
    LEAF, SCRB, LSCR) and mud (LGDM, LGWT, MGDM, MGWT, `MUD `, DIRT, MDDM, MDWT). These have
    `tread=1` and `skid=1`. Width scales: tread 1.1, skid 2.0, side skid 2.25 (2.75 for mud).
  - DEFA marks nothing. `TARM` has no record.
- [D] Loader `740810`: 0x60-byte records keyed by surface name; `offset` goes to global
  `E4C68C` (default 0.01).
- [V] Atlas `diffuse.tga` and `normal.tga`: 1024×256 DXT5 with 10 mips, laid out in 64-px U
  bands. Bands 0–1 tarmac side-skid/skid, 1–2 cobble, then mud, gravel, sand and grass pairs.
  Bands 10–15 are empty. V runs along the mark.
- [V] Shader group `skidmarks`:
  - blend SRC_ALPHA / ONE_MINUS_SRC_ALPHA, depth test LEQUAL with no depth write;
  - pixel alpha = diffuse alpha × vertex COLOR.z;
  - the vertex normal is lerped toward the normal-mapped normal by COLOR.x;
  - two diffuse UV samples are mixed once by COLOR.w, with the old sample selected
    directly when both UVs are identical; this is a UV-identity test, not a derivative test
    (see the 30 October verification below).

### Emission (`73F860`, per car, AI included) [D]

- **Skidding test:** wheel `+AC` ÷ body mass `+15A0` > **2.0**.
  - `+AC` is a 10/s low-pass of `+A4` (`vehicle_propulsion`), the grip-overflow force
    (TYRE_SMOKE_RESEARCH.md §3.1).
  - The port's value reaches about 3.9 at launch wheelspin and about 5 in strong understeer,
    and stays near 0 when rolling.
- **Layer choice:**
  - A skidding wheel needs the surface's skid flag. It uses side-skid when 1 − |cos β| ≥ 0.5
    (β is the angle between the wheel heading and the contact velocity), otherwise skid.
  - A wheel that is not skidding needs the tread flag (soft surfaces only).
  - Otherwise the strip ends.
- **Surface key:** the wheel's raw material token (`+C8`).
- **Points:**
  - A point is laid when the wheel has moved more than 0.1 m.
  - The point is the wheel position lowered by the radius in the car frame, transformed to
    world, then raised by `offset` along the contact normal.
  - Left wheels mirror the U range.
- **A strip ends when:** the wheel loses contact; the surface is unmapped or not allowed; the LOD
  mode forbids marks (beyond LOD 4 none, LOD 2–4 rear wheels only); a reset happens; or the
  contact-plane angle exceeds 10° (`73F0A0`). For unit travel `D = normalize(Pnew - Pold)`,
  the routine compares `(D × Nold) × D` with `normalize(Nnew + Nold)` using their dot product
  and acos. It uses the wheel contact normal at `+0xD0` for the mark offset and angle.
- **Vertices (`739570`):**
  - half width = 0.5 × tyre width (settings `+10A4`) × layer width scale;
  - two incoming V phases advance independently. Each increment uses its own selected
    ΔU, the atlas aspect and stored travel, but **both use the current endpoint's width
    scale** as denominator. The familiar ΔU × 4 × step / width describes an unchanged
    layer; it does not establish a shared phase across layer changes. See below for
    the recovered state fields and remaining initialization/wrap gaps.
- **Colour bytes:**
  - byte0 = ramp × Fade (ramp 0, 0.5, 1 over the first quads);
  - byte1 = wetLightingScale;
  - byte2 = NormalDepth;
  - byte3 = 0 at the previous point and 255 at the current one.
  - The Fade lerp parameter is never written, so Fade = LowerBound in practice.
  - Ending a strip zeroes byte2 of the last point and halves the one before it.
- **Pool:** one global pool of 240 strips × 32 quads (20 cars × 4 wheels).
  - A full strip chains into a new one.
  - Allocation order: the free list, then retiring strips, then steal the active strip farthest
    from the camera [V allocator 0x73F330: free list 0x824F4, front of the retiring list 0x824F0,
    else the active list 0x824EC by +0x2D3C, with no owner test]. Releasing the stolen strip
    (0x7289C0) unlinks its chain neighbours and clears any wheel record that points at it, so a wheel
    still laying it starts a fresh strip (port: F435).
  - There is no time limit. While free + retiring strips < 40, the farthest strip retires and
    fades by 25/255 per update, one quad at a time from its oldest end [V 0x73D270: the farthest
    strip of the active list, with no owner test; the port's `maintain` still skips strips a wheel
    is laying (open, FIDELITY_BACKLOG row 75)].

[I] The COLOR declaration type is `uchar4`, not the particle system's explicit
`uint_color_argb`, so the bytes most likely reach the shader unswizzled. On that reading:
- alpha = texture alpha × byte2 (NormalDepth 1.0, with the end and retirement fades);
- byte0 (Fade, 30/255–210/255) only sets the normal-map strength.

The other reading (D3DCOLOR) would scale alpha by 0.12 on tarmac. With a band-average texture
alpha of 0.4–0.5, that would make marks nearly invisible, so it is rejected.

### 30 October 2026: selected shader and independent V phases

[V] The existing maintained `tools/disassemble_packed_grid_shader.py`, using
Microsoft `D3DDisassemble` from `d3dcompiler_47.dll` version 10.0.26100.9606,
rechecked the selected `skidmarks.cg.fp` program. Its 1544-byte program hash is
`5ce8efb73590ec0d25c23af40ef364db8f1cc0264d8954c99beebb57443307e5`.
Private assembly, source/tool hashes and lookup receipts remain under
`local/handoff/drafts/grass-skid-source-audit01/phase05/`; no original bytecode
or assembly is included here. This verifies a selected static program, not
observed original runtime selection or visual equivalence.

The historical private `local/ground-effects/skidmarks/scripts/sm3dis.py` table
omitted `BEM` at opcode 89, shifting its subsequent names. Installed official
Windows SDK 10.0.26100.0 `d3d9types.h` and Microsoft's disassembly agree:
`DP2ADD` is 90, `DSX` is 91 and `DSY` is 92. The old four-operand instruction
labeled `dsx` is therefore a dot-product-plus-add. Any derivative interpretation
based on that private helper is superseded. The maintained Microsoft-based
disassembly tools were already correct; no new public tool is needed.

Both diffuse samples occur before the condition. The program computes squared
UV separation. Identical UVs select the old diffuse and normal samples directly;
otherwise COLOR.w mixes the new and old samples once. The selected diffuse alpha
is then multiplied by COLOR.z. COLOR.w controls the layer transition; COLOR.x
separately controls the normal-map influence. This does not resolve the existing
COLOR byte-format/normalization caveat above or reproduce source lighting.

[D] Cached vertex producer `739570` reads separate phases from emission context
`+0x10` and `+0x14`, writes them into UV0.V and UV1.V at the previous endpoint,
and advances each separately for the current endpoint. Each phase increment is
its own selected ΔU multiplied by the common factor:

`atlas_aspect × stored_travel × reciprocal_tyre_width / current_width_scale`.

The old lane uses the previous selected band; the new lane uses the current
selected band. Both increments use the **current** selected width scale. U
mirroring happens after this calculation. A common incoming-V anchor, or using
the old width for the old lane, is not supported by this recovered producer.
[V] Saved caller instructions in `73F860` read strip `+0x2D48` and `+0x2D4C`
into that temporary context and write both back after the vertex call.

A subsequent read-only shared-master decompile closes the previously missing
finite-domain lifecycle bodies. It used the existing master with `-noanalysis`
and `-readOnly`, without a new project or naming changes. Private cache hashes,
service receipts and the following qualifications are recorded under
`local/handoff/drafts/grass-skid-source-audit01/lifecycle08/`.

- [D] `BF7620` implements floor on the finite phase domain: its fast path clears
  positive fractional bits and subtracts one for a negative noninteger. Its
  slow path installs the initial control word `E572C8=0x173F`, whose x87 rounding
  bits select downward rounding, then restores the caller's word. Exceptional
  paths and arbitrary live changes to that control global were not executed.
- [D] Pool allocator `7456F0` calls constructor `741D70` once per newly allocated
  slot. That constructor explicitly zeros phases at `+0x2D48/+0x2D4C`.
  Recycled allocation is different: the inspected release/allocator/emission
  chain does not rerun that constructor or clear those phases. Initial pool
  zeroing does not justify zeroing every newly visible strip.
- [V/D] On capacity chaining, save the old pair before writing either result.
  Both new phases use `D=floor(double(oldP0))` as the common divisor:
  `newP0=float32(fmod(double(oldP0),D))` and
  `newP1=float32(fmod(double(oldP1),D))`. The second floor call reads the old
  slot's first phase again, not the first reduced result. This is not a pair
  of independent `fract()` operations. If allocation returns the predecessor
  slot itself, the caller drops that predecessor and skips the chain transform.
- [D] Post-commit helpers `729E90/729FE0` build compact output packets; their
  shared helper `741E10` packs bounds into the packet. The inspected bodies do
  not reset or rewrite the phase pair.

Full lifecycle/precision parity is still not established. No positive-divisor
guard appears in the saved capacity caller: `0<=oldP0<1` gives a zero divisor.
Original CRT domain/exception behavior and natural reachability are untested;
no fallback is inferred. Decompiled casts, x87 intermediates and packing helper
`4B22D0` leave exact float/half conversion and rounding unverified. The source's
three-sample history and allocation timing also differ from the port's direct
segment/point management; equal 32-quad capacity alone does not close that gap.

The production port still starts a new strip on a layer-kind change, as the
implementation table records. Private patch07 supersedes the earlier authored
phase proposals with two lanes, pool-constructor zeroing, recycled-state
retention and the recovered common-divisor capacity formula. It remains
uncompiled and untested, including zero-divisor policy, typed material/shader
integration and actual runtime behavior. It is not a shipped fix or source
lifecycle/visual parity claim. No original-code execution or GPU capture was
performed for this verification.

### Shared layer-continuity fix (G340, delivery checks)

The owner-reported grass frame includes both real contact loss and an authored
strip end whenever Tread/Skid/SideSkid changes. The local candidate removes only
the latter discontinuity: each segment carries immutable previous/current atlas
bands, independent phase lanes and longitudinal RGBA interpolation. Contact loss,
large movement, turning and reset still terminate the strip. A closed lit-Blend
material factory replaces arbitrary StandardMaterial inputs; the shared shader
keeps current PBR lighting, the native OIT terminal and actual `view.mip_bias` on
both atlas samples. Source normal-map/light/fog parity is not claimed.

Recovered pool/capacity phase rules apply in the finite domain. A separate,
explicitly authored safety policy ends an invalid continuation and seeds a fresh
finite point; it does not clamp the divisor to manufacture a connected strip.
Positive recovery events must be reviewed before acceptance. A final containment
check makes an invalid whole quad degenerate instead of uploading NaN vertices.
These are renderer safety deviations, not source CRT exception handling.

The Rust candidate passes558 package tests and strict Clippy before the
subsequent WGSL corrections. An actual GPU check caught a reserved local name;
the corrected combined-feature release now passes three windowless cases: matched
native DLAA, ordinary baseline MSAA4 and native BMW/Shibuya with dense smoke. The control uses the same scripted native
DLAA Lacetti/Donington drive and retains120 frames, ticks102..349. It passed
native/automatic-smoke checks and contains GRAS contacts; the selected299 frame
shows the reported area. The native pair preserves all four recorded player families, the entire frame
request ledger and224contact rows. All three cases record zero safety recovery
events. Root-reviewed stills retain textured tracks without a gross new
regression; remaining irregular marks and universal temporal continuity are not
claimed fixed. Sparse whole-frame pixel residuals remain unclassified. Source is
local only. Private receipts:
`local/graphics/grass-layer-crossfade01/`, source proposals and their documented
limits in `local/handoff/drafts/grass-skid-source-audit01/`.

The source's three-sample history/32-quad emission timing still differs from this
port's direct33-point representation. Vertex allocation grows760320 to1720320
bytes, plus segment/phase state; actual CPU/GPU cost remains unmeasured. No
all-track/device, original visual or universal mark-continuity claim follows.
The next main F645 smoke update must be integrated after the controlled
comparison, with its appearance changes distinguished from this candidate.

## 2. Wheel kick-up (dirt, grass, gravel, sand)

### Selection [V data, D code]

Surface code → `PARTICLE` name (`surface_materials.xml`) → `particleMaterials.xml`
`<kickup><dry>`. The `<wet>` block is ignored by parser `5BBDC0`.

| Surfaces | Player | AI | Multipliers high/med/low/static | tyreslip |
|---|---|---|---|---|
| GRAS, LSCR, SCRB | K_Grass | K_AI_Grass | 0.5/1/0.5/0 | 1 (4 on LSCR/SCRB) |
| MGDR, HGDR, DGDR, GRAV, DIRT, (TRAP 2/1/1/0) | K_Gravel | K_AI_Gravel | 1/1/0.5/0 | 1 |
| LGDR | K_Gravel | K_AI_LightDry | 1/1/0.5/0 | 1 |
| LPDR, MPDR, HPDR | K_Pea_Gravel | K_AI_P_Gravel | 3/1/0.5/0 | 1 |
| SAND | K_Sand | none: K_Sand on all wheels | 1.5/1/0.5/0 | 1 |
| Tarmac family, RMBL | K_Tarmac* (smoke) | K_AI_Tarmac | mostly 0 | — |
| MUD, MDDM, MDWT, COMP, CATG, LEAF, HOLE | none | — | — | — |

Further rules [D]:
- AI front wheels never get a kick-up effect (`004B1F60`), except where no AI variant exists.
- Player front wheels use factor 1.0; AI front wheels use 0.75 (`tunePfx.xml`).
- `fadetime` is 0 everywhere.
- The AI variants `K_AI_Gravel`, `K_AI_LightDry` and `K_AI_P_Gravel` contain smoke only.

### Intensity (`6358B0`, bands `67C590`) [D]

- **B (speed band, from car speed):**
  - below 4 m/s: static·v/4;
  - 4–10 m/s: lerp static → low;
  - 10–15 m/s: lerp low → medium;
  - 15 m/s and above: **medium**. The high multiplier is never used, because the fraction is
    forced to 0 at `67C5FB`.
- **L (wheel load, N):** L/1000 below 1000; 1 up to 2500; 1 + (L − 2500)·0.002 above, capped at 2.
- **S (slip):** tyreslip · max(0, skid − lo), where skid is the same `+AC`/mass quantity.
- **Rate** = (B·L + S) · baseRate · rateMult · F · D, capped at 5 × baseRate.
- **Speed** = (B + S) · baseSpeed · speedMult, clamped to 0..2 × baseSpeed.
- **Distance:**
  - `tunePfx`: ignore distance 400 m, reduction distance 100 m;
  - AI distance factor D: 0.7 → 0.2 over the reduction distance, then 0.2;
  - player D ≈ 1.
- **Stop:** no emission when wheel `+C0` is 0.
- [V] Global limit 12,000 particles (`effects/config.xml`).
- The per-axle thresholds `lo`/`hi` (manager `+214..+220`) were not found in this research;
  the tyre-smoke research recovered them as rear 1.7/9.5 and front 3.5/9.0
  (docs/TYRE_SMOKE_RESEARCH.md §3.2), and the debris port uses those `lo` values.

### Debris emitters [V, decoded from the binary XML; parser `8A49A0`: divergence in degrees, force influence in %, frame `frequencies` normalised weights]

| System / emitter | Texture (frames) | Rate/s | Life s | Speed, cone, inherit | Gravity / drag % | Collision, bounce | Width | Alpha |
|---|---|---|---|---|---|---|---|---|
| K_Grass Dusty mud | mud_grass03 | 48 | 0.2 ±33 % | 2±1, 25.7°, 0.225 | 200/100 | yes, 0.127 | 0.25→0.05 linear | 0.70/0.60/0 |
| K_Grass Muddy_Bits | mud_grass_bits04 (2×2) | 20 | 4.0 ±12.5 % | 6±2, 16.4°, 0.364 | 200/100 | yes, 0 | 0.06 ±71 %, constant | 0/–/0 (in 0.2, out 0.4) |
| K_AI_Grass Grassy Clumps, Dusty mud | mud_grass03 (2×2) | 4, 6 | 0.2, 1.0 | 6±2 / 2±1 | 200/100, 80/100 | no / – | 0.25 ±44 % constant / 0.2→0.1 linear | – |
| K_Gravel Large_Stones | Stones_Single01 (3×3) | 12 | 0.8 ±40 % | 3±1.44, 25.7°, 0.636 | 200/100 | yes, 1.0 | 0.015 ±70 %, constant (finalWidth 4.0 unused) | 1/1/1 (in 0.1, out 0.6) |
| K_Pea_Gravel Large_Stones | Stones_Single01 (3×3) | 96 | 1.0 ±80 % | 5±3, 14.7°, 0.106 | 200/100 | yes, 0.623 | 0.02→0.02 linear | 0.75/0.54/0.24 |
| K_Sand Sand | Sand02 | 24 | 0.3 ±48 % | 3.5±0.19, 18.7°, 0.364 | 150/100 | no | 0.15 ±35 %, constant | end 0 |

Births: emitters sit 0.1–0.3 m above the contact, tilted −0.3° to −20° (`relOrientation` x).
Drag rates (0.003 × influence × rangeX × 0.01 per second, below): K_Grass Dusty mud 6/s,
Muddy_Bits 2.4/s; K_Gravel Large_Stones 0.6/s; K_Pea_Gravel stones 3/s; K_Sand Sand 0.9/s.
Alpha `inTime`/`outTime` are seconds (TYRE_SMOKE_RESEARCH.md §4.2).

### Particle size (recorded 15 October 2026, F316)

Static, from the hash-pinned `grid-unpacked.exe` (capstone disassembly and the existing Ghidra
output in the main checkout's `local/tyre-smoke/`).

- [V] Parser `8A49A0` (`<agescale>` branch at `0x8A5DDE`) stores, in the emitter:
  - `initialWidth` +0x1AC and `initialHeight` +0x1B0;
  - `finalWidth` +0x1B4 and `finalHeight` +0x1B8;
  - `scaleVariance` +0x1BC;
  - `scaleType` +0x1C4 as a code: linear 1, cubicAccelerate 2, cubicDecelerate 3,
    quadraticAccelerate 4, quadraticDecelerate 5. Absent or unknown leaves 0.
  - `<scale growthPercentage>` goes to +0x1C0.
  - The values are stored raw, with no unit conversion.
- [V] Emitter defaults `875620`: the five size floats and growth are 1.0; scaleType is 0.
- [V] Spawn `890A10` (`0x890CB9..0x890D32`):
  - the particle width/height (+0x20/+0x24) start at the initial values;
  - a whole percent v = trunc(U(−sv, sv)) is stored as a short at +0x80, where sv is
    scaleVariance.
- [V] Particle update `8A9CC0` (`0x8AB3ED..0x8AB527`):
  - **scaleType 0:** width = initialWidth × (1 + v·0.01) × growth^⌊25·age⌋. The integer power
    is `8B5320`; age is in seconds. `finalWidth`/`finalHeight` are **never read**.
  - **scaleType 1–5:** width = initial + (final − initial)·F(t), with t = clamp(age/life, 0, 1)
    and F = t, t², 1−(1−t)², t³, 1−(1−t)³. v and growth are not used.
- Consequences [V for the shipped data]:
  - Every debris emitter whose final size is −1 (Muddy_Bits, Grassy Clumps, Sand) or 4.0
    (K_Gravel Large_Stones) has no scaleType, so its final size is ignored. The **gravel stones
    stay 0.015 × (1 ± 0.70)**, about 0.5–2.6 cm, with growth 1 (a half extent: drawn 1–5 cm
    across, see the quad-extent item below).
  - The F313 port read 0.015→4.0 as a linear lerp in metres. Opaque stone sprites grew to
    about 4 m (up to 6.8 m with the variance) within 0.8 s. This is the "big flat pictures"
    on gravel and dirt that the owner reported.
  - `finalWidth −1` has no meaning in the original: it only appears on emitters that do not
    read it.
  - The tyre-smoke port (`grid_tools::tyre_smoke`, `sprites`) already implements this rule.
    Its only differences: it does not truncate v to a whole percent, and it defaults a
    missing scaleVariance to 0 instead of 1. No shipped emitter without a scaleType omits
    scaleVariance, so neither difference has an effect.
- [V] `frequencies` are per-frame weights. The parser normalises them to sum 1, then
  accumulates them, so the K_Gravel values (which only look cumulative) give frame 8 about
  80 %, frame 7 16 % and frame 6 3 %. `grid_formats::kickup` already normalises them the same
  way.
- [V] Quad extent (F319, full evidence in TYRE_SMOKE_RESEARCH.md §4.3): the stored width is
  the **half** extent.
  - Renderer `886BD0` puts the corners at (±width, ±height) (`0x88B3DB..0x88B7EE`).
  - The rows are spin × billboard basis, and both have unit, perpendicular rows:
    - InverseView uses the camera rows (`0x886FF9`, from `setCamera 0x868D60`);
    - CameraFacing and HorizonAligned use the look-at frame `4695B0`;
    - the spin is identity or an axis–angle rotation about a normalised axis.
  - So the drawn quad is 2 × size. A Large_Stones stone is about 1–5 cm (0.015 ± 70 % half
    extent).
  - Both ports drew the size as the full edge until F319; `particles.rs` and `tyre_smoke.rs`
    now use it as the half extent.
- [D] The other appearance properties match the port's approach:
  - Large_Stones is `InverseView` (a camera-facing billboard in the original as well);
  - its particle type `lit` uses shader `pfx_lit` with the lit stream (normal + TEXCOORD1
    light sample) and no depth/soft variant (`litDepth` is the Pea_Gravel/Muddy_Bits type);
  - its alpha is opaque (absent start/middle/end = 1), shaped by the texture alpha.
  The original stones are flat camera-facing sprites too; what made them look like flat
  pictures in the port was their size.

## 3. Ground cover (grass)

- [V] `grass.grs` holds painted terrain triangles, not instance records. All 13 track files
  parse with this layout:
  - `u32 patchCount`;
  - per patch:
    - AABB `f32 min[3], max[3]`;
    - `u32 nverts, ntris`;
    - 12-byte vertices: u16 xyz quantised into the AABB, then 6 bytes = 12 density nibbles
      (type_01..type_12, /15);
    - u16 triangle indices;
    - padding to 4 bytes, which is omitted at the end of the file.
  - Loader `97EAB0`/`94FEA0`.
- [V] Donington: 1,054 patches, 30,468 vertices, 37,168 triangles.
  - 30,457 of the vertices lie exactly on `tracksplit` render triangles.
  - Painted area is 202,741 m², and type_01 has weight on 156,630 m².
- [D] Scatter `977500 → 96CFA0 → 95BC90 → 95AF90`:
  - **Grid:** one candidate per 0.5 m cell, jittered ±0.1 m, on the axis the triangle normal
    mostly faces (threshold 0.707).
  - **Type:** the per-triangle type weight is the mean of the corner nibbles. A type is picked
    by cumulative weight, then accepted with probability equal to its weight.
  - **Placement:** an inside-triangle test, with height taken from the triangle plane.
  - **Sprite:** picked by weight. Width = base × U(width range); height and sink = base ×
    U(height range).
  - **Mirror:** UVs are randomly mirrored left/right (`94FAF0`).
  - **Randomness:** LCG `x = x·0x41C64E6D + 0x40584C0F`, value `(x & 0xFFFF)/65536`.
- [V] LOD subsets: the `groundcover` option n=4 splits cells by the table at `D11698`, indexed
  `[(v & 3) + (u & 3)·4]` = `0 1 2 3 / 3 2 1 0 / 1 0 3 2 / 2 3 0 1`.
- [V] `ground_cover.xml` Donington draw distances: `lod0..3 = 145/30/15/5` m, `fadestart 0.7`.
  Code defaults are 150/40/20/10 (`733DE0`). [D] Subset k uses lod_k (`94F340`), and the
  `layers` option draws the subsets below its number ([GRAPHICS_OPTIONS.md](GRAPHICS_OPTIONS.md) 2.1).
- [V] `ground_cover.pssg` (Donington):
  - one type, `type_01` with userdata `16.0, 0` (mode 0 = billboard, 1 = fixed mesh);
  - four sprites `green_grass_01..04` (0.39–1.14 m wide, 0.19–0.26 m tall). Their userdata
    is weight, (height range), (width range), followed by 90.0, 0.8, 1.0, which are unknown;
  - texture `gc_billboard.tga`, 512² DXT5.
- [D] Rendering:
  - camera-facing billboards (BillboardMatrix rows), sheared by the terrain slope;
  - alpha = 1 up to fadestart·D, then linear to 0 at D;
  - no blending, alpha-to-coverage, depth writes;
  - lit by N·L with the sun, plus the screen-space shadow mask;
  - no wind input [V].
  - Instances regenerate when the camera moves more than 10 m (`97EDE0`).
- Patch selection per route (F707, F709):
  - [D] `96C250` → `959200` takes the candidate patches from a list on the view object
    (`+4` pointer to 8-byte entries with a u16 patch index at `+4`, `+8` count). A patch is
    kept when its centre lies within the draw distance; the kept ones are sorted by distance.
    The scatter then covers every triangle of a kept patch at the triangle plane's height, with
    no route or road-surface test. Only patches on the view's list are ever scattered.
  - [V] Each route's `track.vis` ("visgen test data (x360?)", version 2) holds seven u32 counts
    at offset 40. The fourth equals the track's `grass.grs` patch count: Okutama 943 (routes
    0 and 1), Donington 1054, Washington 388.
  - [V] F709 decoded the file (docs/TRACK_VIS.md): a kd-tree of leaves with per-leaf bitsets
    over a box tree whose slot 1 lists every grass patch once. Along each Okutama route the
    union of visible leaves hides only 37-72 of the raised patches on routes 1, 2, 4 and 5,
    but none of their raised patches lies within 150 m of the route: beyond the ~145 m
    ground-cover draw distance, so neither the original nor the port draws them in a race.
    No per-route patch set is needed; `track.vis` culling would only be a performance step.
  - Not traced: who fills the view's list. The port scatters every patch within draw distance.
- [V] Terrain detail:
  - The Donington grass terrain (`track_surface_simple.fx`, `land.pssg` `track_infield.fx`)
    lerps two 512² diffuse maps on vertex colour and tiles UV0 every ~4 m.
  - A macro map on UV1 carries ambient occlusion in its alpha.
  - `TSkidsMap` is a static painted-skid layer weighted by vertex alpha. It is separate from
    dynamic marks.
  - None of this is a separate detail-texture pass. The port's terrain shading is unchanged.

## 4. Port (crates/grid-app)

Shared modules:
- `wheel_ground.rs` samples every car once per successful tick. Per wheel it records: contact
  token and surface code (`Surfaces::code`), contact point (wheel centre lowered by the radius
  in the car frame), car-up normal, steered heading, contact velocity, excess = `+AC`/mass,
  1 − |cos β|, width `+F8`, load `+138`, car speed.
- `particles.rs` is a CPU billboard store.
- `ground_effect_assets.rs` reads PSSG textures at runtime via
  `grid_formats::texture::read_selected`, which skips texture formats it does not need.

Format readers (with unit tests), all reading the install at runtime:
- `grid_formats::skidmarks`;
- `grid_formats::kickup` (particle materials, binary particle systems, surface → PARTICLE);
- `grid_formats::ground_cover` (`.grs`, distances, sprites).

**Skid marks (`skid_marks.rs`)** — `road_tm.xml` and `road_tm.pssg` `diffuse.tga`, for all cars:

| Area | Behaviour | Source |
|---|---|---|
| Layer choice | Original rule, as in section 1 | [D] |
| Pool and points | 240×32 pool, 0.1 m points, 10° break, chained strips, far-strip stealing and retirement fade, end taper, mirrored U on left wheels, V advance | [D] |
| Alpha | Texture alpha × end/retire fade | [I] |
| Normal map | Not reproduced | AUTHORED |
| Two-UV crossfade on layer changes | Replaced by a new strip | AUTHORED |
| Per-car LOD restriction | Not reproduced (all wheels of all cars) | AUTHORED |
| Tyre width | Wheel `+F8` (the `.ned` width, 0.27 m front for the Lacetti); the original reads settings `+10A4`, which the port does not fill | AUTHORED mapping |

**Wheel debris (`wheel_debris.rs`)** — the systems for every surface come from the shipped XML,
and the textures from `pfx_textures.pssg`. 11 systems; 5 texture/lighting slots.

| Area | Behaviour | Source |
|---|---|---|
| Player/AI variant, AI front-wheel rule, band B, load L, slip S, rate/speed caps, F, D, ignore distance, 12,000 limit | Original rules | [D] |
| Slip threshold `lo` | Rear 1.7, front 3.5 (TYRE_SMOKE_RESEARCH.md §3.2) | [V] |
| Drag | v −= v·dt·0.003·influence·rangeX·0.01 (F316; was an AUTHORED 1/s) | [V] |
| Gravity | 9.81 × influence % | [V] |
| Size | Original rule above: scaleType 0 = initial × (1 + v/100) × growth^⌊25·age⌋, else lerp by F(age/life); quad edge = size (extent open) | [V] (F316) |
| Alpha | inTime/outTime in seconds of the varied life (F316; were life fractions) | [V] |
| Emitter axis | Up, tilted by the birth pitch, with a random cone of the divergence angle | [I] |
| Collision | Bounce on the spawn wheel's ground height | AUTHORED |
| Lighting | Lit/unlit by particle type, alpha blended | AUTHORED |

**Ground cover (`ground_detail.rs`)** — for any route that ships the three files (Donington
531,621 instances; Nürburgring 539,669):

| Area | Behaviour | Source |
|---|---|---|
| Scatter | Original rules: cell grid, jitter, dominant-axis rasterisation, type pick and accept, sprite weights, scale ranges, UV mirroring, subset table | [D] |
| Draw distances and fade | lod0..3 and fadestart per subset | [D]/[I] |
| Per-cell RNG seed | Original seed sequence depends on regeneration order | AUTHORED |
| Billboard mesh | One camera-facing mesh, rebuilt when the camera moves or turns (the original orients billboards in the vertex shader every frame), after every system that places the camera, a replay's too | AUTHORED |
| Terrain-slope shear | Not reproduced | AUTHORED |
| Fixed-mesh types (mode 1) | Not rendered | AUTHORED |
| Fog | Not reproduced | AUTHORED |
| Blending | `AlphaToCoverage` with the terrain normal for lighting | as original |

**Switches:**
- `GRID_GROUND_EFFECTS=0` disables all three effects (A/B checks).
- `GRID_GROUND_TRACE=1` prints per-wheel samples, debris counts and the mean per-frame CPU
  cost.
- `GRID_EFFECTS_CAMERA=x,y,z,lx,ly,lz` fixes the camera for scripted renders.

## 5. Validation (renders under `local/ground-effects/runs/`)

- **Launch** (`launch-v3.png`): front-wheel spin marks at the grid. Excess force/mass is about
  3.9 at launch; the strips end when grip returns.
- **Hard turn** (`turn-final.png`, throttle 1, steering 0.6): curved understeer arcs.
- **12-car autopilot start** (`race-start-12.png`): launch marks from every AI car.
- **Off-track on grass** (`grass-offtrack-final.png`):
  - mud clumps and dust from K_Grass;
  - grass tread marks (tread layer: grass marks while rolling);
  - about 170 live particles, 406 emitted in 64 ticks.
- **Static grass** (`grass-static-a2.png`, `grass-static-start-v1.png`,
  `grass-nurburgring-start.png`):
  - green tufts on the Donington verges;
  - the first render showed black back-lit tufts from mirrored geometry, fixed by mirroring UVs
    as the original does.
- **Windowed 12-car race** (11 AI, damage, autopilot, 3,600 ticks = 57.6 s simulated; rebased
  on F310, so tyre smoke, damage parts and assists are included; build `CDDA6A28961B43FE…`):
  - effects on: 57.7 s wall clock after a 4.5 s startup;
  - effects off (`GRID_GROUND_EFFECTS=0`): 57.6 s;
  - no stderr errors, about 52 frames/s;
  - per-frame mean cost: grass 0.6–1.25 ms, skid mesh 0.01–0.2 ms, debris 0.01 ms,
    per-tick sampling/emission 0.03–0.07 ms.
- **Failures fixed on the way:**
  - The first build ray-probed the track for every wheel, costing 0.7–2.8 ms per frame. It now
    uses the original's wheel-derived point.
  - Empty dynamic meshes made Bevy's mesh allocator log a slab use-after-free thousands of
    times per run, which slowed frames. Every effect mesh now keeps one invisible degenerate
    triangle (`effect_mesh`).
  - Earlier A/B runs under 100 % CPU from parallel builds varied from 58 to 74 s.
- Grass load takes about 0.1 s (`.grs` read 9 ms).
- **Gravel size fix (F316)**, renders in the main checkout's `local/ground-effects/gravel-size/`.
  Before = the F315 playable `7f22c32` (sha256 `c34ffe711fc4…`); after = this change.
  - **Where the gravel is:** Donington `route_0/track.jpk` has K_Gravel surface LGDR
    (7,078 triangles) and pea-gravel MPDR (6,217). Strips of both lie beyond the first
    straight, at about (−490…−600, −15…−75).
  - **Run:** `--drive --drive-ticks 652/660 --throttle 1 --steering -0.02` crosses LGDR at
    ticks 636–660, at about 50 m/s.
  - **Results:**
    - `lgdr-before-7f22c32.png` (chase camera): brown stone sprites several metres across
      behind the car.
    - `lgdr-after.png`: only specks at the wheel.
    - `lgdr-side-*.png` (`GRID_EFFECTS_CAMERA`): half-metre stone quads at the wheels before; after,
      only specks (stones of about 0.5–2.6 cm) at this 8 m distance.
    - Grass (`grass-side-*.png`, throttle 0.5, steering −0.3, tick 272; 400 emitted /
      169 live in both runs): small mud bits both before and after. They stay visible
      longer after the change, because the alpha fades are now seconds rather than life
      fractions.
  - No runtime capture of the original exists; the claim is "matches the recovered rule".
    F319 later settled the size convention: the stored size is the half extent (section 2).

## 6. Open items

- Wheel `+AC` is the 0.1 s low-pass of the grip-overflow force (TYRE_SMOKE_RESEARCH.md §3.1).
  The kick-up handbrake ×2 and the rear drive-slip term from that section are not in the debris
  port.
- The tyre-width settings field `+10A4`.
- Per-car mark LOD and the selected source shader's separate sun, shadow, AO and fog response.
  G384 and G392 resolve the COLOR, source normal and two-UV items below.
- Emitter direction convention: the tyre-smoke research has emitters along local +Z of a
  rearward wheel frame, while the debris port emits along the tilted up axis. Also open: birth
  timelines (`start`/`end`), spin (`initialRotationVariance` is not parsed).
- Ground-cover fixed meshes (mode 1, other tracks); the sprite fields 90/0.8/1.0 and the type
  float 16.0; GPU billboarding to avoid CPU mesh rebuilds; terrain-slope shear and fog.
- Unify `grid_formats::kickup` with the overlapping `grid_tools::tyre_smoke` parsers (both on
  main now; the debris module already shares its `SMOKE_TEXTURES`).

G340 then integrates F645/F646:561tests and strict Clippy pass; current combined
DLAA/paint Clippy/release and three fresh native/baseline/BMW smoke cases pass.
Selected frames retain tracks and cloud occlusion, with no positive safety
recoveries. First automatic replay uses the full-size startup fallback in all
three cases; later reduced-use success has no explicit receipt and stays unknown.
These checks do not establish an original grass screenshot match or eliminate
actual contact/texture/grass/terrain interruptions. Detailed source/artifact,
failed shader trial and exact control records are in G340.


## 7. Contact effects (rows 681 and 744)

### Original [D: read from the code and the data files]

- **Sources.** Two callers share 0x65BA10:
  - every solved contact of every car (0x65CA30, below);
  - a hanging part on the road (0x65CDE0).
- **Solved contacts.** 0x9EF360 runs for each solved contact and each side, and calls the car's
  contact listeners. The car's particle data (0x65ECF0) registers 0x65CA30 there, beside the sound's
  0x4563F0.
  - It passes the point, the normal towards the car and two physical materials: the car's own
    (`CAR_`) and that of the touched triangle or prop shape. A contact with `PAFX` is left out.
  - The strength of each side is its body's impulse of the step (+0x240) over its mass. What has no
    body counts with the car's own value.
  - The slide is the difference of both sides' velocities at the point, across the normal. The
    |cos| < 0.3 test takes the car's own velocity.
- **Hanging parts.** 9D7FE0 (`VISUAL_DAMAGE_PARTS_RESEARCH`, "Lines to the road") calls the part's callback
  for each hanging part it keeps above the road: 0x65CDE0 on every car. The contact is the mean of
  the lines that met the road: point, normal, the part's velocity there, and the material of the last
  line. The strength is the reported impulse over the part's mass, which is its speed.
- **Materials.** `effects/particleMaterials.xml`: the part's (`CAR_BUMPER`, `CAR_DOOR` ...) and the
  road's (`surface_materials.xml` gives the name). Read are `effectName`, `effects` high/medium/low,
  `scrapeEffect` and `priority`; "none" means nothing.
- **Scrape** (0x65BA10, 0x636730, 0x635C20). It needs more than 5 m/s across the normal, a velocity
  within |cos| < 0.3 of the surface, and a `scrapeEffect` of the road. The part's effect is taken
  only when its priority is higher: a bumper gives `Bumper_Sparks` on tarmac, a door `C_Car_Floor`.
  - One scrape runs in the whole race. A contact of the same material moves it, if it is less than
    100 m (first) or 50 m (later) away. Another material stops it and starts its own.
  - It ends 0.3 s after its last contact (0.2 s if it started at up to 2 m/s). Between contacts the
    system moves on at the slide's velocity (898DC0).
  - Its particles leave along the normal and inherit part of the slide's velocity. Their number (rate
    and burst, 892480) is multiplied by (speed - 5) / (15 - 5), held in 0 to 1. That factor is taken
    when the scrape starts and a moved scrape keeps it: a part that begins to drag at walking pace has
    few sparks until its scrape ends, one that comes loose at speed has all of them.
- **Single effects.** At most once per frame for the whole race: the first material's effect for its
  strength (low from 0.2, medium from 4, high from 10 m/s, `vehiclepfxconfig.xml`), and the second's
  for its own if no scrape started.
  - The first's starts 0.01 m behind the contact with its axis against the normal, and rides with the
    car. The second's starts 0.01 m in front along the normal, fixed in the world. Each inherits the
    velocity of its own side.
  - The `strengths` of `particleMaterials.xml` are loaded (0x5BBDC0, +0xF0) but not used here: the
    words at +0xE4..+0xEC that 0x65BA10 passes on are the handles of the three effect names.
- **What touches what.** The materials of the shipped files:

  | Touched | Surface code | Single effect | Scrape |
  |---|---|---|---|
  | another car | `CAR_` | `C_Car_Body_S/M/L` | `C_Car_Floor` |
  | boundary sheet (all routes) | `SHTC` (some `CONC`, `DEFA`) | `C_Car_Floor` | `C_Car_Floor` |
  | armco, signs | `SIGN` | `Metal_Sprk_Col`, not when low | `Metal_Sparks` |
  | tyre walls, cushions, cones, boards | `PLAS`, `CONE` | `C_Plastic` | none |
  | concrete walls and blocks | `ROCK` | `C_Concrete` | `Scrape_Non_Metal` |
  | wire fences | `FENC` | `C_Wood_Barrier` | `C_Wood_Barrier` |
  | tarmac | `STDR`, `SHTR`, ... | none | `C_Car_Floor` |
  | grass | `GRAS` | `C_Grass`, high only | `Scrape_Grass` |
  | gravel, sand | `LGDR`, `SAND`, ... | `C_Gravel` or none, `C_Sand` | `C_Gravel`, `C_Sand` |

- **Rim of a flat wheel.** 0x6574F0 replaces the ground's material by `SPRK` when the wheel is flat
  (+0x22E0) and the ground's `sparks hardness` is above 0 (tarmac, concrete, grass; not gravel or
  sand). The wheel then has the kick-up `Wheel_Rim` in place of the smoke, grass or dust.

### Port

- `grid_tools::contact_effects` holds the rules. `source_vehicle/multi/touches.rs` reports the solved
  contacts of every car with both velocities and strengths, `PropWorld::rides` the hanging parts.
  `grid-app::contact_sparks` starts the systems and `grid-app::effect_systems` runs and draws them.
- Materials: a prop box keeps the code of its shape (`physparams.xml`). A solved contact of the port
  keeps no triangle, so the road's code is looked up again under the point, and the boundary sheet's
  by its nearest triangle. A piece of a broken prop counts as the whole prop [I].
- Cost is bounded: nothing starts 400 m from the camera, at most 10 contacts a tick are looked at,
  at most 80 systems end by themselves, one scrape runs, and all systems share 12,000 particles
  (3,000 on Android).
- Replays start them again from the recorded contacts and wheels (REPLAY.md 3.2, F1882).
- AUTHORED: single effects start at most 60 times a second instead of once per shown frame.
  As in the original, the frame's first contact of known materials takes the turn even if it starts nothing
  (0x65C1CC: the test of the race clock 0xE6CB4C stands before the choice of the effects).
- Drawing by particle type (`effects/config.xml`): `sparks` and `basicAdditive` are added to the picture;
  `smokeHalf` (the bumper's glow) joins the tyre smoke's sprites and so has its light, its order and its
  soft edge above the road (TYRE_SMOKE_RESEARCH §8). The stored colours are display values and are
  converted for the renderer; wheel debris and exhaust flames do not do that yet (row
  762).
- AUTHORED, the enhanced look only (owner, 30 December 2026): the dust of `C_Car_Body_S/M/L` (`SM33`,
  `SM33_dark`) is lighter: 0.65 of the way from its stored brown to the brightness of the tyre smoke. The brown
  stands out of the smoke as a dark ball when two cars push each other. `GRID_CAR_DUST` (developer builds, 0 to 1)
  tries another value. The original look keeps the brown.
- AUTHORED: particles that collide bounce on the plane of the contact, not on the real road; the
  random numbers.

### Between two ticks (row 969)

A frame draws the cars and the camera between the last two ticks, in a replay at the replay's own
time. AUTHORED, because the original steps once per picture:

- Stones and dust from the wheels step with the race. `Store::quads` takes them back by the part of the
  tick that is not shown yet; a particle that is not born at that time is not drawn, and none lies
  under the ground it has just hit.
- The effect systems (sparks, contact dust, radiator and engine smoke) and the exhaust flames step
  with the pictures. Their step is the race time between two pictures (`particles::ShownClock`), not
  the frame's own time. While the race stands still without a pause it is the frame's time.
- A contact belongs to a tick. Its system starts where the drawn car is, along its velocity
  (`EffectSystems::contacts_of`).
- In a replay the wheel effects stand at the end of the tick the replay is in, as in the race
  (`replay_effects::target_tick`), and are drawn back from there (`replay::drawn_part`). In a pause
  the last tick is shown whole; the tyre smoke used to tremble there and in replays.

## Selected skid colour roles and declaration boundary (G377)

This section records the earlier state. G392 resolves the native COLOR declaration
and the paired normal atlas below.

The selected original skid vertex program passes COLOR onward unchanged; its
pixel program consumes x,z,w. There x weights geometric versus mapped normal,
z multiplies atlas opacity, and w crossfades both diffuse and normal-map samples
with the established identical-UV bypass. The wet-lighting y component is not
used by this selected pixel program. The CPU producer packs Fade*ramp,
wetLightingScale, NormalDepth and the layer endpoint byte in that order.

The actual GPU declaration/normalization/swizzle between those packed bytes and
shader components is still not authenticated. A generic uchar4 builtin record
is not proof that this skid submission uses it. In particular strip+0x2D34 is
wheel-emission data, not a GPU stream owner. Do not guess a backend format or
multiply visible opacity by Fade or wet brightness to fill this gap.

A bounded four-profile census finds352 enabled layers with NormalDepth bounds
all1,1, while Fade bounds vary. The current Bevy shader's blend/opacity channel
remapping is an owned adaptation and still lacks the source normal-map/Fade
path. These facts do not prove the remaining ragged grass pixels are an alpha
bug or justify forced continuous marks. Private evidence:
local/handoff/drafts/skid-color-contract149/ and skid-declaration-boundary150/.
No renderer, material values, contact rules or source assets changed.

## Source skid colour declaration and paired normal atlas (G392)

The original skid finalizer selects the Color semantic at the sixth slot
and native type 0x13 at `0x0073EA86`. `0x0073A200` copies each quad as
six 60-byte records without swizzling the COLOR at byte 56. The D3D9
declaration path at `0x00BDC513` selects D3DCOLOR. The normalized shader
values are raw bytes [2, 1, 0, 3] divided by 255, matching G384.

`0x0072EEE0` selects a shared skid asset package. `0x0072EF04` and
`0x0072EF2A` resolve diffuse.tga and normal.tga within it. Their pointers
at plugin +0x82548/+0x8254C reach TDiffuseMap and TNormalMap at
`0x0073EE9C` and `0x0073EEC5`. The four purchased banks all carry
1024×256 DXT5 images for both names.

The selected pixel program decodes A/G/B as signed X/Y/Z and crossfades
the two source UV samples by COLOR.w, with the identical-UV bypass.
`0x00740363` through `0x00740382` subtract and normalize the two ground
points for the segment binormal. The vertex writer at `0x00739570` stores
both endpoint normals and one segment frame. The tangent is the binormal
cross current normal. The mirror flag also reverses the tangent. COLOR.x
mixes the source normal into the geometric normal before normalization,
and COLOR.z controls the diffuse opacity.

The renderer uses the same per-model bank for the diffuse and linear
normal maps. Unsupported devices or an incomplete normal bank use the
diffuse route and its 60-byte vertex layout. The normal route adds 24 bytes
per vertex. Existing PBR lighting consumes the resolved normal. The
original shader's separate sun, shadow, AO and fog response remains open.

Matched Donington native DLAA and mixed Detroit baseline runs retain
identical contact and capture schedules. This change models skid shading.
Source strip discontinuities due to contact, turn and the atlas remain
independent. Direct visual parity of grass gaps with original GRID has not
been established. See [G392](../log/G0392.md) for executable and captures.

### Contact normal and the strip-break angle (G395)

The skid emission at 0x00740155 calls the physical wheel getter at
0x00990EF0. It reads the world contact normal from wheel+0xD0. The
emitter uses this normal for the mark offset and sends it to the angle
test with the current endpoint. F167's tested suspension preparation
retains this value separately from the regularized solver normal.

For successive endpoints with normalized travel D, previous normal
Nold and current normal Nnew, 0x0073F0A0 takes the dot product of
(D cross Nold) cross D and normalize(Nnew + Nold). It applies the
upper bound of one and converts acos to degrees. The stored threshold
is 10.0. The older heading-turn interpretation used the angle between
two travel directions.

The ordinary port reads the physical normal for marks and records it
with the earlier replay contact sample. Body-based smoke and debris
geometry retain their original path. Matched Donington Vulkan native
DLAA arms cut the number of angular terminations from 3 to 1 in the
430-tick grass fixture. All have 57 contact ends. The exact visual
similarity of grass gaps in original GRID and separate cross-section
geometry are open. See [G395](../log/G0395.md).

### Source-shaped strip cross-section

[G398](../log/G0398.md) takes the lateral edge from each accepted contact's
arriving direction crossed with its saved normal. Source 0x007404F6 supplies
the retained contact contexts to 0x00739570. The native cross product is left
unnormalized, preserving its effect on the width on slopes. Both UV layers
select their start and end U for the corresponding edges, with left-wheel
mirroring. Adjacent quads and capacity-linked strips reuse the exact same
edge at a shared point. Replay checkpoints retain that point payload.

The current streamed mesh keeps the existing index buffer and maps the
middle two packed vertices to preserve the source's diagonal and winding.
The first quad tapers to the zero arriving edge. Original three-contact
emission timing and the first fully transparent fade are covered in G400 below. Matched live Donington and Detroit pairs exercise
grass/hard and mixed vehicle banks. Native original captures still provide a
separate visual reference requirement.

### First source quad and fade

[G400](../log/G0400.md) applies the original three-contact startup to the
shared strip generator. The first two accepted contacts keep the initial
texture phase. The third emits from the tapered second point to the third.
Both endpoint colours store zero initial fade. Later accepted endpoints use
half and then full source fade. A linked-capacity strip keeps its arriving
edge and full fade. A new contact after losing the head starts again.

The same priming and linked state lives in the normal replay checkpoint.
Matched Donington grass and mixed Detroit road samples show the actual packed
first alpha pairs and phase shift at emission, with the same physics and
smoke traces. Comparison against video from the original remains separate.

### Raw wheel-local base and spacing

[G414](../log/G0414.md) uses the 73FC1F–73FCC0 construction for the
skid's raw world point. Only local Y receives suspension displacement,
radius subtraction and the contact token's authored mechanics depth.
Before adding the visible lift along the contact normal, 73FD34–73FDBE
compares squared displacement to the previous accepted raw point.
The accepted raw point drives the next check and is stored in the
existing replay checkpoint. The lifted strip positions continue to
drive the source angle test and texture geometry.
