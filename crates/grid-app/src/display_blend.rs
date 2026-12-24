//! `grid::display_blend`: the shader functions that blend a transparent card on
//! display values, as the original does (docs/LIGHT_SHAFTS.md "Blending").
use bevy::{asset::uuid_handle, prelude::*};

const SHADER: Handle<Shader> = uuid_handle!("0d5b7c1e-94a2-4f38-8e61-b3f0c27a9d54");

/// Makes the functions importable. Every material that uses them calls this.
pub(crate) fn install(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let shader = Shader::from_wgsl(include_str!("display_blend.wgsl"), "grid_display_blend.wgsl");
    app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader)?;
    Ok(())
}
