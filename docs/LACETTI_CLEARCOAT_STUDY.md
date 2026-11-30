# Lacetti clearcoat and road-mask follow-through

19 October 2026. Owner requests continued graphics work. Keep performance, physics, crowns and camera features outside this step.

## Candidate source and independent changes

1fb5db4 resolves an omitted surface-specular option to SourceBase only for enhanced, source-layer, non-collision track scenes. The explicit Off/WhiteControl controls survive flag order. Baseline, car-only and single-layer scenes retain their former behavior. This avoids editing a shared primary checkout or changing the baseline engine agent's settings; the dedicated updated executable will supply the normal graphics-launcher behavior after acceptance.

8949dd0 adds bounded player-paint coat controls: --paint-clearcoat0..1 and --paint-coat-roughness0.04..1. Reject nonfinite/out-of-range values and baseline/unlayered explicit overrides. Defaults remain0.20/0.18, preserving the prior coat. Source base mask/roughness, albedo, glass, tyres, lights, physics and opponent materials are independent. These are authored Bevy parameters, not recovered original GRID scalars.

## Planned comparisons

Native3840x2160, same source sun/sky, EV13/AgX, car pose, source masks and camera as G154. Capture legacy roadOff/coat0.20/0.18 for comparison to the installed3bfc image; capture implicit source-road/coat0.20/0.18 against the installed explicit-mask image. Then strength0.35/0.18, strength0.50/0.18 and0.35/0.12. Check sun-facing and shaded panels from front and rear. Inspect white decals, black pillars, hood/roof, angular highlight shape, and motion; avoid using global exposure or brightening all paint to hide missing reflected detail.

Existing3bfc masked-road full6500tick/virtual30FPS lap +30motionframes is running with exact established source inputs and1080p output. This is new default-promotion evidence, not original-game parity. Compare four physical exit records against the accepted F427 control (F438 core libraries unchanged). Shared heavy build load may exhaust the bounded900second capture deadline; preserve that failure as resource/timing evidence if it occurs, rather than call it a handling crash.

New source is building with Cargo2jobs. Full resource tests/Clippy queued; no new executable installed. Private local/graphics/lacquer01 contains command scripts/logs. A documentation mismatch was noticed in the candidate help string (still says surfaceOff default): fix that in the final release source before delivery; do not silently label the diagnostic candidate as finished. No final lacquer/default value accepted before GPU controls and movement checks.

## Acceptance remaining

Build exact candidate, actual CLI rejection checks, native legacy parity/source-default equivalence, inspect strength/roughness controls, then rear/motion and RGBA checks. Complete required source checks, source-identical core canonical/quick evidence, exact-path active-process guard, immutable-candidate delivery and rollback. Preserve the primary normal executable and owner's unrelated notes. Keep source/default status distinct from the currently installed3bfc build throughout.

## Installed-runtime road-mask lap acceptance

The existing3bfc runtime with explicitSourceBase completed6500ticks cleanly,1validlap91.208764765s. Four physical exit records match the accepted F427 fixed-clock control exactly after excluding wall_seconds. Source world/tools/formats remain unchanged across the current graphics commits. Thirty requested30FPS images are unique, ticks6202..6262, max frame-time error3.34ns; first/last inspected. This is virtual clock evidence, not monitor FPS or complete temporal-AA acceptance. Source asphalt stays readable; pre-existing raised/black road-edge strips remain outside this material fix. No timeout occurred despite the shared compile load; a speculative resource-deadline concern above is superseded by the clean actual result. Private asphalt-paint-check01/road-mask-full-validation01.json and road-mask-motion-audit01.json preserve exact scope.

## Diagnostic candidate8949 results so far

Source-stamped paint-specular app built successfully in28m12s under shared heavy compilation (build duration, not runtime FPS). Immutable candidate SHA359b1e509cea92b245d6ea0d64480a781b373f1b3dd1b0c0d0e9cd7752d55ea0. Feature all-target workspace Clippy passed. Actual CLI tests reject NaN strength, zero roughness and an explicit coat override in the baseline profile. The two native4K controls are PNG-byte identical to the installed3bfc equivalents: explicit roadOff/prior coat and new automatic source-road/prior coat. No unintended legacy appearance change observed in these exact controls. Stronger/sharper coat images are still being collected.

The draft full workspace test compile was deliberately stopped before execution when the final-release help/default follow-up was identified; this is not a failing unit test and no729-test pass is claimed. Only this session's guarded Rust/Cargo process ancestry was stopped; peer compilers and the owner prototype were left alone. Complete fresh tests on the final frozen release source before push/promotion. Private test-draft-cancel01.json and unfinished log retain that provenance.

## Native front/rear selection and final source freeze

All five front controls and the rear0.20/0.35/0.50 strength controls rendered successfully. Rear0.20 PNG is byte-identical to installed3bfc rear control, extending legacy parity to a second angle. Native crops show a modest, useful highlight increase along front fenders and rear bumper with0.35/0.18; choose this moderate authored setting for the enhanced player paint.0.50 increases glints further;0.12 roughness sharpens them without a convincing overall improvement and remains diagnostic. Base-mask, base roughness, glass and exposure are unchanged. This is a visual choice from controlled views, not original numerical BRDF recovery. Motion and fallback acceptance are pending. Private lacquer01/front-analysis01.json and native comparisons retain evidence.

Final source updates the enhanced paint default to0.35/0.18 and corrects the stale surface-specular help. Legacy settings remain accessible explicitly. No installed executable replaced yet. Rebuild and complete fresh full release resource tests/default+feature Clippy against this exact frozen source; the diagnostic8949 executable is used only for explicit-setting comparisons.

## Selected-setting movement and fallback

Diagnostic8949 with explicit0.20 and0.35/0.18 completed paired600tick/virtual30FPS drives, each with30unique motion frames. All four physical exit records are exactly equal excluding wall_seconds. First/last native crops inspected; enhancement is deliberately subtle in the chase view, and no new multi-car trail appears in those samples. This is a short presentation check, not all-angle/30–300FPS AA acceptance. ForcedRGBA8 selected-coat native4K capture succeeds with0BC assets,559images/547decoded through the shared uploader. Whole-frame fallback image inspected; no Android hardware claim. Private motion-identity01.json, motion-controls01.json, selected-rgba01.log and coat-moving-comparison30-01.gif retain evidence.

Fresh upstream inspection sees origin/main5004cf9/F454 with career, LeMans, weather-data and tick-paced audio additions. It is not merged into the frozen material candidate; no new core validation is attributed to those upstream changes. After the material release, docs/TEMPORAL_AA_DIAGNOSTICS.md is the concrete next audit design, not implemented functionality.

## Final runtime native parity

Final3362fd0 paint-specular app builds in23m33s under shared load, immutable SHA c1052c4cfab1584502aa88174b4ea84ba3d195b1848f12cf1d0318bb31bf421f. Actual help reports the new source-road and0.35/0.18 coat defaults. Both front and rear native4K defaults are PNG-byte identical to diagnostic8949 with explicit selected settings. Final-source full resource tests are now executing (test harness compile7m57s); no completed729-pass claim until results. Final side-view600tick default-mode smoke and diagnostic TAA comparison are running separately. Stable installed3bfc remains unchanged.

Display endpoint audit in conservative car crops: selected coat adds no white-clipped pixels in the inspected front/rear regions (front allRGB>=254:1before/1after, rear0/0). These are RGB output counts with some background, not proof of unclipped HDR/original-game radiometry.

## Accepted delivery

Final3362 source passes729workspace tests across19harness results,0failed/ignored, with absolute purchased-resource inputs and2test threads. Feature/default all-target release workspaceClippy pass. Core world/tools/formats/Cargo.lock diff against checked e0e76a6 is empty: reused F438 canonical SHA1ee8152565eb08c1048093881897999ea7a8ac0f0f0fcc92e084f841f1e77267 and24/24quick-scenario evidence applies only to those unchanged libraries. Final3362 default-source/default-coat side-view600tick smoke also passes,30unique motion frames; four physical exit records match8949 explicit selected control. Final TAA version matches physical exits too, but is diagnostic rather than the installed AA default.

After fresh exact ExecutablePath guards, atomically installed c1052c4c... into the two dedicated graphics worktree paths and C:/Dev/Reassembly/local/graphics/grid-graphics-app.exe. The ordinary launchers/Play GRID Graphics.cmd now gets automaticSourceBase and coat0.35/0.18. Files are hard links to the immutable lacquer01/grid-materials-3362fd0.exe; replace paths on future updates, never edit executable bytes in place. Prior immutable ground-aa01/grid-ground-3bfc2d1.exe is immediate rollback. Primary normal8762... and owner notec4d52... plus primary working status unchanged. Owned manifests/acceptance-final01.json/promotion-final01.json retain exact hashes and source/runtime scope. No Steam files changed.
