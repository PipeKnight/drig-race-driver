//! Reversible view-local selection of prepared thin-geometry draw bins.
//! The Core3d caller owns readiness, volume, render phase order, and DLSS reset.
use bevy::{
    asset::{AssetId, UntypedAssetId},
    core_pipeline::{core_3d::Opaque3d, prepass::Opaque3dPrepass},
    ecs::entity::Entity,
    mesh::Mesh,
    pbr::{RenderMaterialInstances, RenderMeshInstances},
    render::{
        render_phase::{
            BinnedPhaseItem, BinnedRenderPhase, UnbatchableBinnedEntities, ViewBinnedRenderPhases,
        },
        render_resource::PipelineCache,
        sync_world::MainEntity,
        view::RetainedViewEntity,
    },
};
use std::collections::{HashMap, HashSet};

type Key<P> = (
    <P as BinnedPhaseItem>::BatchSetKey,
    <P as BinnedPhaseItem>::BinKey,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub view: RetainedViewEntity,
    pub frame: u32,
    pub segment: u64,
    pub tick: u64,
}

/// Exact identity from a separate source/material/queue admission witness.
/// These native identifiers are generation-specific, and may include PLACEHOLDER.
pub(super) struct Bin<P: BinnedPhaseItem> {
    pub key: Key<P>,
    pub owners: Vec<(MainEntity, Entity)>,
}

/// Current admitted opaque draw, authenticated by the authored-section producer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub entity: MainEntity,
    pub mesh: AssetId<Mesh>,
    pub material: UntypedAssetId,
}

/// The current render frame must contain every admitted owner in both phases.
/// A sibling sharing a bin stays ordinary unless independently admitted.
pub(super) fn collect_bins<P: BinnedPhaseItem>(
    phase: &BinnedRenderPhase<P>,
    admitted: &HashMap<MainEntity, &Owner>,
    matches: impl Fn(&P::BatchSetKey, &P::BinKey, &Owner) -> bool,
) -> Result<Vec<Bin<P>>, &'static str> {
    let mut seen = HashSet::with_capacity(admitted.len());
    let mut chosen = Vec::new();
    for ((batch, bin), value) in &phase.unbatchable_meshes {
        if !value
            .entities
            .keys()
            .any(|owner| admitted.contains_key(owner))
        {
            continue;
        }
        let mut owners = Vec::with_capacity(value.entities.len());
        for (&main, &render) in &value.entities {
            let owner = admitted
                .get(&main)
                .ok_or("prepared bin contains an unadmitted owner")?;
            if !seen.insert(main) || !matches(batch, bin, owner) {
                return Err("duplicate owner or changed prepared mesh/pipeline");
            }
            owners.push((main, render));
        }
        chosen.push(Bin {
            key: (batch.clone(), bin.clone()),
            owners,
        });
    }
    if seen.len() != admitted.len()
        || phase
            .non_mesh_items
            .values()
            .any(|bin| bin.entities.keys().any(|e| admitted.contains_key(e)))
    {
        return Err("prepared owner missing or also present outside the opaque mesh bins");
    }
    Ok(chosen)
}

pub(super) struct Plan<P: BinnedPhaseItem> {
    // Current order and exact owner relation are frozen before any map changes.
    order: Vec<Key<P>>,
    chosen: Vec<(usize, Bin<P>)>,
}

impl<P: BinnedPhaseItem> Plan<P> {
    pub(super) fn inspect(
        phase: &BinnedRenderPhase<P>,
        expected: Vec<Bin<P>>,
        closure: &HashSet<MainEntity>,
    ) -> Result<Self, &'static str> {
        let mut chosen = Vec::with_capacity(expected.len());
        let mut unique_keys = HashSet::with_capacity(expected.len());
        let mut unique_owners = HashSet::with_capacity(closure.len());
        for mut bin in expected {
            if bin.owners.is_empty() || !unique_keys.insert(bin.key.clone()) {
                return Err("empty or duplicate prepared bin");
            }
            for &(main, _) in &bin.owners {
                if !closure.contains(&main) || !unique_owners.insert(main) {
                    return Err("unexpected or repeated source owner in expected bin");
                }
            }
            let (index, _, current) = phase
                .unbatchable_meshes
                .get_full(&bin.key)
                .ok_or("expected unbatchable key absent")?;
            if !owners_match(current, &bin.owners) {
                return Err("prepared bin owns a different or extra entity");
            }
            // Freeze the actual native owner iteration order, not caller order.
            bin.owners = current
                .entities
                .iter()
                .map(|(&main, &render)| (main, render))
                .collect();
            chosen.push((index, bin));
        }
        if &unique_owners != closure {
            return Err("incomplete expected view ownership");
        }
        if phase.unbatchable_meshes.iter().any(|(key, bin)| {
            !unique_keys.contains(key) && bin.entities.keys().any(|entity| closure.contains(entity))
        }) {
            return Err("source owner also occurs in a different unbatchable bin");
        }
        chosen.sort_unstable_by_key(|(index, _)| *index);
        Ok(Self {
            order: phase.unbatchable_meshes.keys().cloned().collect(),
            chosen,
        })
    }

    pub(super) fn verify(
        &self,
        phase: &BinnedRenderPhase<P>,
        closure: &HashSet<MainEntity>,
    ) -> Result<(), &'static str> {
        if !phase.unbatchable_meshes.keys().eq(&self.order) {
            return Err("prepared phase key order changed before commit");
        }
        for (index, expected) in &self.chosen {
            let (key, bin) = phase
                .unbatchable_meshes
                .get_index(*index)
                .ok_or("planned bin index absent")?;
            if key != &expected.key
                || !bin
                    .entities
                    .iter()
                    .map(|(&main, &render)| (main, render))
                    .eq(expected.owners.iter().copied())
            {
                return Err("prepared bin identity changed before commit");
            }
        }
        let actual_owners = phase
            .unbatchable_meshes
            .values()
            .flat_map(|bin| bin.entities.keys())
            .filter(|owner| closure.contains(owner))
            .count();
        if actual_owners != closure.len() {
            return Err("a source owner gained an additional bin before commit");
        }
        Ok(())
    }

    /// Caller verified every phase and all associated sorted draws first.
    /// The outstanding exclusive borrow excludes any intervening phase writer.
    pub(super) fn detach(self, phase: &mut BinnedRenderPhase<P>) -> Held<P> {
        let mut bins = Vec::with_capacity(self.chosen.len());
        for (planned_index, expected) in self.chosen.into_iter().rev() {
            let (index, key, value) = phase
                .unbatchable_meshes
                .shift_remove_full(&expected.key)
                .expect("validated native unbatchable bin disappeared");
            assert_eq!(index, planned_index, "validated native map order changed");
            bins.push(Detached {
                index,
                key,
                value: Some(value),
            });
        }
        bins.reverse();
        Held {
            order: self.order,
            bins,
        }
    }
}

fn owners_match(current: &UnbatchableBinnedEntities, expected: &[(MainEntity, Entity)]) -> bool {
    current.entities.len() == expected.len()
        && expected
            .iter()
            .all(|(main, render)| current.entities.get(main) == Some(render))
}

struct Detached<P: BinnedPhaseItem> {
    index: usize,
    key: Key<P>,
    // Includes the original private Sparse/Dense buffer_indices and owner iteration order.
    value: Option<UnbatchableBinnedEntities>,
}

pub(super) struct Held<P: BinnedPhaseItem> {
    order: Vec<Key<P>>,
    bins: Vec<Detached<P>>,
}

impl<P: BinnedPhaseItem> Held<P> {
    /// The draw-only scratch phase has no other bins or prepared batch sets.
    /// The detached values retain native unbatchable GPU instance indices.
    pub(super) fn lend_to(&mut self, phase: &mut BinnedRenderPhase<P>) {
        assert!(phase.is_empty());
        for bin in &mut self.bins {
            let value = bin.value.take().expect("bin already lent");
            let old = phase.unbatchable_meshes.insert(bin.key.clone(), value);
            assert!(old.is_none());
        }
    }

    pub(super) fn take_back(
        &mut self,
        phase: &mut BinnedRenderPhase<P>,
    ) -> Result<(), &'static str> {
        if !phase
            .unbatchable_meshes
            .keys()
            .eq(self.bins.iter().map(|b| &b.key))
            || self.bins.iter().any(|b| b.value.is_some())
        {
            return Err("draw-only scratch phase ownership changed");
        }
        for bin in &mut self.bins {
            bin.value = phase.unbatchable_meshes.shift_remove(&bin.key);
        }
        Ok(())
    }

    pub(super) fn verify_missing(&self, phase: &BinnedRenderPhase<P>) -> Result<(), &'static str> {
        let mut bins = self.bins.iter().peekable();
        let remaining = self.order.iter().enumerate().filter_map(|(index, key)| {
            if bins.peek().is_some_and(|held| held.index == index) {
                let _ = bins.next();
                None
            } else {
                Some(key)
            }
        });
        if !phase.unbatchable_meshes.keys().eq(remaining) {
            return Err("remaining native keys changed during the guarded draw");
        }
        Ok(())
    }

    pub(super) fn restore(self, phase: &mut BinnedRenderPhase<P>) {
        for Detached { index, key, value } in self.bins {
            let value = value.expect("held mesh bin must be returned before restoration");
            let previous = phase.unbatchable_meshes.shift_insert(index, key, value);
            assert!(
                previous.is_none(),
                "validated held bin was reinserted unexpectedly"
            );
        }
        assert!(
            phase.unbatchable_meshes.keys().eq(&self.order),
            "native key order was not restored"
        );
    }
}

/// Reversible pre-Early scope. MainEntity closure excludes sorted children;
/// caller independently prepares their existing range journal in the same commit.
pub(crate) struct Prepared {
    stamp: Stamp,
    owners: HashSet<MainEntity>,
    opaque: Plan<Opaque3d>,
    prepass: Plan<Opaque3dPrepass>,
}

impl Prepared {
    /// Resolve exact complete native bins from an independently admitted owner set.
    /// No live mutation or cache invalidation takes place here.
    pub(crate) fn collect(
        stamp: Stamp,
        opaque: &ViewBinnedRenderPhases<Opaque3d>,
        prepass: &ViewBinnedRenderPhases<Opaque3dPrepass>,
        admitted: &[Owner],
        (meshes, materials, cache): (
            &RenderMeshInstances,
            &RenderMaterialInstances,
            &PipelineCache,
        ),
    ) -> Result<Self, &'static str> {
        if admitted.is_empty() {
            return Err("empty admitted owner closure");
        }
        let mut by_entity = HashMap::with_capacity(admitted.len());
        let mut closure = Vec::with_capacity(admitted.len());
        for owner in admitted {
            if by_entity.insert(owner.entity, owner).is_some()
                || meshes.mesh_asset_id(owner.entity) != Some(owner.mesh)
                || materials
                    .instances
                    .get(&owner.entity)
                    .is_none_or(|m| m.asset_id != owner.material)
            {
                return Err("duplicate owner or stale native mesh/material generation");
            }
            closure.push(owner.entity);
        }
        let ordinary_opaque = opaque.get(&stamp.view).ok_or("main opaque phase absent")?;
        let ordinary_prepass = prepass
            .get(&stamp.view)
            .ok_or("main depth/MV phase absent")?;
        let opaque_bins = collect_bins(ordinary_opaque, &by_entity, |batch, bin, owner| {
            bin.asset_id == owner.mesh.untyped()
                && cache.get_render_pipeline(batch.pipeline).is_some()
        })?;
        let prepass_bins = collect_bins(ordinary_prepass, &by_entity, |batch, bin, owner| {
            bin.asset_id == owner.mesh.untyped()
                && cache.get_render_pipeline(batch.pipeline).is_some()
        })?;
        Self::inspect(stamp, opaque, prepass, &closure, opaque_bins, prepass_bins)
    }

    pub(super) fn inspect(
        stamp: Stamp,
        opaque: &ViewBinnedRenderPhases<Opaque3d>,
        prepass: &ViewBinnedRenderPhases<Opaque3dPrepass>,
        closure: &[MainEntity],
        opaque_bins: Vec<Bin<Opaque3d>>,
        prepass_bins: Vec<Bin<Opaque3dPrepass>>,
    ) -> Result<Self, &'static str> {
        let owners: HashSet<_> = closure.iter().copied().collect();
        if stamp.view != RetainedViewEntity::new(stamp.view.main_entity, None, 0)
            || owners.is_empty()
            || owners.len() != closure.len()
        {
            return Err("invalid current native view or owner closure");
        }
        Ok(Self {
            stamp,
            opaque: Plan::inspect(
                opaque.get(&stamp.view).ok_or("main opaque phase absent")?,
                opaque_bins,
                &owners,
            )?,
            prepass: Plan::inspect(
                prepass
                    .get(&stamp.view)
                    .ok_or("main depth/MV phase absent")?,
                prepass_bins,
                &owners,
            )?,
            owners,
        })
    }

    /// On any refusal both live phases are intact. On success the caller must
    /// complete the graph-specific restores and verify complete() before Early.
    pub(super) fn commit(
        self,
        actual: Stamp,
        opaque: &mut ViewBinnedRenderPhases<Opaque3d>,
        prepass: &mut ViewBinnedRenderPhases<Opaque3dPrepass>,
    ) -> Result<NativeHeld, &'static str> {
        if actual != self.stamp {
            return Err("stale or foreign native owner transaction");
        }
        let current_opaque = opaque
            .get_mut(&actual.view)
            .ok_or("main opaque phase absent")?;
        let current_prepass = prepass
            .get_mut(&actual.view)
            .ok_or("main depth/MV phase absent")?;
        self.opaque.verify(current_opaque, &self.owners)?;
        self.prepass.verify(current_prepass, &self.owners)?;
        Ok(NativeHeld {
            stamp: actual,
            opaque: Some(self.opaque.detach(current_opaque)),
            prepass: Some(self.prepass.detach(current_prepass)),
        })
    }
}

#[must_use = "restore both native phase maps, then verify complete() before Early"]
pub(super) struct NativeHeld {
    stamp: Stamp,
    opaque: Option<Held<Opaque3d>>,
    prepass: Option<Held<Opaque3dPrepass>>,
}

impl NativeHeld {
    pub(super) fn restore_prepass(
        &mut self,
        actual: Stamp,
        phases: &mut ViewBinnedRenderPhases<Opaque3dPrepass>,
    ) -> Result<(), &'static str> {
        restore(
            actual == self.stamp,
            phases.get_mut(&actual.view),
            &mut self.prepass,
        )
    }

    pub(super) fn restore_opaque(
        &mut self,
        actual: Stamp,
        phases: &mut ViewBinnedRenderPhases<Opaque3d>,
    ) -> Result<(), &'static str> {
        if self.prepass.is_some() {
            return Err("opaque restore preceded the native prepass restore");
        }
        restore(
            actual == self.stamp,
            phases.get_mut(&actual.view),
            &mut self.opaque,
        )
    }

    pub(super) fn restore_remaining(
        &mut self,
        opaque: &mut ViewBinnedRenderPhases<Opaque3d>,
        prepass: &mut ViewBinnedRenderPhases<Opaque3dPrepass>,
    ) -> Result<(), &'static str> {
        if self.prepass.is_some() {
            self.restore_prepass(self.stamp, prepass)?;
        }
        if self.opaque.is_some() {
            self.restore_opaque(self.stamp, opaque)?;
        }
        Ok(())
    }

    pub(super) fn complete(&self) -> bool {
        self.prepass.is_none() && self.opaque.is_none()
    }
}

fn restore<P: BinnedPhaseItem>(
    matched: bool,
    phase: Option<&mut BinnedRenderPhase<P>>,
    token: &mut Option<Held<P>>,
) -> Result<(), &'static str> {
    if !matched {
        return Err("stale or foreign native restore");
    }
    let phase = phase.ok_or("held native phase absent")?;
    token
        .as_ref()
        .ok_or("native bin restore is repeated")?
        .verify_missing(phase)?;
    token.take().expect("checked owned token").restore(phase);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        core_pipeline::{
            core_3d::{Opaque3dBatchSetKey, Opaque3dBinKey},
            prepass::{OpaqueNoLightmap3dBatchSetKey, OpaqueNoLightmap3dBinKey},
        },
        render::{
            batching::gpu_preprocessing::GpuPreprocessingMode,
            render_phase::{BinnedRenderPhaseType, DrawFunctionId, InputUniformIndex},
            render_resource::CachedRenderPipelineId,
        },
    };

    fn entity(id: u32) -> MainEntity {
        Entity::from_raw_u32(id).unwrap().into()
    }

    fn owner(id: u32, mesh_index: u128) -> Owner {
        let mesh = AssetId::<Mesh>::Uuid {
            uuid: bevy::asset::uuid::Uuid::from_u128(mesh_index),
        };
        Owner {
            entity: entity(id),
            mesh,
            material: mesh.untyped(),
        }
    }

    fn add_opaque(phase: &mut BinnedRenderPhase<Opaque3d>, owner: Owner) {
        phase.add(
            Opaque3dBatchSetKey {
                pipeline: CachedRenderPipelineId::INVALID,
                draw_function: DrawFunctionId(0),
                material_bind_group_index: None,
                slabs: Default::default(),
                lightmap_slab: None,
            },
            Opaque3dBinKey {
                asset_id: owner.mesh.untyped(),
            },
            (Entity::PLACEHOLDER, owner.entity),
            InputUniformIndex(0),
            BinnedRenderPhaseType::UnbatchableMesh,
        );
    }

    fn add_depth(phase: &mut BinnedRenderPhase<Opaque3dPrepass>, owner: Owner, bind_group: u32) {
        phase.add(
            OpaqueNoLightmap3dBatchSetKey {
                pipeline: CachedRenderPipelineId::INVALID,
                draw_function: DrawFunctionId(0),
                material_bind_group_index: Some(bind_group),
                slabs: Default::default(),
            },
            OpaqueNoLightmap3dBinKey {
                asset_id: owner.mesh.untyped(),
            },
            (Entity::PLACEHOLDER, owner.entity),
            InputUniformIndex(0),
            BinnedRenderPhaseType::UnbatchableMesh,
        );
    }

    type BinSnapshot<P> = Vec<(Key<P>, Vec<(MainEntity, Entity)>)>;

    fn ordered<P: BinnedPhaseItem>(phase: &BinnedRenderPhase<P>) -> BinSnapshot<P> {
        phase
            .unbatchable_meshes
            .iter()
            .map(|(key, value)| {
                (
                    key.clone(),
                    value
                        .entities
                        .iter()
                        .map(|(&main, &render)| (main, render))
                        .collect(),
                )
            })
            .collect()
    }

    #[test]
    fn closes_actual_shared_bins_and_restores_exact_order_across_both_phases() {
        let [first, second, third, ordinary] =
            [owner(1, 11), owner(2, 11), owner(3, 33), owner(4, 44)];
        let view = RetainedViewEntity::new(entity(9), None, 0);
        let stamp = Stamp {
            view,
            frame: 100,
            segment: 7,
            tick: 42,
        };
        let mut opaque = ViewBinnedRenderPhases::<Opaque3d>::default();
        let mut depth = ViewBinnedRenderPhases::<Opaque3dPrepass>::default();
        opaque.prepare_for_new_frame(view, GpuPreprocessingMode::PreprocessingOnly);
        depth.prepare_for_new_frame(view, GpuPreprocessingMode::PreprocessingOnly);
        for owner in [first, ordinary, second, third] {
            add_opaque(opaque.get_mut(&view).unwrap(), owner);
        }
        for (owner, bind_group) in [(ordinary, 4), (second, 2), (first, 1), (third, 3)] {
            add_depth(depth.get_mut(&view).unwrap(), owner, bind_group);
        }
        let admit_one = HashMap::from([(first.entity, &first)]);
        assert!(collect_bins(&opaque[&view], &admit_one, |_, _, _| true).is_err());
        let expected_opaque = ordered(&opaque[&view]);
        let expected_depth = ordered(&depth[&view]);
        let admitted = [first, second, third];
        let closure = admitted.map(|owner| owner.entity);
        let by_entity: HashMap<_, _> = admitted.iter().map(|owner| (owner.entity, owner)).collect();
        let plan = |opaque: &ViewBinnedRenderPhases<Opaque3d>,
                    depth: &ViewBinnedRenderPhases<Opaque3dPrepass>| {
            let op = collect_bins(&opaque[&view], &by_entity, |_, key, owner| {
                key.asset_id == owner.mesh.untyped()
            })
            .unwrap();
            let dp = collect_bins(&depth[&view], &by_entity, |_, key, owner| {
                key.asset_id == owner.mesh.untyped()
            })
            .unwrap();
            assert_eq!((op.len(), dp.len()), (2, 3));
            Prepared::inspect(stamp, opaque, depth, &closure, op, dp).unwrap()
        };
        let stale = Stamp {
            frame: stamp.frame + 1,
            ..stamp
        };
        assert!(
            plan(&opaque, &depth)
                .commit(stale, &mut opaque, &mut depth)
                .is_err()
        );
        assert!(ordered(&opaque[&view]) == expected_opaque);
        assert!(ordered(&depth[&view]) == expected_depth);
        let mut held = plan(&opaque, &depth)
            .commit(stamp, &mut opaque, &mut depth)
            .unwrap();
        assert_eq!(
            (
                opaque[&view].unbatchable_meshes.len(),
                depth[&view].unbatchable_meshes.len()
            ),
            (1, 1)
        );
        assert!(held.restore_opaque(stamp, &mut opaque).is_err());
        held.restore_prepass(stamp, &mut depth).unwrap();
        assert!(!held.complete());
        held.restore_opaque(stamp, &mut opaque).unwrap();
        assert!(held.complete());
        assert!(ordered(&opaque[&view]) == expected_opaque);
        assert!(ordered(&depth[&view]) == expected_depth);

        // Simulate interruption after only the depth/MV phase has returned.
        let mut partial = plan(&opaque, &depth)
            .commit(stamp, &mut opaque, &mut depth)
            .unwrap();
        partial.restore_prepass(stamp, &mut depth).unwrap();
        partial.restore_remaining(&mut opaque, &mut depth).unwrap();
        assert!(partial.complete());
        assert!(ordered(&opaque[&view]) == expected_opaque);
        assert!(ordered(&depth[&view]) == expected_depth);
    }

    #[test]
    fn scratch_lends_only_requested_bins_and_restores_after_a_private_draw() {
        let [first, second, ordinary] = [owner(1, 11), owner(2, 11), owner(3, 33)];
        let key = RetainedViewEntity::new(entity(9), None, 0);
        let mut phases = ViewBinnedRenderPhases::<Opaque3d>::default();
        let mut draw_only = ViewBinnedRenderPhases::<Opaque3d>::default();
        phases.prepare_for_new_frame(key, GpuPreprocessingMode::PreprocessingOnly);
        draw_only.prepare_for_new_frame(key, GpuPreprocessingMode::PreprocessingOnly);
        let phase = phases.get_mut(&key).unwrap();
        for source in [first, ordinary, second] {
            add_opaque(phase, source);
        }
        let expected = ordered(phase);
        let wanted = HashMap::from([(first.entity, &first), (second.entity, &second)]);
        let closure = wanted.keys().copied().collect::<HashSet<_>>();
        let bins = collect_bins(phase, &wanted, |_, key, owner| {
            key.asset_id == owner.mesh.untyped()
        })
        .unwrap();
        let plan = Plan::inspect(phase, bins, &closure).unwrap();
        plan.verify(phase, &closure).unwrap();
        let mut held = plan.detach(phase);
        let selected = draw_only.get_mut(&key).unwrap();
        held.lend_to(selected);
        assert!(ordered(selected) == [expected[0].clone()]);
        assert!(ordered(phase) == [expected[1].clone()]);
        held.take_back(selected).unwrap();
        assert!(selected.is_empty());
        held.verify_missing(phase).unwrap();
        held.restore(phase);
        assert!(ordered(phase) == expected);
    }

    #[test]
    fn raw_only_scratch_keeps_all_unselected_opaque_bins() {
        let view = RetainedViewEntity::new(entity(9), None, 0);
        let mut phases = ViewBinnedRenderPhases::<Opaque3d>::default();
        let mut scratch = ViewBinnedRenderPhases::<Opaque3d>::default();
        phases.prepare_for_new_frame(view, GpuPreprocessingMode::PreprocessingOnly);
        scratch.prepare_for_new_frame(view, GpuPreprocessingMode::PreprocessingOnly);
        let ordinary = owner(1, 11);
        let phase = phases.get_mut(&view).unwrap();
        add_opaque(phase, ordinary);
        let order = ordered(phase);
        assert!(Plan::inspect(phase, Vec::new(), &HashSet::from([ordinary.entity])).is_err());

        let selected = HashSet::new();
        let plan = Plan::inspect(phase, Vec::new(), &selected).unwrap();
        plan.verify(phase, &selected).unwrap();
        let mut held = plan.detach(phase);
        let draw_only = scratch.get_mut(&view).unwrap();
        held.lend_to(draw_only);
        assert!(draw_only.is_empty());
        held.take_back(draw_only).unwrap();
        held.verify_missing(phase).unwrap();
        held.restore(phase);
        assert!(ordered(phase) == order);
    }
}
