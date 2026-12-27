//! Turning a posed person's head towards something (row 756).
use super::{AnyResult, Node, Source, VertexBuffers, skin_vertex};
use bevy::prelude::*;

/// Where a crowd's heads turn, in a person's own frame (+Z ahead, +Y up),
/// and how far they go there from the clip's own pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) towards: Vec3,
    pub(crate) weight: f32,
}

/// The head joint, what hangs from it and the vertices these move.
#[derive(Clone, Debug)]
pub(crate) struct Head {
    joint: usize,
    bind: Mat4,
    carried: Vec<usize>,
    vertices: Vec<usize>,
}

fn hangs_from(nodes: &[Node], mut node: usize, ancestor: usize) -> bool {
    // The reader verified that parent chains end.
    loop {
        if node == ancestor {
            return true;
        }
        match nodes[node].parent {
            Some(parent) => node = parent,
            None => return false,
        }
    }
}

impl Source {
    /// The joint 0x763384 names for the crowd's look controller.
    pub(crate) fn head(&self) -> Option<Head> {
        let name = b"Bip_01 Head";
        let joint = self.names.iter().position(|joint| joint == name)?;
        let bind = Mat4::from_cols_array(&self.inverse[joint]);
        if bind.determinant().abs() < 1e-8 {
            return None;
        }
        let node = self.named_node(name).ok()?;
        let carried = |name: &Vec<u8>| self.named_node(name).is_ok_and(|n| hangs_from(&self.nodes, n, node));
        let carried: Vec<_> = (0..self.names.len()).filter(|&i| carried(&self.names[i])).collect();
        let moved = |i: &usize| {
            let mut influences = self.skin.weights[*i].iter().zip(&self.skin.joints[*i]);
            influences.any(|(&weight, &joint)| weight != 0. && carried.contains(&usize::from(joint)))
        };
        Some(Head {
            joint,
            bind: bind.inverse(),
            vertices: (0..self.positions.len()).filter(moved).collect(),
            carried,
        })
    }

    /// Skins the head alone anew, for a palette with the head turned.
    pub(crate) fn deform_head(&self, head: &Head, palette: &[[f32; 16]], frame: &mut VertexBuffers) -> AnyResult<()> {
        for &i in &head.vertices {
            (frame.positions[i], frame.normals[i]) = skin_vertex(
                self.positions[i], self.render_normals[i], &self.skin.weights[i], &self.skin.joints[i], palette,
            )?;
        }
        Ok(())
    }
}

/// 0x752C60: the head's X axis points up, its Z axis away from the target.
fn facing(towards: Vec3) -> Option<Quat> {
    let side = Vec3::Y.cross(towards).try_normalize()?;
    let up = towards.cross(side);
    Some(Quat::from_mat3(&Mat3::from_cols(up, side, -towards)))
}

impl Head {
    fn rotation(&self, palette: &[[f32; 16]]) -> (Quat, Vec3) {
        let world = Mat4::from_cols_array(&palette[self.joint]) * self.bind;
        let (_, rotation, origin) = world.to_scale_rotation_translation();
        (rotation.normalize(), origin)
    }

    /// Lays the look over the head of a skinning palette.
    pub(crate) fn turn(&self, palette: &mut [[f32; 16]], look: Look) {
        let Some(goal) = look.towards.try_normalize().and_then(facing) else { return };
        let (from, origin) = self.rotation(palette);
        let turned = from.slerp(goal, look.weight.clamp(0., 1.)) * from.inverse();
        let turn = Mat4::from_translation(origin) * Mat4::from_quat(turned) * Mat4::from_translation(-origin);
        for &joint in &self.carried {
            palette[joint] = (turn * Mat4::from_cols_array(&palette[joint])).to_cols_array();
        }
    }

    /// Which way the head of a palette faces.
    #[cfg(test)]
    pub(crate) fn faces(&self, palette: &[[f32; 16]]) -> [Vec3; 2] {
        let (rotation, _) = self.rotation(palette);
        [rotation * -Vec3::Z, rotation * Vec3::X]
    }
}
