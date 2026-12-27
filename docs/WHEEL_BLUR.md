# How the original blurs a turning wheel

Row 849, log [F1933](../log/F1933.md). Read from the original's program and shader pack and seen in its pictures, 26 December 2026.

## The rule [D]

The race's motion blur (`SwigMotionBlur` of `postprocess/type2.xml`, [ORIGINAL_POSTPROCESS](ORIGINAL_POSTPROCESS.md)) reads the picture `VelocityDepth`, which a pass of its own draws before the scene. The vertex program for cars there is `car.car_basic_vertex.cg.vp_velocityDepth`:

1. The point's place now: the vertex on its joint (`PSSGPaletteMatricies`).
2. That place in the frame of the draw's node (`PSSGWorldToLocalMatrix`).
3. The earlier place: `prevModel`, then `prevViewProj`.
4. The difference of the two on the screen, times the scale 0.05 of the picture's size, cut to length 1.

`prevModel` comes from 0x745340. A skinned draw (`MATRIXPALETTERENDERINSTANCE`) takes its joint (+0x24, set by the joint's loader 0xBBC200), any other draw its node (+0x38). The node's extension `VELOCITYNODEEXTENSION` (0x8F5DA0) holds the last matrix (+0x50), renewed at most once per frame (0x8F5E30). A node without the extension answers its present matrix, so it does not move by itself. Every draw of a car model belongs to one joint ([STATIC_VIEWER](STATIC_VIEWER.md)), so rim and tyre bring the wheel's own last matrix: **the spin is in the blur**, for the player, the opponents and a wheel that has left its car.

The blur itself takes five samples along the vector, two to each side at 2/9 and 4/9 of `motionBlurLength` (13 pixels). It has no direction, and it is as long for a slow way as for a fast one once the vector is cut.

0x745440 walks each `VehicleNode` and gives every node below it an extension with the flag +0x94, which 0x7425A0 answers as `motionPartition`: 1 for cars, 0 for the world. `skipVelocityDepth` marks draws that stay out of the pass; in the car code only the ghost car sets it (0xA17200).

## What the frame rate does to it

The vector is the straight way between two poses of the wheel. A turn by `a` between two frames puts it `a / 2` off the rotation.

- **The original in the pictures [V].** The research copy ran without vertical sync. The 911 at 150 km/h: the spokes and the tyre's lettering are smeared along the rotation, the ring and the hub are sharp. The turn per frame was therefore small. The frame rate itself was not recorded [O].
- **60 frames per second [I].** The wheel turns by about 110 degrees from frame to frame, the way cuts the ring at 55 degrees and smears the whole wheel. DRIG showed exactly that; with the blur off, ring, hub and spokes were all sharp. The original should do the same at 60, as the calculation is the same. No picture of it at 60 has been taken.

## No blurred rims [D]

The original has no second rim for high speed. The files of all 44 cars hold no texture, node or material whose name speaks of blur or spin, and the program has no such name either. A wheel is the same model at every speed; only the detail level changes, with the distance. DRIG does the same.

## Port

Bevy's motion vectors follow the same rule, each mesh's own last transform, so DRIG had the original's dependence on the frame rate. The intended look must not depend on the machine (F320). `crates/grid-app/src/car_motion.rs` keeps the last place of every wheel part (rim, tyre, disc, caliper; player and opponents; every detail level; on the car or lost) and turns it back by its real step, at most 20 degrees. AUTHORED: at that angle the longest blur crosses the ring by one pixel. Below it, that is at low speed or a high frame rate, the original's vector is unchanged.

- The renderer keeps every mesh's matrix in a buffer and copies the old entry to the last frame's buffer before it writes the new one. A system in the render world bounds the wheels' entries just before that copy. `PreviousGlobalTransform` is not read when the GPU builds the mesh data, which is the desktop path: a first version that wrote it passed its tests and changed nothing in the picture.
- With TAA, DLAA or MetalFX Temporal the same vectors find a point's history. The original has nothing like it, so these views keep the real vectors, and the smear stays there (row 846).
- Without a view that draws motion vectors nothing is collected: the phone pays nothing, its cars are not blurred at all.
- The hub is the middle of the part's bounding box, so the same rule fits every car and every part; a caliper does not spin and is left alone.
- `GRID_WHEEL_BLUR=spin` brings the whole turn back for comparisons, a number sets the angle.

## Seen [V]

Le Mans at about 150 km/h, 60 frames per second, the same place, hour and camera as the original's shots: the 911 rear left and front left and the dbr rear left. Before: ring, hub and spokes smeared together. After: ring and hub sharp, the spokes and the tyre's lettering blurred along the rotation, as in the original. A patch of the bodywork beside the wheel is equal to the pixel.

**Open.** The original's ring looks a little brighter (row 847). A lost wheel follows the same rule, but no picture of one was taken (row 848).
