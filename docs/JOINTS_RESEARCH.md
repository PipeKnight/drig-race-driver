# Joints, armco hinges and ENS links (FIDELITY_BACKLOG row 16, research)

19 October 2026, Claude Code. Static research of the hash-pinned analysis image
(`aac46a64…4514`) with Ghidra 12.1.4 headless `-readOnly -noanalysis` on the private copy of
the dynamic-props project and capstone 5.0.6 (`pe.py`). Pseudocode in this worktree's private
`local/robust/decomp/r16a..`; the purchased `raceload.jpk#physparams.xml` constraint props in
`local/r20/physparams-constraints.txt`. Grades: [V] read from purchased data or run, [D] read
from the decompilation, [I] inferred. The original game was not run.

## What breaks into joined pieces

[V] `objecttypes.pssg` gives a damage behaviour's added components: the pieces
(`TEMPLATESUBENTITY` with a rigid body) and `TEMPLATECONSTRAINT`s between their bodies:

- armco (`armco_*_main*`): 4 rail sections and a post; six constraints: post to world
  (`body2uri="none"`, `cArmcoPost`), post to rail 1 and rail 4 to the neighbour's post
  (`body2uri="link1"`, `cArmcoEnd`), three rail-to-rail (`cArmcoMiddle`). Each constraint has a
  `TEMPLATETRANSFORM` (the joint frame in the entity).
- tyre walls (`tyrewall_*`, `tyre_wall`): six blocks and loose tyres; seven `NeonConstraint_*`
  (`cDeformableRubberLateral`, `Centre`, `Ends`).
- The entity's `TEMPLATEBEHAVIOUR` deletes the intact subentity and adds the pieces and
  constraints (`TEMPLATECOMPONENTCHANGE`).

[V] `physparams.xml` `TEMPLATECONSTRAINTPROPS`: a six-degree-of-freedom joint.
`linearLimitAABBMin/Max` (per-axis linear travel), `linearSpringAABBMin/Max`, `linearSpringK/S`
(per axis), `linearRotation`, `angularRotation0/1` (quaternions), `rotationType`
(`cone`/`plane`/`free`) with `rotationLimitAngle`, `rotationSpringAngle/K/S`,
`rotationTanSpringS`, `twistType` (`circle`/`free`) with `twistLimitAngle`, `twistSpringAngle/K/S`,
`breakLinearImpulse`, `breakAngularImpulse`, optional `hardRotationalFriction`,
`softRotationalFriction`, `softImpulseFactor`, `breakIfAngExtentHit`, `uprootProps`,
`dontCollideWithAny`, `dontCollideWithFixedObjects`, `bodyOverride` and `bodyOverridePriority`.
Armco middle and end joints override the rail bodies with `_rbArmcoMiddle` (sphericalise 1,
spherical mass 7000, damping 14, gravity scale 0, uproot to `rbDefault` only without gravity);
the post joint breaks at impulse 10 and overrides the post with `_rbArmcoPost` (gravity 1).

## Code path [D]

- Property schema: `.data` 0xE4D378.. (name, attribute-id slot, type), the serializer 0x7CF9C0
  and reader 0x7D00F0. Props layout (from the serializer): +0x30 linear limit min, +0x40 max,
  +0x50/+0x60 linear spring box, +0x70 spring K, +0x7C spring S, +0x88 rotation type (1 plane,
  2 cone, else free), +0x8C limit angle, +0x90 spring angle, +0x94 K, +0x98 S, +0x9C tangent
  S, +0xA0 twist type (1 circle, else free), +0xA4.. twist, +0xCC linear rotation, +0xDC/+0xEC
  angular rotations 0/1.
- Template class ids (static initialisers 0xC7A0xx): `TEMPLATECONSTRAINT` 0xE7A6B0,
  `TEMPLATESUBENTITY` 0xE7A770, `TEMPLATECLOTH` 0xE7A9B0.
- Component add 0x7D3C40: a constraint component goes to 0x7D3AF0 (once per entity; resolves
  the two bodies, `link1` through the entity's link list +0xD8), then 0x7CC1E0 builds the
  world joint: 0x7C7B10 fills a descriptor from the props and the transform, and 0xA74670
  copies it into the physics world's create call (0xA75EA0 allocates 0x330 bytes and runs
  the joint constructor 0xAEFEB0, 1569 lines).
- The joint class: vtable 0xD3ADFC (destructor 0xAFCC50, debug draw 0xAF2240, base reset
  0xB827C0); base constructor 0xB825E0 links it into the world's constraint list (world
  +0x1C), each body's list (+0x320 / +0x324) and merges the bodies' islands (0xB24E70).
  The image names it "NeMouse" (its error strings).
- The solver: an island has joint pools beside the contact pools (island +0x9C/+0xB0 and
  +0xA4/+0xB8). The main response 0xB7ACC0 builds each joint's rows with 0xAF4890
  (1997 lines) and counts them into +0xBC/+0xC4; the optional correction 0xB7B5E0 solves
  them with 0xAEF930 and 0xAEFBB0 beside the contact rows (0xB0CE10/0xB0CEC0).
- Links: 0x7D5540 propagates a break along ENS entity links (DYNAMIC_PROPS_RESEARCH.md).

## The port today

Phase 1 (F473): the joint itself is ported and verified. Phase 2 (F477): the solver runs
world joints (islands merged through them, rows beside the contact rows, impulse sums,
breaking, the correction pass). Phase 3a (F484): a breakable whose damage state joins its
own pieces (tyre walls, Milan's green cushions) breaks into pieces with their joints.
Phase 3b (F501): armco breaks, with joints to the world's fixed object and through ENS links
to the neighbouring section, body overrides, static link targets and break propagation.
Close-drift flags (F509) break into a static base and a phantom pole post.
Still static (`Catalog::unported`): armco end pieces, uproots, templates with static damage
pieces or several behaviours other than the flags.

### Phase 1: constructor, prepare, rows (F473)

- `grid_world::joint`: the joint kept as the original's 0x330-byte object (pointer words
  left out). `construct` = AEFEB0 with B825E0/B827F0's fields; `prepare` = AF4890 with
  AEED10 (per-degree-of-freedom limit and spring state), AF1F10 (swing axis) and the
  verified `pose::rotation` (0x772670).
- `grid_world::joint_rows`: `write` = AF71C0 (two dynamic bodies) and AF9430 (one), with
  AEF780 (limit and spring rows of a degree of freedom), B82550 (compliance) and AFCBF0
  (impulse bounds), into the contact row pools and B7ACC0's batch bookkeeping
  (`Context`).
- [D] The constructor's two branches: a frame joint (descriptor byte 0x164 clear) puts
  three descriptor frames into body space (+0x70 A's frame, +0x180 A's second frame, +0x1C0
  B's frame; copied to +0x200, the target the friction rows use) and re-orthonormalises
  them; a point joint keeps two anchors relative to the bodies' mass centres (+0x230) and
  their rest distance (+0x240).
- [D] Prepare: the three linear degrees of freedom along A's world frame (state at +0x264,
  stride 0x28, errors written back into the offset by 0x4B4440), the rotation limit
  (+0x25C: 1 plane with an acos and an axis-angle test, 2 cone with a 0.999 near-axis
  fallback), the twist (+0x260, AF1F10), the rotational friction factor (+0x250
  `hardRotationalFriction`, +0x258 = mass-weighted anchor lengths times it) and the
  re-seat of B's target frame when byte 0x32D is set (0.8 of the limit). Row counts in
  +0x14/+0x18, the angular ones in +0x54.
- [D] Rows: friction rows (2 for a plane joint, 3 otherwise; bounds +-step x +0x258,
  bias reduction x inverse step x angle), the rotation-limit rows (AEF780 on +0x2DC, plus
  one row about +0x120), the twist rows (+0x304) and the linear rows along A's frame with
  lever arms from the mass centres; a point joint has one row along the anchor separation
  with bounds 0..FLT_MAX.
- [D] Arithmetic order comes from the disassembly, not Ghidra's chains: a row times a
  matrix is (x R0 + z R2) + (w R3 + y R1) and a dot product (p0 + p1) + (p2 + p3);
  normalisation is RSQRTPS with one Newton step (`sse_approx::rsqrt`), lengths
  ((1 - p r) p) 0.5 + p; acos is the CRT's (0xBF4067 and the dispatcher 0xBF33B0) as f64
  rounded to f32. `-0.0 - x` keeps a NaN operand as SUBSS does (Rust may fold it to a sign
  flip). An unordered compare in the point branch counts as below (COMISS/JB).

Verification [V]: `tools/probe_joint.c` runs the original functions in-process on the
hash-pinned analysis image (code pages unchanged, four lazy-data pages writable),
`grid-joint` (crates/grid-probes) runs the port on the same JNT1 cases and
`tools/validate_joint.py` compares them byte for byte: modes 0 (constructor), 1
(+ prepare with moved bodies and the re-seat flag) and 2 (+ rows into pre-initialised
pools with or without a current batch), 8192 random cases each, 0 mismatches. Cases cover
frame and point joints, one and two bodies, rotation types 0..2, twist, friction, limit
and spring rows, re-seats and aligned rest frames. Evidence: this worktree's
`local/joint/` (cases, original and Rust outputs).

### Phase 2: island pools, merging, breaking (F477)

Original path [D] (decompiles `local/robust/decomp/r16e`, `r16f`; asm `local/r20/*.asm`):

- Grouping, AD6C40: before the contacts, every active body pushes its unbroken joints
  (byte +0x48 clear) from its A list (+0x320, newest first, B825E0 prepends) onto a stack;
  a joint enters from B's list (+0x324) only while A is inactive. The stack is grouped with
  AD6250, the contacts' union routine: the joint joins its bodies' groups (a fixed B, +0xC,
  does not) and goes to the head of the group's list. B24C90 then sets each item's solver
  indices (B82850: +0x1C = A's +0x404, +0x20 = B's or -1 when B is fixed or absent) and,
  for a joint (byte +0xF clear), clears +0xE (AEEC80).
- B7B850 sorts the group list into four pools by +0xF and by bodies: two-body contacts
  +0xA0, two-body joints +0xA4, one-body contacts +0x98, one-body joints +0x9C, each in list
  order.
- B7ACC0: AF4890 prepares every joint while counting its rows into the normal spans
  (joints have +0x14 = +0x18: no friction rows), so the normal pools are two-body contacts,
  two-body joints, one-body contacts, one-body joints; AF71C0/AF9430 continue the contacts'
  batches; B7ACC0 closes each pool's last batch. Context: +4 inverse time, +8 error
  reduction (manager parameter 6), +0x14 compliance scale (parameter 3), +0x18 impulse
  scale (parameter 4), +0x1C default softness.
- After the solve, AFB280 (two-body) / AFB800 (one-body) walk the joint's rows in the order
  they were written: friction rows ask for a re-seat (byte +0x32D) when |impulse| reaches
  0.95 x +0x258 x context +0x14; every limit and spring row (AF47C0) and the extra rotation row add
  impulse x (rcp(n) J refined once) into the sums +0x140 (linear A), +0x150 (angular A),
  +0x160/+0x170 (B) and break the joint (+0x48) when 1.01 x |impulse x scale / inverse
  time| passes the row's limit (`breakAngularImpulse` +0x24C for angular rows,
  `breakLinearImpulse` +0x248 for linear ones); finally the sums are scaled by scale /
  inverse time and the joint breaks when a sum's squared length (four lanes,
  (x0^2 + x1^2) + (x2^2 + x3^2)) passes the limit squared (FLT_MAX, 0xE51D40, means none).
  A point joint only skips its rows.
- Correction, B7B5E0 (manager correction iterations > 0): every normal row is reset (bias 0,
  the correction softness) and the pools get their position biases in order; AEF930 /
  AEFBB0: a broken or disabled joint keeps no response (words 16..31, one body 16..23); the
  angular rows (+0x54) lose theirs; each linear degree of freedom with its limit flag
  (state +2) biases the next row by (error -/+ threshold) x scale, zeroed when it points
  the wrong way, and asks for the pass; the point row uses distance - (rest + 0.1). The
  one-body frame joint always asks for the pass. The limit loop advances one row per
  flagged degree of freedom, so a degree of freedom with spring rows shifts the later
  biases by a row: ported as the original does it.

Port: `joint_rows::write_back` (AFB280/AFB800 with AF47C0, AFCD90/AFCC80), `joint_rows::correct`
(AEF930/AEFBB0); `contact_groups::WorldJoint` in `Input`/`Output.joints` with
`Output.joint_groups` (each root's joints in list order); `grouped_physical_frame` hands each
island's joints to `impact_step::Input.joints` (`Joints`: the island's body records in local
order and the joints) and writes the solved joints back; `impact_step` prepares, counts,
writes and writes back the joint rows; `impact_frame`/`impact_correction` add the joint rows
to the correction pass.

Verification:

- [V] Probe modes 3 (write-back after supplied row impulses and denominators) and 4
  (B7B5E0's row reset, then the correction rows) against the original, 8192 cases each,
  0 mismatched words; mode 3 breaks 5556 joints and re-seats 2947, mode 4 activates the pass
  in 1316 cases (most others are broken by mode 3). Modes 0..2 still pass.
- Unit tests: `impact_step` a joint alone (no contacts) holds a leaving body and breaks
  with a small `breakLinearImpulse`; `grouped_physical_frame` two bodies with no contact
  form one island through a joint, and two without it.
- Not verified against the original: the whole island solve with joints (B7ACC0 end to end)
  and the grouping order with several joints and contacts; those follow from the verified
  parts and the decompiled order. [I] The correction context gives contacts +0xC (island +0xE8) and
  joints +0x10 (island +0xEC); the port uses one threshold for both (both 0.02 in the captured race,
  `source_vehicle`).
- Limits: the manager's row capacity is not grown for joint rows yet (a full pool gives
  status 1 as before); a fixed B (static object) is accepted but nothing builds one yet.

### Phase 3a: joints from the entity templates (F484)

Original path [D] (decompiles `local/robust/decomp/r16g`, `r16h`; asm `local/r20/*.asm`):

- Props, 0x7B7FC0 / 0x7D00F0, schema 0xE4D390.. (names read from the table): +0x30/+0x40
  `linearLimitAABBMin/Max`, +0x50/+0x60 `linearSpringAABBMin/Max` (the reader writes lane 3
  as zero), +0x70 `linearSpringK`, +0x7C `linearSpringS`, +0x88 `rotationType` ("cone" 2,
  "plane" 1, else 0; default 2), +0x8C..+0x9C limit angle (default 0.5236), spring angle, K,
  S, tangent S, +0xA0 `twistType` ("circle" 1, else 0; default 1), +0xA4..+0xB0 twist,
  +0xB4/+0xB8 `breakLinearImpulse`/`breakAngularImpulse` (0x7D8600: "+inf" is FLT_MAX,
  "-inf" -FLT_MAX, else atof; default FLT_MAX), +0xBC `softRotationalFriction`, +0xC0
  `hardRotationalFriction`, +0xC4 `softImpulseFactor`, +0xC8 `breakIfAngExtentHit`, +0xCC /
  +0xDC / +0xEC `linearRotation` / `angularRotation0/1` (quaternions; default all zero),
  +0xFC `uprootProps` (other constraint props, 0x7B7F80 picks them for an uprooted joint),
  bytes +0x100 `dontCollideWithAny`, +0x101 `dontCollideWithFixedObjects`, +0x102
  `specificPostCollision`, +0x104 `bodyOverride`, +0x108 `bodyOverridePriority` (default -1).
- Template, 0x7CF4B0: +0x2C/+0x30 `body1uri`/`body2uri`, +0x140 `display`, +0x148 the props,
  +0x100..+0x13F the `TEMPLATETRANSFORM` with rows 0 and 1 normalised (RSQRTPS and one
  Newton step over all four lanes) and row 2 the normalised cross product 0x67C200 of the
  new rows. 0x7C7C00 then keeps three frames: +0x40, +0x80, +0xC0 = the transform times the
  rotation matrices of the three quaternions (0x7C06B0, 0x7C08E0, 0x7C0B10, one routine:
  rows (C0, B1, D2), (D0, C1, B2), (B0, D1, C2) with C the diagonal (1 - 2y y) - 2z z..., B
  2y w + z 2x..., D y 2x - 2z w...).
- Component, 0x7D3AF0 (once per constraint of the entity) resolves the bodies (A the
  template body; B the template's `body2uri` body, or for `link1` the linked entity's body
  through the entity's link list +0xD8) and calls 0x7CC1E0:
  - B absent: the world's fixed object (0x958200), joint byte +0xC set by 0xA74670.
  - `dontCollideWithAny` (when the component has no explicit pair lists +0xB4..+0xC0): every
    shape of A and B gets the pair filter 0x7B62C0 (shape +0x188). The narrow phase's pair
    test 0xB38D80 skips a pair whose filter returns non-zero, and a pair an unbroken joint
    joins directly (each body's joint list +0x320/+0x324). 0x7B62C0 returns non-zero for two
    shapes of the same entity whose bodies are joined through unbroken joints (0xAD68F0,
    depth-first over the joint lists with the world +0x7D0 visit stamp).
  - `dontCollideWithFixedObjects`: A's and a dynamic B's body byte +0x416 cleared
    (0xA69560); B18300 / B15B70 schedule a pair with static geometry (the road included)
    only while it is set.
  - `specificPostCollision` (phantom posts) and a soft rotational friction different from
    the hard one (shape callback 0x7C5210) have their own paths.
  - The request (0x7D8C40 defaults; +0x170 point flag clear): 0x7C7B10 copies the three
    frames to +0x70/+0xB0/+0xF0 and 0x7C04D0 the props: limit and spring boxes, spring K
    and S times the entity scale, the rotation and twist words raw, the break impulses
    times the scale unless FLT_MAX (+0x15C/+0x160), `hardRotationalFriction` (+0x164), the
    callback 0x7B81A0 for `breakIfAngExtentHit` (+0x168); +0xC = `display`.
  - Each frame's position row is multiplied lane by lane by the entity's scale vector
    (+0x80, 0x4B1BD0), then the frame by the entity matrix (the inlined SSE row product).
  - 0xA74670 maps the request to AEFEB0's descriptor: frames to +0x10/+0x50/+0x90, boxes to
    +0xD0.., K and S to +0x110.., rotation type (0, 1, else 2) to +0x128, the rotation words
    to +0x12C.., twist type != 0 to +0x140, twist words to +0x144.., break impulses to
    +0x154/+0x158, friction to +0x15C, callback to +0x160, point flag to +0x164; byte +0xC
    fixed B, +0xD `display`.
  - After the joint, a break callback is registered (0x7C45C0) when either break impulse is
    finite.

Port: `grid_formats::entities::Constraint` (typed `TEMPLATECONSTRAINT`s of a damage state),
`grid_formats::physparams::Constraint` (typed props with the constructor's defaults),
`grid_world::joint_template` (`template_transform`, `quaternion_matrix`, `template_frames`,
`request`, `descriptor`), and `grid_tools::dynamic_props`:

- `Catalog::read` keeps a breakable whose constraints join two of its own pieces
  (`JointSpec`: the pieces, the request at unit scale, the two collision flags). Still
  static: a constraint to the world or `link1`, a body override, uproot props, a phantom
  post filter, or soft friction different from the hard friction. A scaled placement
  is joined since F783: the request takes `0x7CC1E0`'s scale, x when strictly the
  smallest lane, else y when strictly the smallest, else z (a tie of x and y below z takes
  z), and the frames' positions take the scale vector lane by lane before the unit entity
  matrix (`joint_scale`, `joint_template::descriptor`).
- `PropWorld::apply` builds each joint after the entity's pieces, in the damage state's
  order: the descriptor from the request and the placement, `joint::construct` on the
  pieces' spawn poses, appended to the world's joint list (B825E0), with body byte +0x416
  cleared for `dontCollideWithFixedObjects`. Each committed step it reads back which joints
  broke.
- `PropWorld::contacts` skips piece pairs as 0xB38D80 and 0x7B62C0 do, and track contacts
  (and `continuous` the road sweep) of a body without byte +0x416.
- `reserve` grows the solver rows by 16 per live joint (authored bound).

Verification:

- [V] Template stage: `tools/probe_joint_template.c` runs 0x7C7C00 and 0x7C7B10 (with
  0x7C04D0) in-process on random props and template transforms (unit and non-unit
  quaternions, scales 0.5..2, FLT_MAX and finite break impulses); `grid-joint-template`
  runs the port; `tools/validate_joint_template.py`: 8192 cases, 0 mismatched words (the
  callback compared as an image address).
- [D] The reader's renormalisation and 0x7CC1E0's frame product use the joint's verified
  normalise, cross product and row product in the same operation order (asm); not run
  natively.
- Unit test: a Donington tyre wall breaks into 22 pieces and 7 joints; after five seconds
  the springs keep the blocks within 0.03 m of their rest distances, no joint breaks and
  every piece is at rest (`a_broken_tyre_wall_stays_joined_and_settles`).
- [V data] Breakables with joints: Donington 588 `tyre_wall` (7 joints each, all
  `cDeformableRubber*`, `dontCollideWithAny`, unbreakable), Istanbul Park 221
  `tyrewall_black`, Le Mans 208 tyre walls, Spa 55 `tyrewall_b_*`, Milan 113
  `green_cushion_a`, San Francisco 171 `tyrewall_black`. Armco breaks since F501 and its
  ends since F804; Spa's 709 `tyrewall_a_*` and Long Beach's 275 `tyrewall_*` (a static
  back row) since F817 ("Tyre walls with a static back row").
- Not verified: the whole break against a live capture of the original (needs the
  coordinator's go), the narrow phase's pair filter in a live world.

### Phase 3b: armco, ENS links, body overrides (F501)

Original path [D] (decompiles `local/robust/decomp/r21a..r21g`, read-only; asm capstone
5.0.6 on the hash-pinned analysis image):

- Armco template (all circuits): a post (the `link1` body, `dam_link1`), four rails
  (`obj01..04`); constraints post to world (`body2uri="none"`, `cArmcoPost`, breaks at 10),
  rail 1 to post (`cArmcoEnd`), three rail to rail (`cArmcoMiddle`), rail 4 to `link1`
  (`cArmcoEnd`). Istanbul Park, Le Mans and the Nürburgring posts have no collision shape.
  End pieces (`armco_end_*`) join the post with `link0` and have a rail of three shapes.
- Body resolution 0x7B7EE0: each body uri resolves to the entity's body of that template
  body, or 0 ("none", "link1": no template body); a static A with a dynamic B is swapped.
  B = 0 becomes the world's fixed object (0x958200 -> world +8 -> +0xDC -> +0x50) with
  joint byte +0xC; a static B is handed as its fixed object too (0xA7D3C0).
- `link<index>` (0x7D3AF0 -> 0x7B7160): over the entity's held links (+0xC0, next +0x44),
  the first whose constraint-link entry has the constraint's index and whose primary has
  the named body; none found: B stays 0 (the world). The ENS file's `TEMPLATEENTITYLINK`
  (`primaryentity`, `index`, `TEMPLATECONSTRAINTLINK body`) is the link; 0x7BDE30 puts it
  at the head of the primary's +0xBC list and the holder's +0xC0 list (newest first), sets
  the primary's entity +0xF4 and each named body template's +0x42. The +0xB4/+0xB8 lists
  0x7D5540 also walks have no writer besides their initialisation (0x7B6C76).
- Static link targets, 0x7CDCD0: a body is built static when its template is infMass
  (+0x40) or when the entity is a primary (+0xF4) and the body a link target (+0x42). So
  a section that others link to keeps its post static when it breaks. 0x7D2D90 (called
  from 0x7D3AF0 when B is such a static body) rebuilds it: removes the entity's joints on
  it, creates the body dynamic, and makes again those joints with two bodies that were not
  broken (the post-to-world joint is not made again).
- [D] A static body keeps its shapes, so the post goes on colliding with cars and loose
  pieces. 0xB38D80 also covers a pair with a static shape: it skips the pair when an
  unbroken joint of the dynamic body has the fixed flag (joint +0xC) and its B (+8) is the
  static shape's fixed object (shape +0xDC). So a rail does not collide with the post it
  hangs on. The filter 0x7B62C0 adds nothing there: 0xAD68F0 wants a physics body on both
  shapes (+0xD8), and a static shape has none.
- Body overrides, 0x7B85A0 (at level load, 0x7D7B00): per template body, a shape's own
  `bodyOverride` (shape props +0x5C), else the highest `bodyOverridePriority` above -1 among
  the entity's constraints on it (props from 0x7B7F80: the uproot props when uprooted),
  into the body template's active props (+0x48, default +0x44).
- Sphericalise, 0xB11520 (body refresh after the shape sums, only when the inertia is not
  supplied, body +0x411 = 0): `I += (r r M 0.4 - I) s` lane by lane over the 4x4 tensor
  (off-diagonals towards 0) and `m = (M - m) s + m`, with s `sphericalise` (+0x394), M
  `sphericalmass` (+0x398), r `sphericalradius` (+0x39C), 0.4 at 0xCB22A4. A body without
  shapes starts from mass 1 and a unit tensor (0xCAF888).
- Propagation, 0x7D5540 (from 0x7D64B0 with `propagate` after 0x7D5180): for each link
  where the entity is the primary (+0xBC) and each holder constraint of that index, a
  broken holder's joint for it is removed and made again (0x7D3AF0, now to this entity's
  body) unless it already broke; an intact holder (+0xEB, set by 0x7D5180 for the default
  state) breaks too when `propagate`, then 0x7D5540 runs for it without propagation. With
  `propagate`, for each link the entity holds (+0xC0) an intact primary breaks the same way.
  0x7B5A70's pool counts and 0x7D4940's room check gate both.
- `breakIfAngExtentHit` (0x7B81A0, joint +0x254 callback): breaks every unbroken joint of
  the entity. No armco or tyre-wall props set it. The break callback 0x7C45C0 (finite break
  impulses) posts an entity event. Uproot (`uprootProps`, `uprootOnlyIfNoGravity` on the
  rigid-body props; 0x7B7F80 on constraint props): the trigger (component +0x14) is not
  found.

Port (`grid_formats::entities::EntityLink`, `grid_tools::dynamic_props`):

- `Catalog::read`: constraints to "none"/"world" and `link<index>`; per piece the
  highest-priority override with the sphericalise blend; shapeless pieces (mass 1, unit
  inertia, no collision, pose the entity placement [I]); `static_pieces` from the links;
  each breakable's held links (`LinkSpec`) that a `link<index>` constraint uses, to ported
  primaries.
- `PropWorld::apply`: per queued break, `break_entity` (pieces, static pieces kept in
  `statics`, then the joints in the damage state's order) and `follow_links` (propagate).
  `make_joint` resolves B as above (a static or missing B: fixed, world frames); a static A
  makes no joint. [D] 0x7CC1E0 (F817): a static A hands no physics body (0), a static B
  its own fixed object and a missing B the world's (0x958200), both with the fixed flag,
  so a constraint between two static pieces, or from a static piece to the world, has no
  dynamic body and does nothing in the solver; only a primary's post goes on. `make_dynamic` is 0x7D2D90. A removed joint keeps its
  record with byte +0x48 set (the solver skips it); a break by propagation records force 0.
- The shapes of a post in `statics` are route boxes (`PropBox::post`, `Breakable::standing`),
  after all other boxes and off at first. `apply` returns the boxes to switch, in order: the
  break turns a post's boxes on, `make_dynamic` turns them off again (also within one step).
  `tied_boxes` leaves out the post a piece hangs on (0xB38D80), in the contacts and the
  sweep. `poses` reports the static pieces at their places: the app shows only the pieces
  listed there.
- Link list order follows 0x7BDE30's prepend (newest link first); the original's list
  order is [D], not observed live.

Verification:

- Unit tests: Donington's 243 sections (238 links, 238 static posts; override masses 7000,
  inertia 2800, rail gravity 0, damping 14), `a_broken_armco_breaks_its_neighbours_and_hangs_together`
  (one break takes both linked neighbours; after five seconds every piece is within the test bound of
  1.5 m of its spawn).
- Not verified: any of it against a live capture of the original (needs the coordinator's
  go); the uproot trigger; list orders.
- [V data] Breakable armco: Donington 243, Jarama 506, Yokohama 42, Spa 296, Milan 1012,
  Haruna 939, Istanbul Park 802, Le Mans 637, Nürburgring 813. Still static: the end
  pieces (Jarama 54, Yokohama 7, Spa 39, Milan 22, Haruna 32, Le Mans 78, Nürburgring 6),
  14 Nürburgring sections with a non-unit placement scale (0x7CC1E0's scale lanes). The
  close-drift flags break since F509 (below).

### Close-drift flags: the phantom post (research F503; ported F506, F509)

Original path [D] (decompiles `local/robust/decomp/r22a..r22h`, read-only; Ghidra 12.1.4,
capstone 5.0.6 on the hash-pinned analysis image; constants read from the image):

- Template `close_drift_flag.max` (Istanbul Park, Jarama, the Nürburgring; also Yokohama and
  the drift routes):
  - Intact: one static body (`obj_03`, `infMass`) with two shapes and two behaviours:
    - the pole (`col_03`, cylinder r 0.1, h 2.98, sPlastic) with `bPhantom` (impulse 50);
    - the base (`col_05`, box 0.96 x 0.26 x 0.96, sStone) with `bHeavy` (2000).
    Both behaviours lead to the same damage state.
  - Damage state:
    - a static base `obj_01` (`infMass`; box 0.285 x 0.02 x 0.285 sMetal and cylinder
      r 0.295, h 0.08 sStone);
    - a dynamic pole `obj_02` (cylinder r 0.1, h 2.93, sRubberPole, density 70);
    - two `cPhantomPost` constraints: base to "none" and base to pole.
  - `cPhantomPost` constraint: cone limit 1.6 rad with a rotation spring (K 1000, S 100, tangent
    S 100), twist limit 1.0 (S 100), unbreakable, `specificPostCollision` 1. Its body override
    `_rbPhantomPost` (priority 0) gives the pole gravity 0, damping 0, max angular velocity 5,
    max linear speed 2 and sphericalise 0.
- 0x7B7EE0 swaps the static base A with the dynamic pole B. So the joint holds the pole to
  the base's fixed object. The base-to-world constraint has a static A and no B (the port
  makes no joint there, as for armco posts).
- 0x7CC1E0 with `specificPostCollision` (props +0x102):
  - Applies only when the entity's name contains `close_drift_flag` (strstr 0xBF8380 against
    the string at 0xCE8084).
  - On body A (the pole) it calls 0xA692F0(FLT_MAX), which sets body +0x3FC to FLT_MAX.
    That body word is otherwise descriptor +0xEC squared (50 squared, 0x7B8F40); the port
    reads no consumer of it.
  - On every shape of A it calls 0xA6A290(0), which clears shape byte +0x15. The narrow
    phase (0xB39500, 0xB3A700) makes a pair only when both shapes have +0x15 set and +0x14
    clear, so the pole collides with nothing: not cars, not the road, not its base.
  - After the joint, 0xAD9220 takes a post from the manager's pool (manager +0xBC40), and
    0x7B6B10 fills it with the joint, body A and the manager. 0x7B6340 registers it in the
    manager's post list (+0xBCB0, count +0xBCD8, at most 10, no duplicates). 0x7B6390
    removes a post.
- The post update, 0x7C4830 (manager, each tick):
  - Every post: 0x7BB910 takes the pivot (+0x30, the joint's world point, 0xA7E2F0) and
    the pole body's centre (+0x50). From them it sets the tip (+0x40 = pivot + 2 x
    (centre - pivot)), the length (+0x70 = |centre - pivot|), the direction (+0x60) and an
    AABB (+0x10/+0x20).
  - Then for every car with a vehicle shape (car +0x24 -> vehicle +0xDC8, shape type 0):
    - It reads the car's box: the shape's world matrix (0xA6A6E0), half extents
      (shape +0x14 -> +0x240) and the body's motion this tick (current minus previous
      position, 0xA69880 - 0xA698A0).
    - It forms the AABB of the oriented box, grown along the motion, and runs
      0x7BD240 for every post.
  - The vehicle box [D] is the `CAR_` shape that 0xA01960 makes (0x9B8AE0 -> 0xA72CF0):
    - half extents are half the extent of the min/max of the car's collision hull points
      (the points 0x9B8B70 converts for 0xB23E40);
    - the box is centred on that AABB in the body frame.
  - Frame order [D], 0x5F0EE0: the world step 0xAB7550, then 0x7CA8F0, the entity breaks
    0x7D64B0, the posts 0x7C4830 and [rigid-body wind](TRACK_READERS.md#wind-on-rigid-bodies)
    0x7BB150. The posts run once per frame, after the
    step and the breaks.
- 0x7BD240 (post against one car):
  - Rejects on an AABB test first (0x7D8700).
  - Steps the car box along its motion in n + 1 positions, n = round(|motion| x -3.333)
    negated (one position per 0.3 m).
  - At each position, 0x7BCDA0 makes up to three passes:
    - 0x7BBB70 tests the box against the pole segment and gives a penetration vector.
    - The segment is pushed by twice that vector.
    - 0x7BC370 finds the closest points of the pushed segment and the box. The pass
      stops when the pivot side moved less than 0.1 m or the new point is within 1e-5 of
      the pivot.
    - Otherwise the post's direction turns towards the new point; centre and tip follow
      and the hit flag (+0x74) is set.
  - With the hit flag set and the direction turned by more than acos(0.99999):
    - it rotates the pole body's matrix about the pivot by the angle between the old and
      new directions (axis = their cross product, 0xBF4067 acos, 0x772670 axis-angle);
    - writes the matrix back (0xA69780) and zeroes the body's linear and angular velocity
      (0xA69840/0xA69860);
    - refreshes the post (0x7BB910) and returns 1.
  - A return of 1 makes 0x7C4830 send the car a body contact through 0xA01910, the car
    body-impact dispatcher. The record names the pole body's and the car's shapes, the
    contact point and normal, and an impulse of 1e-6 (0xCB22E4). This is how the car's
    drift listener sees the flag touch (DISCIPLINES.md 4.3).

So the broken flag is a kinematic pole. Cars sweep it aside with no physical response
(only the 1e-6 event), and the joint's spring and cone limit stand it back up. The base
is static geometry. Before the break, the intact pole and base are ordinary static shapes
whose contact limits are their behaviour thresholds (50 and 2000).

The port (F506, F509):

1. Catalog (`dynamic_props::Catalog`, `entity_geometry::Props::read_route`):
   - per-shape thresholds for an intact body with several behaviours
     (`Breakable::limits`, in the route boxes' shape order): pole 50, base 2000;
   - static `infMass` pieces of the damage state: no piece body; their shapes are route
     boxes (`PropBox::damaged`), appended after every other box so the active boxes keep
     their indices, off until the break (`Breakable::damaged`);
   - the swap of a static A with a dynamic B (0x7B7EE0);
   - `specificPostCollision` on a `close_drift_flag` entity with a dynamic A records the
     joint as a post (`Breakable::posts`); the pole's collision is cleared (no points, so
     `collides()` is false) and its limit is FLT_MAX.
   - Gate (removed): only the close-drift flags used static damage pieces or several
     behaviours on one body (`entity_geometry::static_damage_ported`). Several behaviours
     pass since F789 for every template, static damage pieces since F817 (Long Beach's
     275 and Spa's 709 tyre walls, "Tyre walls with a static back row").
   - Flags now breakable: the Nürburgring 4, Jarama 16, Yokohama 17 of 21 (4 stay
     unported for another reason), Shibuya 19. Donington has none.
2. The post geometry, verified bit for bit [V] (`grid_world::phantom_post`):
   `penetration` (0x7BBB70), `closest` (0x7BC370), `push` (0x7BCDA0), the CRT acos
   (0xBF4067 as 0x7BD240 calls it: the cosine widened to double, narrowed back) and the
   axis-angle matrix (0x772670: one quadrant reduction n = trunc(angle x 2/pi +- 0.5)
   with a two-part pi/2, sine and cosine polynomials, rows (axis_i axis_j)(1 - cos)
   plus the cosine or the signed sine).
   - `tools/probe_phantom_post.c` runs the original functions in-process on supplied
     inputs (modes 0..4) and `grid-phantom-post` runs the port.
     `tools/validate_phantom_post.py` found 0 mismatched bytes on 6,144 cases (seed
     20261020) and 30,000 cases (seed 7) for the first three, and on 2 x 30,000 cases
     (seeds 20261020 and 11, 6,000 per mode) for all five. Evidence: worktree
     `local/behavior/phantom-post/` (`validation*.json`).
   - 0x7BC370 [D]: in the box frame, each axis is reflected so the segment runs
     non-negative along it and classified against the faces (below, inside, above). The
     squared distance is piecewise quadratic in the segment parameter. It is walked from 0
     through the face crossings until its slope is non-negative (the root by the secant
     of the slope), then the point is clamped into the box. Two operation orders came
     from the assembly: the slope sum (n − t2)c2 + ((n − t1)c1 + (n − t0)c0), and the
     box-to-world sum (q2·r2 + q0·r0) + (q1·r1 + q3·r3).
   - A push needs the pushed segment's closest point to lie off its pivot by at least
     0.1 m. A box that reaches down to the pivot therefore does not bend the pole.
3. The runtime [D, not probed: its inputs come from the world]:
   - `refresh` (0x7BB910), `sweep` (0x7BD240), `turn_body` (0x7BD240's matrix product:
     the pole's centre matrix times the rotation, the translation turned about the
     pivot), `place` (0xA69780 -> 0xB12910, the centre-matrix mirror of B12710, then the
     velocities zeroed by 0xA69840/0xA69860), `pivot` and `swept_bounds`.
   - The pivot is 0xA7E2F0 -> 0xAEFE20: with a B body and joint byte +0xC set it returns
     the B anchor (+0xF0); otherwise the A anchor (+0xA0) through A's centre matrix. The
     port's post joint holds the static base as the world's fixed object, so it takes
     the second branch [I].
   - `PropWorld` registers up to ten posts (0x7B6340) when it makes the pole joint, and
     `update_posts` runs them in the multi-car tick after the step and the breaks: every
     post refreshed, then each car's box sweeps every post. A turned pole is placed
     about the pivot with zero velocity and the post refreshed again.
   - The car box (`BodyGeometry::car_box`) is the `CAR_` shape of 0xA01960: the
     MINPS/MAXPS AABB of the collision hull points, half its extent, centred on it,
     posed like the hull. The port takes the current hull points [I: the original builds
     the box when it builds the hull]. The motion is the body's centre +0x1C0 minus the
     previous +0x2A0 (0xA69880 / 0xA698A0); the AABB of the oriented box grows by minus
     the motion (0x4B1C40, read as a per-axis union).
   - The 1e-6 contact (0xA01910) is a flag touch: `PropWorld::post_touches`,
     `MultiRuntime::touched_post`, read by the drift detectors in grid-app and
     grid-opponent-race.
   - Test: `a_car_beside_a_broken_drift_flag_pushes_its_pole_aside` (Jarama): a car 0.7 m
     beside the pole bends it 15 degrees away about a fixed pivot at constant length,
     and the car is reported.
   Not ported: the single-car tick (`source_vehicle::Runtime`) does not run the posts;
   the touch's contact record (shapes, point, normal) is not built, only the flag touch.

Before the break, the intact pole and base are static boxes with contact limits 50 and
2000. The original breaks the flag at those impulses; so does the port now.

### Tyre walls with a static back row (F817)

Spa's `tyrewall_a_red`/`_white` (360 and 349 placements on route_0) and Long Beach's
`tyrewall_single_*` and `tyrewall_*` (blue, white, yellow; 275) differ from the Donington
wall in one point: the three back blocks of the damage state are `infMass`. Static analysis
(no game run; probe `local/drift-soak/infmass_probe.txt`):

- [V data] Intact: one `infMass` box, `bDeformableRubber` (impulse 1000, explosion 0.35),
  no ENS links. Damage state: static back blocks `bl`, `bc`, `br`; dynamic front blocks
  `fl`, `fc`, `fr`; 8 or 16 loose tyre cylinders; seven constraints, Lateral `bc→bl`,
  `bc→br`, `fc→fr`, `fc→fl`, Centre `bc→fc`, Ends `fl→bl`, `fr→br`.
- [V data] physparams: `cDeformableTyreWallCentre`/`Ends` limit z to −1..0 with a spring
  (K 1e5, S 1e4) on z, plane rotation 0.1 and twist 0.1; `Lateral` is free within ±10 m. All
  three are unbreakable (`breakLinear`/`breakAngular` +inf) and set
  `dontCollideWithFixedObjects`; they are the only constraints that set it, and none sets
  `dontCollideWithAny`.
- [D] 0x7B7EE0 swaps a static A with a dynamic B, so `bc→fc` becomes `fc` on `bc`'s fixed
  object. [D] 0x7CC1E0: the static-static `bc→bl` and `bc→br` have no dynamic body (see
  Phase 3b), and a finite break impulse alone registers the break callback.
- [D] `dontCollideWithFixedObjects` clears body byte +0x416 on A and on a dynamic B; the port
  then skips the track contacts and the road sweep of that body (`dynamic_props`), so the
  front blocks hang from the back row on the z springs.
- [V port] Found by the test (Long Beach `tyrewall_single_blue`): block `fr` kept 1.3 m/s
  down and 3.1 rad/s for 60 s with a frozen pose and no contacts. A per-tick trace showed the
  frame publishing it 5.5 cm lower each tick and the authored `PropWorld::lift_sunk` (F564,
  `SINK_TOLERANCE`) lifting it back before the next predict. Two defects in that shared
  pass, fixed for every piece: it lifted bodies with +0x416 clear, which hang into the
  road by design and get no road contacts or sweep; and its "stop moving down" cleared
  +0x214 (angular velocity y) instead of +0x224 (linear velocity y).
- So every step of the break is a mechanism the port already has from the original, and
  F817 lifts the gate: the back blocks' shapes become route boxes off until the break, the
  front blocks get five joints (two between front blocks, three on a fixed object).
- Test: `a_broken_tyre_wall_with_a_static_back_row_hangs_on_it_and_settles` (Spa red and
  white, Long Beach single blue and white).
- Measured (`local/drift-soak/step4/measure.sh`, matched before/after `grid-opponent-race`
  builds, 12 AI cars, 15000 ticks, `GRID_DYNAMIC_PROPS=1`, seeds 0-3, after the `lift_sunk`
  fix): Spa route_0 is unchanged (0 breaks, 12 laps, no retirement in all four seeds; the
  AI never hits a tyre wall hard enough, and car 0 steered into an `a_red` or `a_white`
  wall does not break it either). Long Beach route_0 had 2/1/2/1 breaks (tyre stacks only)
  before and 7/7/5/13 after (mostly `tyrewall_single_*`), 24 laps and no retirement in every
  seed before and after; car 0 steered into a `single_blue` or `white` wall breaks 4 pieces.
  No NaN or panic in any run.
- Observation: a first measurement with the gate lifted but before the `lift_sunk` fix
  (`measure.out`) had 6/6/8/8 breaks, 23/22/24/24 laps and a terminal-damage retirement in
  seeds 0 and 1, where a car slid along the barrier line after a wall broke and met
  `concrete_fence_orange` behind it (seed 1 car 4, tick 4820, `s1.props.tsv`). With the fix
  (`measure2.out`) no car retires. Interpretation: the front blocks that kept a constant
  velocity pushed the cars; whether the original's AI loses cars at these walls cannot be
  checked without a capture.
- Not verified: the break against a live capture of the original.

## Size [D]

Decompiled lines (Ghidra, `local/robust/decomp/r16a..r16c`): joint constructor 0xAEFEB0 1569;
prepare 0xAF4890 1997; two-body row initialisation 0xAF71C0 1834; one-body 0xAF9430 1523;
correction solvers 0xAEF930 151 and 0xAEFBB0 136; ENS link propagation 0x7D5540 489; props
reader 0x7D00F0 334; descriptor 0x7C7B10 and header 0x7C04D0 170. The main response 0xB7ACC0
handles the joint pools beside the contact pools: AF4890 counts each joint's rows into the
island totals (+0xBC/+0xC4), AF71C0/AF9430 write them after the contact rows, and the shared
row solver runs them all. The port's frame pipeline has no joint pools, so the solver
integration (contact groups, grouped and impact frames) is part of the work, as are islands
merged through joints, breaking, body overrides and the entity side.

Verification: the native probes (`tools/probe_*.c`) run original functions in-process on
supplied state; a joint probe (constructor, prepare, row initialisation) gives the same
bit-for-bit comparison the impact pools have.

## Plan

1. ~~Constructor, prepare and rows (0xAEFEB0, 0xAF4890, 0xAF71C0/0xAF9430)~~: F473.
2. ~~The joint pools in the island solve (0xB7ACC0, 0xB7B850), islands merged through joints,
   the correction solvers 0xAEF930/0xAEFBB0, and breaking~~: F477.
3. ~~Breaking (break impulses)~~: F477. Joints between a breakable's own pieces: F484.
   Body overrides: F501. Still open: `breakIfAngExtentHit` (0x7B81A0, unused by armco and
   tyre walls) and uproot (trigger not found).
4. ~~Entities: constraint components in `dynamic_props`, `link1` across entities, and the
   ENS link propagation 0x7D5540~~: F484, F501. Open: the armco end pieces (`link0`, a
   rail of three shapes), the close-drift flags as the original builds them. Props to
   descriptor ([D]): the reader 0x7D00F0 and 0x7C04D0/0x7C7B10/0xA74670 map
   `hardRotationalFriction` to joint +0x250, `breakLinearImpulse`/`breakAngularImpulse`
   to +0x248/+0x24C, `breakIfAngExtentHit` to a callback (0x7B81A0).
