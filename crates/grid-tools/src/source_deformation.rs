//! Direct purchased-resource deformation construction; explicit player policy.
//! Graphical selection is an explicit independent prototype policy.
use grid_formats::{binxml, deformation, lamp_clusters, pssg};
use grid_world::{
    deformation_initialization::{self, Output},
    deformation_layout::{Bounds, Parameters},
};
use std::{collections::BTreeMap, io::Read, path::Path};
pub struct Prepared {
    pub settings: Vec<u32>,
    pub bounds: deformation::Bounds,
    pub consumers: deformation::ConsumerSettings,
    lamp_anchors: [Option<[f32; 3]>; 12],
}
fn read(path: &Path, bound: u64) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    grid_formats::game_fs::open(path)?
        .take(bound + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > bound {
        return Err("deformation source exceeds bound".into());
    }
    Ok(bytes)
}
pub fn load(root: &Path, stem: &str) -> Result<Prepared, Box<dyn std::error::Error>> {
    // Any purchased car folder (F401); the files below must parse.
    crate::car::Car::new(stem)?;
    let ned_bytes = read(
        &root.join(format!("cars/{stem}/{stem}.ned")),
        16 * 1024 * 1024,
    )?;
    let document = binxml::read(&ned_bytes)?;
    let settings = deformation::settings(&document)?;
    let consumers = deformation::consumer_settings(&document)?;
    let pssg_bytes = read(
        &root.join(format!("cars/{stem}/{stem}_highLOD.pssg")),
        256 * 1024 * 1024,
    )?;
    let tree = pssg::read_tree(&pssg_bytes)?;
    let bounds = deformation::player_lod1_bounds(&tree)?;
    // Incomplete lamp metadata must not reject an otherwise supported body.
    let lamp_anchors = lamp_clusters::lod0_anchors(&tree).unwrap_or_default();
    Ok(Prepared {
        settings,
        bounds,
        consumers,
        lamp_anchors,
    })
}

impl Prepared {
    // File-backed scalar defaults verified at the whole constructor boundary.
    // The graphical selection is an explicit prototype policy, not a factory claim.
    fn calculate(
        &self,
        descriptor: &[u32],
        settings_token: u32,
    ) -> Result<Output, grid_world::Error> {
        deformation_initialization::calculate(
            descriptor,
            &[Bounds {
                minimum: self.bounds.minimum,
                maximum: self.bounds.maximum,
            }],
            Parameters {
                margin: 0.01,
                spacing_factor: 0.025,
                spacing_growth: 1.02,
                fallback_xy: -1.,
                fallback_z: -3.,
                flag_a4b0: 1,
            },
            &self.settings,
            [0.75; 2],
            0x9a0c90,
            settings_token,
        )
    }

    /// The construction over an empty descriptor, for comparison with the original.
    pub fn construction(&self) -> Result<Output, grid_world::Error> {
        self.calculate(&vec![0; grid_world::deformation_layout::WORDS], 0)
    }
}

/// The models of one field. Cars of a model share its files and, when they
/// start from equal descriptor words, the grid built from them.
#[derive(Default)]
pub struct Field(BTreeMap<String, (Prepared, Built)>);
/// The last descriptor and the grid built from it.
type Built = Option<[Vec<u32>; 2]>;

impl Field {
    pub fn initialize(
        &mut self,
        root: &Path,
        stem: &str,
        owner: &[u32],
    ) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
        if !self.0.contains_key(stem) {
            self.0.insert(stem.to_owned(), (load(root, stem)?, None));
        }
        let (prepared, built) = self.0.get_mut(stem).unwrap();
        Ok(initialize_existing(prepared, built, owner)?)
    }
}

/// Initialize over an existing Standard owner, retaining history and descriptor
/// words which the original constructor preserves (including A480=-1).
fn initialize_existing(
    prepared: &Prepared,
    built: &mut Built,
    owner: &[u32],
) -> Result<Vec<u32>, grid_world::Error> {
    use grid_world::{Error, vehicle_publication::VEHICLE_WORDS};
    if owner.len() != VEHICLE_WORDS
        || owner[0xc7f8 / 4] != 0xd240
        || owner[0xc8a4 / 4] != 0
        || owner[0xd004 / 4] != 0
    {
        return Err(Error("unsupported source deformation owner"));
    }
    let descriptor = &owner[0x2300 / 4..0xc800 / 4];
    if built.as_ref().is_none_or(|[from, _]| from != descriptor) {
        let grid = prepared.calculate(descriptor, 0xd240)?.initialized;
        *built = Some([descriptor.to_vec(), grid]);
    }
    let mut next = owner.to_vec();
    next[0x2300 / 4..0xc800 / 4].copy_from_slice(&built.as_ref().unwrap()[1]);
    next[0xd240 / 4..0xd240 / 4 + prepared.settings.len()].copy_from_slice(&prepared.settings);
    for (at, value) in [
        (0xee40, prepared.consumers.light_cluster_threshold),
        (0xeef8, prepared.consumers.wheel_deformation_amount),
        (0xeefc, prepared.consumers.wheel_movement_level),
    ] {
        next[at / 4] = value.to_bits();
    }
    grid_world::deformation_publication::bind_initial_lamp_anchors(
        &mut next,
        &prepared.lamp_anchors,
    )?;
    // Verified outer defaults. Wheel anchors derive from the already
    // source-initialized wheel positions relative to the grid center.
    for at in [0xcd90, 0xcd94, 0xcd98, 0xcd9c] {
        next[at / 4] = 0.1f32.to_bits();
    }
    for i in 0..4 {
        for a in 0..4 {
            let value = if a == 3 {
                0.
            } else {
                f32::from_bits(next[(0x1990 + i * 0x150) / 4 + a])
                    - f32::from_bits(next[0x1630 / 4 + a])
            };
            next[(0xcda0 + i * 16) / 4 + a] = value.to_bits();
        }
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cars of a field get the grid a car on its own gets, from equal and from
    /// different descriptor words, and with another model in between.
    #[test]
    #[ignore = "requires purchased GRID sources"]
    fn a_field_shares_only_equal_grids() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let runtime = crate::source_vehicle::Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let first = runtime.state.car.owner.vehicle.clone();
        // A480 is history the constructor keeps.
        let mut other = first.clone();
        other[(0x2300 + 0xa480) / 4] ^= 1;
        let mut field = Field::default();
        let mut results = Vec::new();
        for (stem, owner) in [
            ("lac", &first),
            ("lac", &first),
            ("lac", &other),
            ("bmw", &other),
            ("lac", &first),
        ] {
            let shared = field.initialize(root, stem, owner).unwrap();
            let alone = Field::default().initialize(root, stem, owner).unwrap();
            assert!(shared == alone, "{stem}");
            results.push(shared);
        }
        assert!(results[0] == results[1] && results[0] == results[4]);
        assert!(results[0] != results[2] && results[2] != results[3]);
    }
}
