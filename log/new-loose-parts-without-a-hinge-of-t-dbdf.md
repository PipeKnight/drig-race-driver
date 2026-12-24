Fnew-loose-parts-without-a-hinge-of-t-dbdf Loose parts without a hinge of their own stay on their car (2026-12-24, Claude Code).
- Found by watching the loose parts of row 27 (F1751) in motion: every hinged part of all 44 cars came loose at
  race speed (Donington, AI drivers), and each tick its turn and its shift against its place on the car were
  written down.
- Observation: most parts hold within a few centimetres. The front wings of je4 and sal, the rear doors of bos, the
  rear wings of r10 and exhausts of 390, ccx, c5r, gtr, esp, bmw did not, also when nothing else was loose: shifts
  of 1 to 7 m, 31 m for the exhausts of 390, or whirling. All of them have their node 3.4 to 18 half diagonals
  away from the part, at the model's origin.
- Cause [I]: 9DB0E0 passes case 0 (the node's origin) to 9AA960 for them too, so the inputs are the original's; a
  light part on an arm of ten times its size is more than the solver's passes hold. Whether the original shows the
  same is not recorded.
- Fix (AUTHORED): beyond three half diagonals the joint sits at the part's own point nearest the node
  (`loose_hinge::Pivot::place`). 19 parts of ten cars; every other part keeps the original's place.
- Second fault: the exhausts of a car come loose together and their boxes overlap, so they turned each other round
  in place (tch, bmw). Two loose parts of one car no longer make contacts with each other (AUTHORED,
  `PropWorld::exclusion`); the original lets them collide.
- Result, all 44 cars, every hinged part loose at race speed, two cars each for 36 s: wings, doors, bumpers, bonnets
  and boots hold on every car (worst wing 0.28 m from its place, 2.4 m before). Three exhausts still misbehave for
  moments: row new-three-exhausts-still-jump-on-the-daac.
- The four races of `tools/identity.tsv` give the same output with and without the change (same source otherwise,
  compared on Linux), so no hash changes.
