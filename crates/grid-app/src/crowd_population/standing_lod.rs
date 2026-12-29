//! Authored standing spectator profile, independent mesh admission and card fade.

use super::{Element, Prepared, Template, attr, one};

const DETAILS: usize = 5;
const GAPS: [usize; 13] = [8191, 4095, 2047, 1023, 511, 255, 127, 63, 31, 15, 7, 3, 1];
pub(crate) const RANGE: f32 = 250.;
/// The card fades out over these last metres of [`RANGE`].
const CARD_FADE: f32 = 40.;
pub(crate) const TRAVERSAL_LIMIT: usize = 1000;

#[derive(Clone, Copy, PartialEq)]
struct Fade {
    mesh_out: f32,
    mesh_full: f32,
    card_full: f32,
    card_out: f32,
    proximity_near: f32,
    proximity_far: f32,
    offset_near: f32,
    offset_far: f32,
}

#[derive(Clone, Copy)]
struct Row {
    speed: f32,
    distance: [f32; DETAILS],
    quotas: [u32; DETAILS],
}

pub(crate) struct Profile {
    fade: Fade,
    rows: Vec<Row>,
    pub(crate) slots: usize,
}

fn number(set: &Element<'_>, key: &'static str) -> Result<f32, String> {
    let value = attr(set, key).map_err(|error| error.to_string())?;
    value
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.)
        .ok_or_else(|| format!("invalid {key}"))
}

impl Prepared<'_, '_, '_, '_> {
    pub(crate) fn standing_lod(&self, template: &Template) -> Result<Option<Profile>, String> {
        let Some((_, skin)) = super::optional(self.definitions, template.definition_element, "skinData", None)
            .map_err(|error| error.to_string())? else { return Ok(None) };
        if attr(skin, "renderInstancesAreLODs").map_err(|error| error.to_string())? != "1" {
            return Ok(None);
        }
        let mesh_tag = attr(skin, "meshTag").map_err(|error| error.to_string())?;
        if template.mesh.as_ref() != self.dataset_resources.get(mesh_tag) {
            return Err("standing profile skin and template resolve different banks".into());
        }
        let slots = attr(skin, "numLODsUsed")
            .map_err(|error| error.to_string())?
            .parse::<usize>()
            .ok()
            .filter(|slots| (1..=DETAILS).contains(slots))
            .ok_or("invalid standing skin slot count")?;
        let mut links = template.definition_fields.iter().filter(|(key, _)| key == "lodDef");
        let Some((_, link)) = links.next() else { return Ok(None) };
        if links.next().is_some() {
            return Err("ambiguous standing lodDef link".into());
        }
        let (batch, _) = one(self.definitions, 0, "lodBatch", Some(&self.context.map_group))
            .map_err(|error| error.to_string())?;
        let (_, definition) = one(self.definitions, batch, "lodDef", Some(link))
            .map_err(|error| error.to_string())?;
        let mut rows: Vec<Row> = Vec::new();
        let mut fade = None;
        const DISTANCE: [&str; DETAILS] = ["skin0Dist", "skin1Dist", "skin2Dist", "skin3Dist", "skin4Dist"];
        const QUOTAS: [&str; DETAILS] = ["skin0Num", "skin1Num", "skin2Num", "skin3Num", "skin4Num"];
        for i in definition.children.clone() {
            let set = &self.definitions.elements[i];
            if set.name != "lodSet" || !set.children.is_empty() {
                return Err("unsupported standing lodSet".into());
            }
            let speed = number(set, "speed")?;
            if rows.last().map_or(speed != 0., |previous| speed <= previous.speed) {
                return Err("standing lodSet speeds must start at zero and increase".into());
            }
            let fields = Fade {
                mesh_out: number(set, "startSkinFadeIn")?,
                mesh_full: number(set, "endSkinFadeIn")?,
                card_full: number(set, "startBillboardFadeOut")?,
                card_out: number(set, "endBillboardFadeOut")?,
                proximity_near: number(set, "distToTrackForMaxLodOffset")?,
                proximity_far: number(set, "distToTrackForMinLodOffset")?,
                offset_near: number(set, "maxLodOffset")?,
                offset_far: number(set, "minLodOffset")?,
            };
            if fields.mesh_out <= fields.mesh_full || fields.card_full <= fields.card_out
                || fields.proximity_far <= fields.proximity_near || fields.offset_near < fields.offset_far
                || fade.is_some_and(|previous| previous != fields)
            {
                return Err("unsupported standing fade profile".into());
            }
            fade = Some(fields);
            let mut distance = [0.; DETAILS];
            let mut quotas = [0; DETAILS];
            for slot in 0..DETAILS {
                distance[slot] = number(set, DISTANCE[slot])?;
                quotas[slot] = attr(set, QUOTAS[slot])
                    .map_err(|error| error.to_string())?
                    .parse()
                    .map_err(|_| format!("invalid {}", QUOTAS[slot]))?;
            }
            if distance.windows(2).any(|pair| pair[0] > pair[1]) {
                return Err("standing mesh detail thresholds must increase".into());
            }
            rows.push(Row { speed, distance, quotas });
        }
        Ok(Some(Profile { fade: fade.ok_or("standing profile has no lodSet")?, rows, slots }))
    }
}

pub(crate) fn distance_scale(fov: f32) -> Option<f32> {
    (fov > 0. && fov < std::f32::consts::PI).then_some(fov * 1.0417415)
}

pub(crate) fn distance([x, y, z]: [f32; 3], scale: f32) -> f32 {
    ((scale * scale) * ((x * x + y * y) + z * z)).sqrt()
}

/// What the port changes in the authored profile. The original fades the card
/// in over 20-30 m, the body out over 30-40 m, and so draws both between.
/// Here the card takes exactly the pixels the body gives up over 30-40 m
/// (`handover_step` in crowd_preview.wgsl).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Policy {
    /// Multiplies the distances at which a body becomes a card.
    pub(crate) reach: f32,
    /// One body detail up to [`STEADY_DETAIL_METRES`], instead of up to three
    /// changes of shape in the authored distances and speed-keyed quotas.
    pub(crate) steady: bool,
}

/// Where a steady body changes to the coarsest detail, before `reach`.
const STEADY_DETAIL_METRES: f32 = 50.;

impl Policy {
    /// `GRID_CROWD_REACH=<factor>` and `GRID_CROWD_DETAIL=authored|steady`
    /// override the defaults; the phone keeps the authored details.
    pub(crate) fn current() -> Self {
        static POLICY: std::sync::OnceLock<Policy> = std::sync::OnceLock::new();
        *POLICY.get_or_init(|| Self {
            reach: crate::dev::var("GRID_CROWD_REACH").ok()
                .and_then(|value| value.parse().ok())
                .filter(|reach: &f32| (0.5..=4.).contains(reach))
                .unwrap_or(1.),
            steady: match crate::dev::var("GRID_CROWD_DETAIL").as_deref() {
                Ok("authored") => false,
                Ok("steady") => true,
                _ => !crate::mobile::enabled(),
            },
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Coverage {
    /// The body's share of the pixels, out of 255.
    pub(crate) mesh: u8,
    far: f32,
}

impl Coverage {
    /// The card's share beside the drawn body: what the body leaves.
    pub(crate) fn card_beside_mesh(self) -> u8 {
        (f32::from(255 - self.mesh) * self.far) as u8
    }

    /// The card's share when no body is drawn.
    pub(crate) fn card_alone(self) -> u8 {
        (self.far * 255.) as u8
    }
}

pub(crate) fn far_fade(distance: f32) -> f32 {
    ((RANGE - distance) / CARD_FADE).clamp(0., 1.)
}

impl Profile {
    pub(crate) fn coverage(&self, distance: f32, proximity: f32, reach: f32) -> Coverage {
        self.coverage_with(distance, self.offset(proximity), reach)
    }

    /// The distance offset of an actor at `proximity` from the track.
    pub(crate) fn offset(&self, proximity: f32) -> f32 {
        let p = self.fade;
        let ratio = (proximity.clamp(p.proximity_near, p.proximity_far) - p.proximity_near)
            / (p.proximity_far - p.proximity_near);
        ratio * (p.offset_far - p.offset_near) + p.offset_near
    }

    /// [`Self::coverage`] with the actor's [`Self::offset`].
    pub(crate) fn coverage_with(&self, distance: f32, offset: f32, reach: f32) -> Coverage {
        let p = &self.fade;
        let biased = (distance - offset).max(0.) / reach;
        let mesh = ((p.mesh_out - biased) / (p.mesh_out - p.mesh_full)).clamp(0., 1.);
        Coverage { mesh: (mesh * 255.) as u8, far: far_fade(distance) }
    }

    /// Whether [`Self::coverage_with`] is a whole card without a body: past
    /// the distance at which the body ends, before the card starts to fade.
    pub(crate) fn whole_card(&self, distance: f32, offset: f32, reach: f32) -> bool {
        let p = &self.fade;
        distance <= RANGE - CARD_FADE && p.mesh_out > p.mesh_full && (distance - offset).max(0.) / reach >= p.mesh_out
    }

    fn row(&self, speed: f32) -> Row {
        let upper = self.rows.partition_point(|row| row.speed < speed);
        if upper == 0 || upper == self.rows.len() {
            return self.rows[upper.saturating_sub(1)];
        }
        let a = self.rows[upper - 1];
        let b = self.rows[upper];
        let t = (speed - a.speed) / (b.speed - a.speed);
        Row {
            speed,
            distance: std::array::from_fn(|i| a.distance[i] + t * (b.distance[i] - a.distance[i])),
            quotas: std::array::from_fn(|i| {
                let count = a.quotas[i] as f32;
                (count + t * (b.quotas[i] as f32 - count)) as u32
            }),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Candidate<'a> {
    pub(crate) actor: usize,
    pub(crate) distance: f32,
    pub(crate) profile: &'a Profile,
}

/// Quotas are charged at the selected detail before the submission callback
/// checks the actor's slot and clone. Higher detail is never a fallback.
pub(crate) fn select(
    candidates: &mut [Candidate<'_>],
    speed: f32,
    policy: Policy,
    mut submit: impl FnMut(usize, usize),
) {
    let len = candidates.len();
    let count = len.min(TRAVERSAL_LIMIT);
    for gap in GAPS.into_iter().filter(|&gap| gap < len) {
        for i in gap..len {
            let held = candidates[i];
            let mut cursor = i;
            while cursor >= gap && candidates[cursor - gap].distance > held.distance {
                candidates[cursor] = candidates[cursor - gap];
                cursor -= gap;
            }
            candidates[cursor] = held;
        }
    }
    let mut used = [0; DETAILS];
    // A scene has a few profiles, so each one's row is made once.
    let mut rows: Vec<(&Profile, Row)> = Vec::new();
    for actor in &candidates[..count] {
        if policy.steady {
            let near = actor.distance < STEADY_DETAIL_METRES * policy.reach;
            submit(actor.actor, if near { 0 } else { actor.profile.slots - 1 });
            continue;
        }
        let known = rows.iter().find(|(profile, _)| std::ptr::eq(*profile, actor.profile)).map(|&(_, row)| row);
        let row = known.unwrap_or_else(|| {
            let row = actor.profile.row(speed);
            rows.push((actor.profile, row));
            row
        });
        let slots = actor.profile.slots;
        let first = row.distance[..slots]
            .iter()
            .position(|&threshold| actor.distance < threshold)
            .unwrap_or(slots - 1);
        if let Some(slot) = (first..slots).find(|&slot| used[slot] < row.quotas[slot]) {
            used[slot] += 1;
            submit(actor.actor, slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The installed `generic`/`basic` profile (`anims/crowdDefs.xml`).
    fn profile() -> Profile {
        let row = |speed, quotas| Row { speed, distance: [10., 20., 40., 50., 60.], quotas };
        Profile {
            fade: Fade {
                mesh_out: 40., mesh_full: 30., card_full: 30., card_out: 20.,
                proximity_near: 0., proximity_far: 5., offset_near: 100., offset_far: 0.,
            },
            rows: vec![row(0., [100, 100, 100, 1000, 1000]), row(40., [0, 0, 50, 1000, 1000])],
            slots: 5,
        }
    }

    /// `handover_step` of crowd_preview.wgsl.
    fn step(byte: u8) -> u32 {
        (u32::from(byte) * 16 + 127) / 255
    }

    #[test]
    fn body_and_card_share_every_pixel_once() {
        for mesh in 0..=255_u8 {
            let coverage = Coverage { mesh, far: 1. };
            for threshold in 0..16 {
                let body = threshold < step(mesh);
                let card = threshold + step(coverage.card_beside_mesh()) >= 16;
                assert!(body != card, "mesh {mesh} threshold {threshold}");
            }
        }
    }

    /// `whole_card` holds only where the coverage is a whole card alone, and
    /// it misses none of those by more than the last step of the body's fade.
    #[test]
    fn a_whole_card_is_known_without_the_fades() {
        let profile = profile();
        let mut whole = 0;
        for offset in [0., 3., 50., 100.] {
            for reach in [0.5, 1., 1.7, 4.] {
                for step in 0..5200 {
                    let distance = step as f32 / 20.;
                    let coverage = profile.coverage_with(distance, offset, reach);
                    if profile.whole_card(distance, offset, reach) {
                        assert_eq!((coverage.mesh, coverage.card_alone()), (0, 255), "{distance} {offset} {reach}");
                        whole += 1;
                    } else {
                        let ends = offset + profile.fade.mesh_out * reach;
                        assert!(distance < ends + 0.01 || distance > RANGE - CARD_FADE, "{distance} {offset} {reach}");
                    }
                }
            }
        }
        assert!(whole > 20_000, "{whole}");
    }

    #[test]
    fn a_person_is_whole_at_every_distance_up_to_the_far_fade() {
        let profile = profile();
        for proximity in [0., 2.5, 5.] {
            for reach in [1., 2.] {
                for tenth in 0..2100 {
                    let distance = tenth as f32 / 10.;
                    let coverage = profile.coverage(distance, proximity, reach);
                    assert_eq!(coverage.card_alone(), 255);
                    assert_eq!(step(coverage.mesh) + step(coverage.card_beside_mesh()), 16);
                }
            }
        }
        assert_eq!(profile.coverage(250., 5., 1.).card_alone(), 0);
    }

    fn details(distances: &[f32], speed: f32, policy: Policy) -> Vec<Option<usize>> {
        let profile = profile();
        let mut candidates: Vec<_> = distances.iter().enumerate()
            .map(|(actor, &distance)| Candidate { actor, distance, profile: &profile })
            .collect();
        let mut chosen = vec![None; distances.len()];
        select(&mut candidates, speed, policy, |actor, slot| chosen[actor] = Some(slot));
        chosen
    }

    #[test]
    fn a_steady_body_keeps_one_detail_at_any_speed() {
        let steady = Policy { reach: 1., steady: true };
        let distances: Vec<_> = (0..200).map(|i| i as f32 * 0.2).collect();
        for speed in [0., 15., 40., 90.] {
            assert!(details(&distances, speed, steady).iter().all(|&slot| slot == Some(0)));
        }
        assert_eq!(details(&[49.9, 50.1], 0., steady), [Some(0), Some(4)]);
        // The authored rule changes the same person's detail with the speed.
        let authored = Policy { reach: 1., steady: false };
        assert_ne!(details(&[5.], 0., authored), details(&[5.], 40., authored));
    }
}
