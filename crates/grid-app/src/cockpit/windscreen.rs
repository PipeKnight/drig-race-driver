//! Cockpit panes use the shared encoded transparent span where available.
use bevy::{
    asset::uuid_handle,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

pub(crate) const SHADER: Handle<Shader> = uuid_handle!("e19e49f8-290e-426b-b8cb-eca9ba215020");

#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub(crate) struct Pane {}

pub(crate) type Material = ExtendedMaterial<StandardMaterial, Pane>;

impl MaterialExtension for Pane {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub(crate) fn install(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("windscreen.wgsl"), "grid_windscreen.wgsl"),
    )?;
    crate::car_reflection_overlay::lamp_linear_trial::encoded_lamp_owner::install_windscreens(app)?;
    app.add_plugins(MaterialPlugin::<Material>::default());
    Ok(())
}
