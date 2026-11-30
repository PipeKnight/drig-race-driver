// DRIG patch (F874): bind group cache (third_party/README.md).
pub mod drig_bind_group_cache;
mod fog;
mod gpu_preprocess;
mod light;
pub(crate) mod mesh;
mod mesh_bindings;
mod mesh_view_bindings;
mod morph;
pub(crate) mod skin;

pub use fog::*;
pub use gpu_preprocess::*;
pub use light::*;
pub use mesh::*;
pub use mesh_bindings::MeshLayouts;
pub use mesh_view_bindings::*;
pub use morph::*;
pub use skin::{
    drig_skin_uniform_choice, extract_skins, prepare_skins, skins_use_uniform_buffers, SkinUniforms,
    MAX_JOINTS,
};
