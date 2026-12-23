//! Authored standing spectator profile, independent mesh admission and card fade.

use super::{Element, Prepared, Template, attr, one};

const DETAILS: usize = 5;
const GAPS: [usize; 13] = [8191, 4095, 2047, 1023, 511, 255, 127, 63, 31, 15, 7, 3, 1];
pub(crate) const RANGE: f32 = 250.;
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

#[derive(Clone, Copy)]
pub(crate) struct Coverage {
    pub(crate) mesh: f32,
    card: f32,
    far: f32,
}

impl Coverage {
    pub(crate) fn card(self, mesh_rejected: bool) -> u8 {
        let card = if mesh_rejected { self.card.max(self.mesh) } else { self.card };
        ((card * self.far) * 255.) as u8
    }
}

pub(crate) fn far_fade(distance: f32) -> f32 {
    ((RANGE - distance) / 40.).clamp(0., 1.)
}

impl Profile {
    pub(crate) fn coverage(&self, distance: f32, proximity: f32) -> Coverage {
        self.coverage_with(distance, self.offset(proximity))
    }

    /// The distance offset of an actor at `proximity` from the track.
    pub(crate) fn offset(&self, proximity: f32) -> f32 {
        let p = self.fade;
        let ratio = (proximity.clamp(p.proximity_near, p.proximity_far) - p.proximity_near)
            / (p.proximity_far - p.proximity_near);
        ratio * (p.offset_far - p.offset_near) + p.offset_near
    }

    /// [`Self::coverage`] with the actor's [`Self::offset`].
    pub(crate) fn coverage_with(&self, distance: f32, offset: f32) -> Coverage {
        let p = &self.fade;
        let biased = (distance - offset).max(0.);
        Coverage {
            mesh: ((p.mesh_out - biased) / (p.mesh_out - p.mesh_full)).clamp(0., 1.),
            card: ((biased - p.card_out) / (p.card_full - p.card_out)).clamp(0., 1.),
            far: far_fade(distance),
        }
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
