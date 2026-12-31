//! Both registered static-contact deformation phases inside the physical frame.
//! Source construction, grouping and dirty consumer publication stay external.
use crate::{
    Error, contact_groups::Shape, deformation_callback_state as bulk,
    deformation_contact_limit as limit, deformation_preparation, impact_frame, impact_step,
    vehicle_record::Record,
};

/// The contacts one owner's deformation takes per step: the original's
/// collector stops at 80 (0xB775D0, capacity pushed at 0xB787BE and 0xB788D4)
/// and leaves the rest of the pool out.
const OWNER_CONTACTS: usize = 80;

/// Indices of the first [`OWNER_CONTACTS`] contacts, in pool order, whose two
/// shapes are both not `disabled`.
fn selection(contacts: &[[u32; 32]], disabled: impl Fn(u32) -> bool) -> Vec<usize> {
    contacts
        .iter()
        .enumerate()
        .filter(|(_, c)| !disabled(c[0x28 / 4]) && !disabled(c[0x2c / 4]))
        .map(|(i, _)| i)
        .take(OWNER_CONTACTS)
        .collect()
}

#[derive(Clone)]
struct Context {
    owner: Record,
    physical: [u32; 0x424 / 4],
    contacts: Vec<[u32; 32]>,
    settings: Vec<u32>,
    shapes: Vec<Shape>,
    limit: limit::Parameters,
    bulk: bulk::Parameters,
    scalar: f32,
    random_seed: u32,
    bulk_invoked: bool,
    records: usize,
    /// The descriptor's grid verdict from the validation, for the prepare
    /// phase on the same descriptor (the limit never writes its grid).
    grid: Option<Result<usize, Error>>,
}
impl impact_frame::Callbacks for Context {
    fn prepare(
        &mut self,
        step: &mut impact_step::Input,
        _: &mut [impact_frame::Body],
    ) -> Result<(), Error> {
        // In place: an error discards the whole context.
        let (_, complete) = deformation_preparation::calculate_in(
            &mut self.owner.tick_mut()[0x2300 / 4..0xc800 / 4],
            &mut self.grid,
            &self.physical,
            std::array::from_fn(|i| f32::from_bits(self.physical[0x1c0 / 4 + i])),
            &mut self.contacts,
            0,
            10000,
            0,
            self.limit,
        )?;
        if !complete {
            return Err(Error("incomplete deforming frame preparation"));
        }
        for (c, raw) in step.contacts.iter_mut().zip(&self.contacts) {
            c.previous_impulse = f32::from_bits(raw[0x3c / 4]);
        }
        Ok(())
    }
    fn solved(
        &mut self,
        step: &mut impact_step::Output,
        bodies: &mut [impact_frame::Body],
    ) -> Result<(), Error> {
        for (c, raw) in step.contacts.iter().zip(&mut self.contacts) {
            raw[0x3c / 4] = c.previous_impulse.to_bits();
            raw[0x38 / 4] = c.accumulated.to_bits();
        }
        let selected = selection(&self.contacts, |id| self.shapes[id as usize - 1].flag230);
        if selected.is_empty() {
            return Ok(());
        }
        self.physical[0x210 / 4..0x220 / 4]
            .copy_from_slice(&step.bodies[0].contact.angular.map(f32::to_bits));
        self.physical[0x220 / 4..0x230 / 4]
            .copy_from_slice(&step.bodies[0].contact.linear.map(f32::to_bits));
        self.physical[0x380 / 4..0x390 / 4]
            .copy_from_slice(&bodies[0].pending_shift.map(f32::to_bits));
        self.physical[0x390 / 4] =
            (self.physical[0x390 / 4] & !255) | u32::from(bodies[0].shift_active);
        self.physical[0x334 / 4] = 0x1c0;
        let contacts: Vec<_> = selected.iter().map(|&i| self.contacts[i]).collect();
        let result = bulk::calculate(
            &self.owner,
            &self.physical,
            &contacts,
            &self.settings,
            self.scalar,
            &self.bulk,
            self.random_seed,
        )?;
        self.owner.replace(result.owner);
        self.physical = result.physical;
        self.random_seed = result.random_seed;
        self.bulk_invoked = true;
        self.records = result.records;
        for (&i, c) in selected.iter().zip(result.contacts) {
            self.contacts[i] = c;
            step.contacts[i].accumulated = f32::from_bits(c[0x38 / 4]);
        }
        step.bodies[0].contact.angular =
            std::array::from_fn(|i| f32::from_bits(self.physical[0x210 / 4 + i]));
        step.bodies[0].contact.linear =
            std::array::from_fn(|i| f32::from_bits(self.physical[0x220 / 4 + i]));
        bodies[0].pending_shift =
            std::array::from_fn(|i| f32::from_bits(self.physical[0x380 / 4 + i]));
        bodies[0].shift_active = self.physical[0x390 / 4] & 255 != 0;
        Ok(())
    }
}
pub struct Input<'a> {
    pub frame: &'a impact_frame::Input,
    pub owner: &'a [u32],
    pub physical: &'a [u32; 0x424 / 4],
    pub contacts: &'a [[u32; 32]],
    pub settings: &'a [u32],
    pub shapes: &'a [Shape],
    pub limit: limit::Parameters,
    pub bulk: &'a bulk::Parameters,
    pub random_seed: u32,
}
pub struct Output {
    pub frame: impact_frame::Output,
    pub owner: Record,
    pub contacts: Vec<[u32; 32]>,
    pub random_seed: u32,
    pub bulk_invoked: bool,
    pub records: usize,
}
pub fn calculate(input: Input<'_>) -> Result<Output, Error> {
    let (frame, owner) = (input.frame, input.owner);
    let context = prepare(input)?;
    finish(frame, None, context, owner.to_vec().into())
}

/// The checked frame state of [`calculate`], waiting for its owner record.
pub(crate) struct Prepared(Context);

/// [`calculate`]'s checks and state, without the owner record: [`finish`]
/// takes it by value, so a caller can move it instead of copying it.
pub(crate) fn prepare(input: Input<'_>) -> Result<Prepared, Error> {
    let Input {
        frame,
        owner,
        physical,
        contacts,
        settings,
        shapes,
        limit,
        bulk,
        random_seed,
    } = input;
    if frame.bodies.len() != 1
        || frame.step.bodies.len() != 1
        || contacts.len() != frame.step.contacts.len()
        || !(0xd230 / 4..=0x21000 / 4).contains(&owner.len())
        || owner[0xdb0 / 4] > 1
        || owner[0xc7f8 / 4] != 0
        || physical[0x334 / 4] != 0x1c0
        || [0x418, 0x41c, 0x420].iter().any(|at| physical[at / 4] != 0)
        || physical[0x3f0 / 4] != frame.bodies[0].mass.to_bits()
        || (0..4).any(|i| {
            physical[0x210 / 4 + i] != frame.step.bodies[0].contact.angular[i].to_bits()
                || physical[0x220 / 4 + i] != frame.step.bodies[0].contact.linear[i].to_bits()
                || physical[0x1c0 / 4 + i] != frame.step.bodies[0].contact.position[i].to_bits()
        })
        || contacts.iter().zip(&frame.step.contacts).any(|(r, c)| {
            c.two_bodies
                || c.bodies != [0, 0]
                || r[1] != 0
                || r[2] != 0
                || r[3] & 255 > 1
                || c.accumulated.to_bits() != r[0x38 / 4]
                || c.previous_impulse.to_bits() != r[0x3c / 4]
                || (0..4).any(|i| {
                    c.point[i].to_bits() != r[0x50 / 4 + i]
                        || c.normal[i].to_bits() != r[0x60 / 4 + i]
                })
                || [r[0x2c / 4], r[0x28 / 4]]
                    .into_iter()
                    .enumerate()
                    .any(|(i, id)| {
                        id == 0
                            || id as usize > shapes.len()
                            || c.shapes[i] != Some(shapes[id as usize - 1].angular)
                    })
        })
        || limit.corner_scale.to_bits() != bulk.generation[0].to_bits()
        || limit.unlimited.to_bits() != bulk.generation[1].to_bits()
        || limit.damage_scale.to_bits() != bulk.policy_scale.to_bits()
        || limit.table.map(f32::to_bits) != bulk.policy_table.map(f32::to_bits)
        || limit.global_disabled != bulk.global_disabled
    {
        return Err(Error(
            "invalid deforming frame correspondence or aliased globals",
        ));
    }
    let mut physical = *physical;
    physical[0x334 / 4] = 0;
    let mut grid = None;
    deformation_preparation::validate(
        &owner[0x2300 / 4..0xc800 / 4],
        &mut grid,
        &physical,
        std::array::from_fn(|i| f32::from_bits(physical[0x1c0 / 4 + i])),
        contacts,
        limit,
    )?;
    Ok(Prepared(Context {
        owner: Record::default(),
        physical,
        contacts: contacts.to_vec(),
        settings: settings.to_vec(),
        shapes: shapes.to_vec(),
        limit,
        bulk: bulk.clone(),
        scalar: frame.step.parameters[0],
        random_seed,
        bulk_invoked: false,
        records: 0,
        grid,
    }))
}

/// Runs a [`prepare`]d frame with the owner record it was checked against
/// (`Input::owner`, equal word for word) and the frame's row buffer given away
/// (see `impact_frame::calculate_with_callbacks_rows`). An error drops `owner`.
pub(crate) fn finish(
    frame: &impact_frame::Input,
    rows: Option<Vec<crate::contact_rows::Row>>,
    Prepared(mut context): Prepared,
    owner: Record,
) -> Result<Output, Error> {
    context.owner = owner;
    let (frame, c) = impact_frame::calculate_with_callbacks_rows(frame, rows, context)?;
    Ok(Output {
        frame,
        owner: c.owner,
        contacts: c.contacts,
        random_seed: c.random_seed,
        bulk_invoked: c.bulk_invoked,
        records: c.records,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The player's car on nine pieces reaches more than 80 contacts with the
    /// road and the barriers; the original leaves the rest out and goes on.
    #[test]
    fn an_owner_takes_the_first_eighty_enabled_contacts() {
        let mut contacts = vec![[0u32; 32]; 100];
        for (i, c) in contacts.iter_mut().enumerate() {
            c[0x28 / 4] = 1;
            c[0x2c / 4] = if i % 10 == 3 { 2 } else { 3 };
        }
        let all = selection(&contacts, |_| false);
        assert_eq!(all, (0..80).collect::<Vec<_>>());
        let enabled = selection(&contacts, |id| id == 2);
        assert_eq!((enabled.len(), enabled[3], enabled[79]), (80, 4, 88));
        assert!(selection(&contacts, |id| id == 1).is_empty());
        assert_eq!(selection(&contacts[..5], |id| id == 2), [0, 1, 2, 4]);
    }
}
