//! Independent visual displacement policy over the verified source grid.
//! No original graphical shader, detached-part or renderer equivalence claim.
use grid_world::{
    Error,
    deformation_grid::{Grid, Location},
    vehicle_publication::VEHICLE_WORDS,
};
pub struct Field {
    dimensions: [usize; 3],
    spacing: f32,
    minimum: [f32; 4],
    current: Vec<[f32; 4]>,
    rest: Vec<[f32; 4]>,
    active: bool,
    /// [`Self::layout`], once it was asked for: every part of a car does.
    layout: std::sync::OnceLock<Vec<u32>>,
}
/// Points located in one car's deformation layout ([`Field::probes`]).
pub struct Probes {
    layout: Vec<u32>,
    located: Vec<(Location, [f32; 4])>,
}
/// `points` moved by the car's current lattice, as 0x9A39D0 moves them; `None`
/// while the lattice is at rest (body +0xC7AD clear) or not usable.
pub fn moved<const N: usize>(owner: &[u32], points: [[f32; 4]; N]) -> Option<[[f32; 4]; N]> {
    let mut out = points;
    move_points(owner, &mut out)?;
    Some(out)
}

/// [`moved`] in place; the points stay when it is `None`.
pub fn move_points(owner: &[u32], points: &mut [[f32; 4]]) -> Option<()> {
    if owner.get(0xc7ac / 4)? >> 8 & 255 == 0 {
        return None;
    }
    if owner.len() != VEHICLE_WORDS || owner[0xc7ac / 4] >> 8 & 255 > 1 {
        return None;
    }
    let f = |at: usize| f32::from_bits(owner[at / 4]);
    let grid = Grid {
        dimensions: std::array::from_fn(|i| owner[0xc714 / 4 + i] as usize),
        spacing: f(0xc720),
        minimum: std::array::from_fn(|i| f(0xc730 + i * 4)),
        positions: &[],
    };
    let node = |i: usize| std::array::from_fn(|a| f(0x4880 + i * 80 + a * 4));
    let out: Vec<[f32; 4]> =
        points.iter().map(|p| grid.sample_nodes(*p, node).ok()).collect::<Option<_>>()?;
    points.copy_from_slice(&out);
    Some(())
}
impl Field {
    pub fn read(owner: &[u32]) -> Result<Self, Error> {
        if owner.len() != VEHICLE_WORDS || owner[0xc7ac / 4] >> 8 & 255 > 1 {
            return Err(Error("invalid visual deformation owner"));
        }
        let dimensions: [usize; 3] = std::array::from_fn(|i| owner[0xc714 / 4 + i] as usize);
        if dimensions.iter().any(|d| !(2..=16).contains(d))
            || dimensions.iter().product::<usize>() > 400
        {
            return Err(Error("invalid visual deformation dimensions"));
        }
        let count = dimensions.iter().product::<usize>();
        let f = |at| f32::from_bits(owner[at / 4]);
        let out = Self {
            dimensions,
            spacing: f(0xc720),
            minimum: std::array::from_fn(|i| f(0xc730 + i * 4)),
            current: (0..count)
                .map(|i| std::array::from_fn(|a| f(0x4880 + i * 80 + a * 4)))
                .collect(),
            rest: (0..count)
                .map(|i| std::array::from_fn(|a| f(0x4890 + i * 80 + a * 4)))
                .collect(),
            active: owner[0xc7ac / 4] >> 8 & 255 != 0,
            layout: Default::default(),
        };
        out.grid(false).prepare()?;
        out.grid(true).prepare()?;
        Ok(out)
    }
    /// What [`Self::current`] of [`Self::read`] gives, for a caller that needs
    /// nothing else: it fails in the same cases, but checks the rest lattice
    /// where it lies instead of copying it (row 818).
    pub fn read_current(owner: &[u32]) -> Result<(Vec<[f32; 4]>, bool), Error> {
        if owner.len() != VEHICLE_WORDS || owner[0xc7ac / 4] >> 8 & 255 > 1 {
            return Err(Error("invalid visual deformation owner"));
        }
        let dimensions: [usize; 3] = std::array::from_fn(|i| owner[0xc714 / 4 + i] as usize);
        if dimensions.iter().any(|d| !(2..=16).contains(d)) || dimensions.iter().product::<usize>() > 400 {
            return Err(Error("invalid visual deformation dimensions"));
        }
        let f = |at: usize| f32::from_bits(owner[at / 4]);
        let nodes = &owner[0x4880 / 4..].as_chunks::<20>().0[..dimensions.iter().product()];
        // Without an early end: every node is finite in every normal frame.
        let bad = nodes.iter().fold(false, |bad, node| {
            node[..8].iter().fold(bad, |bad, word| bad | (word & 0x7f80_0000 == 0x7f80_0000))
        });
        if bad || !f(0xc720).is_finite() || f(0xc720) <= 0. || (0..4).any(|i| !f(0xc730 + i * 4).is_finite()) {
            return Err(Error("invalid deformation grid input"));
        }
        let current = nodes.iter().map(|node| std::array::from_fn(|a| f32::from_bits(node[a]))).collect();
        Ok((current, owner[0xc7ac / 4] >> 8 & 255 != 0))
    }
    fn grid(&self, rest: bool) -> Grid<'_> {
        Grid {
            dimensions: self.dimensions,
            spacing: self.spacing,
            minimum: self.minimum,
            positions: if rest { &self.rest } else { &self.current },
        }
    }
    /// The moved lattice nodes and the activity flag: the part of the field a
    /// replay records (the layout and rest lattice are fixed per car).
    pub fn current(&self) -> (&[[f32; 4]], bool) {
        (&self.current, self.active)
    }
    /// This car's field with a recorded lattice; the node count must match.
    pub fn with_current(&self, current: &[[f32; 4]], active: bool) -> Result<Self, Error> {
        if current.len() != self.current.len() || current.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Error("recorded deformation lattice does not fit"));
        }
        let out = Self {
            dimensions: self.dimensions,
            spacing: self.spacing,
            minimum: self.minimum,
            current: current.to_vec(),
            rest: self.rest.clone(),
            active,
            layout: self.layout.clone(),
        };
        out.grid(false).prepare()?;
        Ok(out)
    }
    /// Complete cache key includes consumed current/rest nodes and layout only.
    pub fn key(&self) -> Vec<u32> {
        self.dimensions
            .into_iter()
            .map(|d| d as u32)
            .chain([self.spacing.to_bits(), u32::from(self.active)])
            .chain(self.minimum.map(f32::to_bits))
            .chain(
                self.current
                    .iter()
                    .chain(&self.rest)
                    .flatten()
                    .map(|v| v.to_bits()),
            )
            .collect()
    }
    /// Whether `owner` holds the field whose [`Self::key`] is `key`. The key
    /// holds every value `read` validates, so then `read` would succeed with
    /// that same key: a caller that keeps the key of its last successful read
    /// skips the read (two lattice copies, two validations) while the car's
    /// body is unchanged, which is most frames.
    pub fn unchanged(owner: &[u32], key: &[u32]) -> bool {
        if owner.len() != VEHICLE_WORDS || owner[0xc7ac / 4] >> 8 & 255 > 1 || key.len() < 9 {
            return false;
        }
        let count: usize = key[..3].iter().map(|&d| d as usize).product();
        let word = |at: usize| owner[at / 4];
        key.len() == 9 + 8 * count
            && (0..3).all(|i| word(0xc714 + i * 4) == key[i])
            && word(0xc720) == key[3]
            && u32::from(word(0xc7ac) >> 8 & 255 != 0) == key[4]
            && (0..4).all(|i| word(0xc730 + i * 4) == key[5 + i])
            && {
                // Without an early end: the bodies are unchanged in most frames.
                let (current, rest) = key[9..].split_at(4 * count);
                let nodes = owner[0x4880 / 4..].as_chunks::<20>().0.iter().take(count);
                nodes.len() == count
                    && nodes.zip(current.as_chunks::<4>().0.iter().zip(rest.as_chunks::<4>().0)).fold(0, |differ, (node, (c, r))| {
                        differ
                            | (node[0] ^ c[0]) | (node[1] ^ c[1]) | (node[2] ^ c[2]) | (node[3] ^ c[3])
                            | (node[4] ^ r[0]) | (node[5] ^ r[1]) | (node[6] ^ r[2]) | (node[7] ^ r[3])
                    }) == 0
            }
    }
    /// The words that set where points sample and what the rest lattice
    /// gives there: the layout and the rest nodes, fixed per car.
    fn layout(&self) -> &[u32] {
        self.layout.get_or_init(|| {
            self.dimensions
                .into_iter()
                .map(|d| d as u32)
                .chain([self.spacing.to_bits()])
                .chain(self.minimum.map(f32::to_bits))
                .chain(self.rest.iter().flatten().map(|v| v.to_bits()))
                .collect()
        })
    }
    /// The part of [`Self::displacements`] of `points` that the layout and
    /// the rest lattice set (where each point samples and its rest sample),
    /// for every field of the same car ([`Self::displacements_at`]). Fails
    /// where `displacements` would for a point, whatever the current nodes.
    pub fn probes(&self, points: &[[f32; 4]]) -> Result<Probes, Error> {
        if points.len() > 1_000_000 || points.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Error("invalid visual deformation queries"));
        }
        let rest_grid = self.grid(true);
        let rest = rest_grid.prepare()?;
        let located = points
            .iter()
            .map(|&p| {
                let at = rest.locate(p)?;
                Ok((at, rest.sample_at(&at)?))
            })
            .collect::<Result<_, Error>>()?;
        Ok(Probes { layout: self.layout().to_vec(), located })
    }
    /// Whether `probes` were made for this field's layout and rest lattice.
    pub fn fits(&self, probes: &Probes) -> bool {
        probes.layout == self.layout()
    }
    /// [`Self::displacements`] of the points `probes` were made for, with
    /// the same bits: only the current lattice is sampled.
    pub fn displacements_at(&self, probes: &Probes) -> Result<Vec<[f32; 3]>, Error> {
        if !self.fits(probes) {
            return Err(Error("deformation probes of another layout"));
        }
        if !self.active {
            return Ok(vec![[0.; 3]; probes.located.len()]);
        }
        // Every way to make a field prepares its lattice.
        let current_grid = self.grid(false);
        let current = current_grid.prepared();
        let mut out = vec![[0.; 3]; probes.located.len()];
        let mut finite = true;
        for (delta, (at, b)) in out.iter_mut().zip(&probes.located) {
            let a = current.sample_at(at)?;
            *delta = std::array::from_fn(|i| a[i] - b[i]);
            finite &= delta.iter().fold(true, |ok, v| ok & v.is_finite());
        }
        if finite { Ok(out) } else { Err(Error("nonfinite visual deformation displacement")) }
    }
    /// Delta relative to the pristine source lattice avoids baseline rounding
    /// shifts and cumulative mesh drift. XYZ are the chosen visual policy.
    pub fn displacements(&self, points: &[[f32; 4]]) -> Result<Vec<[f32; 3]>, Error> {
        if points.len() > 1_000_000 || points.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Error("invalid visual deformation queries"));
        }
        if !self.active {
            return Ok(vec![[0.; 3]; points.len()]);
        }
        let current_grid = self.grid(false);
        let rest_grid = self.grid(true);
        let current = current_grid.prepare()?;
        let rest = rest_grid.prepare()?;
        points
            .iter()
            .map(|&p| {
                let a = current.sample(p)?;
                let b = rest.sample(p)?;
                let delta = std::array::from_fn(|i| a[i] - b[i]);
                if delta.iter().any(|v| !v.is_finite()) {
                    Err(Error("nonfinite visual deformation displacement"))
                } else {
                    Ok(delta)
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {

    use grid_math::SimMath;
    use super::*;

    fn owner() -> Vec<u32> {
        let mut owner = vec![0u32; VEHICLE_WORDS];
        for (i, d) in [2u32, 3, 2].into_iter().enumerate() {
            owner[0xc714 / 4 + i] = d;
        }
        owner[0xc720 / 4] = 0.5f32.to_bits();
        owner[0xc7ac / 4] = 1 << 8;
        for i in 0..12 {
            for a in 0..4 {
                owner[(0x4880 + i * 80) / 4 + a] = (i as f32 + a as f32 * 0.25).to_bits();
                owner[(0x4890 + i * 80) / 4 + a] = (i as f32 - a as f32).to_bits();
            }
        }
        owner
    }

    #[test]
    fn a_dented_lattice_moves_points_and_a_rested_one_does_not() {
        let mut owner = owner();
        // Nodes on their regular grid, the far Z layer pushed in by 0.1 m.
        for i in 0..12usize {
            let node = [i % 2, i / 2 % 3, i / 6].map(|n| n as f32 * 0.5);
            let z = if i / 6 == 1 { node[2] - 0.1 } else { node[2] };
            for (a, v) in [node[0], node[1], z, 1.].into_iter().enumerate() {
                owner[(0x4880 + i * 80) / 4 + a] = v.to_bits();
            }
        }
        let points = [[0.25, 0.1, 0.8, 1.], [0.25, 0.1, -0.3, 1.]];
        let out = moved(&owner, points).unwrap();
        // Beyond the lattice a point takes the nearest cell's displacement.
        assert!((out[0][2] - 0.7).abs() < 1e-3, "{out:?}");
        assert!((out[1][2] + 0.3).abs() < 1e-3, "{out:?}");
        owner[0xc7ac / 4] = 0;
        assert!(moved(&owner, points).is_none());
    }

    #[test]
    fn probed_displacements_have_the_bits_of_sampled_ones() {
        let mut owner = owner();
        let points: Vec<[f32; 4]> = (0..40)
            .map(|i| {
                let f = i as f32;
                [f * 0.07 - 0.9, (f * 0.37).sim_sin() * 2., f * 0.031, 1.]
            })
            .collect();
        let probes = Field::read(&owner).unwrap().probes(&points).unwrap();
        for step in 0..6 {
            for i in 0..12 {
                owner[(0x4880 + i * 80) / 4 + step % 3] ^= (step * 7 + i) as u32 & 0xff;
            }
            owner[0xc7ac / 4] = u32::from(step != 4) << 8;
            let field = Field::read(&owner).unwrap();
            assert!(field.fits(&probes));
            let bits = |d: Vec<[f32; 3]>| d.iter().map(|v| v.map(f32::to_bits)).collect::<Vec<_>>();
            assert_eq!(
                bits(field.displacements_at(&probes).unwrap()),
                bits(field.displacements(&points).unwrap())
            );
            // Moving points reads the car's words without copying the field.
            let mut moved = points.clone();
            assert_eq!(move_points(&owner, &mut moved).is_some(), step != 4);
            let grid = field.grid(false);
            for (m, p) in moved.iter().zip(&points).filter(|_| step != 4) {
                assert_eq!(m.map(f32::to_bits), grid.sample(*p).unwrap().map(f32::to_bits));
            }
        }
        // Another rest lattice is another layout.
        owner[0x4890 / 4] ^= 1;
        assert!(!Field::read(&owner).unwrap().fits(&probes));
        assert!(Field::read(&owner).unwrap().displacements_at(&probes).is_err());
    }

    #[test]
    fn read_current_is_the_current_part_of_read() {
        let mut owner = owner();
        let bits = |r: Result<(Vec<[f32; 4]>, bool), Error>| {
            r.ok().map(|(nodes, active)| (nodes.into_iter().map(|n| n.map(f32::to_bits)).collect::<Vec<_>>(), active))
        };
        let both = |owner: &[u32]| {
            let read = Field::read(owner).map(|field| {
                let (nodes, active) = field.current();
                (nodes.to_vec(), active)
            });
            (bits(read), bits(Field::read_current(owner)))
        };
        let (mut fine, mut refused) = (0, 0);
        let count = both(&owner).0.unwrap().0.len();
        let layout = (0xc714..0xc740).step_by(4).chain([0xc7ac]);
        let nodes = (0x4880..0x4880 + count * 80 + 80).step_by(4);
        for at in layout.chain(nodes) {
            let saved = owner[at / 4];
            let values = [0, 1, 1 << 8, 2 << 8, 17, 0x8000_0000, 1.5f32.to_bits(), (-1f32).to_bits()];
            for value in values.into_iter().chain([f32::INFINITY.to_bits(), f32::NAN.to_bits(), 0xff80_0001]) {
                owner[at / 4] = value;
                let (read, current) = both(&owner);
                assert_eq!(read, current, "word {at:x} = {value:x}");
                *if read.is_some() { &mut fine } else { &mut refused } += 1;
            }
            owner[at / 4] = saved;
        }
        assert!(fine > 1000 && refused > 250, "{fine} {refused}");
        assert!(Field::read_current(&owner[1..]).is_err());
    }
    #[test]
    fn unchanged_matches_read_key() {
        let mut owner = owner();
        let key = Field::read(&owner).unwrap().key();
        assert!(Field::unchanged(&owner, &key));
        // Every word the key covers changes the answer, as it changes the key.
        let words = [0xc714, 0xc718, 0xc71c, 0xc720, 0xc730, 0xc73c, 0x4880, 0x4890 + 11 * 80 + 12];
        for at in words {
            let saved = owner[at / 4];
            owner[at / 4] ^= 1;
            let changed = Field::read(&owner).map(|f| f.key());
            assert!(!Field::unchanged(&owner, &key), "word {at:#x}");
            assert_ne!(changed.ok().as_ref(), Some(&key));
            owner[at / 4] = saved;
        }
        // So does each word of each node, and only their first eight.
        for word in 0..key[..3].iter().product::<u32>() as usize * 20 {
            owner[0x4880 / 4 + word] ^= 1 << (word % 23);
            assert_eq!(Field::unchanged(&owner, &key), word % 20 >= 8, "word {word}");
            owner[0x4880 / 4 + word] ^= 1 << (word % 23);
        }
        // An activity byte `read` refuses is never unchanged.
        owner[0xc7ac / 4] = 2 << 8;
        assert!(Field::read(&owner).is_err());
        assert!(!Field::unchanged(&owner, &key));
        owner[0xc7ac / 4] = 0;
        assert_eq!(
            Field::unchanged(&owner, &key),
            Field::read(&owner).unwrap().key() == key
        );
        // A word outside the field does not.
        let mut other = self::owner();
        other[0x4880 / 4 + 8] ^= 1;
        assert!(Field::unchanged(&other, &key));
        assert!(Field::read(&other).unwrap().key() == key);
    }
}
