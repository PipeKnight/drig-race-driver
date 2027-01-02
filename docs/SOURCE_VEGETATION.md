# Donington source vegetation

17 October2026. Missing trees remain a candidate explanation for exposed far boundary strips; no claim that loading trees alone fixes those strips. Source files stay private. Existing validated PSSG/mesh/material readers are reused; no new tools installed.

## Observed resources

Donington trees.pssg404752bytes contains9ROOTNODE prototypes,27RENDERDATASOURCE/RENDERSTREAMINSTANCE,21RENDERNODE and36NODE. Each ordinary species has a closest NODE ending_x0 with trunk/foliage and an alternative_x2card; three distant species onlyhave_x0. Do not render both detail levels at once. All51saved texture references point to treestextures.pssg(4786385bytes,47TEXTURErecords). Normal maps, secondaryUV and source colours have separate semantics; wind and exact shader execution are not yet reconstructed.

Route_0/trees.bin34190bytes differs from ornaments.bin:36byteheader(no leading versionword),48byteprototype records,52byteinstances. Header:6float bounds at0, total646at24, table offset36at28, prototypecount9at32. Prototype: nameoffset0,6float bounds4, total28, firstindex32, dataoffset36, stored40, opaque word44. Instances:12little-endianfloat affine values followed by1uninterpretedword. The matrix maps groups of3to rows and translation values9..11, homogeneous fourthcolumn0,0,0,1. Header+9*48+646*52 ends exactly at34060, followed by130bytes of bounded names. Do not treat the compact instance word as a float or assign a colour meaning without evidence:643instances carry0x680dff, three distant instances0.

New grid-formats/tree_placements reader validates ranges, counts, finite ordered bounds and matrices, unique bounded names, contiguous instance ranges and total boundaries; unknown words stay raw. Three tests pass including actual purchased646placements/9types and malformed count/range/name/nonfinite fixtures; packagealltargetClippy1.72spass. Earlier attempt to read tree_attributes.xml asUTF8 failed because it is binary XML, not evidence of corrupt assets. Binary-XML reader exists; attribute semantics remain to investigate.

Next: select only_x0ancestry from static draws, bind646actual placements, use shared texture_upload helper after GPU format selection, explicit foliage alpha/cull policy, source/offsame-camera comparison. Keep physics untouched. Exact wrap enum meanings, vertexcolour/UV1/wind/normal shader behaviour remain open; do not invent an exact original shader.

Private surveys and parser logs:local/graphics/vegetation01. No renderer integration or GPU-tree success claimed yet.

CPU renderer pilot: opt-in --trees source|off(defaultoff). Source27draws filtered to21closest_x0draws,646instances/1914subdraw placements/212471triangles,18diffuseDDS. Stageall beforemutatingCar; duplicate namespaces rejected. UV1 preserved without shader interpretation; no guessed vertex-colour/tint/wind use. Current authored two-sided Mask0.5 and existing world-repeat sampler are approximations; sourceWrap enum semantics not recovered. Source bounds include very large distant forest cards, extending beyond the anchor header bounds; do not clamp or move them to hide this. Purchasedforest assembly test passes incl second-append rejection; appalltargetClippy5.70s. GPU evidence still pending, no fix claimed.


## First GPU comparison and facing foliage (17 October 2026)

The 6cc686b pilot rendered the recovered historical chase-camera view at native 3840x2160, with source trees off/source and forced RGBA8. Images `local/graphics/vegetation01/far-off4k01.png` and `far-source4k01.png` were inspected. Trees appear in their source placements, but the far strips remain and broadleaf crowns are absent. This is a failed foliage-quality acceptance, not a finished forest or strip fix. The shared uploader reports 537 RGBA-decoded images, zero BC assets; the only warning is the existing nil-UUID gilrs mapping warning.

Static source evidence establishes the missing vertex operation. Facing-foliage buffers contain four repeated centre positions per leaf quad, intentionally nonfinite saved normals, diffuse UV0 and signed corner offsets in UV1. `facing_foliage.fx` materials map to this distinct family. The installed shaderpack's `tree_facing.tree_facing.cg.vp`, disassembled with the existing D3DDisassemble helper, expands the offsets along inverse-view right/up after instance scale when wind is zero. Evidence: `foliage-shader-survey.json`, `tree-facing-vp.asm` and its pinned metadata; no shader bytecode/disassembly is published. The ordinary `tree_foliage` program is different and does not justify treating all trees as billboards.

The adaptation tags only the four facing source draws. Each placed facing draw owns a mutable mesh; CPU presentation expands its original centres using UV1 and the current main camera, maps the world offset back into local space, and uses source radial normals. Conservative source bounds include the maximum corner radius. A rotated/scaled-camera math test and the purchased forest test pass; actual facing placements are verified orthogonal/uniform-scale. Wind remains zero. This is not exact original wind or wrapped lighting. Reflection views follow the original's env-map pass rule since L39 (section "Trees in reflections (L39)" below). Sun shadows (row 122, F747): the original faces each pass to its own view, so in the shadow pass the quads face the sun. Cast from the camera-facing mesh, tree shadows turned with the camera and nearly vanished from views where the quads stood edge-on to the sun (owner report on b6eaecae). Each facing placement (`trees/facing`, `trees/sheet`, `trees/card`) now has a sun-facing shadow twin (`source_trees::ShadowTwin`): the same centres expanded along the sun's right/up, or about world Y towards the sun for sheets and cards, with the atlas view seen from the sun for cards. The twin is rewritten only when the sun turns, sits on `car_batch::shadow_layer()`, and replaces its part in every sun cascade list (`swap_shadow_twins`, after Bevy's light check and before `shadow_cull`), so it casts when and where the part would. Bevy's render-world shadow queue drops meshes whose layers the light does not see, so a twin on the hidden layer would cast nothing. Keep the pilot opt-in until new images are inspected.

Checks on 6cc686b before this correction: 454 workspace tests passed, workspace all-target release Clippy passed in 18.26 s, solo output exactly matches the baseline (a4a35f899a490c36, two laps 88.42029812185638/86.28228501935392). Quick soak repeats the known F342/F345 marker-board fall: seed12, tick3003, 1/12 failures, 58003ticks. Not an all-green soak result. Changed-app facing tests: 2 passed, zero ignored; app all-target release Clippy 5.03 s.

Failed local attempts retained: cargo td has no grid-app library target, corrected to release --bin grid-app; a bounds .into() type ambiguity and nested Assets borrow failed compilation and were fixed. Automatic approval rejected reconstructing main.rs from HEAD due to possible loss of uncommitted work. Instead, a full private backup was made and only proven whitespace-only formatting hunks were removed, with an assertion that every non-whitespace character remains unchanged. No owner work was discarded. Two guessed diagnostic filenames did not exist; existing tools/survey_pssg_payloads.py and shader disassembly helpers were then reused.

Corrected GPU capture: 437b20061075 / executable SHA256 42779513f732b75a3cb211cc74e61c4d3f0cbe596e2f73a995f1a67abf5f81fe, release build 1m01s. Native4K far-facing4k01.png inspected: broadleaf crowns now visible, diffuse alpha silhouettes render and positions agree with trunks. Far wall strips remain visible between trees. ForcedRGBA537/zeroBC; only known nilUUID gamepad warning. This establishes the zero-wind geometry correction, not complete forest-lighting/moving acceptance. Pilot stays opt-in. Main meanwhile advanced with F348–F356; rebase/integration checks must use that new engine base before promotion.


## Rebased validation and remaining work

Merged engine main bee2e56 into graphics 21b0ed70b932; the only conflict was the journal, resolved by retaining both additions. New cameras/HUD/pause menu, four circuits, prop contacts and rigid loose-wheel behaviour belong to the other agent and are preserved. 518 workspace release tests pass (zero ignored/failed); all-target workspace release Clippy passes in23.60s; source-stamped app build1m01s, SHA25685451fe658c5174ea9b455702c93d380c38895c550a42297a7eb4e814553c6ad. Exact solo state/laps remain unchanged. Fresh quick soak passes20/20,100000ticks; the former seed12 residual is resolved by the upstream physics work. The new CLI uses --out, not --output: the mistakenly supplied latter option was ignored and the completed report is actually local/soak/quick-1792234392/summary.md. Read and retain that real report; no redundant rerun.

Two rebased native4K views inspected (merged-far4k01 / merged-side4k01). Combined two-texture/mild-wheel/source-forest run completed6500ticks/104simulatedseconds, one valid89.955257484s lap, terminalnone, four wheel contacts at exit. Pose/velocity/lap endpoint equals the earlier texture-only run despite the newer main engine base; wall140.72s is not displayFPS. Final lap4k01.png inspected. The same whole-lap endpoint is useful non-interference evidence, not proof that every moving leaf is artifact-free.

The source route binary XML was decoded with the existing grid-binxml and tools/binxml_tree.py: ordinary trees have10/15m near and30m next LOD distances,1000m final; distant forest templates1000/1000/10000m. The pilot deliberately uses only closest geometry. Private tree-attributes.tsv/.txt. The source foliage shader has LightWrap0.3 and InvFoliageDensity0.3 for the inspected maple instance, plus backlight sun/ambient colours and a normal texture. Its fragment stage doubles alpha and uses alpha-to-coverage with GREATER0; authored Mask0.5 is not the original coverage policy. Main-camera-facing shadows/reflections and source colour-space/radiometry remain open, especially the excessively dark crowns visible in side view. Do not silently relabel diffuse textures as linear or claim the original lighting is recovered.

Inspected original owner-video frames65/70/75seconds under C:/Dev/Reassembly/local/recordings/donington-race-20261009/overview: dense distant treeline and tan boundary wall. Cameras differ from our diagnostic, so not a pixel match. Wall's visible draw !pE is directly under LODVISIBLERENDERNODE; physics duplicate !oE is in a separate rigidbody branch and is already excluded. Its EnvironmentColour is zero; diffuse map itself is opaque512BC1, so a guessed tint or alpha-hole explanation is not established. Distant-tree diffuse has44.96%alpha>127 and51.59%alpha>0, not an entirely transparent texture. Continue source visibility/treesheet/lighting investigation rather than arbitrarily removing the wall.

Optional launcher mode: `"launchers/Play GRID Graphics.cmd" "" "3840x2160" trees` (command shell invocation; source assets required). Standard/Wheels/Textures modes remain unchanged. This exposes the experimental forest without declaring its shading finished. Next: moving-facing acceptance, source backlight/normal/coverage reconstruction and distant treesheet/visible-wall comparison.

Motion sequence moving30-01:30 unique1080p frames, tick602..662, request-clock audit passes <2ns. Frames0/15/29 inspected: foliage is distant/partly hidden by buildings and an opponent; strong black/white crown shading remains. This does not satisfy close foliage motion acceptance or monitorFPS30..300. All rebased GPU logs checked: zeroBC poststartup, known nilUUIDgilrs warning only, no other WARN/ERROR.

Lighting draft after a2c61b2: pinned Bevy prepare_world_normal flips no-normal-map double-sided back faces; original tree_facing VS radial lighting has no corresponding face inversion. Pilot now separates original shader families into leaf/bark material namespaces, keeps culling disabled but preserves supplied normal orientation, and tests an authored PBR diffuse-transmission0.3 leaf lobe/roughness1/reflectance0.1. This is not a mapping of original LightWrap/InvFoliageDensity into physically equivalent values. RGB colour space, normal-map decoding and alpha coverage remain unchanged; same-camera GPU comparison pending. Current main playable remains the verified21b0ed7 build while the lighting candidate is isolated.

Lighting a3e5ae3 GPU: source-stamped release1m00s/SHAff24333560d4aad06514ccacc7072b8a21950d27488d981cab4decb0cc533ab8, changedapp2tests/Clippy4.42s. Same-camera native4K lighting-side/far inspected: stark black/white crown patches are replaced by more coherent green shading. RGBA537/0BC and knownnilUUIDwarningonly. Two30frame1102..1162 motion sequences audited; first negative look direction faces grandstand, second positive1.1 sees MCN-side foliage and frame15 inspected. No universal temporal/monitorFPS acceptance claimed. Private lighting-validation01.json. Far strip CPU ray stillhitswallthenland; static distant sheet geometry does not intersect that ray. Facing leaves are still collapsed at this pre-presentation CPU pick, so it is not a complete foliage-occlusion test.

486e7eb combines the improved radial/thin-leaf lighting with restored validated mips. Static BC/RGBA/native4K views inspected; 520tests/Clippy/exactsolo/20of20soak pass. Source foliage motion before/after mips has identical frame-clock/physics metadata and30uniqueframes, not measuredmonitorFPS. Far wall strips persist. Optional forest remains off by default; no exact original coverage/wind/normal-map or universal foliage-quality claim. The general mip-reader change also restores eligible rumble/object maps without modifying source pixels; see PSSG_PAYLOADS.md.


## Coverage-loss investigation (17 October 2026)

Source foliage uses a different coverage policy than the pilot Mask0.5. Read-only texel statistics confirm species-dependent loss under our threshold: maple_green base25.45%,8x8 9.38%,4x4and smaller0%; birchbush base27.1%,4x4and smaller0%; persimmon base29.2%,8x8 14.1%,2x2and smaller0%. Ordinary birch instead grows from42.6%base to50%at8x8. Distant-sheet coverage stays close to45% through64x32 before coarse-level quantization. Therefore blanket alpha boosting is not justified. The original distant DDS diagnostic had only its base level; a fresh export through the current validated reader recovered all11levels. Both reports are retained, not compared as if identical inputs.

New authored read-only tools/audit_alpha_mips.py uses Pillow12.3.0/NumPy2.3.5, bounded legacy2D BC1/BC3 DDS, exact mip payload accounting and create-new private report. Measurements count texels alpha>=128, not bilinear screen samples, perspective, subpixel geometry or actual moving coverage. Private alpha-mip-coverage01.json/02.json and coverage-*.dds; existing export_texture release build0.57s, no tools installed or source assets modified.

Technique background: [Castaño, Computing Alpha Mipmaps](https://www.ludicon.com/castano/blog/articles/computing-alpha-mipmaps/) describes preserving threshold coverage by rescaling lower-mip alpha. [Wyman and McGuire, Hashed Alpha Testing, I3D2017](https://research.nvidia.com/sites/default/files/pubs/2017-02_Hashed-Alpha-Testing/Wyman2017Hashed.pdf) distinguishes reduced alpha variance from subpixel geometry and discrete rasterization losses; texture correction alone cannot solve all three. These are technique sources, not evidence of GRID's implementation.

An explicitly opt-in `--trees coverage` pilot keeps source geometry, base alpha and every decoded RGB texel intact; it adjusts lower-mip alpha only for bound leaf diffuse BC3 maps. It chooses a discrete threshold closest to base texel coverage with a bounded multiplicative scale128/255..2; equal-error cases retain the original threshold, and tiny mips cannot always represent the target fraction. Alpha zero stays zero. Ordinary source mode/defaults are unchanged. Derived mip images use bounded uncompressed BGRA8 DDS then the common texture_upload::image path; no BC requirement, normal/data maps or proprietary derived data published. This is authored mask adaptation, not reproduction of original MSAA/A2C. GPU quality and movement acceptance are pending; do not promote this draft to the owner build yet.

CPU verification: 2release app tests pass (synthetic coverage recovery/zero-alpha/tiny-mip limits and purchased maple base/RGB/full-mip preservation through common upload). Initial changed-package Clippy rejected constant chunks_exact and indexed-range loops under Rust1.99; replaced with as_chunks iteration/enumerate, then app all-target Clippy passed4.47s. Logs tests-coverage-draft01/clippy-coverage-draft01/02. GPU acceptance remains pending.

Candidatef78b7e0f099d / executable SHA25638f3753aef7943f65d797aafd5f584430842d99acad3e91b733ebd1f360aed7e, release build1m00s; isolated GPU comparisons started. Histogram boundary and truncated-DDS checks passed after retrying a sandbox-blocked temp write inside ignored local/ with authorized access; the single temporary truncated image was removed. Current main/verified8b9919f executable remains untouched.


Owner review: the right-hand coverage pilot was explicitly preferred on the distant-tree crop (17 October2026): fewer holes, remaining gaps still visible. This is the owner's visual assessment; it does not change the incomplete geometry/coverage status. Static4K source/coverage native-pixel crops inspected; localized improvement, not wholesale disappearance of far holes. Both30-frame1080sequences passed request-clock audit (30unique,<=2.05ns error) and retain identical physics metadata; final visual motion review is recorded next. First sequence invocation combined mutually exclusive --render-fixed-step and --render-fps; parser rejected before GPU setup. Failed log retained, retry02 uses --render-fps only. New full524tests, workspaceClippy0.84s, exactsolo and20/20quick passed before grass-isolation controls.

Final grass/foliage validation: source917ca5f / executable785488a1..., 525workspace tests/Clippy/exactsolo/20of20unchanged-headless soak and combined native4K6500tick validlap89.955257484s pass; physical endpoint exact old control. Soft grass selected enhanced default; trees/Atmosphere launcher uses owner-preferred coverage mips, forest remains explicit. Moving30-frame audit/metadata exact, first/last frames inspected; original LOD/coverage/wind gaps remain. See GRASS_RENDERING.md and private grass-final-validation02.json.

## Missing distant forest geometry diagnosed —17 October2026

Owner comparison with original video70seconds correctly raised a missing-background question. Existing646placements/9prototypes were not proof of visible completeness. Three placed distant-tree prototypes (02/03/04, one identity placement each) bind treesheet_foliage.fx, corresponding to the examined packed tree_sheet shader family. Their saved vertices are repeated centres; UV1 holds signed billboard offsets. The source vertex program expands each centre about world Y toward the eye, with world-up vertical extent. This differs from the previously restored spherical inverse-view X/Y facing_foliage path.

Our importer included all three draws but tagged them as ordinary static leaves, so their triangles stayed collapsed. Read-only distant_tree03 geometry audit:682triangles/1364vertices and0projectedXYarea. A new source-asset test checks full3Dzero area and nonzero expanded area for every triangle of all three draws; result pending. Thus a successful placement/draw count was insufficient, and earlier wording implying all forest geometry restored must be read with this correction. No invented tree placements, source asset edits or wall hiding.

Draft: explicitly tag trees/sheet parts, reuse per-placement camera presentation with cylindrical expansion (per-centre horizontal facing; world-up), preserve nearer spherical facing behaviour, extend conservative bounds by offset radius, supply source-like upward sheet lighting normals. Main-camera orientation for shadow/probe views remains an adaptation, not original per-pass reproduction. Keep owner-selected alpha-mip coverage and soft grass unchanged. CPU/GPU acceptance pending. Private tree-sheet-vp01.asm/tree-sheet-fp01.asm and metadata, distant-forest-passes02.json and distant-tree03/distant_tree04/distant_tree02-geometry01.json. Initial guessed packed group treesheet names returned no matches; corrected to tree_sheet after enumerating source programs.

First corrected GPU view: sourceafccf08, release1m56s, executable SHA256925384372d5a75596c835144769ab2c1aa756898f7a138355d6da2c8b9537bce. Native3840x2160, same documented far camera, rawsky/sourceIBL/coverage/softgrass/hazeoff; known-warning-only, source_tree_sheets reports3draws/2922triangles. Image inspected against previous same-camera raw view: continuous distant forest now appears behind the near trees and hills, matching the missing-layer diagnosis. This does not prove every original placement/LOD/pass is complete. Private distant-sheets-far4k01.png/.log and distant-forest-comparison01.png.

Merged mainfb32d54 (other agent's P6 Steam-executable CD01 derivation) into667dd2b; only conflict was the journal, both records retained. Source/default graphics launcher candidate now selects coverage forest in ordinary/Wheels/Textures/Reflections modes; explicit no-trees third mode preserves a control. Haze and new source sky tone remain opt-in. New merged build/moving and final workspace/headless checks are required before promotion.

Completeness audit of this route's tree inputs: private forest-inventory01.json matches all9placement prototypes to all9library roots;21_x0draws selected and6lower-LOD draws excluded intentionally. Three distant layers contain341/468/652quads (1461total). Other-container inventory: land4draws; tracksplit413draws; patchup_ot391textures/no render draws; objecttypes no render draws; objects133prototype roots/no tree/forest-named nodes. Node naming alone is not proof that no other visual layer exists, and this audit does not establish runtime culling/LOD parity. It does rule out an unmatched root in the examined trees.bin/trees.pssg pair.

Owner reviewed distant-forest-comparison01 positively and requested a future background-detail/lighting stage (17October). Preserve current correction, then improve volume, lighting separation and distant ground detail; source sheets remain flat images, not the final remaster. Roadmap updated without interrupting current validation.

Merged source3d12ef1, release2m29s, SHA256f0ce990f5a64b5c52ed38305d46d63edd6b61d7d7f3e96d7c562d65f124deb08: nativeBC4K result is byte-identical to the accepted prior-engine corrected view; forcedRGBA4K inspected with restored horizon too. Native-versus-RGBA whole image mean0.123byte/max138 differs (not byte-equivalent and not a phone test). Common texture uploader remains in use. First30-frame side-facing sequence passes request audit (30unique;<=2.05ns), retains exact previous1200tick pose/velocity/handling/deformation/lap exit and inspected0/15/29 images. It mainly shows near MCN trees, so a forward-facing sequence is required for the targeted distant-layer motion acceptance; that run is pending. Private distant-sheets-gpu-validation01.json and related captures/audit.

Final merged validation:531release workspace tests/0failed/0ignored, all-target workspace Clippy32.58s, exact solo statea4a35f899a490c36/11018ticks and fresh quick20of20/100000ticks/0failures pass. Forward30-frame sequence also passes request audit (30unique,1102..1162ticks,<=2.05ns) and exact previous1200tick physical exits. Frames0/15/29 inspected with restored far treeline visible throughout; this is limited visual evidence, not monitorFPS/full-rendered-lap or per-pass billboard fidelity. Private distant-sheets-gpu-validation01.json combines evidence. Promotion of source3d12ef1/SHAf0ce990f... is next. Source fog/sky-tone controls stay opt-in; ordinary graphics forest uses preferred coverage.

Playable promotion completed17October: primary mainfb32d54 fast-forwarded to2fa3db2 under exact status/hash guards, source3d12ef1/SHAf0ce990f... copied atomically to primary release and both verified backups. Four manifests updated; no active prototype closed/replaced (another checkout remains running). Ordinary Donington graphics modes now select the restored coverage forest; no-trees remains a diagnostic third mode. Detailed private promotion-forest01.json. This supersedes earlier opt-in-only launcher notes while CLI source_trees defaults remain unchanged. Publication follows the completed checks above.

## Replay camera ordering — 18 October 2026

F360 adds a replay camera writer in Update after live drive presentation. Source foliage must follow both writers, otherwise camera-facing leaves/sheets can use the previous camera in the same frame. Explicit ordering now follows replay::frame_camera. A regression uses the actual replay camera with a two-frame stream and checks the expanded sheet against the final camera, including horizontal facing and unchanged vertical offset. Four focused release tests (including purchased forest data) pass; app all-target release Clippy passes in 13.99s on the pre-F361 integration base. GPU/replay acceptance on latest main remains pending. This change does not add camera features or alter physics.


## Distant-sheet RGB gradient pilot — 18 October 2026

The recovered treesheet VS forwards saved vertex colour v3.rgb into o1.xyz; its fragment shader multiplies lit diffuse by that RGB. Alpha instead uses diffuse alpha times instance v7.w, not saved vertex alpha. The three saved distant blocks contain exactly two opaque greys:139 at the bottom offsets and201 at positive vertical offsets. Across2922 bottom and2922 top vertices these values were previously discarded. Private tree-vertex-colors01.json pins trees.pssg SHA03d486ac... and all27saved colour blocks. This establishes a missing source gradient, not a complete original lighting model. Ordinary foliage colours may have a different binding and are deliberately excluded.

New opt-in `--trees coverage-shaded` selects the same coverage mips/geometry as coverage, adding only raw RGB/255 vertex tint to distant sheets. No speculative sRGB conversion; alpha stays1, so coverage and shadow silhouettes remain unchanged. Bevy applies it through PBR base colour, whereas the original multiplies its wrapped/backlit diffuse output; this is an adaptation, not radiometric equivalence. Source backlight constants, instance tint, normal textures and per-pass billboard orientation remain open. Default coverage and normal launchers retain the existing image. Four source-tree release tests pass including actual saved gradients and replay orientation; paired GPU checks follow.

## Forest on every preset, with the original's level switch (2026-11-03)

The pilot ran only on the enhanced preset, which admits Donington route 0 alone, so every other
track drew no trees (Washington's god-ray cards then stood in open air). The forest is now drawn
on every preset and route by default with the owner-preferred leaf coverage (`--trees coverage`);
`--trees off` leaves it out, and the native smoke diagnostic requires it off. All 18 track folders
ship `trees.pssg` and a `trees.bin` per route. The phone draws it too (its only cut is resolution).

### Levels in the data [O]

- Each species' `ROOTNODE` holds a `lod` node with a `<species>_x0` NODE (trunk, branches and
  facing foliage: the full tree) and a `<species>_x2` RENDERNODE: one quad (4 vertices) with
  shader group `#foliage_billboard.fx`. The distant-forest species (`distant_tree*`) have `_x0`
  only, itself a tree sheet.
- The route's `tree_attributes.xml` gives each species `lod_distance_00..02` and
  `instance_buffer_max_00..02` (Washington `large_tree`: 30 / 150 / 940 m, buffers 12 / 20 / 150;
  `distant_tree01`: 20 / 100 / 900 m, buffers 30 / 1 / 1). Read by 0x9637C0 into 0x48-byte
  records (distances at +0x30); `lodQuality` "trees" folds the buffer counts together; a flag at
  manager +0x1EC multiplies `lod_distance_00/01` by 6 (not traced).
- The `_x2` quad is an eight-view impostor (`tree_lowlod.cg.vp`): its corners sit on the centre
  with signed offsets in UV1, expanded about a per-instance axis towards the eye; with `d` towards
  the eye, `a = atan2(d . v6, d . v4)`, `x = -4a/pi`, the pixel program blends atlas view
  `ceil(x) + 1` into the next by `frac(x)` (atlases are 8 views of 128x256 or 64x256). Its alpha is
  the blended atlas alpha times vertex alpha (`tree_lowlod_shadowed.cg.fp`).

### Selection [O except where marked]

The tree pass 0x97A160 computes the ornament FOV factor `k` and calls 0x972500 per instance
(made by 0x963C30 in 0x971A20: box at +0x20, type at +0xA4), which takes `v` from the ornament
metric 0x965790 with `far = lod_distance_02` (type +0x4C). The type is built by 0x981D40: it copies
the species record (0x48 bytes) to type +0x14, so d0, d1, d2 sit at +0x44, +0x48, +0x4C,
applies `lodQuality` "trees" (0 zeroes d1 and d0, 1 zeroes d0, 2 keeps both) and
calls 0x986550 on them. 0x986550 writes, with `v(x) = 1 - x / d2` and `D = d1 - d0`:

| field | v at | role in 0x972500 |
|---|---|---|
| +0x94 | d2 (0) | card fades in from here |
| +0x98 | d1 + 0.9 (d2 - d1) | card fully drawn |
| +0x9C | d0 + 0.95 D | card fades out from here |
| +0xA0 | d0 + 0.6 D | card gone |
| +0xA4 | d1 | full tree fades in from here |
| +0xA8 | d0 + 0.75 D | full tree fully drawn |
| +0xAC, +0xB0 | d0, 0.75 d0 | near-motion weight (0 at d0 and beyond, 1 inside 0.75 d0); buffer index 0 inside d0, 1 beyond |
| +0xB4..+0xC0 | | reciprocals of the four widths |

So the card (`+0xF0`, 0x9606D0) and the full tree (`+0xF4`, 0x970BE0 -> 0x962250) are both drawn
between `d0 + 0.6 D` and d1, cross-fading by distance; the fade goes into each instance's colour.
Washington `large_tree` (30 / 150 / 940 m): full tree from 150 m (fully in at 120 m), card out
between 144 and 102 m. A species without a card draws its one geometry fading in from d2. The
full-tree draw appends into buffer 0 (inside d0) or 1 (d0..d1) only while the buffer holds fewer
than `instance_buffer_max_00/01`; extra instances are not drawn [O, 0x962250; order = the pass's
visible list, not sorted]. The ×6 / 2000 m branch of 0x9637C0 and the "all counts = limit"
branch of 0x981D40 depend on manager +0x1EC, which only an initialiser stores (0x97E390) [I: off].
All routes' distances: `local/r52/tree_attributes.tsv` (d0 10-30 m, d1 90-200 m for carded species).

### Port (`source_trees.rs`, `ornament_lod.rs`)

- Trees join the ornament levels: one type per placed species with the route's distances, an
  instance per placement (the species bounds placed), `_x0` draws at level 0 and `_x2` cards at
  level 1. The card replaces the full tree at `d0 + 5/6 (d1 - d0)`, where the original's two
  fade weights are equal (`ornament_lod::impostor_switch`; Spa 10 / 150 m: 127 m, Washington
  `large_tree`: 130 m) [the original draws both across 102-150 m; the port's levels are
  exclusive]. Until F735 (row 114) the switch was at d0 (Spa 10 m), where the card's low-resolution
  atlas showed at close range; `GRID_TREE_SWITCH=d0` keeps that for review. The buffer caps are not
  ported (all trees are drawn). Each switch, and each appearance at `lod_distance_02`, fades over 0.4 s with the
  ornament dither (F703, F713). Shadows follow the ornament rule (one level casts inside D,
  through the fading proxy at D). The full tree casts; the original's card turned to the sun is a
  switch for review ([race shadow cards](#race-shadow-cards)).
  `GRID_ORNAMENT_LOD=0` keeps the full trees everywhere.
- Cards are expanded on the CPU about world up like the tree sheets and blend two atlas views as
  the original does (`tree_lowlod.cg.vp` [V static]: view `ceil(x) + 1` at U offset
  `view / 8` plus the card's own U, the next view one eighth further, wrapping with the sampler;
  weight `frac(x)`; the pixel program lerps both colour and alpha and both decoded normals by it).
  The CPU writes view A into UV0 and the weight into UV1.x each frame (`v4`/`v6` taken as the
  tree's X and Z axes [I]); `tree_cards.wgsl` samples both views, also in the depth/motion
  prepass so its alpha test matches,
  and are lit per corner with the radial normal the full tree's leaves use (towards the eye,
  tilted out to the card's side and up or down) [AUTHORED; the original reads a baked normal
  atlas and adds `LightWrap` and `InvFoliageDensity` (0.3) in `tree_lowlod_shadowed.cg.fp`].
- Card colour check (`local/r48/*-cmp.png`, full trees | first switch | this; mean foliage value):
  cards stay darker than the full trees they replace, by 0-35% (Spa 30: 39.9 full, 25.3 cards
  on the left, 37.8 / 27.4 on the right; Washington 53.1 / 44.1). Diffuse transmission on cards
  changed nothing; the radial normals lift the side-lit Spa views and darken Washington slightly.
  The cause is open: the atlas bakes the crown's own shading, and the original's card lighting
  is not ported.
- Card lighting (`tree_cards.rs`, `tree_cards.wgsl`; the follow-up to the colour check):
  `tree_lowlod_shadowed.cg.fp` [V static] reads a per-view normal atlas (`TNormalMap`, bound per
  card material in `treestextures.pssg`, same layout as the diffuse atlas), builds the light in
  the card's frame (level axis towards the eye, its cross with up, up), bends the atlas normal
  towards the sun, `N = normalize(n + L * LightWrap)`, and lights with
  `sat(N.L + InvFoliageDensity) * sun * shadow + back * (1 - N.L) / 2 + ambient`. Saved values:
  LightWrap 0.3-0.5, InvFoliageDensity 0.3 (Washington's `LOD!0` saves none: 0 [AUTHORED]).
  The port samples the atlas at the card's UV, gives Bevy the bent normal and adds the
  `+InvFoliageDensity` lift of the sun term itself; back and ambient stay the F716 fill's lights.
  The atlas X axis sign is set from the render [I]: with it Spa's side-lit conifer cards are
  bright on the sun's side like the full trees; the other sign lights the far side
  (`local/r48/spa30-zoom.png`). Cards without a normal atlas keep the radial corner normals.
  Mean foliage value, full trees / F718 cards / card lighting (`local/r48/*-cmp6.png`): Spa 30
  right 37.8 / 27.4 / 35.3, left 39.9 / 25.3 / 33.0; Spa 75 41.1 / 26.7 / 33.1; Washington
  53.1 / 44.1 / 49.2 and 61.2 / 52.9 / 51.9. The remaining gap is open (the atlas bakes the
  crown's self-shading).
- View blend checks (`local/r49/`): a unit test sweeps the eye around a card in 512 steps and
  finds the shown mixture (view + weight) moving under 0.1 view per step, also across view
  boundaries. A sideways truck of the Spa 75 view in 0.5 m steps (`t-blend-*`, `t-snap-*`;
  `GRID_CARD_BLEND=0` restores the nearest view for review): with the nearest view, the left card
  tree has an extra jump at step 3 (9,831 pixels changing by more than 50 per channel against a
  trend of about 9,000), absent with the blend; over the run the blend changes 10-20% fewer
  pixels abruptly. Brightness (`*-blend.png`) is unchanged: Spa 30 34.8 / 33.4, Spa 75 33.0,
  Washington 49.1 / 51.9.
- Cost of the card material (blend and lighting) against the plain one (`GRID_CARD_LIGHTING=0`,
  same binary, interleaved, uncapped, `local/r49/v-*.log`; the machine was busy, floors 9.5 and
  12 ms): Washington 9.48 / 9.46 / 9.94 plain, 10.13 / 9.66 / 9.63 card; Spa 12.08 / 12.07 / 11.80
  plain, 12.07 / 12.45 / 12.42 card: up to +0.6 ms, within the run-to-run spread.
- Card alpha (L40) [O static: the shader packs' pass tables and the disassembled programs]: the
  original draws `tree_lowlod` and `tree_lowlod_shadowed` with `alphaToCoverageEnable 1`,
  `alphaTestFunc GREATER`, reference 0, blend ONE/ZERO and no culling; the pixel program writes
  `sat(blended atlas alpha * vertex alpha)` without sharpening. Both colour programs sample
  the diffuse and normal atlases with `texldb` at bias -1, one mip sharper; the depth and velocity
  program samples without a bias. So a texel covers a share of the
  samples equal to its alpha and only alpha 0 is dropped: a distant card, whose mips average
  leaf and gap, thins instead of breaking up. Its depth and velocity pass
  (`tree_lowlod.cg.fp_depthvel`) kills alpha below 0.35; the cascade shadow program for
  alpha-tested meshes (`csm_depth_opaque.psh.mainLowAlphaTested`) kills below 0.1. The full
  trees' foliage groups use the same coverage state. The port drew the cards as a 0.5 mask, which
  cut every averaged texel under one half and left holes in distant crowns. Since L40 the colour
  passes add the original's -1 to Bevy's mip bias (`tree_cards.wgsl`, `ATLAS_BIAS`; the prepass
  none), which keeps more of a distant crown's alpha above the mask (foliage pixels +0.3 to +6% in
  the L40 crops). Since row 282 the cards draw with alpha to coverage sharpened around 0.35, the
  original's depth-pass cut (`tree_cards::CardAlpha::Sharp`): under MSAA the main pass writes
  `saturate((alpha - 0.35) / fwidth(alpha) + 0.5)` as coverage, so a texel above the cut is solid
  and an edge spreads over about one pixel of samples; a view without MSAA samples (DLAA and the
  enhanced presets, phone `Msaa::Off`), where Bevy falls back to a discard, and every prepass keep
  the texels with alpha of at least 0.35 (`NO_SAMPLES_CUTOFF`). Against the 0.5 mask this filled the
  distant crowns' holes (row 282 crops: foliage pixels +0.1 to +0.6% at the default look, +1.8 and
  +5.7% on the enhanced preset). The original's coverage is unsharpened [difference]: written raw
  (`GRID_CARD_ALPHA=raw`), it left Haruna's mid-distance crowns see-through with a dither pattern
  under 4x MSAA (L40, row 282). `GRID_CARD_ALPHA=mask50` or `mask35` draws a plain mask for review.
  The cards' shadows are cut at 0.1, as in the original (`tree_cards::SHADOW_CUTOFF`).
  **Correction (31 December 2026) [V]:** the coverage is twice the alpha. `dp2add_sat oC0.w, r1.w,
  v2.y, 0` with replicated operands adds the product twice, and the programs without a fade write
  `add_sat oC0.w, a, a`. So a texel covers half of the samples at alpha 0.25 and all of them from
  0.5 on, and the depth pass, which kills `saturate(2 x alpha x fade)` below 0.35, cuts at alpha
  0.175. `raw` was see-through because it lacks the factor. Since row 310 the cards cut and sharpen
  at 0.25 and the full trees' leaves are a mask at 0.25 (`source_trees::leaf_cut`,
  `GRID_LEAF_CUT` for review). Their shadow keeps the cut at 0.5 it had before
  (`tree_fog::CASTER_CUT`), and the prepared mips serve both. The broadleaf trees' quads (`tree_facing*.cg.fp`)
  read colour and normal map one mip sharper, as the cards do; `tree_fogged.wgsl` does so in the
  colour, depth and motion passes. [difference] Leaves have hard edges under MSAA too.
- **Fog on trees** (rows 813, 693). [O] Every colour program of a tree ends in the fog of the other
  surfaces, on display values: `mix(lit, fogColour * brightness, saturate((distance - 30) /
  fogDistance) * fogDensityCap)`. `tree_foliage`, `tree_facing` and `tree_trunk` also exist without
  it, but `tree_shader_select` (0x970C40) never binds those: it tests the address `this + 0x3b0`,
  which is never null, and so always takes the `_x1` forms. `tree_sheet` and `tree_lowlod` have the
  fog too. The port has it on the cards (`tree_cards.wgsl`), the full trees and the sheets
  (`tree_fog.rs`, `tree_fogged.wgsl`); Le Mans changes it with the time of day. `GRID_TREE_FOG=0`
  draws trees without it, for review.
- Hidden facing entities are no longer rewritten each frame.
- Since F838 the facing (sphere quads, sheets and cards: POSITION, NORMAL, and for cards UV0
  and UV1.x) runs in a compute pass at the start of the render graph
  (`source_trees/gpu_facing.rs`, `tree_facing.wgsl`), which writes each visible placement's
  vertices straight into its mesh slab; the main thread only queues the visible placements.
  The arithmetic is the CPU path's; matched captures are identical to the pixel. The CPU path
  stays as the fallback, chosen automatically: `gpu_path_supported` (F841) takes the GPU path
  only with compute shaders, at least 4 storage buffers per stage and 64-wide workgroups, so
  WebGL2, GLES 3.0 and low-limit Vulkan devices use the CPU; meshes in a slab without `STORAGE`
  or larger than one storage binding are faced on the CPU; placements or sources beyond one
  binding switch the GPU path off; `GRID_TREE_FACING=cpu` forces it for review. Shadow twins are still faced to the sun on the CPU.
- Checks (private `local/r46/`): `w-shafts-ab.png`, `spa30-ab.png`, `haruna48-ab.png` (full trees
  everywhere | level switch); `c-x0-vs-n.png` (Washington cards, close crop);
  `switch-large_tree.png` (one `large_tree` at 40, 44, 50, 56 m from its trunk; the switch is at
  30 m from the near side of its box, about 48 m here; the 50 m frame looks into a
  `distant_tree01` sheet 16 m from the camera, the same without the switch).
- Cost (uncapped windowed drive on the start grid, 1280x800, RTX 4070; F718): with the switch,
  trees on and off both run at the ~6.06 ms floor on Washington and Spa (before the switch:
  +2.2..4.3 ms and +1.2..2.3 ms). With the full trees casting the shadows (`local/r48/u-*.log`):
  Washington off 6.07 / 6.06, on 6.19 / 6.10 ms; Spa off 6.06 / 6.14, on 6.79 / 6.65 ms.
- Bounds (F724): facing, sheet and card entities carry their Aabb grown by the largest quad
  offset and `NoAutoAabb`; without it Bevy recomputes the box from the collapsed centres on
  every `Mesh3d` change and culls trees whose centres leave the view while leaves are on screen.

### Light on trees (row 954)

[V, from the disassembled `_x1` programs, `tree_sheet` and `tree_lowlod`] All of them compute, on
display values,

`colour = texture x vertex shade x (sun x saturate(saturate(c) + density) x shadow + back x (1 - c) / 2 + ambient)`

and then the fog. `c` is the cosine between the mapped normal and the sun, with the normal bent
towards the sun by `LightWrap`; `density` is `InvFoliageDensity`, which a trunk's program does not
have. `sun`, `back` and `ambient` are `backlightSunColour`, `backlightColour` and
`backlightAmbientColour`. A facing leaf turns its normal map about the direction to the eye instead
of the normal. The crowns of `foliage.fx` take normals pointing away from a point above the root
(`NormalShiftUpBase`, `NormalShiftUpFactor`).

**A trunk has no normal.** [V] `tree_trunk*.cg.vp` reads its normal from `TEXCOORD1`, and that is
the mesh's second texture coordinate, not the saved normal: the leaf quads' program reads the
corner offsets from the same input, and those are the second coordinate. On about half of the
trunks and branches (every silver birch, Douglas fir, cork oak and palm) it is zero at every
vertex. `N + LightWrap x sun` then points at the sun, so the bark is lit from every side as if the
sun shone straight on it; with `LightWrap` 0 as well (Washington's `cork_md01`) no sun reaches it.
The others hold left-over coordinates between -5 and 5, used as they are. So the white birches at
Haruna shine on the side away from the sun too.

**By day a leaf reads no shadow map.** [V] The renderer keeps two colour programs per part
(`tree_store_render_node` 0x979AC0: record +0x70 plain, +0x78 `_shadowed`) and starts with the plain
one. `trees_select_day_night_shader` (0x953BC0) binds the other only when the lamps come on, and
back when they go out. The plain programs of `foliage.fx`, `facing_foliage.fx`, the sheets and the
cards have no shadow sampler. Leaves and cards take the shadow from one value of the tree
(`v7.w` of the instance): `shadow = 1 + strength x (lit - 1)`, for cards with the strength squared;
sheets have none. Trunks always bind `tree_trunk_shadowed` and so do read the map. [AUTHORED] Here
the whole crown casts, not a flat card, so a trunk keeps half of the sun in that shade
(`tree_fog::trunk_sun`, `GRID_TRUNK_SUN` for review), times the stored shade of its tree.

[V] `lit` is computed once, when a tree is placed (0x971A20): the share of five points, the four
corners of the tree's world box and its origin, where the box is taller than the value `route.clm`
stores there (0x8F2300). So the grid holds the height in metres that the static shadow reaches
[I: the unit follows from the comparison; the cells hold 0 to 127]. With registry +0x8D58 = 1 (the
24 hours of Le Mans) every tree counts as lit. Trees with at least one shaded point, route 0:
Shibuya 81 %, San Francisco 51 %, Milan 25 %, Detroit 16 %, Yokohama 12 %, Haruna 10 %,
Washington 5 %, all others below 2 %.

Port: `tree_fog::Light` (follows the clock), `day_lit` in `tree_fog.wgsl`, used by
`tree_fogged.wgsl` and `tree_cards.wgsl`; `tree_fog::shaded_points` and `Shade` for the five points,
handed to the shaders as the mesh tag. At Le Mans leaves change over to the shadow map as soon as
the night has a share in the picture. On the desktop the plain look keeps the engine's lighting; a
phone takes the original's by day, because the engine's over all the leaves hung its GPU (row 903).
At Le Mans and on forced nights phones keep the engine's lighting, and with it the leaves' old cut
of 0.5 (`source_trees::leaf_cut`). At Le Mans the reason is that the other shader
has not run on one (`GRID_TREE_LIGHT=source` tries it). A forced night keeps the engine's lighting, which
`night_lights.wgsl` replaces. `GRID_TREE_LIGHT=engine` draws trees with the engine's lighting, for
review.

**Ground cover takes the same light.** [V] `ground_cover_billboard.cg.fp` lights the blades by the
trees' formula and fades them into the same fog colour; the normal is the ground's, and the vertex
program cuts N.L at zero before the back light reads it. Unlike leaves, the blades read the sun's
shadow by day too. The factor each blade brings along is always 1 [D: 0x94FAF0]. Port:
`ground_cover_lit.wgsl` with `tree_fog::TreeFog`. `GRID_GRASS_LIGHT=engine` draws them with the
engine's lighting, for review. Phones draw no ground cover by default. Switched on, it ran on the
Adreno 740 at Donington for 11 minutes without a freeze (2 January 2027, 540 rows, 12 cars, slowed
phone): 14.5 GPU ms with this light, 14.8 with the engine's, one race of 2.5 minutes each, so not
visibly dearer. Other tracks, night and the original's look are not checked on the phone.

### Sheets cast no shadow (F781)

The tree setup 0x970C40 (`tree_shader_select` in docs/re/symbols.tsv) [D] picks the shaderpack
group from the instance's saved shader name: `foliage` → `tree_foliage`, `facing_foliage` →
`tree_facing`, `foliage_environment` / `foliage_trunk` → `tree_trunk_shadowed`,
`treesheet_foliage` / `treesheet_trunk` → `tree_sheet` (each `_x1` for the second tree type,
`_shadowed` when the caller asks). In `shaderpack.pssg` [O] every tree group has three or four
passes, among them `vpShadow` with `csm_depth_opaque.psh.mainLowAlphaTested` at passConfigMask 4,
except `tree_sheet` and `tree_sheet_shadowed`: colour (mask 1) and velocity/depth (mask 2) only.
The cascade pass draws a list with the pass of its mask, so the distant tree sheets cast no sun
shadow in the original [I: that a group without a mask-4 pass draws nothing in the shadow pass is
read from the pass table, not traced in the draw loop]. No track saves `treesheet_trunk`; 13
`.pssg` files save `treesheet_foliage`.

The port cast them, through the sun-facing twins of row 122: the sheets are tall strips of
leaves expanded about world up, and their shadows fell as hard vertical bands on the canopies in
front of them (Le Mans, Spa forests; docs/GRAPHICS_AUDIT.md). `source_trees::casts_sun_shadow`
now keeps `trees/sheet/` parts out of the shadow (`NotShadowCaster` at spawn, no twin); the ornament
fade proxies already skip shadowless parts. Test `tree_sheets_cast_no_sun_shadow`.

### Trees in reflections (L39)

Every env-map pass of the original is built by `env_map_pass_ctor` 0x5C1880, which sets the pass
mask at +0xA8 to 0x10 [D]. It builds the dynamic `env map` and `far map` passes, and
`renderer_render_static_env_maps` 0x5FBA30 builds a temporary one ("base scene renderer", far
2000 m) before `static_env_probes_render` 0x64C9B0, so the static probes use mask 0x10 too.
In `shaderpack.pssg` [O] the tree groups have these passConfigMasks:

| Group | Masks |
|---|---|
| `tree_facing`, `tree_foliage`, `tree_trunk` (and `_x1`, `_shadowed`) | 1, 2, 4 |
| `tree_sheet`, `tree_sheet_shadowed` | 1, 2 |
| `tree_lowlod`, `tree_lowlod_shadowed` | 1, 2, 4, 16 (`tree_lowlod.cg.vp` with `tree_lowlod.cg.fp_envmap`) |

So the env maps draw the distant tree cards only, each faced to the pass eye (the cube centre),
and no facing quads, sheets, mesh foliage or trunks [I: that a group without a mask-16 pass draws
nothing in that pass is read from the pass table, as for the shadow pass in F781]. Tree LOD is
chosen per main camera, so near full trees are in no reflection; only the cards beyond about
127 m remain [I: how the original picks the LOD inside a pass is not traced]. The separate
`reflections` pass 0x5F7B40 (mask 0x20, near 0.2 m, far 500 m, cull 200 m) draws groups such as
`object_simple`; no tree group has a mask-32 pass. Its role is not traced (docs/CAR_REFLECTIONS.md
1.1).

The port, before L39, drew every tree part in every reflection view with the geometry faced to the
main camera (F747 left this open). Now:

- `source_trees::has_env_pass` keeps only `trees/card/` parts; every other tree part gets
  `NoEnvPass` at spawn.
- Dynamic car-reflection faces: `car_reflections::assign_layers` leaves `NoEnvPass` entities off
  the reflection layer. Cards keep the main camera's facing there: the faces sit a few metres from
  the car and the cards are at least about 127 m away, so the angle error is about 2 degrees.
- Static probe cubes (water and scenery, `water_probe::Face`): `water_probe::env_pass_trees` runs
  between Bevy's `CheckVisibility` and `MarkNewlyHiddenEntitiesInvisible`, drops `NoEnvPass`
  entities from each face's list and swaps each card for a twin faced to that probe's centre
  (`source_trees::eye_faced`, the atlas view seen from the centre). Twins sit on
  `car_batch::hidden_layer()`, so no other camera or light draws them, are built once per probe
  centre and are despawned with the last face.
- `GRID_DIAGNOSTIC_ENV_TREES=legacy` restores the old behaviour, for matched comparisons.

Tests: `reflections_draw_only_the_impostor_cards`, `eye_faced_cards_turn_to_the_probe_centre`,
`probe_faces_draw_cards_faced_to_their_centre_and_no_other_tree`. Crops and frame times: the L39
log entry. The packed near/far reflection pass draws no foliage at all; that is a separate gap.

## What actually moves the near leaves? (2026-12-18)

The Type2 trace prefix has 4,241 binds of the facing x1 vertex program. A bind
alone does not establish movement. The two race windows inspected at Jarama
contain 96 and 105 tree draws, all sheet or low-detail paths. Earlier, in the
garage, nine consecutive and twelve widely spaced facing draws have complete
matching instance uploads. The declaration uses 56-byte records, with two
half4s at 40 and 48. Translation, scale (within 0.001) and low 24 colour bits
match the birch records of `garage_01`; its two layouts have identical tree
files, so these checks cannot distinguish the layouts.

The rustle table changes, with scale 0.03. Bluster scale is zero. The *second*
half at 40 is also zero for **all 152 instances** across those 21 draws.
The vertex program multiplies both the rustle angle and displacement by
that lane. Thus the changing constants produce **no leaf motion here**.
No inference about other placements follows. In particular, applying the
scenery ripple or a time-dependent rotation to every tree would break this case.

The full-tree path (0x972500 → 0x970BE0 → 0x962250) passes the near ramp as
the second half. It is zero at and beyond d0, rising towards one at 0.75 d0.
The placement path (0x971A20 → 0x963C30) initializes additional force lanes
to zero. A useful next sample needs a full tree **inside** d0 with a nonzero
ramp; check the same instance across time before changing CPU, GPU or shadow
presentation. Evidence: `local/handoff/wind60/{first,spread}/audit.json`,
`decl.txt`, `append.txt`, `ctor.txt`, `placement.txt`. Spread counts include
only draws with a retained upload in the same contiguous trace window.

Fixture screen: 60 of 92 layouts with placements, attributes and progress
data have a sampled point with an `_x0` facing or mesh foliage placement
inside 0.75 d0, ahead by over 0.25 d0 and within a forward cone (cosine
above 0.55). This uses the placement translation, a 1.3 m eye above each
progress point and the local path tangent, **not** measured camera or LOD
state. Milan route 0 has a facing birch candidate at sample 1 and San
Francisco route 0 a mesh palm at sample 1. Check actual draw eligibility,
tree quality and the uploaded weight before inferring movement.

### Tree quality and near eligibility

The PC options `trees` low and medium both set `lodQuality=1`; high sets
`2`. These are **not** the option indices. The port now applies that choice
to each species before deriving the LOD switch. With 30/150 m, for example,
the lower settings move the switch from 130 to 125 m and eliminate the
near-motion interval. High and the unset port default use the authored
distances. The separate `--trees` mode still selects texture coverage or
omits the forest. Missing distance fields use the tree record defaults
30/100/300 m; explicit zero near distances are valid.

The integer comparisons in 0x981D40 cap the three instance **counts**
(record +0x24..2C), not the float distances (+0x30..38). In particular
they do not establish a cap using the XML `visibility` values 500/1000/2000.
The previously cited 0x733DE0 initializes ground cover. A tree visibility
reader remains unverified. In 96 attribute files, 127 of 681 records have
d2 above 2000 m, including distant sheets. The port keeps their d2.

Cross-checks: the resource dispatcher 0x984BB0 calls the attribute reader
at 0x984C40 [O, call site only]. At quality 1 the reader adds the first
capacity into the second. Its call to 0x9867E0 propagates a value to ten
slots per entry, without a distance comparison. The full-geometry setup
0x981690 gets the species record before 0x981D40 clears the near threshold
in the LOD copy. Buffer allocation and near-motion eligibility therefore
need separate checks.

Rechecking the 152 garage uploads against the placed bounding boxes and the
eye and vertical projection scale from each draw gives a **minimum effective
distance of 42.53 m** (nearest translation 49.02 m). All would have zero
weight even at high quality, since d0 is 30 m. They cannot establish which
quality was active. The current profile is not evidence of trace-time settings.

For the 60 candidate layouts, a second screen uses the near corner projected
towards the box centre, a 55° vertical lens, a forward cosine above 0.8 and
counts *all* near placements of that species against buffer 0, even those
behind the eye. 193 species/layout pairs have a candidate; 190 also have
an intermediate weight between 0.2 and 0.8. At progress sample 0, Milan
route 0 birch 57 gives 19.61 m (weight 1, 6 of 12 slots); San Francisco
route 0 palm 38 gives 25.42 m (weight 0.611, 3 of 15 slots). These are
fixture predictions with a road-tangent camera, not observed race draws.
Private evidence: `local/handoff/wind62/screen.json`.

### Isolated near-leaf response

The local `tree_facing` and `tree_foliage` vertex programs can be exercised
without a race. A private windowless D3D9 test passed local vertex data and
placements through them as points. The eye is fixed on the centre of each
placed box, at the road sample with a 55° lens. To isolate one term, use two
different rustle tables from the garage trace, then the first again. The
scale is held at 0.03 **by the test**; bluster and directed force are zero.
This does not measure either course's settings or the game's time source.

| Geometry | Vertices | Test weight | Changed point-mask pixels A → B | Predicted 95th percentile motion at 1080p |
|---|---:|---:|---:|---:|
| Milan birch | 132 | 1 | 87 | 1.30 px |
| Milan birch | 132 | 0.605 | 54 | 0.65 px |
| San Francisco palm | 235 | 1 | 121 | 0.60 px |
| San Francisco palm | 235 | 0.611 | 32 | 0.25 px |

With weight zero all four masks stay fixed. All return passes match the
first mask. Independently projecting on the CPU and submitting the resulting
clip positions through a pass-through vertex program gives identical
point coverage on all 24 comparisons. Rounding projected points directly
to integer pixels instead differed at up to four pixels even without motion.
Coverage equality is not bitwise vertex equality. Evidence:
`local/handoff/wind62/{prediction,control}.json`.

The two responses need different inputs. The facing quads use the
fractional scaled local X coordinate for a 16-bin table lookup and
fractional Y for amplitude. The angle also contributes to horizontal
translation. The mesh foliage uses separate X and Z lookups, with amplitude
proportional to the larger absolute horizontal coordinate divided by the
radius. Both use the local node transform *before* world placement.
This isolated test does not establish a moving race draw, the shadow
variant or the effect's visibility in ordinary driving. Keep those as
separate checks before changing vertex presentation.

### Moving race foliage (2026-12-19)

The high-quality race draws **do move**. In the Milan and San Francisco
traces, the same placements receive different horizontal displacements and
rustle phases on consecutive presentations. The shadow geometry does not
receive those updates. See [the runtime path](#near-foliage-in-the-renderer)
for how the port uses this evidence.

Both runs used 1280×1024 windowed, `trees.lodQuality=2` and shadows enabled
at 1024, mask quality 1. Match the program by its creation payload, the
instance by its translation and low 24 colour bits, and the draw by the
stream offset and instance count. Keep **all** ranges appended with
`NOOVERWRITE` since the last discard, not just the last lock. Of 402 and
141 sampled instance records, respectively, 45 in each belong to the garage
and have zero weight. The remaining 357 and 96 match the race banks. Layouts
can share placements; their indices need not agree. Use the coordinates,
not the index, to identify an instance across layouts.

| Placement (route 0 numbering) | Positive records | Consecutive pairs | First → last, p95 at fixed eye | Rustle alone | Bend alone |
|---|---:|---:|---:|---:|---:|
| Milan `birch_tl02` 45 | 9 | 6 | 1.24 px | 0.84 px | 1.18 px |
| San Francisco `palm_tall_01` 36 | 12 | 8 | 6.26 px | 0.84 px | 6.31 px |
| Palm 37 | 6 | 4 | 6.06 px | 0.60 px | 6.15 px |
| Palm 38 | 9 | 6 | 2.29 px | 0.98 px | 2.14 px |
| Palm 39 | 6 | 4 | 0.21 px | 0.20 px | 0.14 px |

These are projected displacements of the source vertices, not final-image
errors. For each placement hold the view and facing axes of its most
populated point mask. Use the observed local matrix, scales, weight, tables
and force lanes. Submit the first and last inputs, then the first again,
through the bound x1 vertex program in a windowless D3D9 point test. Also
test adjacent pairs. All 28 adjacent pairs change coverage; zero-weight
controls and A/B/A returns are exact. With each draw's own camera, CPU
clip positions through the same rasterizer give identical coverage on 35/42
masks, 18 XOR pixels total on the other seven (8,127 occupied pixels summed
over all 42). This does not establish bitwise equality. The earlier box/FOV
prediction is within 0.002 of all 42 positive weights.

**Two terms.** Both sampled styles use rustle scale 0.03 (facing c23,
mesh c45) and zero bluster scale (c30, c46 respectively). Mesh compression
and lift are zero. In addition to the rustle described above, both add a
world XZ offset `scale * weight * (p.y / height)^2 * bend.xz`. Here `p`
is the local node position multiplied by instance scale, `height` is c21
and bend is the first two halves at byte 48. The next two halves carry
force direction, not more offsets. The activity at byte 44 does not replace
the near weight at byte 42. A zero bluster scale does **not** disable bend.
Use the captured local matrix for this control: the XZ rotation of the Milan
birch differs from a simple product of its saved ancestors (about 0.083 in
one matrix element). See [full-tree transforms](#full-tree-transforms) for
the independent reconstruction. The original control alone is not an
end-to-end asset test.

### Full-tree transforms

The full-tree path composes **already rooted** matrices [D]. At species
creation (0x981D40), 0x9541C0 visits the selected `_x0` subtree and
0x4F0900 resolves each local matrix at +0x50 against its parent's rooted
matrix, writing +0x90. During full geometry setup (0x981690), 0x962060
counts the render nodes. A second walk (0x97E0A0) multiplies the +0x90
matrix by the incoming accumulator. Children inherit the product, siblings
inherit the original accumulator. 0x979AC0 stores the product for the draw.

In row-vector notation, let `W(n)` be the ordinary product from node `n`
up to the prototype root. For a render node `f` below trunk `t` below
`x0`, the local shader matrix is `W(f) W(t) W(x0)`. Place that result
once per instance. Keep the same matrix for wind coordinates and rendering.
This is specific to full-tree assembly; neither distant `_x2` cards nor
the general scene reader perform the second walk. Spring sampling still
uses the placement and prototype bounds.

Observed main-view c36–39 [O], with the same original traces as above.
Counts include repeated instances sharing a draw's constants, not distinct
matrices. The last columns give maximum absolute element error.

| Bank and prototype | Instances | Ordinary | Second walk |
|---|---:|---:|---:|
| Garage 01 birch_tl02 | 90 | 0.37519 | <0.000001 |
| Milan birch_tl02 | 294 | 0.08301 | <0.000001 |
| Milan maple_red_01 | 63 | 0 | 0 |
| San Francisco birch_sil_01 | 27 | 0.04784 | <0.000001 |
| San Francisco palm_tall_01 | 69 | <0.000001 | <0.000001 |

The garage trunk both translates and rotates. Its observed foliage
translation is (-0.716126, 1.262177, 0.255692), versus the ordinary
(-1.09132, 1.26218, 0.06912). Doubling just the yaw cannot explain this.
Holding the recorded eye, placement and wind constant for each of the nine
Milan near draws, the change moves the 132 projected corners by 5.86–6.73
pixels at p95 (1280×1024, before occlusion). Across 18 installed banks,
23 of 235 full draws in 15 banks change by more than 0.0001 in at least
one element: 15 facing and eight mesh foliage draws. This inventory measures
potential impact; it does not establish visibility in every layout.

### Tree wind inputs and integration

`tree_fx_read` (0x9546F0) [D] reads `effects/tree_fx.xml`. The sibling
0x961AA0 writes debug settings, not live state. The attribute reader
0x9637C0 resolves `fx_id` through 0x954400 into a 40-byte style, with a
manager fallback. Full geometry setup copies it via 0x953B10. The 96 route
attribute files use IDs 0/1/2/3/4 in 335/262/68/10/6 records. Their rustle
scales are 0/0.03/0.04/0.01/0.03 and air resistances 0/0.8/0.8/0/1.5.
In particular style 3 can rustle without bending. These are asset values,
not a per-species switch.

`tree_manager_init` (0x97E260) [D] seeds both 16-element angle arrays at
`i * (1/15) * 2π`. The plugin callback 0x72A8B0 forwards its float step
to `tree_wind_update` (0x971650). Each angle advances by the signed step
times its XML frequency (bluster 0, rustle 3 radians/s), modulo the widened
float turn, then is stored as float. The sines go to the full-geometry
records. The same step, not the camera speed or a draw count, feeds the
following placement update.

`tree_bend_update` (0x962A40) [D] visits the placement array. The binary
and XML paths 0x983D80 and 0x982F70 pass the prototype bounds to 0x981D40.
Use `q = translation + (prototype_max - prototype_min)` to pick a corner
of the **placed** box: minimum on axes where q exceeds the reference eye,
maximum otherwise. The native distance uses four lanes (corner W=1, eye
W=0), so `distance = sqrt(dot(delta_xyz, delta_xyz) + 1)`. It is independent
of the projected render LOD metric. The renderer currently uses XYZ only;
see [the attenuation control](#vehicle-wake-exposure). Reset displacement, velocity and
activity at 40 m or beyond, or if the style, positive speed limit or
positive air resistance is missing. **Do not wait for positive draw
weight to start the spring.** The Milan sequence already has nonzero
displacement on presentations 4320–4350, before the first positive weight.

1. Sample wind at `q + (0,2,0)`. `wind_component_drag` (0x872910)
   transforms each velocity component `u` to `resistance * abs(u) * u`.
   Limit the resulting vector length to `L = resistance * speed_max²`
   (speed_max 30). Ignore fractions `length / L` at or below 0.001.
2. With the limited fraction `r`, update activity once per step as
   `clamp(activity + 2*r - 0.5*abs(dt), 0, 1)`. Save force direction
   separately. At negligible force the direction defaults to +X.
3. Begin with `h = 0.9*abs(dt)`; halve h and double the substep count until
   `h <= 0.032`. Reuse the force. Per substep, `a = (force - k*x)/mass`
   (zero for nonpositive mass), `x += h*v + 0.5*h²*a`, then
   `v = (v + h*a) * (1 - damping)`. The styles with nonzero resistance
   use k=80, mass=100 and damping=0.001.
4. Once after the substeps multiply activity, displacement **and velocity**
   by `clamp(4 - distance/10, 0, 1)`. This is a state attenuation between
   30 and 40 m, not the vertex ramp between 0.75 d0 and d0.

**Conditional check, not a reconstruction of the wind field.** In two
131-presentation windows, use contiguous positive-weight runs of at least
five samples with activity strictly between zero and one. Recover dt from
unwrapped phase, force length from activity changes (undo attenuation first)
and direction from the upload. Infer initial velocity from the first two
displacements only. Advance without resetting; compare all subsequent XZ
displacements. Refit initial velocity identically for each control.

| Presentations (zero based) | Predictions | RMS mm | Without force | With unscaled dt |
|---|---:|---:|---:|---:|
| Palm 36, 3778–3799 | 20 | 0.024 | 110.21 | 22.45 |
| Palm 36, 3830–3874 | 43 | 4.51 | 40.36 | 59.40 |
| Birch 45, 4351–4441 | 89 | 2.81 | 107.95 | 16.69 |

Omitting attenuation raises the birch error to 40.26 mm. Using the previous
draw's eye instead of the current one gives 0.625 mm. One approach is not
enough to select the time of the view update. Force and activity are half
precision; saturated samples cannot be inverted.

### Independent forward check

The tree query differs from the cloth query in **two** places. Use unit
ambient velocity instead of the cloth multiplier of 1.5, keeping the vortex
term unchanged. Sample at the end of the current tree step. This distinction
affects direction as well as strength: scaling the entire cloth vector down
would also reduce turbulence.

For timing, unwrap the 16-sine register uploads from the first tree draw of
the race. Start the field at zero there. Across the missing stretch of each
trace use one extra turn (about 2.094 s), consistent with the number of
intervening presentations and the surrounding frame intervals. This choice
is inferred; the first palm spans do not cross a gap. The common scene field
uses the second generation after the garage. Use installed wind settings,
noise grid, style and placement geometry. Start each visible series with
zero displacement and velocity. Do not initialize, correct or drive the
prediction with any uploaded force, activity, displacement or direction.

| Placement and interval | Steps scored | XZ RMS mm | Current eye | Previous wind time | Cloth ambient | First generation |
|---|---:|---:|---:|---:|---:|---:|
| Palm 36, 3778–3799 | 22 | 0.037 | 0.037 | 4.49 | 140.55 | 31.85 |
| Palm 37, 3778–3799 | 22 | 0.016 | 0.016 | 0.109 | 2.29 | 0.509 |
| Birch 45, 4335–4450 | 116 | 1.429 | 6.30 | 5.08 | 145.47 | 33.50 |

These are independent Python calculations, not a claim that the Rust
renderer reproduces reference pixels. Both palms start at the observed
reset. The birch is already moving at the first available sample (4320);
discard 15 rows for settling and use the preceding eye for the state
attenuation. Direction RMS is below 0.00045 in all three spans. Sampling
at the trunk plus 2 m instead raises displacement RMS to 47.25, 0.84 and
57.79 mm. Local vehicle or helicopter effects were not isolated. A running
scene does not need the trace, a fitted time offset or a fixed generation.

### Vehicle wake exposure

**Query mode [D].** `wind_component_drag` forwards the tree's nonzero
mode and a unit scale to slot zero of the wind service (0xCFB534 →
0x7E0EA0). Zero mode returns only directed noise-scaled wind. Nonzero
mode also samples the moving vortex and the local grid (0x7DC500);
it is not a switch for vehicles alone. At unit scale the local vector
is added to the ambient and vortex terms before component drag. The
grid visits the query's XZ cell and its eight neighbours, tests active
entries against XYZ bounds (0x7DC020) and calls their +8 sampler.

**Which cars [D].** 0x7E53E0 reads the grid and pool limits from the wind
settings. 0x7E4390 attaches the grid created by 0x7E06C0 with separate
local-effect pools; 0x7E5C60 releases it on field teardown.
0x7E4400 updates active lists via 0x7DC430. *After* that step, the scene
publisher at 0x5FCDD0 visits the vehicle manager in index order and
0x7DC330 admits a previously untracked physical body at speed squared
at least 100 if a slot is free. 0x7DC110 starts the accumulator at 0.1 s.
This is a finite pool, not one permanently attached effect per car.

For the vehicle table at 0xCFB4E0:

- 0x7E14A0 saves position and velocity in a ten-entry ring. When accumulated
  time exceeds 0.1 s, subtract full intervals but append at most one sample
  per update. A sample below 10 m/s detaches the vehicle; surviving samples
  continue to age. Lifetime is 1 s (0xE4D9D4). For normalized age `a`,
  outer radius is `3 + 9a` metres, inner radius `1 + 8a` through half
  life and `5 + 6(a - 0.5)` thereafter. Live samples expand the XYZ box.
- 0x7E19C0 tests the **3D** offset from a projected point along the
  sampled trail, including a final segment to the current attached body.
  The selected sample's outer radius is a strict cutoff. At the inner
  boundary the vector mixes half the saved velocity and half the outward
  radial expansion velocity. The outer band scales this by the remaining
  radial fraction to power 0.3. Inside, the sampler blends from a velocity
  and vortex term using the cubed distance fraction. Remaining lifetime
  contributes a further power of 0.6. A stationary disk at the current
  car position would not represent this field.

**Race check [O].** Match car skinning palettes (first 3×4 at VS c12,
velocity/depth or shadow pass) and 56-byte foliage uploads by successful
Present. Use the same independent ambient prediction and phase clock as
above. Distances are to the wind query, not the trunk. Speeds are centred
four-frame estimates from nearby rendered poses, not physics telemetry.

| Tree | Near presentations | Closest frame | m | m/s | Max XZ direction error | XYZ bend RMS mm |
|---|---|---:|---:|---:|---:|---:|
| SF 36 | 3881–4050 | 4010 | 13.22 | 16.61 | 0.00118 | 0.111 |
| SF 37 | 4001–4120 | 4075 | 13.72 | 18.83 | 0.00141 | 0.165 |
| SF 38 | 4081–4240 | 4093 | 14.15 | 26.51 | 0.00088 | 0.162 |
| SF 39 | 4141–4240 | 4213 | 17.37 | 22.00 | 0.00092 | 10.834 |
| Milan 45 | 4351–4515 | 4429 | 15.99 | 22.76 | 0.00134 | 1.464 |

The 715 positive-weight records show no direction residual above 0.00141.
For displacement, palm 36 is already moving: fit initial displacement
and velocity to its first 15 samples only and score the next 155. A cold
start there fails (289 mm RMS). The other four have pre-roll and start
from zero. Across the 700 scored rows, direction RMS per tree is below
0.00043, versus 0.41–0.51 using trunk plus 2 m.

**Attenuation control.** The above and earlier forward checks used XYZ
distance. Palm 39 stays just inside the attenuation band at 30.21–30.23 m.
At 0x962A40 the fourth corner component is explicitly set to one and the
eye's to zero before the sum of four squares. Vary only the squared fourth
component between 0, 1 and 2. Palm 39 bend RMS goes from 10.834 to **0.095**
to 9.976 mm; Milan 45 from 1.464 to **0.046** to 1.429 mm. At one, all five
are below 0.18 mm. The small persistent loss compounds every step in the
30–40 m band. This accounts for the residual without a passing-car term.
No visible gameplay discrepancy was established for that distance refinement.

Extending the search to available poses up to one second earlier does
not lower these minima. These are **outside-range controls**: rendered
origins are proxies, omitted cars are unknown and discrete poses are not
continuous trail segments. The observations support ambient prediction
here, not the absence of vehicle wind.

**Inside a trail [O].** In a separate diagnostic copy only, lower two
queries in San Francisco and keep neighbouring placements unchanged.
SF12 captured 303 consecutive positive-weight presentations of palm 37
(3728–4030). Palm 36 did not appear. Palm 38 had zero draw weight but
138 nonzero spring displacements; use those as a state control, excluding
distant stale direction values. Measure XZ error against the independent
ambient prediction, with no adjustment of the phase from the observed bend.

- Before the first response (3728–3849), maximum direction error was
  0.000653. The first body passed at 27.4 m/s, 5.32 m from the query.
  At 3850 activity rose from 0.058 to 0.248, reaching one at 3853.
- For mutual-nearest velocity/depth body segments at 10–60 m/s, take
  interior projections and mark presentations 0.15–0.8 s later inside
  the growing outer radius. Of 78 such candidates, 77 had direction
  error above 0.01, versus 22 of 225 other frames. This narrow screen
  misses some of the one-second history. The control peaked below 0.00137,
  including 57 frames simultaneous with a deviation on palm 37.
- Using body tracks and backward differences for velocity, starting
  their sampling clocks at zero at first sight, reduces bend RMS from
  4.36 to 0.424 m from 3850 through 4030. Both predictions use the first
  15 frames only for initial spring state. Over all 303 frames, direction
  RMS falls from 0.303 to 0.0423. The estimate is sensitive to track
  continuity. A 1 m constant-velocity association gate breaks three
  trajectories at body palette changes (e.g. 3866–3867: six to five
  velocity draws, heading almost unchanged); RMS then rises to 1.57 m.
  Gates of 1.5, 2, 2.5 and 3 m all give the same ten track fragments.
  On the first passage (3850–3865), RMS drops from 0.293 to 0.057 m.
  Rendered poses lack exact physics origins, admission times and hidden
  vehicles. This supports a local flow contribution, not exact numerical
  parity or the frequency of such large bends in unmodified placements.

**Runtime.** `route_cloth_motion/wind/wake.rs` uses the authored grid
and pool limit (all 18 installed banks: 50 m cells and ten wakes).
0x7E1340 indexes the centre of the trail's live bounds. With a small
pool the renderer scans occupied slots, testing the same neighbouring
cells and bounds rather than allocating empty cell lists. A sample ages
on its insertion frame. Its expansion speed is the change in inner
radius divided by the step. The core adds half the saved speed times
the rotating cell vector, sampled **without** the ambient translation,
reflecting any positive component along the saved velocity. Contributions
from overlapping trails add. The local term is independent of the cloth
ambient multiplier.

The scene updates from physical player and opponent bodies once per
presentation. Trees read current flow; cloth at route and hand pins
uses the previous completed field. Pause and Instant Replay hold the
trails. A new segment or backward tick clears them to avoid connecting
unrelated positions. Global ripple remains an ambient query at the
origin. The positive control covers trees; local cloth response and
helicopters have not been independently measured.

**Unmodified route screen.** Among the 60 layouts with near foliage in
the earlier screen, 24 have positive-resistance trees with a query less
than 12 m from an authored progress segment raised by 0.45 m. These
are possible exposures, not a count of visible responses: road elevation,
lateral car position, timing, pool occupancy and the camera all matter.
The screen only keeps up to eight nearest placements per species/layout.
It is not a runtime filter.

**Cloth exposure screen.** Using the same raised progress segments and
the cached first particle, 633 of 5,548 valid cache entries on 48 of 92
layouts with paths are within 12 m. Only four entries are within 4 m.
This tests proximity, not exposure to a live trail or visible movement.
In retained car observations, San Francisco route 0 panels 5 and 32
and Milan route 0 panel 131 have candidate passes. These are cache
indices, not scene object IDs. The uploaded panels moved in all 55
candidate display intervals. Subtract the first point, average particle
travel, and divide by the measured presentation interval:

| Recording / panel | Candidate steps | Other steps | Median speed, candidate / other (m/s) |
|---|---:|---:|---:|
| SF08 / 32 | 12 | 137 | 1.51 / 1.75 |
| SF08 / 5 | 24 | 163 | 1.89 / 1.96 |
| SF12 / 5 | 8 | 112 | 1.34 / 1.33 |
| Milan07 / 131 | 11 | 209 | 0.97 / 0.73 |

Exclude exact repeats of the relative centroid within five presentations:
SF08 / 5 cycles through the last three values at 4078–4100, after all
candidate intervals. An upload need not be a new simulation or visible draw.
These are relative motion measurements, not air speeds. Neither the sign
nor the magnitude repeats. The distant San Francisco panels in the same
uploads were frozen. The one-step test below holds the ambient field,
time steps and attachments fixed.

**Hand-panel check.** Screen 420-byte index and 1,536-byte vertex upload
pairs for a straight six-point edge spanning 0.48–0.52 m, with less than
10 mm deviation from equally spaced points. SF08 has 381 matches and
Milan07 has 442. In one continuous sequence in each, both ends of the
attachment moved by less than 0.003 mm (191 and 221 displays). To measure
folds separately from translation, subtract each pin from its opposite
free point, then average the six distances from the mean of those vectors.
Median spread inside / outside the candidate windows: 15.4 / 15.7 mm
in SF08 (33 / 158 displays) and 28.1 / 18.5 mm in Milan07 (16 / 205).
Both peaks were outside. A fixed attachment removes hand motion from the
comparison but not ambient fluctuations. This does not isolate a wake.
None of the 242 SF12 pairs met the edge test. SF12 frame intervals were
55.7–64.9 ms, compared with 40.5–49.9 ms in SF08. See the free-drift
check below before interpreting those pairs.

#### Predicting the next cloth upload

**Test [O].** Keep the candidate intervals from the proximity screen,
including the slow SF12 passage. Use two consecutive original uploads
to estimate the initial position and velocity. Recompute normals, drag,
gravity, spring forces and extension limits from that state and the
installed template. Use the independent scene clock, with the solver
step capped at 50 ms. Score the next upload only after predicting it.
Exclude sequences with repeated positions and use only stationary
attachments. For the Milan track template, distinguish the two widths
by their residuals outside the candidate windows.

For each step compare the **same** initial state and field with and
without a vehicle term. The proxy uses body palettes, never cloth
motion. Join tracks across LOD changes, admit after reaching 10 m/s,
keep ageing stored samples after a body leaves view, and add no new
samples there. Use the preceding update and average ten evenly spaced
registration phases over 0.1 s. The query is the pre-step position of
particle zero. Reverse the contribution or shift it by 15 displays
as controls. Errors are RMS 3D distances in mm over free points and
candidate steps; the last column counts individual steps with lower
mean squared error than ambient alone.

| Recording / panel | Ambient | With trail | Reversed | Shifted ±15 (better of two) | Improved |
|---|---:|---:|---:|---:|---:|
| SF08 / 32 | 24.126 | 5.593 | 52.649 | 24.107 | 12/12 |
| SF08 / 5 | 26.619 | 5.753 | 56.763 | 20.263 | 24/24 |
| Milan07 / 131 | 17.256 | 2.984 | 34.025 | 15.966 | 11/11 |
| SF12 / 5 | 0.028 | 1.658 | 1.583 | 0.028 | 0/8 |
| SF08 / hand | 13.262 | 3.914 | 24.180 | 11.525 | 32/33 |
| Milan07 / hand | 19.478 | 5.739 | 37.753 | 17.879 | 16/16 |

As a separate check, estimate air velocity from three successive cloth
poses without the cars. A robust fit to the impulse before extension
correction gives median excess speeds of 3.75, 4.22 and 3.16 m/s on
the first three rows. Median cosines against the earlier, unadjusted
body predictor are 0.996, 0.999 and 1.000. The same inverse fit is
unreliable for the hand template with ten correction passes. The table
uses the forward solve throughout.

The results support local vehicle flow on both kinds of cloth. They do
not identify exact admission or timing. In SF12 the nearest body crosses
the speed threshold almost at closest approach (9.5, 10.2, 11.0 m/s).
Letting it emit immediately raises the error to 22.144 mm. The actual
cloth agrees with ambient alone. In Milan some visible body tracks end
before the nearest point. Absence of a predicted trail is not evidence
of quiet air, and adjacent steps are not independent passages.

**Where a hand panel samples.** A track flag can pin particle zero.
On the 8 × 6 hand template, zero is the free corner across from pin 7.
Compare both queries on fixed-edge sequences outside the candidate
windows where all three proxy timing variants give zero. Median
per-step RMS errors in mm:

| Recording / hand | Steps | Pin 7 | Old particle 0 |
|---|---:|---:|---:|
| SF08 / first | 130 | 2.540 | 0.066 |
| SF08 / second, before the cue | 43 | 4.676 | 0.065 |
| Milan07 / first | 198 | 5.065 | 0.052 |
| Milan07 / second, before the cue | 25 | 6.556 | 0.046 |

For the two shorter sequences the free corner wins on all 68 steps.
The first Milan sequence includes large outliers (overall RMS 18.21
and 17.69 mm). These comparisons isolate the query location much more
reliably than the exact strength or phase of the trail.

**SF12 free drift.** All 242 updates have the same 70-triangle indices
as SF08 and Milan07. Both groups travel several metres below the track.
With **no** fixed points, the one-step model predicts their 48 positions
with median errors 0.031 and 0.028 mm (15.887 and 12.247 mm with no
wind). Even 1,305 of 1,428 nominal pin positions agree within 0.1 mm.
This is consistent with free cloth, not a different vertex order.
Join the lock, upload and stream-zero handle and offset through to
successful 48-vertex, 70-triangle draws. Each of the 1,065 uploads
across the three windows has four submissions on the same display,
including `vpBack` and `vpFront` in SF12. All three end settings
files are identical with cloth and crowd enabled. A subsequent
[clip-plane check](CROWD_ANIMATION_RESEARCH.md#which-hand-panels-reach-the-view)
places both drifting panels entirely outside the SF12 view. Do not
detach flags based on frame rate.

**Helicopter sources.** All 18 `basewind.xml` files reserve ten slots.
`audio/animatedObjectEmitters.xml` names `heli_rescu_01` and `Heli_engine`.
The `os_helicopter` sample in `audio/autoplaybanks.bin` belongs to
`fe_garage_4` and `fe_garage_5` (rare one-shot). A case-insensitive
ASCII and UTF-16LE string screen of 662 route and object files found
no `heli_rescu_01`, `helicopter`, `chopper`, `heli_engine` or `heli_`.
This cannot exclude compressed, hashed or dynamically created objects.
Neither an audio emitter definition nor pool capacity establishes
a live source of rotor wash. No positive observation yet.

#### Rotor wash: registration and sampling

The second pool does have a working *calculation* [D]. It has a separate
entry point from vehicle admission. In the unpacked PC image, the grid
initialiser at 0x7E06C0 builds 0x80-byte entries with table 0xCFB4FC.
The free head is at grid +0x38, the active head at +0x3C. The entry
itself uses those same offsets for two different pointers.

- 0x7DC420 takes the first free slot if one exists and tail-jumps to
  0x7DC190. That routine moves an inactive entry to the active list,
  saves both arguments, sets the active byte at +0x34 and clears the
  plane flag at +0x70. 0x7DC180 only clears the pointers and plane flag.
  Table +4 (0x7DF6E0) also unlinks the effect from its cell and returns
  it to the free list.
- Table +0x14 (0x7E2310) needs an active entry and a live position
  pointer. It copies the centre, sets horizontal bounds of ±10 m and
  vertical bounds from 20 m below the source to source height, then
  calls 0x7E1340. The optional second pointer enables a ground-plane
  estimate. Table +0x10 (0x7DF770) draws diagnostics, including the
  plane when valid. The shared +0xC stub (0x7E6460) returns false.
- Table +8 (0x7E2870) rejects horizontal radii above 10 m. Beyond 5 m it
  also requires a valid plane and a query height at most 4 m above it.
  The vertical component changes sign across that inner radius. The
  sampler uses height below the source, radial falloff and a vortex
  contribution. This is distinct from a moving vehicle trail.

**Reachability.** In the reference image `grid_re.py xrefs` finds
exactly one reference to 0x7DC190 (the jump at 0x7DC427), and **none**
to 0x7DC420. By comparison it finds the call to vehicle activation
0x7DC110 at 0x7DC404. A separate `.text` screen for immediate byte-one
stores at displacement +0x34 with nearby list operations also finds
the two activators. These screens do not rule out computed targets or
other ways to write the list. A live non-null second active head or
an observed source registration would justify revisiting this. Do not
spawn an effect from a sound name or an allocated free slot.

**Other local effects [D].** The other +0x34 activation near the wind
code is 0x7E2FF0. It uses grid +0x48/+0x4C, not the helicopter lists.
0x7E37C0 creates 0x90-byte entries (table 0xCFB514) from `LOCALWINDBOX`
elements with a 16-number `box` attribute. 0x7DFFF0 tests projected
distances on three box axes and returns the scalar at entry +0x7C
inside; 0x7DFCA0 releases the entry and 0x7DFD20 draws diagnostics.
There is a separate grid +0x54 map: 0x7E5AF0 contains branches for
loading the box and map data; 0x7DC280 samples one byte divided by 255
at the XZ cell, or returns 1 for missing/out-of-range data. 0x7DC500
takes the minimum attenuation, separate from additive wake velocity.
No contiguous case-insensitive ASCII `LOCALWINDBOX` in the 1,252
installed track XML and BIN files screened. That result says nothing
about map presence or packed data.

### Wind inputs on the installed routes

The regular load manifest is `track_loader.xml` **inside** `raceload.jpk`.
Its two WindPlugin inputs are the track's `basewind.xml` (`w`) and shared
`windNoise.per` (`perlin`). `0x8F1810` dispatches `w` to the name and
buffer setters `0x7DC830` / `0x7DC850`, `lw` to `0x7DC880`, `perlin` to
`0x7DC8B0` and the remaining binary case to `0x7DC8D0`. Neither `lw` nor
the last case is supplied here. The 192 route JPAK directories contain
26,061 `.vcqtc` and 1,089 `.rm` entries only, all with equal stored and
unpacked lengths. They do not supply a separate named attenuation asset.

`WindPlugin::finalise` (`0x8F18F0`) also gives a useful negative control.
At `0x7E5AF0` the base buffer `+0xA58` is either null on entry or cleared
at `0x7E5B53` after consumption. Both subsequent paths require this
**same pointer** to be non-null: `0x7E5B66` before reading the `+0xA68`
boxes, `0x7E5BD8` before installing the `+0xA78` map. In ordinary sequential
execution with no intervening republish, neither branch installs data.
There is a second box parser call in `0x7E5270`, with no direct references
found. This explains why porting the sampler alone would not demonstrate
wind shelter. It does not exclude other producers or modified datasets.

**Coverage, not visibility.** Across 18 tree banks, 97 layouts, 610
prototype records and 56,035 placements, join the full `_x0` draws
using `facing_foliage` or `foliage`, authored positive `d0` and matching
style. 43,120 placements have nonzero resistance and 938 have rustle
only. Of the rest, 1,816 have zero gains, 46 have no near range, 10,084
lack a matching full draw and 31 have no route attribute file (`garage_02`).
Among the 10,084, 1,608 have style 1 but use tree sheets. A style alone
is insufficient to animate them. These are counts across layouts, not
unique physical trees or a count of visible moving trees in any frame.

**Tree sheets with a nonzero style.** The 1,608 placements are 210 on
each of two Le Mans layouts (`d0 = 1`) and 16 + 182 on each of six Milan
layouts (`d0 = 30`). The 31 unbound birches are in a garage containing
`trees.bin` and the mesh and texture banks but no `tree_attributes.xml`.
The loader uses default draw distances for absent attributes, not the
style of a similarly named species on another route.

The instance buffer alone is misleading. In Milan route 0, all 609
sampled sheet records (42 draws) match a unique authored position and
colour. Fifteen have positive near weight and six of those also carry
nonzero XZ bend. The latter all belong to one placement. Compare shader
**semantics** rather than register numbers: the sheet colour and
velocity/depth programs (including the shadowed variants) read only X
of `TANGENT5` (scale) and do not declare `TANGENT6`. All 42 draws also
bind a stream declaration ending at the half4 at byte 40, so the two
bend values at byte 48 are not even inputs despite a 56-byte stride.
By contrast the facing control reads `TANGENT5` Y and `TANGENT6` XY.
The existing separation between sheet expansion and near wind is correct.

**Contact is a separate mechanism.** The EntityManager dataset loads
`tracks/vegetationdeform.xml` (path in `0x5C6E70`, record reader
`0x7C3E20`). See [basic bodies](BARRIER_COLLISION.md) for the soft
material gate. Of 18 shape property definitions in `raceload.jpk`'s
`physparams.xml`, three select VEGS, VEGM or VEGL. All 4,405 shape nodes
in the track `objecttypes.pssg` libraries (3,292 boxes, 1,102 cylinders,
11 spheres) resolve a property and **zero** reference those three.
The two garage XML stubs contain no entities. No additional shape nodes
or soft-property names were found in the patchup libraries or the 97
`objects.ens` banks. Thus there is no installed shape candidate for
this link even before the nearest-tree test.

**Other motion candidates.** The 97 ENS files contain 148,504 full
and basic instance records. In the 18 `objects.pssg` banks the two
named animated shader families are ripple (58 shader instances) and
emissive (15); see [object materials](STATIC_OBJECT_MATERIALS.md).
The ENS census counts **instances**, not unique template references:
60 balloon records across six layouts and 57 inflatable records across
eight. For example Milan route 0 has three balloon references and
13 placements. [Live matrices](TRACK_READERS.md#finite-initial-bodies)
confirm that all 13 are submitted, four with moving parts.

### Near foliage in the renderer

`source_trees/wind.rs` joins each route's `fx_id` to `effects/tree_fx.xml`
and prepares one spring per eligible placement, shared across its leaf draws.
The installed styles need only rustle and horizontal bend; bluster, lift
and compression have zero gain. The activity lane is not an input to either
active term. The live clock holds on pause and replay, continues after
Flashback and resets on a new race segment. [Replay](REPLAY.md#wind-presentation-in-replay)
reads the earlier wind time and bends without stepping the springs. The state taper uses
the preceding eye; the draw weight uses the current camera and lens. Low
and medium tree quality have d0 zero and allocate no wind jobs. Broken or
absent style metadata leaves the affected foliage at rest.

The CPU stream and `tree_facing.wgsl` read the same 16 transposed sine
values. Both index by the fractional part of scaled prototype coordinates,
including negatives. Start from immutable centres and signed corners for
facing leaves, or immutable positions and original normals for mesh leaves.
Transform offsets back through the inverse placement. The mesh radius is
half the larger horizontal prototype span; height is the Y span. The port
retains its existing node transforms, including the unresolved difference
on the Milan birch. Sheets, cards and the separate sun-facing shadow meshes
do not read the animated stream.

For matched checks, `GRID_TREE_WIND=0` omits this motion; `GRID_TREE_WIND=trace`
reports segment, time and nonzero-weight CPU/GPU jobs by geometry type.
`GRID_TREE_FACING=cpu` forces the fallback. The counts measure submitted
jobs, not occlusion or final pixels.

### Race shadow cards

The shadow pass `tree_shadow_collect` (0x97A250) [D] checks placement
boxes and calls 0x972500. With the world cascade code 0x401 the selector
replaces positive visibility by the fully drawn card threshold at +0x98.
0x970BE0 admits full geometry only for 0x400. This explains why a full
foliage shadow program in the pack does not imply a moving foliage shadow.

In the sampled windows all 93 indexed tree shadow draws per trace used the
low-LOD shadow program and 64-byte vertices. For each positive colour record,
transform the saved `_x2` billboard centre by the node and placement matrices.
Require a four-vertex match within 0.2 mm and check its placement axes.
Matching the trunk origin instead finds **none**. The centre and axes match
in **42/42** cases (63 card submissions including repeated passes). Each
placement's four packed vertices are byte-identical across its samples. The
program takes the pass eye, projection and shadow depth, no rustle or bend.
This tests the caster input, not a fixed shadow-map pixel as cascades move.
Keep leaf deformation out of caster geometry.

The program (`tree_lowlod.cg.vpShadow` [V static]) places a corner at
`centre + cross(axis, d) * offset.x + axis * offset.y`, with `d` the unit vector from the
centre to the pass eye. The product is not normalised, so a high sun draws a narrower card. It
passes UV0 on unchanged: every shadow shows the atlas's first view, unblended. A tree type
without a card casts nothing, because 0x970BE0 takes the full tree for code 0x400 only [D].

Port [difference, on purpose]: the full tree casts. The owner compared both on 31 December 2026 and
finds the full tree's shadow more realistic. `GRID_TREE_SHADOWS=card` (developer builds) shows the
original's way: `source_trees::card_shadows` makes the card the shadow level, `shadow_card` is the
program above with one direction to the sun for every tree [AUTHORED: the original's `d` comes from
the place of the cascade camera], and full trees do not cast.
