//! Whole selected A03220 after collision/wheel rebuilding, with an owned empty
//! graphical part collection and bounded light/wheel presentation records.
use crate::{
    Error, deformation_grid,
    spawn::reference_seed,
    vehicle_publication::{self, State, VEHICLE_WORDS},
};
const LAMP_CLUSTERS: usize = 12;

fn lamp_record(cluster: usize) -> usize {
    0xcc10 + cluster * 32
}

/// Bind source LOD0 centres before the first physical publication. A carried
/// owner with any existing cluster states keeps its records.
pub fn bind_initial_lamp_anchors(
    owner: &mut [u32],
    anchors: &[Option<[f32; 3]>; LAMP_CLUSTERS],
) -> Result<(), Error> {
    if owner.len() != VEHICLE_WORDS
        || anchors
            .iter()
            .flatten()
            .flatten()
            .any(|v| !v.is_finite() || v.abs() > 1000.)
    {
        return Err(Error("invalid source light cluster anchors"));
    }
    if (0..LAMP_CLUSTERS).any(|cluster| owner[lamp_record(cluster) / 4] != 0) {
        return Ok(());
    }
    for (cluster, anchor) in anchors.iter().enumerate() {
        let Some(anchor) = anchor else { continue };
        let at = lamp_record(cluster) / 4;
        owner[at] = 1;
        owner[at + 4..at + 7].copy_from_slice(&anchor.map(f32::to_bits));
        owner[at + 7] = 0;
    }
    Ok(())
}

/// The last committed source damage state, before selecting a render LOD.
pub fn lamp_cluster_smashed(owner: &[u32], cluster: u8) -> Option<bool> {
    let cluster = usize::from(cluster);
    if owner.len() != VEHICLE_WORDS || cluster >= LAMP_CLUSTERS {
        return None;
    }
    match owner[lamp_record(cluster) / 4] {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

fn f(b: &[u32], at: usize) -> f32 {
    f32::from_bits(b[at / 4])
}
fn byte(b: &[u32], at: usize) -> u8 {
    (b[at / 4] >> (at % 4 * 8)) as u8
}
fn put_byte(b: &mut [u32], at: usize, v: u8) {
    let shift = at % 4 * 8;
    b[at / 4] = (b[at / 4] & !(255 << shift)) | (u32::from(v) << shift);
}
fn vector(b: &[u32], at: usize) -> [f32; 4] {
    std::array::from_fn(|i| f(b, at + i * 4))
}
fn squared(a: [f32; 4], b: [f32; 4]) -> f32 {
    let d: [f32; 3] = std::array::from_fn(|i| a[i] - b[i]);
    (d[1] * d[1] + d[0] * d[0]) + d[2] * d[2]
}
/// 0xA032B2..0xA032F5, on every publication while the car's mode +C7A0 is 1.
/// Only a body impact above `terminalDamageSpeed` sets it (0xA06050,
/// `contact_preparation`), and only a repair or a restart clears it. The engine
/// temperature goes to 1, the turbo level too on a car with a turbo (+104D),
/// and 0x9E64E0(5, 0) takes the car out of the race: status +444 = 5 whatever
/// it was before, behind the gates +442 and 0xA14E40 (car +B13 and +B14). The
/// wheel statuses 3 and 4 only replace 7, so they cannot undo it.
fn wreck(b: &mut [u32]) {
    b[0xcdfc / 4] = 1f32.to_bits();
    if byte(b, 0x104d) != 0 {
        b[0xcdf4 / 4] = 1f32.to_bits();
    }
    if byte(b, 0xd232) != 0 && byte(b, 0xb13) != 0 && byte(b, 0xb14) != 0 && b[0xd234 / 4] != 5 {
        b[0xd234 / 4] = 5;
        put_byte(b, 0xd238, 0);
    }
}
pub fn calculate(input: &State, delta: f32) -> Result<State, Error> {
    calculate_owned(input.clone(), delta)
}

/// [`calculate`] on a state the caller gives up (an error drops it). No word
/// it writes is read after the write, so the update runs in place.
pub fn calculate_owned(mut next: State, delta: f32) -> Result<State, Error> {
    let b = &next.vehicle;
    if b.len() != VEHICLE_WORDS || !delta.is_finite() || !(0. ..=0.1).contains(&delta) {
        return Err(Error("invalid deformation publication framing"));
    }
    let independent = b[0x1554 / 4] == 0;
    if b[0xdb0 / 4] != 0
        || b[0x1620 / 4] != 4
        || b[0xdb8 / 4..0xdc8 / 4].iter().any(|&x| x != 0)
        || b[0xdd4 / 4] != 0
        || byte(b, 4) > 1
        || byte(b, 0xc7f2) != 0
        || b[0xba0 / 4] != if independent { 2 } else { 1 }
        || byte(b, 0x20fb4) != u8::from(independent)
        || [0xc798, 0xc790].iter().any(|&at| !f(b, at).is_finite())
        || [0x15c0, 0x15d0]
            .iter()
            .any(|&at| (0..3).any(|i| !f(b, at + i * 4).is_finite()))
        || b[0xc8a4 / 4] != 0
        || b[0xd004 / 4] != 0
    {
        return Err(Error(
            "unsupported deformation publication ownership or pending rebuild",
        ));
    }
    vehicle_publication::update_in(&mut next, delta);
    let b = next.vehicle.tick_mut();
    if b[0xc7a0 / 4] == 1 {
        wreck(b);
    }
    if byte(b, 4) == 0 {
        return Ok(next);
    }
    if b[0xc7f8 / 4] != 0xd240
        || !f(b, 0xee40).is_finite()
        || f(b, 0xee40).abs() > 1000.
        || (0..LAMP_CLUSTERS).any(|i| {
            let at = lamp_record(i);
            b[at / 4] > 2
                || vector(b, at + 16)
                    .iter()
                    .any(|v| !v.is_finite() || v.abs() > 1e6)
        })
        || (0..4).any(|i| {
            !f(b, 0xcd90 + i * 4).is_finite()
                || f(b, 0xcd90 + i * 4) <= 0.
                || vector(b, 0xcda0 + i * 16)
                    .iter()
                    .any(|v| !v.is_finite() || v.abs() > 1e6)
        })
    {
        return Err(Error("invalid owned deformation view"));
    }
    if byte(b, 0xc7ad) == 0 {
        for i in 0..4 {
            put_byte(b, 0xcde0 + i, 255);
        }
        return Ok(next);
    }
    let dimensions: [usize; 3] = std::array::from_fn(|i| b[0xc714 / 4 + i] as usize);
    if dimensions.iter().any(|d| !(2..=16).contains(d))
        || dimensions.iter().product::<usize>() > 400
    {
        return Err(Error("invalid published deformation grid"));
    }
    // The lattice stays in the record: a few points read eight nodes each.
    let nodes = b[0x4880 / 4..].as_chunks::<{ 80 / 4 }>().0.iter().take(dimensions.iter().product());
    // Four words at a time; all ones in the exponent are an infinity or a NaN.
    let bad = nodes.fold([0; 4], |bad: [u32; 4], node| {
        std::array::from_fn(|j| bad[j] | u32::from(node[j] & 0x7f80_0000 == 0x7f80_0000))
    });
    if bad != [0; 4] {
        return Err(Error("invalid deformation grid input"));
    }
    let grid = deformation_grid::Grid {
        dimensions,
        spacing: f(b, 0xc720),
        minimum: vector(b, 0xc730),
        positions: &[],
    };
    for i in 0..LAMP_CLUSTERS {
        let at = lamp_record(i);
        if b[at / 4] == 0 {
            continue;
        }
        let original = vector(b, at + 16);
        let mut point = original;
        point[3] = 0.;
        let sampled = grid.sample_nodes(point, |n| vector(b, 0x4880 + n * 80))?;
        let local = std::array::from_fn(|a| sampled[a] - f(b, 0xc740 + a * 4));
        if squared(original, local) > f(b, 0xee40) * f(b, 0xee40) {
            b[at / 4] = 2;
        }
    }
    for i in 0..4 {
        let original = vector(b, 0xcda0 + i * 16);
        let mut point = original;
        point[3] = 0.;
        let sampled = grid.sample_nodes(point, |n| vector(b, 0x4880 + n * 80))?;
        let square = squared(sampled, original);
        let root = if square == 0. {
            0.
        } else {
            let seed = reference_seed(square, false)?;
            let product = seed * square;
            (1. - product * seed) * (product * 0.5) + product
        };
        let at = 0xcd90 + if i < 2 { 8 } else { 0 };
        let amount = (root - f(b, at)) * (255. / f(b, at + 4));
        if !amount.is_finite() || amount < i32::MIN as f32 || amount >= 2147483648. {
            return Err(Error("published wheel damage conversion exceeds i32"));
        }
        let level = 255i32.wrapping_sub(amount as i32).clamp(0, 255) as u8;
        put_byte(b, 0xcde0 + i, level);
    }
    Ok(next)
}

/// Boundary after the caller has successfully rebuilt the actual collision
/// geometry. Stage the original dirty flag/body4 transition and whole wheel
/// update, then the reached publication. This does not implement A01960.
pub fn after_geometry_rebuild(input: &State, delta: f32) -> Result<State, Error> {
    after_geometry_rebuild_owned(input.clone(), delta)
}

/// [`after_geometry_rebuild`] on a state the caller gives up.
pub fn after_geometry_rebuild_owned(mut next: State, delta: f32) -> Result<State, Error> {
    if next.vehicle.len() != VEHICLE_WORDS
        || byte(&next.vehicle, 0xc7f2) > 1
        || byte(&next.vehicle, 4) > 1
    {
        return Err(Error("invalid completed deformation rebuild boundary"));
    }
    if byte(&next.vehicle, 0xc7f2) != 0 {
        put_byte(&mut next.vehicle, 0xc7f2, 0);
        put_byte(&mut next.vehicle, 4, 1);
        next.vehicle = crate::wheel_deformation_state::calculate(&next.vehicle)?.into();
    }
    calculate_owned(next, delta)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_lamp_anchors_configure_only_pristine_record_slots() {
        let mut owner = vec![0; VEHICLE_WORDS];
        let mut anchors = [None; LAMP_CLUSTERS];
        anchors[3] = Some([1., 2., 3.]);
        anchors[7] = Some([f32::NAN, 2., 3.]);
        let original = owner.clone();
        assert!(bind_initial_lamp_anchors(&mut owner, &anchors).is_err());
        assert_eq!(owner, original);
        anchors[7] = None;
        bind_initial_lamp_anchors(&mut owner, &anchors).unwrap();
        assert_eq!(lamp_cluster_smashed(&owner, 3), Some(false));
        assert_eq!(lamp_cluster_smashed(&owner, 7), None);
        assert_eq!(lamp_cluster_smashed(&owner, 12), None);
        assert_eq!(vector(&owner, lamp_record(3) + 16), [1., 2., 3., 0.]);
        owner[lamp_record(3) / 4] = 2;
        anchors[7] = Some([4., 5., 6.]);
        let damaged = owner.clone();
        bind_initial_lamp_anchors(&mut owner, &anchors).unwrap();
        assert_eq!(owner, damaged);
        assert_eq!(lamp_cluster_smashed(&owner, 3), Some(true));
    }

    #[test]
    fn a_strong_impact_takes_the_car_out_by_its_engine() {
        let car = |status: u32, turbo: u8, damage: u8| {
            let mut b = vec![0; VEHICLE_WORDS];
            b[0xd234 / 4] = status;
            b[0xd238 / 4] = 0x0102_0302;
            put_byte(&mut b, 0x104d, turbo);
            put_byte(&mut b, 0xd232, 1);
            put_byte(&mut b, 0xb13, 1);
            put_byte(&mut b, 0xb14, damage);
            wreck(&mut b);
            (b[0xd234 / 4], b[0xd238 / 4], f(&b, 0xcdfc), f(&b, 0xcdf4))
        };
        assert_eq!(car(7, 1, 1), (5, 0x0102_0300, 1., 1.));
        // A car already out by a wheel becomes an engine failure too.
        assert_eq!(car(3, 0, 1), (5, 0x0102_0300, 1., 0.));
        // Damage switched off (online only): no terminal damage.
        assert_eq!(car(7, 0, 0), (7, 0x0102_0302, 1., 0.));
    }

    #[test]
    fn late_view_failure_preserves_earlier_decay_mode_and_velocity_state() {
        let mut state = State {
            vehicle: vec![0; VEHICLE_WORDS].into(),
            physical: [0; 0x424 / 4],
            damage_random_state: Some(17),
        };
        let b = &mut state.vehicle;
        b[0x1620 / 4] = 4;
        b[0xba0 / 4] = 2;
        b[0x20fb4 / 4] = 1;
        b[1] = 1;
        b[0xc7a0 / 4] = 1;
        b[0xc7f8 / 4] = 0xd240;
        for (at, value) in [
            (0xc798, 0.1f32),
            (0xc790, 0.5),
            (0xcdf4, 0.3),
            (0xcdfc, 0.4),
            (0xee40, 0.1),
        ] {
            b[at / 4] = value.to_bits();
        }
        for at in [0xcd90, 0xcd94, 0xcd98] {
            b[at / 4] = 0.1f32.to_bits();
        }
        b[0x15cc / 4] = 0x7fc01234;
        let before = state.clone();
        assert!(calculate(&state, 0.016).is_err());
        assert_eq!(state.vehicle, before.vehicle);
        assert_eq!(state.physical, before.physical);
        assert_eq!(state.damage_random_state, Some(17));
    }
}
