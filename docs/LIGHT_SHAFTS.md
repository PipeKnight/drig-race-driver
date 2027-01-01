# Light shafts: the god-ray cards (row 107)

Status: 2026-11-03, Claude Code (session fervent-napier). Owner's report (2026-11-02, Washington,
screenshots 29-32, 35): long black "drops" in the air. F699 found these are the `god_rays*.fx`
cards and stopped drawing them; the owner then asked whether they really are light shafts. This
ports their shader.

## The cards

- `objects.pssg` shader instances of `god_rays.fx` (7 tracks) and `god_rays_single_sided.fx`
  (4 tracks), on cards such as Washington's `godray_tree`, under trees.
- Each instance saves `GodColour`, `GodStrength`, `GodDensity`, `DustSpeedX/Y`,
  `distanceStartFadeOut`, `distanceEndFadeOut`, `smoke_scale` (and `LightColour`, `UV1Offset`,
  `rotation_axis_*`, which the programs below do not read). The texture is `godrays4.tga`.
- `lighting.xml` saves `lightShaft_colour`, `lightShaft_strength`, `lightShaft_density`
  (Washington: white, 1.42, 3.0).

## The original's programs [V static]

Programs `god_rays*.object_light_shafts.cg.vp` (both groups identical) and
`object_light_shafts.cg.fp_light_shafts` (private: `local/r41/` in the fervent-napier worktree).

Vertex program:
- `fade = 1 - smoothstep` of the card origin's view depth from `distanceStartFadeOut` to
  `distanceEndFadeOut`;
- alpha `fade * |dot(world normal, normalize(P - eye))| * vertex alpha`: a card seen edge-on
  vanishes;
- dust UV = UV1 + `(timer + origin.x * origin.z / 11) * DustSpeed`.

Pixel program, with `shape` the texture at UV0, `dust` at the dust UV, `S = strength * GodStrength`
and `D = density * GodDensity` (the `trackLightShaft*` uniforms, named after lighting.xml's keys [I]):
- colour `(1 + 0.3 dust.g) * backlightSunColour * GodColour * trackLightShaftColour`;
- `m = lerp(shape.a, dust.g, S shape.a / 2)`;
- `body = lerp(m, smoke.b, S m)`, with smoke the texture at `smoke_scale * (uv0.x, dust.x)`;
- alpha `body * D * vertex alpha * saturate(z/w / 2)`;
- blend SRC_ALPHA / ONE_MINUS_SRC_ALPHA.

So the texture gives only the shape and the moving dust. The colour is the sun's colour: warm
and bright on Washington (`backlight_suncolour` 2.07 1.54 0.79), and the cards are translucent.
In the original they are sunlight falling through the trees, not dark shapes.

## Port

`crates/grid-app/src/light_shafts.rs` and `light_shafts.wgsl`. `append_objects` keeps the cards
as object parts with UV1 and vertex colour; a PostStartup system swaps their material for the
light-shaft one (alpha-blended, unlit, no depth write, two-sided for `god_rays.fx`). The float
audit skips them: they hang in the air by design.

The shader reads each draw's world origin from Bevy's mesh instance. That origin sets the dust
phase and the camera-space fade for the whole card. Thus two cards sharing a material can have
different dust phases, and a card does not fade according to each pixel's distance to the eye.
Material attachment precedes static batching, so the batcher cannot bake away these instance origins.

### Blending

The original blends on display values. `display_blend.wgsl` (`grid::display_blend`) holds the shared
functions for a linear target: `display_blend(rgb, alpha, dark)` is the premultiplied line that is
exact over the display values `dark` and `bright`; the shafts use 0.15 and 0.8, since the line is
too dark in between (up to 17 of 255 with 0.1 and 0.9). One share of the background for all three colours
leaves a white sky white behind a yellow shaft. Each colour therefore has its own share
(`display_layer`, dual-source blending) where the graphics device can; others keep the one share
(`GRID_SHAFT_BLEND=shared` for review). Garages and race tracks blend alike;
`GRID_SHAFT_BLEND=linear` blends a race's shafts in linear light, as before.

The original's frame has 8 bits, so each colour ends at one before it is blended. The sun of a
race track goes up to 3 (Haruna: 2.96, 2.09, 1.02): its shafts are white or pale yellow, not
orange. The garages' colours stay near or below one.

### Denser rays for the enhanced look

The owner likes the thick rays a race had before row 815 (San Francisco: "like smog"). They came from
the linear blend and a colour above one, which also burnt Milan out and made a yellow cloud of
Haruna's mist. The enhanced look can therefore draw a card as `n` layers of the same haze,
`1 - (1 - alpha)^n` with `n = 1 + 4.5 x density`: 0 is the original, 1 about as bright as the old
blend, and never beyond the shaft's own colour. The card's texture decides [AUTHORED]: `godrays*.tga`
(every track but Haruna) are rays and take the density, `godfog3.tga` and `godwater.tga` (Haruna)
are mist and spray and have a density of their own. Capped at one the sun's light is paler
than the old look, which was orange. A tint from 0 to 1 brings that hue back: the uncapped colour taken
as linear light and scaled until its strongest colour is as bright as before, so it cannot burn out.

The owner chose density 0.25 with the warm hue as the enhanced look's default on 31 December 2026.
"Light shafts" in PC Settings > Graphics offers Original (density and tint 0), 1/4, 1/2 and 1, all
three with tint 1 (`[video] light_shafts`, `--light-shafts`; [SETTINGS.md](SETTINGS.md)), and changes
the running race at once. "Mist and spray" beside it (`[video] mist`, `--mist`) gives Haruna's cards
the same four values without the tint; its default is Original. Garages and the Base look keep the
original's rays and mist. `GRID_SHAFT_DENSITY`, `GRID_MIST_DENSITY` and
`GRID_SHAFT_TINT` override all of it for review.

`GodColour` is one number in the pixel program (`c16.x`); the files save three. Every card of the
game saves white, so the port's per-colour product gives the same.

AUTHORED:
- `timer` is seconds; the near-plane fade assumes a 0.5 m near plane;
- with `GRID_SHAFT_BLEND=linear` the colour is used as linear HDR before the port's tone mapping;
- the texture's green and blue are re-encoded from the sRGB upload.

### What the haze lies over

[V] The saved material groups say which draws are sorted by distance (`instancesRequireSorting` in
`shaderpack.pssg`). Sorted: `god_rays*`, `glass_simple*`, `carglass`, `car_light_glass`,
`interior_windscreen`, `object_laser` and every `pfx_*` (smoke, dust, sparks, flames). Not sorted, so
in the queue before them ([TYRE_SMOKE_RESEARCH.md](TYRE_SMOKE_RESEARCH.md)): `decal`, `decal_reflective`,
`decal_catseyes`, `skidmarks`, `water`, `ground_cover_foliage_billboard` and all solid or cut-out
things. The haze therefore lies over all paint, marks, water and grass.

Bevy sorts every blended mesh by the distance of one point, its centre. A long road decal whose centre
was nearer than a shaft's came after the shaft and stood out through the haze. The port now
puts the layers of the ground first (`mesh_stream::GroundLayer`): decals, tyre marks, water, blended
grass, and then everything else by distance. For what lies on an opaque surface this is exact, because
whatever passes the depth test there is in front of it. Blended grass writes no depth, so a blade in
front of a shaft gets its haze too [difference]. `GRID_GROUND_FIRST=0` restores the order by distance,
`GRID_GROUND_FIRST=road` only the grass's.

Cut-out things (leaves, fences, spectators) write depth and always were right.

## What they look like (owner's question)

The original's own arithmetic makes them faint: with the card texture's colour black where its
alpha is set (the plain-object render showed it black), `body` peaks near 0.2, and the alpha is
`body * 2.1 * vertex alpha * facing * 0.5`, at most about 0.2. So in the original they are a
thin, warm, translucent haze in the sun's colour, mostly seen against the trees they sit under.
On the baseline preset the port draws no trees (`source_trees` is enhanced only), so the cards
stand in open air and read even fainter against the sky.

No capture of the running original was made (the original is not launched); "the original's
look" here is its shader applied to its data.

Crops of the owner's Washington spot (camera 703, 8.2, 858 looking at 729, 6.6, 858.9; private
`local/r41/crops/` in the fervent-napier worktree): `shafts-before.png` (black spindles,
a8cef46b9294's plain-object draw), `shafts-after.png` (this port) and
`shafts-after-stretched.png` (the same, contrast stretched 165..200 to show the warm streaks).
