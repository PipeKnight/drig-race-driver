# Donington source-sky environment lighting

15 October 2026, opt-in authored experiment, `--ibl source` (enhanced graphics, Donington scene and source sky required). Procedural IBL remains the CLI default while validating this experiment.

The visible source dome previously coexisted with an unrelated procedural Earth environment map. This can make the car and shaded track inconsistent with the sky shown on screen. The new path projects rays onto the actual purchased sky triangles, interpolates their original UVs and bilinearly samples BC1 color in linear light. It creates a private in-memory 256×256×6 sRGB cubemap; Bevy 0.19.1 generates 32×32 diffuse irradiance and roughness-filtered specular mips on GPU.

Cube face layout follows installed Bevy `utils.wgsl::sample_cube_dir`, including the Z flip used by `atmosphere/environment.wgsl` and the environment sampler. This is not an assumed panorama/equirectangular conversion. Both triangle winding directions are accepted, nearest positive intersection wins, positions are scaled uniformly for conditioning. Input counts/indices, BC1 block size and finite positions/UVs are bounded/validated.

Actual first bake: 205260 of 393216 rays intersect source geometry, zero upper-hemisphere misses. The missing lower hemisphere uses authored ground color RGB67/63/52; it is not a captured road reflection or original GRID radiometry. Intensity8000 cd/m² is an authored scale for LDR sky data. Visible background shader, sun direction/exposure and original EGO sky radiometry remain separate unresolved choices. No local buildings/cars are in this map; it is distant sky plus ground approximation.

`sky-ibl-source01.png` and `sky-ibl-procedural01.png`: matched native3840×2160/start camera, same sky/sun/materials. Both inspected, source variant is less washed out and shaded surfaces are darker. This is a visual observation, not proof of original exposure or completed reflection fidelity. First pilot source2883aa9 had a formatting-only working diff subsequently committed as e6539d1.

Validation: synthetic ray hit/miss/UV, axis/handedness and BC1 endpoint/interpolation test passed; release all-target Clippy passed. GPU pilot exits with no errors. Requested component/log alone is insufficient proof of filtering; the follow-up diagnostic checks all five compute pipelines and generator bind groups after the installed downsampling/filtering systems. Its scope is dispatch readiness, not a GPU texture readback. An initial diagnostic used private `light_probe` module path and failed compilation; corrected to the public `bevy::pbr::generate` re-export.

Next: confirm readiness in a source-stamped capture, compare car close views and short driving against unchanged physics, then decide the graphics launcher's default. Material-specific paint/glass/rubber response and local reflections remain subsequent work. Keep original game/derived texture data private; only independently authored projection code and prose enter Git.

Follow-up verified: source79e40e0b6259 `sky-ibl-source02` native4K logs all five pipelines and generator bind groups ready, source256/diffuse32/specular9mips after filtering systems. `sky-ibl-car01` close view inspected and240tick `sky-ibl-drive01` normal; final motion/handling equals G007 control. No GPU readback claimed. Source6404c7091e44 adds layered Lacetti material responses and repeats close/driving checks. The separate graphics launcher now chooses source IBL; CLI keeps explicit procedural/source selection. Radiance/ground approximation remain authored and local reflections remain absent.

16 October update: first static local HDR scene probe is now independently implemented and GPU-readback verified. It captures actual buildings/advertising/road while retaining this source-sky fallback; a polished diagnostic sphere shows recognizable objects behind the main camera. This supersedes the earlier "local reflections absent" status for explicit --reflections probe only. Normal launcher still uses source sky; moving/full-lap coverage is being validated. See [scene probe evidence and limitations](SCENE_HDR_PROBE.md).

## Recovered source sky tone pilot — 17 October 2026

Static shaderpack evidence (SHA256 b6b29b80...) identifies sky_main.psh.main: output RGB is (sample*skyScaleAndInvGamma.x)^skyScaleAndInvGamma.y. The sky_env variant uses the same transform before its separate HDR-range encoding. XML string references at72be7c/72be91 bind skyscale/skygamma to object+A4/A8 through A67B60; that helper parses a number and stores the returned float directly. Existing743220 dispatch selects these fields directly for skyScaleAndInvGamma (CF30AC), matching741520 registration labels skyScale/skyGamma. Thus saved0.8/0.7 are scale/exponent in this examined path, not a reason to invert0.7 based on the uniform name.

Optional --sky-tone source applies those controls to both the visible dome and source-IBL bake; raw identity remains default. Computation uses our current linear sampling/PBR/AgX pipeline. Original D3D sampler sRGB state, runtime variation, exposure and full original post-processing remain unverified, so this is a linear-space adaptation of recovered algebra, not1:1 colour reproduction. Generated lower-hemisphere ground stays authored and unchanged. Common texture_upload::image is preserved.

Private evidence vegetation01/sky-main-fp01.asm/.json, sky-env-fp01.asm/.json, sky-pass-survey02.json, sky-xml-refs01.json and sky-xml-registration01.txt. Initial guessed sky.cg.fp program name was absent; exact names were enumerated and used. Ghidra12.1.4 read-only open failed because the shared project was locked; no lock or other process was altered. Continued with existing decompilation and installed Capstone5.0.6/static PE reads. pefile/cv2/scipy absent from checked runtime; no tools installed. The initial empty sky-pass-survey01 matched sky.fx instead of actual packed-group id sky; corrected02 retains exact selected group. CPU/GPU acceptance of the new pilot pending.

## Isolated light-angle calculation

Installed isolated Unicorn2.1.4 from the official [PyPI release](https://pypi.org/project/unicorn/2.1.4/) after checking the existing runtime; it was absent. cp37-abi3-win_amd64 wheel15943079bytes, SHA256d7107500c64ce5c168fbff6bef9485b5db1350050036f4cea568650cf8bdbdf5 verified against PyPI metadata before offline/no-dependency installation under ignored local/tools/graphics-python. Python3.12.14. Smoke x86 mov eax,42 passed; separate actual-PE calculation also completed below.

Independently authored tools/probe_grid_light_math.py maps only the pinned private x86 PE in an emulated address space, a synthetic lighting object and stack; no Windows executable load, live attachment, host imports or original-install changes. It limits instructions/time, rejects unexpected instruction addresses, verifies the known executable hash, and refuses public/existing output. The one environment getter98CE10 is explicitly stubbed with a zero-mode synthetic object. This is an isolated calculation, not observed game state or complete runtime compatibility.

Four inputs (zero,90degree pitch,90degree yaw, saved Donington144.9/163.6) return after1275instructions each/one stub call. Their first matrix matches column-major Ry(-rotation)*Rx(-height) within2.0e-7. Original first attempt hit the deliberately narrow instruction-range guard at732602; aligned decoding from the known function entry located the real epilogue RET732966, then the allowed range was corrected to that observed boundary. Failed light-math-emulation01.json retained; successful02/03.json records matrices and comparison errors.

This proves the rotation composition only. The shader-uniform dispatcher reads sunDirection from its own render-context+10, whereas these matrices belong to the lighting object reached through context+C; they must not be conflated. The context construction, basis/sign selection and shadow-projection convention still need tracing before changing the Bevy sun direction. Current authored sun unchanged.

Sky-tone pilot validation: sourcea890ece4c1f7, release2m01s, executable SHA256538110bef6bd324b3701e248443c1519992e6faa6151a5e30e83bc964c2d2e5e. Four matched native4K static/driving captures succeed, known nilUUID warning only;240tick pose/velocity/handling/lap exit equal between raw/source. Raw mode versus the previous executable's same static view has max1byte/mean0.000100byte difference, so identity is visually preserved rather than falsely claimed byte-exact. Static pair and source driving image inspected: modest lighting/sky change, no compelling reason to switch the default.528workspace tests and workspace all-target Clippy29.06s passed before the subsequent sheet-geometry correction. Private sky-tone-validation01.json. Owner's missing-background observation now prioritizes the separate distant-treesheet correction; no additional colour-mode tuning until forest completeness is validated.

## Source sun vector traced — 18 October 2026

A static executable-section scan identifies the direct dispatcher caller at 0x735675. Aligned instruction decoding around it shows the temporary render context at stack+0x40: lighting-object+0x20/+0x28 are copied into context+0x10/+0x18, while object pointer is put at context+0x0C. Stack pushes/additions are accounted for: the first copy is stack+0x58 before add esp,8, hence final stack+0x50. No XYZ negation occurs in these copies. The dispatcher 0x743220 reads context+0x10, preserves XYZ using masks at 0xCAF430 (W-only) / 0xCAF460 (all bits), zeros W and submits the name at 0xCF3108 = sunDirection.

This connects the previously emulated matrix's third basis vector to the examined source shader uniform. For saved Donington angles its XYZ is approximately (0.2309974, 0.5750054, 0.7848624). Source track-infield pixel shader uses saturate(dot(normal, sunDirection)), confirming the vector points towards the light for diffuse shading. Static selected-path evidence is not a live runtime capture or a proof of all weather modes. Bevy's directional light emits along local -Z, so an adaptation must aim it opposite that vector, retaining our independent radiometry/exposure. No change to the default light has been made yet.

Private evidence: vegetation01/light-callers01.json, light-context-writer01.txt, light-uniform-dispatch01.txt; existing shaders/track-infield-pixel01.txt and tree-sheet-fp01.asm. Executable identity remains the pinned aac46a64... image. Scan found one direct caller each for 0x730F90, 0x743220 and 0x742DC0; indirect callers are not excluded.

An additional isolated Unicorn2.1.4 run executes the original context-write instructions 0x7355B6..0x735614 with synthetic stack/root/lighting memory and the previously computed Donington vector. It returns at the explicit stop within100instructions, stack advances8bytes, the final context+0x10 equals all four input floats exactly, and context+0x0C points to the lighting object. Private light-context-copy-emulation01.json. No calls/imports/live process are involved.

The opt-in `--sun source` pilot reads bounded finite heightangle/rotationangle from the selected track lighting.xml (enhanced currently restricts this to Lacetti/Donington). `--sun authored` remains the default. It maps the recovered towards-light vector into Bevy's local -Z emission; vertical poles use a different up vector to avoid an undefined look-at. Direction only is transferred: sunlight strength/colour, sky/ground radiance, exposure, foliage response, original independent specular direction and weather interpolation remain separate. No promise of original radiometric matching. Static/drive GPU acceptance is pending; no launcher default changed.

F709: `read_sun` and `read_sun_colour` fell back to nothing on every lighting file but
Donington's ("unexpected lighting structure": binary XML or a `WEATHER` element). They now fall
back to the general `track_environment::read_lighting` reader when the strict text reader rejects
the structure (duplicates are still rejected), and `--sun source` reads the route's own lighting
file where one exists (Haruna's night routes), as the sky and water do. An ignored data test reads
the sun of all 23 shipped `lighting.xml` files. `--sun source` still needs enhanced graphics,
which are Donington-only, so on other tracks it stays unavailable; the graphics launchers
(Donington) are unchanged.

Targeted release checks: four track_lighting tests pass (including purchased XML), and the renderer test verifies emission sign and finite transforms at both vertical poles; 1pass/0fail. Baseline transform equality is checked. Latest-main replay integration source84d681d, SHA2564fda8151aa63d4138a3127cc02a938cc323459bf956f25023c0671a6dc194a42, build2m28s: offscreen Instant Replay after1200ticks inspected, normal shader startup and only the known nil gamepad UUID warning. Physical exits match the earlier forest control. This view faces the pits and does not establish distant-forest appearance during replay. Full merged checks and source-sun paired captures are in progress.


Pilot acceptance, source53764d51a7b0 / SHA25645a87859d479eb09496e6dc720c2b0442db812c0369eaff9cb24913c5ccae47b, release1m59s:572workspace release tests0failed0ignored; workspace all-target Clippy1m29s clean. Native4K authored/source far-track and240tick side-driving pairs inspected, source direction changes expected shadows/highlights. Previous source84d681d versus new authored/default far capture is pixel-identical. Paired driving physical/handling/lap exits are equal except excluded wall time. Known nilUUID warning only. The initial static car-camera pair had no vehicle, so it is retained as start-wall lighting evidence and not car acceptance; actual side-driving pair supplies that view. Private source-sun-validation01.json. This is a limited sample, no full rendered lap/display-FPS or final radiometry claim; default sun unchanged.

## Colour packing/scale traced — 18 October 2026

Do not multiply the saved HDR sun colour by the separately saved sunscale blindly. XML binding at72BC4F..72BC5A targets object+1B0 (backlight_suncolour), scalar binding72BCAA targets+304. Later XML completion72C21C..72C247 calls742B00 with the parsed colour and pointers to the packed-colour destination/+304, then stores the packed result at+2F8. The helper overwrites scale with max(1,R,G,B) and packs truncated8bit RGB/scale with alpha255. The lighting calculation730F90 reconstructs+1B0 from packed+2F8 and scale+304. Thus the saved HDR colour and saved scale are not two independent intensity multipliers in this examined path.

Isolated Unicorn2.1.4 execution of742B00..742C35 (synthetic argument memory; no calls/imports,500instruction/1second bounds) checked black, unit, HDR synthetic colours and actual purchased Donington sun RGB. Saved(2.16488,1.85925,1.23950) produces scale2.1648800373, packedFF92DBFF / RGBbytes255,219,146 and reconstructs the original within float precision. The source shader consumes this as a warm direct-light colour; original colour-space/radiometric relation to Bevy lux remains unproved. Keep direction pilot separate, no colour default change yet.

Private sun-colour-refs01.json, light-colour-parser01.txt, light-colour-xml-continuation01.txt, light-colour-normalizer01.txt, light-colour-normalizer-emulation01.json and light-calculation-full01.txt. Existing shared Ghidra project untouched; research uses static pinned PE and isolated calculations only. Next: establish applicable colour-space/ambient mapping and compare a bounded warm-sun/cool-sky adaptation on the already validated direction, rather than changing several intensity controls together.


F367 integration checkpoint: source0ffe4affccd1 / SHA256c59806b299bf775dc27db85b890560a88563f6ec2e48a93cddd06f13cda9a781, release2m06s,585workspace tests and Clippy28.69s pass. Private source-sun-flashback-validation01.json: matched native4K source-sun far image remains pixel-identical, forward30frame sequence has30unique images/<=2.05ns request error, replay with Flashback panel inspected. All1200tick physical exits equal earlier control. Full native4K6500tick driving acceptance is pending; first4K sequence request hit the existing1080p sequence guard and was corrected without bypassing it. Primary has independently advanced toF368, not overwritten by this older checkpoint.


Full native4K acceptance: source0ffe4affccd1 renders6500ticks and completes valid89.955257484s lap (tick5721), final image inspected, no terminal wheel, known nilUUID warning only. Private source-sun-full-lap-validation01.json. This validates the recovered direction on a full offscreen lap; it does not validate monitor FPS, source radiometry or original per-pass vegetation. Graphics launcher now chooses --sun source, with third argument sun-authored for the old direction. Generic CLI/baseline and colour defaults stay unchanged. Source-colour ratio draft is a separate subsequent experiment.


Optional warm-colour pilot: `--sun source-colour` chooses source direction plus saved HDR RGB ratios divided by max(1,R,G,B), without multiplying by sunscale or transferring its peak into Bevy lux. Values are finite/bounded0..32; exactly three components required. This deliberately keeps float ratios rather than reproducing the old8bit intermediate; interpreting those ratios as linear is an explicit adaptation, not proof of original colour space. It changes direct light only: visible sky, source IBL, ambient fill, exposure and materials remain controls. `--sun source` retains direction-only and authored/default is unchanged. Five lighting-parser tests plus two source-sun renderer tests pass; workspace all-target release Clippy26.37s clean. GPU acceptance pending. Stable promoted graphics executable remains source0ffe4affccd1/SHA256c59806b2..., which has the verified direction but not this colour draft.


Colour GPU pilot accepted for opt-in testing: source96dddba54905, release1m39s. Four native4K far/240tick side-driving captures inspected, known nilUUID warning only. Direction-only control differs from prior0ffe4af by1pixel/1byte (mean4.02e-8byte); initial strict identity assertion failed and was corrected to reporting the measured error, not claiming identity. Paired colour/direction driving physical/handling/lap exits equal. Saved ratio[1,0.85882354,0.57254905] gives a modest warmer direct light while source sky/IBL remain controls. Private source-sun-colour-validation01.json. Limited pilot: no colour default or full-lap colour claim. The promoted launcher still chooses direction only. PrimaryF369/P11 merged next as36da0b9 before final integration checks.


P11 integrated warm static control (233c19b versus96dddba) differs in exactly2pixels at native coordinates2579,628 and2585,635; maximum37byte/mean4.98e-6byte over the whole image. Reported as measured rather than identity; no broad colour change is implied, and its cause was not isolated. The side-driving physical exits remain exact. F370 changes only settings whitespace parsing plus journal; seven focused settings/profile tests pass on the subsequent merge, broader602suite applies to the preceding P11 graphics base.


## Lighting-unit integration boundaries (G330, 29 October 2026)

The saved sun height90 is +Y in the recovered selected-path basis, not a horizon marker. The existing synthetic original matrix has third column approximately(0,1,-4.37e-8); `Sun::direction_to_light` and its cardinal test agree. Shibuya93.6 therefore maps near vertical in this path. This corrects the old environment-document inference; it does not establish a live night/weather light or justify changing the angle conversion.

A general lighting adaptation needs an explicit unit and colour-space contract. Current baseline uses authored white18000lux and ambient450 while the route environment resource mainly retains/logs source values. Its inherited photographic exposure/tone mapping differs from enhancedEV13/AgX. Custom sky outputs recovered multiply/power RGB without Bevy photographic exposure; PBR applies view exposure. Source sky sampler sRGB state and original live exposure remain unverified, so a global EV or sky-scale tweak cannot be assumed to repair their relationship. Gaussian is already the baseline default; inserting it is a no-op.

Cached selected source consumers provide the following boundaries (static evidence, not a new original runtime):

| Stage | Observed operation | Integration limit |
|---|---|---|
| Surface direct/back/ambient | Direct uses saturate(N·L); complementary backlight uses(1-N·L)/2; ambient is added separately, with material/screen AO and fog elsewhere. | A single white directional light plus ambient does not represent all three terms; source colour packing and scale bindings still need tracing. |
| Shadow contrast | Direct shadow factor includes1+w·(shadow.r-1). | XML `shadow_strength`→the uniform W component is now statically connected below; it is dimensionless contrast, not filter size or lux. |
| Specular | Independent specular direction/colour drives a Phong lobe. | Diffuse direction alone is not the source specular policy or Bevy PBR roughness. |
| Sky environment | Recovered tone RGB is multiplied by HDRRange and common-max RGB/alpha packed. | HDRRange participates in encoding; it is not directly a lux or EV value. |
| Display | A selected tone-map path scales scene RGB by key/(sampled luminance+.001). | Live coefficients, weather/profile selection and adaptation remain unknown. |

Private shader inventory and hashes are in local/handoff/drafts/shibuya-sky-source-audit01/CONSUMER_INVENTORY05.md; the original cached angle check is preserved in local/graphics/lighting-units01/source-math-audit01.json. Continue the shared binding audit before any renderer change. Original reference observation remains deferred because the owner has denied computer use while the computer is occupied. No per-track brightening constant, global haze or new night classifier is admitted by these findings.


### XML-to-uniform bindings on the selected path

[V static; G330] Cached parser/dispatcher records connect `shadow_strength` at0x00CF2364 to the scalar destination at0x0072BD02 (`lighting_xml_shadow_strength_destination`): the XML reader writes lighting-object+0xAC. The already verified context builder carries that same owner pointer as context+0xC. Dispatcher0x743220 reads+0xAC and diffuseRGB+0x1B0, packs the strength intoW, and submits `backlightSunColour`. The selected track shader usesW in1+W*(shadow.r-1). This closes the XML coefficient binding without assuming that equal strings imply equal dataflow. Its additional interior-ambient consumer is separate; it is not a Gaussian radius or a physical light unit.

The XML completion path also uses the same HDR colour normalizer0x742B00 for sun, back and ambient. Back completion at0x0072C277 (`lighting_xml_pack_back_colour`) readsRGB+0x1C0/scale+0x308 and stores packed+0x2FC. Ambient completion at0x0072C299 (`lighting_xml_pack_ambient_colour`) readsRGB+0x1D0/scale+0x30C and stores packed+0x300. The shared max(1,R,G,B) normalization/8bit packing replaces the stored scale: do not multiply raw saved HDR RGB by the derived peak a second time. The calculated/unpacked RGB and raw XML remain different provenance layers.

Dispatcher labels0x00743550 (`lighting_uniform_back_colour`) and0x0074369C (`lighting_uniform_ambient_colour`) read the same owner backRGB/ambientRGB; backW comes from+0xB0 while ambientW is1. [D] Pinned PE string reads additionally identify0x00CF354C (`lighting_key_back_colour`) as `backlight_backcolour` and0x00CF3048 (`lighting_uniform_name_back_colour`) as `backlightColour`;0x00CF2364 (`lighting_key_shadow_strength`) is `shadow_strength`. These names are indexed with the selected static dataflow in docs/re/symbols.tsv.

The calculation routine0x730F90 reconstructs packed back/ambient only on its lighting+0xBD nonzero branch; the zero branch writes other values. Its constructor initialization is now traced below; the original named meaning and later override writers remain open. These bindings therefore do not prove every mode/weather produces the raw XML RGB or establish original runtime exposure. Existing master/cache lookups preceded this analysis; no duplicate decompile or new Ghidra project was used. Private BINDINGS06.md and binding06-string-proof.json under local/handoff/drafts/shibuya-sky-source-audit01/ retain the exact cached-file and pinned original-PE provenance.


### Back/ambient branch initialization

[V static; G330] The cached lighting constructor0x741520 first calls0x007411E0 (`lighting_initialize_defaults`) on the same owner. The aligned initializer sets a group of bytes+0xBC..+0xC4 to1; at0x007412A8 (`lighting_default_back_ambient_reconstruction`) it writes+0xBD=1. The constructor default therefore selects the packed back/ambient reconstruction branch above, unless a later writer changes the byte. This does not identify it as an XML-key-presence, night, weather or LOD flag.

The master-known XML reader0x0072BB40 (`lighting_xml_parameter_reader`, extent0x72BB40..0x72C45E) calls0x00726A50 (`lighting_xml_control_defaults`) before parsing. Bounded aligned reads find no direct+0xBD/+0xBC access in that reader or short initializer; indirect helper/alias writes remain possible. A cached different zero-record initializer0x742DC0 clears a word covering+0xBD in its own record, but its owner has not been connected to this lighting object and must not replace the traced default.

Shared lookups preceded all new-address reads. No new Ghidra project/decompile or original execution was needed. Private BD_BRANCH07.md, bd07-lookup-receipt.txt and bd07-hashes.json under local/handoff/drafts/shibuya-sky-source-audit01/ retain the exact provenance; original instruction listings stay private. This closes the default-writer gap, not every live override or the source-to-Bevy radiometric/display boundary.

## Shared screen-space lighting mask (G332, static recovery)

[D, selected static paths] The source target is connected by pointer identity, not only by matching names: resource `shadow_mask` is stored at renderer+0x708 and at CSM-owner+0x648, then bound to material instances as `TShadowMask`. Setup0x605CB0/0x005BA1D0 establishes that identity; binding0x005FB180 submits it. The CSM owner is renderer+0xC0.

| Selected producer | Final RGBA meaning | Selected surface consumer |
|---|---|---|
| CSM visibility and smoothing | `(V, 0, 0, 0)` | Direct factor is `1 + shadow_strength * (V - 1)`; this branch adds no projected RGB. |
| NightLights full, quick or BSP | `(1, L.r, L.g, L.b)` | Direct factor is1; GBA adds a separate projected-light RGB contribution. |

The selected CSM stage0x005CD5F0 draws into intermediate owner+0x644, then smooths into final owner+0x648. Its smoothing fragment samples four interpolated UV pairs, each offset by half the inverse texture dimensions, and averages their R values with equal1/4 weights. It explicitly zeros GBA. There is no scene-depth sampler or unequal/Gaussian weighting in that fragment. Vertex-generated coordinates and sampler state still determine the effective footprint; this does not establish a four-pixel radius or physical penumbra.

The port of the NightLights term is in docs/NIGHT_LIGHTS.md. The three selected NightLights fragments saturate accumulated projected texture contributions, multiply the result by `lightColour.rgb`, then pack RGB into GBA. Shared-input binding0x0072E170 connects `headlightMap` and `screenDepthMap` to these shaders. Wrapper0x0073CA10 draws into the same final mask target.

Selector0x0062E0F0 returns after its selected NightLights branch, before the alternative CSM branch. Camera wrapper0x006430A0 completes mask work before colour dispatch0x0063AEB0. Saved NightLights blending is disabled; the observed dataflow therefore does not support inventing an additive NightLights-plus-CSM compositor.

The selector checks a generic pass byte `+0x53` and a float at NightLights `+0x10BC4` against zero. `0x0073B890` writes that float as the clamped global headlight fade `sat(F)` from `+0x10B28`, before the individual beam delays. Thus the active mask can omit sun shadow even where no beam reaches the current pixel. The generic pass byte and live Shibuya values remain unknown; this does not establish a global shadow-disable rule. The port's authored vehicle receiver uses the projector admission and this shared fade. Exact screen-depth projection, backend state overrides and visual parity remain separate checks.

Provenance: six selected shader fragments only; purchased shaderpack SHA256 `b6b29b80397d12def9c90f5afcff9ea8f335d07da3dc81e293273b468c9029a6` unchanged before/after, installed D3DDisassemble DLL10.0.26100.9606 and Python3.14.4. Shared lookups preceded address reads; existing master/cache reused. Private `local/handoff/drafts/shadow-mask-cache08/` retains CHAIN11.md, SMOOTH12.md, FINAL-lookups.txt, PROVENANCE09.json and FINAL-MANIFEST.json. No original execution, UI, GPU, new decompile or renderer change was needed. Proprietary instructions and binary fragments remain private.
