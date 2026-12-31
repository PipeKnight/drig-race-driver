//! Adds the authored lamp signal in the Type2 scene's display domain.
use bevy::{
    prelude::*,
    shader::{ShaderImport, Source as ShaderSource},
};

pub(super) const DISPLAY_SIGNAL: f32 = -1.;

#[derive(Default, Resource)]
pub(super) struct DisplayLamp {
    pub ready: bool,
    refused: bool,
}

pub(super) fn install(app: &mut App, track_grade: bool) {
    if track_grade && crate::dev::var("GRID_LAMP_SOURCE_DISPLAY").as_deref() != Ok("legacy") {
        // Track light specialization runs in Update. Extend the material
        // module only after it has installed its point/spot routines.
        app.init_resource::<DisplayLamp>()
            .add_systems(PostUpdate, patch_material_shader);
    }
}

pub(super) fn patch_material_shader(world: &mut World) {
    let state = world.resource::<DisplayLamp>();
    if state.ready || state.refused || !crate::night_lights::shader_extensions_ready(world) {
        return;
    }
    let found = {
        let shaders = world.resource::<Assets<Shader>>();
        let mut matching = shaders.iter().filter(|(_, shader)| {
            shader.import_path == ShaderImport::Custom("bevy_pbr::pbr_functions".into())
        });
        let Some((id, shader)) = matching.next() else {
            return;
        };
        matching.next().is_none().then(|| (id, shader.clone()))
    };
    let Some((id, mut original)) = found else {
        world.resource_mut::<DisplayLamp>().refused = true;
        eprintln!("lamp_display shader=refused reason=ambiguous-material-module");
        return;
    };
    let patched = match &original.source {
        ShaderSource::Wgsl(wgsl) => patch_output(wgsl),
        _ => None,
    };
    if let Some(patched) = patched {
        original.source = ShaderSource::Wgsl(patched.into());
        world
            .resource_mut::<Assets<Shader>>()
            .insert(id, original)
            .expect("existing material shader ID");
        world.resource_mut::<DisplayLamp>().ready = true;
        println!("lamp_display shader=patched domain=display composition=source-signal");
    } else {
        world.resource_mut::<DisplayLamp>().refused = true;
        eprintln!("lamp_display shader=refused reason=unsupported-material-output");
    }
}

/// The added code is compiled only for materials with a negative emissive
/// exposure weight ([`DISPLAY_SIGNAL`], the lamps): the vendored material key
/// sets the shader def. In every standard material it cost the card 0.4 ms a
/// frame at 1440p.
fn patch_output(source: &str) -> Option<String> {
    const IMPORT: &str = "#import bevy_render::maths::{E, powsafe}";
    const STORAGE: &str =
        "    emissive_light = emissive_light * mix(1.0, view_bindings::view.exposure, emissive.a);";
    const TOTAL: &str = "    output_color = vec4<f32>(
        (view_bindings::view.exposure * (transmitted_light + direct_light + indirect_light)) + emissive_light,
        output_color.a
    );";
    if [IMPORT, STORAGE, TOTAL].iter().any(|marker| source.matches(marker).count() != 1) {
        return None;
    }
    let only_lamps = |lamp: &str, other: &str| format!("#ifdef DRIG_DISPLAY_SIGNAL\n{lamp}\n#else\n{other}\n#endif");
    Some(source
        .replacen(IMPORT, &format!("{IMPORT}\n#import bevy_render::color_operations as grid_srgb"), 1)
        .replacen(STORAGE, &only_lamps("    // The signal is a display value: no exposure.", STORAGE), 1)
        .replacen(TOTAL, &only_lamps("    let grid_lit = view_bindings::view.exposure * (transmitted_light + direct_light + indirect_light);
    let grid_encoded = grid_srgb::linear_to_srgb(max(grid_lit, vec3(0.0)));
    output_color = vec4<f32>(grid_srgb::srgb_to_linear(grid_encoded + emissive_light), output_color.a);", TOTAL), 1))
}

#[cfg(test)]
mod tests {
    /// Every other material keeps the shader it has without lamps.
    #[test]
    fn the_signal_is_compiled_for_lamps_only() {
        let source = include_str!("../../../../third_party/bevy_pbr/src/render/pbr_functions.wgsl").replace("\r\n", "\n");
        let patched = super::patch_output(&source).expect("the anchors of the vendored shader");
        let (mut others, mut lamps, mut inside) = (Vec::new(), 0, None);
        for line in patched.lines() {
            match (line, inside) {
                ("#ifdef DRIG_DISPLAY_SIGNAL", _) => inside = Some(true),
                ("#else", Some(true)) => inside = Some(false),
                ("#endif", Some(false)) => inside = None,
                (_, Some(true)) => lamps += 1,
                ("#import bevy_render::color_operations as grid_srgb", _) => {}
                _ => others.push(line),
            }
        }
        assert_eq!(others, source.lines().collect::<Vec<_>>());
        assert_eq!(lamps, 4);
        assert_eq!(super::patch_output("no anchors"), None);
    }
}
