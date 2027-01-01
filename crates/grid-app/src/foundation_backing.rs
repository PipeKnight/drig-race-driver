//! Shared source mesh-family coverage trial and retained legacy backing diagnostic.
//! Raw4x/cheap-rule1x coverage, explicit auxiliary policies; no original runtime parity claim.
use bevy::{
    app::AppExit,
    asset::{AssetId, uuid_handle},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::{ClusteredDecal, NotShadowCaster},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey},
    prelude::*,
    render::{batching::NoAutomaticBatching, render_resource::*},
    shader::{ShaderDefVal, ShaderRef},
};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
pub(crate) const TARGET: &str = "objects/building_grandstand_01_j_01";
pub(crate) const SHADER: Handle<Shader> = uuid_handle!("567492aa-d1c9-4f1f-b099-d577bb8012be");
const AUX_SHADER: Handle<Shader> = uuid_handle!("2b79be9e-6d23-4b78-a9d5-15654a286c7b");
const CUTOUT_SHADER: Handle<Shader> = uuid_handle!("d50dbfd0-18e1-4ae1-b6f8-64dfb2fe2385");
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Off,
    Control,
    RawA2c,
}
impl Mode {
    pub(crate) fn parse(s: &str) -> Result<Self, &'static str> {
        match s {
            "off" => Ok(Self::Off),
            "control" => Ok(Self::Control),
            "raw-a2c" => Ok(Self::RawA2c),
            _ => Err("--foundation-backing needs off, control or raw-a2c"),
        }
    }
    pub(crate) fn validate(
        self,
        c: super::foundation_front::Context,
        front: super::foundation_front::Mode,
    ) -> Result<(), &'static str> {
        if self == Self::Off {
            return Ok(());
        }
        super::foundation_front::Mode::Control.validate(c)?;
        if front != super::foundation_front::Mode::SourceFront {
            return Err(
                "active backing requires explicit fixed SourceFront composite in both arms",
            );
        }
        Ok(())
    }
}
#[derive(Resource, Clone)]
pub(crate) struct Fixture {
    pub mode: Mode,
    pub stopping: Arc<AtomicBool>,
}
#[derive(AsBindGroup, Clone, Debug)]
#[bind_group_data(bool)]
pub(crate) struct RawBindings {
    #[uniform(100)]
    marker: Vec4,
    #[uniform(101, visibility(fragment))]
    light: crate::mapped_ornament::Terms,
    #[texture(102, visibility(fragment))]
    #[sampler(103, visibility(fragment))]
    specular: Option<Handle<Image>>,
    authored: bool,
    cheap: bool,
    #[uniform(104, visibility(fragment))]
    loading: crate::mapped_ornament::LoadingLight,
    // AsBindGroup requires a texture paired with the image's sampler.
    // The alpha shader uses the material's diffuse texture at binding 1.
    #[sampler(105, visibility(fragment))]
    #[texture(106, visibility(fragment))]
    cutout_sampler: Option<Handle<Image>>,
    ordered_samples: bool,
    // Binding equals mapped_ornament::TIMELINE_BINDING; stripped where the
    // device lacks fragment storage buffers.
    #[storage(113, read_only, visibility(fragment))]
    timeline: Handle<bevy::render::storage::ShaderBuffer>,
}

impl From<&RawBindings> for bool {
    fn from(material: &RawBindings) -> Self {
        material.cheap
    }
}

/// Material extension: the raw bindings plus whether the authored terms read
/// the timeline sample from the shared TIMELINE_LIGHT buffer, as the mapped
/// ornaments do. Without it the timeline rewrites each material, and every
/// write re-prepares the material and re-marks its meshes.
#[derive(Asset, TypePath, Clone, Debug)]
pub(crate) struct RawPass {
    bindings: RawBindings,
    shared_timeline: bool,
    /// The authored terms have full weight for the whole race, so the shader leaves the engine's own
    /// lighting out (row 903). False where the engine's lighting still takes over at dusk.
    full_weight: bool,
}

impl AsBindGroup for RawPass {
    type Data = (bool, bool, bool);
    type Param = <RawBindings as AsBindGroup>::Param;

    fn label() -> &'static str { "RawPass" }

    fn bind_group_data(&self) -> Self::Data {
        (self.bindings.bind_group_data(), self.shared_timeline, self.full_weight)
    }

    fn unprepared_bind_group(
        &self,
        layout: &BindGroupLayout,
        device: &bevy::render::renderer::RenderDevice,
        param: &mut bevy::ecs::system::SystemParamItem<'_, '_, Self::Param>,
        force_no_bindless: bool,
    ) -> Result<UnpreparedBindGroup, AsBindGroupError> {
        let mut bindings = self.bindings.unprepared_bind_group(layout, device, param, force_no_bindless)?;
        if !crate::mapped_ornament::timeline_layout_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| *slot != crate::mapped_ornament::TIMELINE_BINDING);
        }
        Ok(bindings)
    }

    fn bind_group_layout_entries(
        device: &bevy::render::renderer::RenderDevice,
        force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        let mut entries = RawBindings::bind_group_layout_entries(device, force_no_bindless);
        if !crate::mapped_ornament::timeline_layout_supported(device) {
            entries.retain(|entry| entry.binding != crate::mapped_ornament::TIMELINE_BINDING);
        }
        entries
    }
}
pub(crate) type RawMaterial = ExtendedMaterial<StandardMaterial, RawPass>;
impl MaterialExtension for RawPass {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef { AUX_SHADER.into() }
    fn enable_prepass() -> bool { true }
    fn enable_shadows() -> bool { true }
    fn reads_view_transmission_texture(&self) -> bool {
        self.bindings.ordered_samples
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let (cheap, shared_timeline, full_weight) = key.bind_group_data;
        if cheap && crate::mapped_ornament::specialize_cheap(
            d, key.mesh_key, &SHADER, None, "GRID_SCENERY_CHEAP_MESH",
        ) {
            return Ok(());
        }
        // Never panic in specialisation: a variant the source coverage does not know (an
        // unexpected pass or sample count) keeps Bevy's stock descriptor and logs once.
        if let Err(why) = specialize_source(d, key.mesh_key) {
            static WARNED: AtomicBool = AtomicBool::new(false);
            if !WARNED.swap(true, Ordering::Relaxed) {
                println!("source_coverage unsupported_variant samples={} reason={why:?} fallback=stock_descriptor", d.multisample.count);
            }
        }
        if let Some(fragment) = d.fragment.as_mut().filter(|f| f.shader == SHADER) {
            let words = crate::dev::var("GRID_RAW_SHADER").unwrap_or_default();
            lighting_defs(&mut fragment.shader_defs, full_weight && !crate::hide_materials::raw_trial(), &words);
        }
        if shared_timeline && let Some(fragment) = d.fragment.as_mut().filter(|f| f.shader == SHADER) {
            fragment.shader_defs.push("GRID_SHARED_TIMELINE".into());
            if crate::hide_materials::raw_trial() {
                fragment.shader_defs.push("GRID_RAW_TRIAL".into());
            }
        }
        Ok(())
    }
}
/// Row 903: at full authored weight the engine's lighting is not compiled in (`GRID_AUTHORED_ONLY`); only
/// skipping it at run time did not stop the Adreno 740's freezes. No scene spawns a clustered decal
/// (scene_setup.rs refuses them), so the loop over them is left out too. `GRID_RAW_SHADER` and, for the
/// mapped ornaments (row 985), `GRID_ORNAMENT_SHADER` (developer switches) bring them back for comparisons:
/// `twice` the engine's lighting, `decals` the loop.
pub(crate) fn lighting_defs(defs: &mut Vec<ShaderDefVal>, full_weight: bool, words: &str) {
    let has = |word| words.split(',').any(|w| w.trim() == word);
    if full_weight && has_def(defs, "VERTEX_UVS_A") && !has("twice") {
        defs.push("GRID_AUTHORED_ONLY".into());
    }
    if has("decals") {
        defs.push("GRID_RAW_DECALS".into());
    }
}
pub(crate) fn def_name(d: &ShaderDefVal) -> &str {
    match d {
        ShaderDefVal::Bool(s, _) | ShaderDefVal::Int(s, _) | ShaderDefVal::UInt(s, _) => s,
    }
}
fn forbidden(defs: &[ShaderDefVal]) -> bool {
    // VISIBILITY_RANGE_DITHER is admitted: both shaders apply Bevy's dither
    // (ornament level fades).
    const BAD: [&str; 9] = [
        "MAY_DISCARD",
        "PREMULTIPLY_ALPHA",
        "OIT_ENABLED",
        "PREPASS_PIPELINE",
        "DEFERRED_PREPASS",
        "FORWARD_DECAL",
        "MESHLET_MESH_MATERIAL_PASS",
        "READS_VIEW_TRANSMISSION_TEXTURE",
        "BLEND_PREMULTIPLIED_ALPHA",
    ];
    defs.iter().any(|d| BAD.contains(&def_name(d)))
}
/// Preserve the stock forward colour domain. HDR stays linear for camera postprocessing;
/// non-HDR keeps stock in-shader postlighting and hardware sRGB attachment encoding.
fn forward_colour(target: &ColorTargetState, defs: &[ShaderDefVal]) -> Result<(), &'static str> {
    if !matches!(target.format, TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba16Float)
        || target.write_mask != ColorWrites::ALL {
        return Err("source coverage needs RGBA8sRGB or HDR16F/all colour lanes");
    }
    if target.format == TextureFormat::Rgba16Float && has_def(defs, "TONEMAP_IN_SHADER") {
        return Err("HDR source coverage must retain linear stock postlighting; no in-shader tonemap");
    }
    Ok(())
}
fn attachment(d: &RenderPipelineDescriptor) -> Result<(), &'static str> {
    let f = d.fragment.as_ref().ok_or("no fragment")?;
    if f.targets.len() != 1 {
        return Err("one colour target required");
    }
    let t = f.targets[0].as_ref().ok_or("no colour target")?;
    forward_colour(t, &f.shader_defs)?;
    if d.multisample.count < 2 {
        return Err("source raw coverage requires MSAA (2x or 4x)");
    }
    let z = d.depth_stencil.as_ref().ok_or("no scene depth")?;
    if z.format != TextureFormat::Depth32Float
        || z.depth_compare != Some(CompareFunction::GreaterEqual)
        || z.depth_write_enabled != Some(true)
    {
        return Err("Depth32/reverseLEQUAL/write required");
    }
    if forbidden(&d.vertex.shader_defs) || forbidden(&f.shader_defs) {
        return Err("unsupported auxiliary/alpha variant");
    }
    Ok(())
}
fn source_blend() -> BlendState {
    BlendState {
        color: BlendComponent {
            src_factor: BlendFactor::One,
            dst_factor: BlendFactor::Zero,
            operation: BlendOperation::Add,
        },
        alpha: BlendComponent {
            src_factor: BlendFactor::Zero,
            dst_factor: BlendFactor::Zero,
            operation: BlendOperation::Add,
        },
    }
}
fn remaps(defs: &[ShaderDefVal]) -> usize {
    defs.iter()
        .filter(|d| def_name(d) == "ALPHA_TO_COVERAGE")
        .count()
}
fn active_remap(defs: &[ShaderDefVal]) -> bool {
    remaps(defs) == 1
        && defs
            .iter()
            .any(|d| matches!(d,ShaderDefVal::Bool(name,true) if name=="ALPHA_TO_COVERAGE"))
}
fn specialize_raw(d: &mut RenderPipelineDescriptor) -> Result<(), &'static str> {
    attachment(d)?;
    let f = d.fragment.as_ref().unwrap();
    if f.shader != SHADER
        || !d.multisample.alpha_to_coverage_enabled
        || !active_remap(&d.vertex.shader_defs)
        || !active_remap(&f.shader_defs)
    {
        return Err("expected exact A2C source variant/custom fragment");
    }
    // ALL checks above; keep every other define, shader import, cull and bias unchanged.
    d.vertex
        .shader_defs
        .retain(|v| def_name(v) != "ALPHA_TO_COVERAGE");
    let f = d.fragment.as_mut().unwrap();
    f.shader_defs.retain(|v| def_name(v) != "ALPHA_TO_COVERAGE");
    f.targets[0].as_mut().unwrap().blend = Some(source_blend());
    Ok(())
}
fn has_def(defs: &[ShaderDefVal], name: &str) -> bool {
    defs.iter().any(|d| def_name(d) == name && !matches!(d, ShaderDefVal::Bool(_, false)))
}
fn source_depth(d: &RenderPipelineDescriptor) -> Result<(), &'static str> {
    let z = d.depth_stencil.as_ref().ok_or("source coverage missing depth")?;
    if z.format != TextureFormat::Depth32Float || z.depth_write_enabled != Some(true)
        || z.depth_compare != Some(CompareFunction::GreaterEqual) {
        return Err("source coverage requires Depth32/write/reverseLEQUAL");
    }
    if d.primitive.cull_mode.is_some() { return Err("mesh source family requires no face culling"); }
    Ok(())
}

/// Actual descriptor routing precedes the old forward4x validator: shadows use
/// the prepass hook but have no colour target and are not main1x coverage.
fn specialize_source(d: &mut RenderPipelineDescriptor, key: MeshPipelineKey) -> Result<(), &'static str> {
    let f = d.fragment.as_ref().ok_or("coverage requires a fragment for alpha ownership")?;
    let aux = has_def(&d.vertex.shader_defs, "PREPASS_PIPELINE") || has_def(&f.shader_defs, "PREPASS_PIPELINE");
    if aux {
        // Bevy also emits DEFERRED_PREPASS for an ordinary forward view that
        // binds a G-buffer. Only a prepass descriptor writes that G-buffer.
        if has_def(&d.vertex.shader_defs, "DEFERRED_PREPASS")
            || has_def(&f.shader_defs, "DEFERRED_PREPASS")
        {
            return Err("source coverage trial has no deferred G-buffer shader");
        }
        return specialize_auxiliary(d, key);
    }
    // Any multisampled main pass (the player's 2x or the default 4x) owns hardware A2C.
    if d.multisample.count > 1 { return specialize_raw(d); }
    specialize_main_one(d)
}

/// Saved mesh cheap mask16's strictGREATER.25 coverage rule is an explicit
/// source-backed adaptation, NOT proof the original chose it when MSAA was off.
fn specialize_main_one(d: &mut RenderPipelineDescriptor) -> Result<(), &'static str> {
    source_depth(d)?;
    let f = d.fragment.as_ref().ok_or("no main fragment")?;
    let t = f.targets.first().and_then(Option::as_ref).ok_or("no main colour")?;
    forward_colour(t, &f.shader_defs)?;
    if d.multisample.count != 1 || d.multisample.alpha_to_coverage_enabled
        || f.shader != SHADER || f.targets.len() != 1 || t.write_mask != ColorWrites::ALL
        || remaps(&d.vertex.shader_defs) != 0 || remaps(&f.shader_defs) != 0 {
        return Err("source cheap coverage needs actual1x colour/no hardware A2C");
    }
    const BAD: [&str; 5] = ["PREMULTIPLY_ALPHA", "OIT_ENABLED", "PREPASS_PIPELINE",
        "FORWARD_DECAL", "MESHLET_MESH_MATERIAL_PASS"];
    if d.vertex.shader_defs.iter().chain(&f.shader_defs).any(|v| BAD.contains(&def_name(v))) {
        return Err("unsupported source cheap main variant");
    }
    if !has_def(&d.vertex.shader_defs, "MAY_DISCARD") || !has_def(&f.shader_defs, "MAY_DISCARD") {
        return Err("expected native1x A2C routing MAY_DISCARD");
    }
    let f = d.fragment.as_mut().unwrap();
    f.shader_defs.push("OBJECT_COVERAGE_QUARTER".into());
    f.targets[0].as_mut().unwrap().blend = Some(source_blend());
    Ok(())
}

fn specialize_auxiliary(d: &mut RenderPipelineDescriptor, key: MeshPipelineKey) -> Result<(), &'static str> {
    source_depth(d)?;
    let f = d.fragment.as_ref().ok_or("no auxiliary alpha fragment")?;
    if f.shader != AUX_SHADER || d.multisample.count != 1 || d.multisample.alpha_to_coverage_enabled {
        return Err("auxiliary coverage requires custom fragment/actual1x/no A2C");
    }
    const BAD: [&str; 6] = ["DEFERRED_PREPASS", "BINDLESS", "MESHLET_MESH_MATERIAL_PASS",
        "STANDARD_MATERIAL_NORMAL_MAP", "PREMULTIPLY_ALPHA", "OIT_ENABLED"];
    if d.vertex.shader_defs.iter().chain(&f.shader_defs).any(|v| BAD.contains(&def_name(v))) {
        return Err("unsupported source auxiliary layout");
    }
    let directional = key.contains(MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO)
        && key.contains(MeshPipelineKey::VIEW_PROJECTION_ORTHOGRAPHIC);
    let normal = key.contains(MeshPipelineKey::NORMAL_PREPASS);
    let motion = key.contains(MeshPipelineKey::MOTION_VECTOR_PREPASS);
    let rule = if directional {
        if !key.contains(MeshPipelineKey::DEPTH_PREPASS) || normal || motion || !f.targets.is_empty() {
            return Err("unexpected directional shadow outputs");
        }
        "OBJECT_AUX_CLIP_CSM_HALF"
    } else {
        if key.contains(MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO) || (!normal && !motion) {
            return Err("ambiguous depth-only/point-shadow pass is not admitted");
        }
        // Native camera normal/motion output locations are pinned Bevy0.19.1.
        if f.targets.iter().enumerate().any(|(i,t)| match t {
            Some(t) => t.blend.is_some() || t.write_mask != ColorWrites::ALL || match i {
                0 => !normal || t.format != TextureFormat::Rgb10a2Unorm,
                1 => !motion || t.format != TextureFormat::Rg16Float,
                _ => true,
            },
            None => (i == 0 && normal) || (i == 1 && motion),
        }) || (normal && f.targets.first().and_then(Option::as_ref).is_none())
            || (motion && f.targets.get(1).and_then(Option::as_ref).is_none()) {
            return Err("wrong camera prepass outputs");
        }
        "OBJECT_AUX_CLIP_QUARTER"
    };
    // Preserve all shadow bias/unclipped-depth state, targets, shaders and cull.
    d.fragment.as_mut().unwrap().shader_defs.push(rule.into());
    Ok(())
}

pub(crate) fn actual_pipeline(d: &RenderPipelineDescriptor, raw: bool) -> bool {
    if attachment(d).is_err() {
        return false;
    }
    let f = d.fragment.as_ref().unwrap();
    remaps(&d.vertex.shader_defs) == 0
        && remaps(&f.shader_defs) == 0
        && if raw {
            f.shader == SHADER
                && d.multisample.alpha_to_coverage_enabled
                && f.targets[0].as_ref().unwrap().blend == Some(source_blend())
        } else {
            f.shader != SHADER
                && !d.multisample.alpha_to_coverage_enabled
                && f.targets[0].as_ref().unwrap().blend.is_none()
        }
}
// Pinned PBR emission is multiplied by output alpha. Do not compare coverage
// with different emission radiance between Opaque and raw-alpha arms.
pub(crate) fn zero_material_emission(base: &StandardMaterial) -> bool {
    base.emissive.red == 0.
        && base.emissive.green == 0.
        && base.emissive.blue == 0.
        && base.emissive.alpha.is_finite()
        && base.emissive_exposure_weight.is_finite()
        && base.emissive_texture.is_none()
}
pub(crate) fn clustered_scene_admitted(decals: &Query<(), With<ClusteredDecal>>) -> bool {
    // Reject even invisible/texture-less decals: this is an explicit clean scene,
    // not an inference that a particular decal cannot reach this material.
    decals.is_empty()
}
fn admitted(base: &StandardMaterial) -> bool {
    base.alpha_mode == AlphaMode::Opaque
        && zero_material_emission(base)
        && base.base_color.alpha().to_bits() == 1f32.to_bits()
        && base.base_color_texture.is_some()
        && base.specular_transmission == 0.
        && base.diffuse_transmission == 0.
}
fn raw_material(base: &StandardMaterial) -> RawMaterial {
    assert!(admitted(base));
    let mut base = base.clone();
    base.alpha_mode = AlphaMode::AlphaToCoverage;
    RawMaterial {
        base,
        extension: RawPass {
            bindings: RawBindings { marker: Vec4::ZERO, light: Default::default(),
                specular: None, authored: false, cheap: false, loading: Default::default(),
                cutout_sampler: None, ordered_samples: false,
                timeline: crate::mapped_ornament::TIMELINE_LIGHT },
            shared_timeline: false,
            full_weight: false,
        },
    }
}
/// Permanent shared factory: caller selects exact source mesh-family members.
/// AlphaToCoverage routes4x to raw coverage and1x to MAY_DISCARD; specialization
/// chooses the explicit actual-sample backend. No panel names or fixture swaps.
pub(crate) fn source_material(base: &StandardMaterial) -> Result<RawMaterial, &'static str> {
    let mut base = base.clone();
    base.alpha_mode = AlphaMode::Opaque;
    if !admitted(&base) || base.normal_map_texture.is_some() || base.cull_mode.is_some() {
        return Err("source coverage requires non-emissive non-transmissive textured unit-alpha/no-normal-map/no-cull base");
    }
    base.opaque_render_method = bevy::material::OpaqueRendererMethod::Forward;
    Ok(raw_material(&base))
}

pub(crate) fn mesh_cutout_sampler(images: &mut Assets<Image>) -> Handle<Image> {
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.set_address_mode(ImageAddressMode::Repeat);
    sampler.anisotropy_clamp = 4;
    // Shaders read only the sampler from this image.
    images.add(Image {
        sampler: ImageSampler::Descriptor(sampler),
        ..default()
    })
}

pub(crate) fn apply_rgb(
    mut material: RawMaterial,
    source: Option<(crate::mapped_ornament::Terms, Option<Handle<Image>>)>,
    loading: Option<&crate::mapped_ornament::LoadingLight>,
    cutout_sampler: Handle<Image>,
    ordered_samples: bool,
    shared_timeline: bool,
) -> RawMaterial {
    let bindings = &mut material.extension.bindings;
    bindings.cutout_sampler = Some(cutout_sampler);
    bindings.ordered_samples = ordered_samples && loading.is_none();
    if let Some(loading) = loading {
        bindings.cheap = true;
        bindings.loading = *loading;
    }
    if let Some((light, specular)) = source {
        material.extension.full_weight = light.full_weight() && !material.base.unlit;
        bindings.light = light;
        bindings.specular = specular;
        bindings.authored = true;
        // Only authored terms follow the timeline; the others keep their own.
        material.extension.shared_timeline = shared_timeline;
        println!("source_mesh_family_lighting material_bound=true");
    }
    material
}

/// Applies a timeline sample to the authored materials that do not read it
/// from TIMELINE_LIGHT (`shared`: the timeline writes that buffer). `steady`:
/// the authored terms keep full weight at every time of day.
pub(crate) fn apply_timeline(
    materials: &mut Assets<RawMaterial>,
    sample: super::track_surface::InfieldLight,
    shared: bool,
    steady: bool,
) {
    let full = |mat: &RawMaterial| steady && sample.weight == 1. && !mat.base.unlit;
    let changed: Vec<_> = materials.iter()
        .filter(|(_, mat)| mat.extension.bindings.authored && mat.extension.full_weight != full(mat))
        .map(|(id, _)| id)
        .collect();
    for id in changed {
        if let Some(mut mat) = materials.get_mut(id) {
            mat.extension.full_weight = full(&mat);
        }
    }
    let active: Vec<_> = materials.iter()
        .filter(|(_, mat)| mat.extension.bindings.authored && !(shared && mat.extension.shared_timeline))
        .map(|(id, _)| id)
        .collect();
    for id in active {
        if let Some(mut mat) = materials.get_mut(id) {
            mat.extension.bindings.light.apply_timeline(sample);
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct SourceAssets<'w, 's> {
    pub standard: ResMut<'w, Assets<StandardMaterial>>,
    pub raw: ResMut<'w, Assets<RawMaterial>>,
    pub mesh_light: Option<ResMut<'w, crate::mapped_ornament::Bindings>>,
    pub decals: Query<'w, 's, (), With<ClusteredDecal>>,
}

pub(crate) fn register_source_material(app: &mut App) -> Result<(), std::io::Error> {
    if app.is_plugin_added::<MaterialPlugin<RawMaterial>>() { return Ok(()); }
    let raw = crate::night_lights::receiver_shader(
        app, include_str!("foundation_backing.wgsl"), "foundation_backing_raw.wgsl",
    ).map_err(|e| std::io::Error::other(e.to_string()))?;
    app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), raw)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    for (handle, text, path) in [
        (AUX_SHADER, include_str!("object_coverage_aux.wgsl"), "object_coverage_aux.wgsl"),
        (CUTOUT_SHADER, include_str!("object_cutout.wgsl"), "object_cutout.wgsl"),
    ] {
        app.world_mut().resource_mut::<Assets<Shader>>().insert(handle.id(), Shader::from_wgsl(text, path))
            .map_err(|e| std::io::Error::other(e.to_string()))?;
    }
    crate::mapped_ornament::insert_timeline_buffer(app).map_err(|e| std::io::Error::other(e.to_string()))?;
    app.add_plugins(MaterialPlugin::<RawMaterial>::default());
    Ok(())
}

#[derive(Component, Clone)]
struct Backup {
    original: Handle<StandardMaterial>,
    replacement: Option<AssetId<RawMaterial>>,
    no_batch: bool,
    no_shadow: bool,
}
fn still_owned(
    b: &Backup,
    standard: Option<AssetId<StandardMaterial>>,
    raw: Option<AssetId<RawMaterial>>,
) -> bool {
    match b.replacement {
        Some(expected) => standard.is_none() && raw == Some(expected),
        None => raw.is_none() && standard == Some(b.original.id()),
    }
}
#[derive(Resource, Default)]
struct Restoring(Vec<(Entity, Backup)>);
fn restored(
    b: &Backup,
    standard: Option<AssetId<StandardMaterial>>,
    raw: Option<AssetId<RawMaterial>>,
    has_backup: bool,
    no_batch: bool,
    no_shadow: bool,
) -> bool {
    standard == Some(b.original.id())
        && raw.is_none()
        && !has_backup
        && no_batch == b.no_batch
        && no_shadow == b.no_shadow
}
pub(crate) fn install(app: &mut App, mode: Mode) -> Result<(), Box<dyn std::error::Error>> {
    if mode == Mode::Off {
        return Ok(());
    }
    if mode == Mode::RawA2c { register_source_material(app)?; }
    app.insert_resource(Fixture {
        mode,
        stopping: Arc::default(),
    })
    .add_systems(PostStartup, attach);
    install_restoration(app);
    super::foundation_backing_audit::install(app);
    Ok(())
}
// ScreenshotCaptured is delivered in Update; restore before Bevy's PostUpdate
// material/mesh change collectors, so the terminal render sees one material type.
fn install_restoration(app: &mut App) {
    app.init_resource::<Restoring>().add_systems(
        PostUpdate,
        (restore, verify_restored)
            .chain()
            // Both private material-to-mesh markers are AFTER this public anchor.
            .before(bevy::mesh::mark_3d_meshes_as_changed_if_their_assets_changed)
            .before(bevy::pbr::check_entities_needing_specialization::<StandardMaterial>)
            .before(bevy::pbr::check_entities_needing_specialization::<RawMaterial>),
    );
}
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn attach(
    mut commands: Commands,
    fixture: Res<Fixture>,
    source: Res<Assets<StandardMaterial>>,
    meshes: Res<Assets<Mesh>>,
    mut extended: Option<ResMut<Assets<RawMaterial>>>,
    cameras: Query<&Msaa, With<super::ViewerCamera>>,
    decals: Query<(), With<ClusteredDecal>>,
    parts: Query<(
        Entity,
        &super::track_surface::SourcePart,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
        Has<NoAutomaticBatching>,
        Has<NotShadowCaster>,
        Option<&Backup>,
    )>,
) {
    assert!(
        clustered_scene_admitted(&decals),
        "backing requires no main-world ClusteredDecal"
    );
    assert_eq!(
        *cameras.single().expect("one backing main camera"),
        Msaa::Sample4
    );
    let rows: Vec<_> = parts.iter().filter(|(_, p, ..)| p.0 == TARGET).collect();
    assert!(
        (1..=128).contains(&rows.len()),
        "exact backing target count bound"
    );
    for (_, _, mesh, material, _, _, backup) in &rows {
        assert!(backup.is_none(), "duplicate backing installation");
        assert!(
            admitted(source.get(&material.0).expect("backing source asset")),
            "backing source alpha/material contract"
        );
        let mesh = meshes.get(&mesh.0).expect("backing CPU mesh");
        assert!(
            mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some()
                && mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_none(),
            "backing source UV/no vertex-alpha ambiguity"
        );
    }
    // Prepare all clones before scheduling any entity/component change.
    let mut handles: HashMap<AssetId<StandardMaterial>, Handle<RawMaterial>> = HashMap::new();
    if fixture.mode == Mode::RawA2c {
        let assets = extended.as_mut().expect("backing material plugin");
        for (_, _, _, material, ..) in &rows {
            handles
                .entry(material.0.id())
                .or_insert_with(|| assets.add(raw_material(source.get(&material.0).unwrap())));
        }
    }
    for (entity, _, _, material, no_batch, no_shadow, _) in &rows {
        let replacement = handles.get(&material.0.id());
        commands.entity(*entity).insert((
            NoAutomaticBatching,
            NotShadowCaster,
            Backup {
                original: material.0.clone(),
                replacement: replacement.map(Handle::id),
                no_batch: *no_batch,
                no_shadow: *no_shadow,
            },
        ));
        if let Some(handle) = replacement {
            commands
                .entity(*entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(handle.clone()));
        }
    }
    println!(
        "backing_attach mode={:?} selected={} replaced={} matched_no_auto=true matched_no_shadow=true material_emission=zero emissive_texture=false main_clustered_decals=0 control_neutral_to_off=false geometry_texture_front_fence=unchanged scope=components_not_draws",
        fixture.mode,
        rows.len(),
        if fixture.mode == Mode::RawA2c {
            rows.len()
        } else {
            0
        }
    );
}
#[allow(clippy::type_complexity)]
fn restore(
    mut commands: Commands,
    mut exits: MessageReader<AppExit>,
    fixture: Res<Fixture>,
    mut pending: ResMut<Restoring>,
    parts: Query<(
        Entity,
        &Backup,
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<RawMaterial>>,
    )>,
) {
    if fixture.stopping.load(Ordering::Acquire) || exits.read().next().is_none() {
        return;
    }
    fixture.stopping.store(true, Ordering::Release); // Observer stops BEFORE deferred restoration.
    for (_, b, standard, raw) in &parts {
        assert!(
            still_owned(b, standard.map(|h| h.0.id()), raw.map(|h| h.0.id())),
            "backing foreign material switch: will not overwrite"
        );
    }
    pending.0 = parts
        .iter()
        .map(|(entity, backup, _, _)| (entity, backup.clone()))
        .collect();
    let mut count = 0;
    for (entity, b, _, _) in &parts {
        let mut e = commands.entity(entity);
        e.remove::<MeshMaterial3d<RawMaterial>>()
            .insert(MeshMaterial3d(b.original.clone()))
            .remove::<Backup>();
        if !b.no_batch {
            e.remove::<NoAutomaticBatching>();
        }
        if !b.no_shadow {
            e.remove::<NotShadowCaster>();
        }
        count += 1;
    }
    println!(
        "backing_restore scheduled=true entities={count} original_handles_and_marker_presence=true note=deferred_commands_not_postapply_proof"
    );
}
#[allow(clippy::type_complexity)]
fn verify_restored(
    mut pending: ResMut<Restoring>,
    parts: Query<(
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<RawMaterial>>,
        Has<Backup>,
        Has<NoAutomaticBatching>,
        Has<NotShadowCaster>,
    )>,
) {
    if pending.0.is_empty() {
        return;
    }
    let mut restored_count = 0;
    let mut despawned = 0;
    for (entity, b) in &pending.0 {
        if let Ok((standard, raw, backup, no_batch, no_shadow)) = parts.get(*entity) {
            assert!(
                restored(
                    b,
                    standard.map(|h| h.0.id()),
                    raw.map(|h| h.0.id()),
                    backup,
                    no_batch,
                    no_shadow
                ),
                "backing post-apply restoration failed"
            );
            restored_count += 1;
        } else {
            despawned += 1;
        }
    }
    println!(
        "backing_restore complete=true original_handles_and_marker_presence=true restored={restored_count} despawned={despawned} stage=after_deferred_apply"
    );
    pending.0.clear();
}
#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> StandardMaterial {
        StandardMaterial {
            base_color_texture: Some(Handle::default()),
            ..default()
        }
    }
    fn pipe() -> RenderPipelineDescriptor {
        let defs = vec![
            "ALPHA_TO_COVERAGE".into(),
            "VERTEX_UVS".into(),
            ShaderDefVal::UInt("MAX_LIGHTS".into(), 16),
        ];
        let mut d = RenderPipelineDescriptor {
            vertex: VertexState {
                shader_defs: defs.clone(),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: defs,
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba8UnormSrgb,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            ..default()
        };
        d.multisample.count = 4;
        d.multisample.alpha_to_coverage_enabled = true;
        d
    }
    #[test]
    fn coverage_comparison_rejects_emission_texture_nonfinite_and_hidden_decals() {
        let old = base();
        assert!(admitted(&old));
        for component in 0..3 {
            for value in [1., -1., f32::NAN, f32::INFINITY] {
                let mut bad = old.clone();
                match component {
                    0 => bad.emissive.red = value,
                    1 => bad.emissive.green = value,
                    _ => bad.emissive.blue = value,
                }
                assert!(!admitted(&bad));
            }
        }
        let mut bad = old.clone();
        bad.emissive_texture = Some(Handle::default());
        assert!(!admitted(&bad));
        let mut bad = old.clone();
        bad.emissive_exposure_weight = f32::INFINITY;
        assert!(!admitted(&bad));
        let mut bad = old;
        bad.emissive.alpha = f32::NAN;
        assert!(!admitted(&bad));
        // Same typed check is used on both worlds; hidden decals are not ignored.
        let mut world = World::new();
        let mut state =
            bevy::ecs::system::SystemState::<Query<(), With<ClusteredDecal>>>::new(&mut world);
        assert!(clustered_scene_admitted(&state.get(&world).expect("fixture query validated")));
        let decal = world
            .spawn((ClusteredDecal::default(), Visibility::Hidden))
            .id();
        assert!(!clustered_scene_admitted(&state.get(&world).expect("fixture query validated")));
        world.despawn(decal);
        assert!(clustered_scene_admitted(&state.get(&world).expect("fixture query validated")));
    }
    #[test]
    fn real_deferred_restore_preserves_original_markers_in_all_four_combinations() {
        let mut app = App::new();
        app.add_message::<AppExit>();
        app.insert_resource(Fixture {
            mode: Mode::Control,
            stopping: Arc::default(),
        });
        install_restoration(&mut app);
        let original = Handle::<StandardMaterial>::default();
        let mut expected = Vec::new();
        for no_batch in [false, true] {
            for no_shadow in [false, true] {
                let entity = app
                    .world_mut()
                    .spawn((
                        MeshMaterial3d(original.clone()),
                        NoAutomaticBatching,
                        NotShadowCaster,
                        Backup {
                            original: original.clone(),
                            replacement: None,
                            no_batch,
                            no_shadow,
                        },
                    ))
                    .id();
                expected.push((entity, no_batch, no_shadow));
            }
        }
        let _ = app.world_mut().write_message(AppExit::Success);
        app.update();
        for (entity, no_batch, no_shadow) in expected {
            let e = app.world().entity(entity);
            assert_eq!(
                e.get::<MeshMaterial3d<StandardMaterial>>().unwrap().0.id(),
                original.id()
            );
            assert_eq!(e.contains::<NoAutomaticBatching>(), no_batch);
            assert_eq!(e.contains::<NotShadowCaster>(), no_shadow);
            assert!(!e.contains::<Backup>());
            assert!(!e.contains::<MeshMaterial3d<RawMaterial>>());
        }
        assert!(app.world().resource::<Restoring>().0.is_empty());
    }
    #[derive(Resource, Default)]
    struct DeliverCapture(Option<Entity>);
    fn deliver_capture_in_update(mut commands: Commands, mut delivery: ResMut<DeliverCapture>) {
        if let Some(entity) = delivery.0.take() {
            // CPU-delivered actual event type, not a claimed GPU image/readback.
            commands.trigger(bevy::render::view::screenshot::ScreenshotCaptured {
                entity,
                image: Image::default(),
            });
        }
    }
    #[derive(Resource, Default, Debug)]
    struct CollectorEvidence {
        observed: bool,
        standard_present: bool,
        raw_present: bool,
        std_changed: bool,
        raw_removed: bool,
        raw_changed: bool,
        mesh_changed: bool,
    }
    #[derive(Resource)]
    struct CheckedEntity(Entity);
    #[allow(clippy::type_complexity)]
    fn observe_native_collectors(
        fixture: Res<Fixture>,
        checked: Res<CheckedEntity>,
        standards: Res<bevy::pbr::EntitiesNeedingSpecialization<StandardMaterial>>,
        raws: Res<bevy::pbr::EntitiesNeedingSpecialization<RawMaterial>>,
        parts: Query<(
            Ref<Mesh3d>,
            Has<MeshMaterial3d<StandardMaterial>>,
            Has<MeshMaterial3d<RawMaterial>>,
        )>,
        mut evidence: ResMut<CollectorEvidence>,
    ) {
        // This real ECS system runs on both warmup updates as well, establishing
        // its own last-run tick before checking native Mesh3d change detection.
        if !fixture.stopping.load(Ordering::Acquire) {
            return;
        }
        let (mesh, standard_present, raw_present) = parts.get(checked.0).unwrap();
        *evidence = CollectorEvidence {
            observed: true,
            standard_present,
            raw_present,
            std_changed: standards.changed.contains(&checked.0),
            raw_removed: raws.removed.contains(&checked.0),
            raw_changed: raws.changed.contains(&checked.0),
            mesh_changed: mesh.is_changed(),
        };
    }
    #[test]
    fn actual_material_collectors_see_postupdate_restore_but_miss_old_last_restore() {
        use bevy::{asset::AssetPlugin, mesh::MeshPlugin};
        for earlier in [false, true] {
            for error_exit in [false, true] {
                let mut app = App::new();
                app.add_plugins((
                    MinimalPlugins,
                    AssetPlugin::default(),
                    MeshPlugin,
                    MaterialPlugin::<StandardMaterial>::default(),
                    MaterialPlugin::<RawMaterial>::default(),
                ));
                assert!(app.get_sub_app(bevy::render::RenderApp).is_none());
                app.insert_resource(Fixture {
                    mode: Mode::RawA2c,
                    stopping: Arc::default(),
                })
                .init_resource::<CollectorEvidence>()
                .init_resource::<DeliverCapture>()
                .add_systems(Update, deliver_capture_in_update);
                if earlier {
                    install_restoration(&mut app);
                    app.add_systems(Last, observe_native_collectors);
                } else {
                    // Exact previous lifecycle is the negative control. REAL
                    // MaterialPlugin collectors still run in PostUpdate.
                    app.init_resource::<Restoring>().add_systems(
                        Last,
                        (restore, verify_restored, observe_native_collectors).chain(),
                    );
                }
                let original = app
                    .world_mut()
                    .resource_mut::<Assets<StandardMaterial>>()
                    .add(base());
                let raw = app
                    .world_mut()
                    .resource_mut::<Assets<RawMaterial>>()
                    .add(raw_material(&base()));
                let mesh = app
                    .world_mut()
                    .resource_mut::<Assets<Mesh>>()
                    .add(Mesh::new(
                        PrimitiveTopology::TriangleList,
                        bevy::asset::RenderAssetUsages::MAIN_WORLD,
                    ));
                let entity = app
                    .world_mut()
                    .spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(raw.clone()),
                        NoAutomaticBatching,
                        NotShadowCaster,
                        Backup {
                            original: original.clone(),
                            replacement: Some(raw.id()),
                            no_batch: false,
                            no_shadow: false,
                        },
                    ))
                    .id();
                app.insert_resource(CheckedEntity(entity));
                let capture = app
                    .world_mut()
                    .spawn_empty()
                    .observe(
                        move |_: On<bevy::render::view::screenshot::ScreenshotCaptured>,
                              mut exits: MessageWriter<AppExit>| {
                            exits.write(if error_exit {
                                AppExit::error()
                            } else {
                                AppExit::Success
                            });
                        },
                    )
                    .id();
                app.finish();
                app.cleanup();
                app.update();
                app.update();
                assert!(!app.world().resource::<CollectorEvidence>().observed);
                app.world_mut().resource_mut::<DeliverCapture>().0 = Some(capture);
                app.update();
                let e = app.world().resource::<CollectorEvidence>();
                assert!(e.observed && e.standard_present && !e.raw_present, "{e:?}");
                assert_eq!(e.std_changed, earlier, "actual Std collector: {e:?}");
                assert_eq!(
                    e.raw_removed, earlier,
                    "actual Raw removal collector: {e:?}"
                );
                assert!(!e.raw_changed, "removed Raw is not still active: {e:?}");
                assert_eq!(
                    e.mesh_changed, earlier,
                    "actual private material mesh-marker: {e:?}"
                );
                let part = app.world().entity(entity);
                assert_eq!(
                    part.get::<MeshMaterial3d<StandardMaterial>>()
                        .unwrap()
                        .0
                        .id(),
                    original.id()
                );
                assert!(
                    !part.contains::<Backup>()
                        && !part.contains::<NoAutomaticBatching>()
                        && !part.contains::<NotShadowCaster>()
                );
                assert!(app.world().resource::<Restoring>().0.is_empty());
                let exit = app
                    .should_exit()
                    .expect("actual Update observer delivered AppExit");
                assert_eq!(exit.is_error(), error_exit);
            }
        }
    }
    #[test]
    fn off_has_no_resources_and_active_mode_requires_exact_composite_and_common_guards() {
        let mut app = App::new();
        install(&mut app, Mode::Off).unwrap();
        assert!(!app.world().contains_resource::<Fixture>());
        assert!(!app.world().contains_resource::<Assets<RawMaterial>>());
        assert_eq!(Mode::default(), Mode::Off);
        assert!(Mode::parse("blend").is_err());
        let c = super::super::foundation_front::Context {
            enhanced: false,
            aa: 0,
            drive: false,
            reference: true,
            collision: false,
            headless: false,
            render: true,
            route8: true,
            lod0: true,
            clean_settings: true,
            source_sky: true,
            source_track: true,
            sky_reflections: true,
            native1080: true,
            other_pilots_off: true,
            no_perf: true,
            no_orbit: true,
            no_menu: true,
            frames: Some(120),
        };
        for mode in [Mode::Control, Mode::RawA2c] {
            assert!(
                mode.validate(c, super::super::foundation_front::Mode::SourceFront)
                    .is_ok()
            );
            assert!(
                mode.validate(c, super::super::foundation_front::Mode::Off)
                    .is_err()
            );
            assert!(
                mode.validate(
                    super::super::foundation_front::Context { drive: true, ..c },
                    super::super::foundation_front::Mode::SourceFront
                )
                .is_err()
            );
        }
    }
    #[test]
    fn raw_pipeline_removes_only_exact_remap_and_preserves_cull_bias_shaders() {
        let mut d = pipe();
        let mut expected = d.clone();
        expected.vertex.shader_defs.remove(0);
        expected.fragment.as_mut().unwrap().shader_defs.remove(0);
        expected.fragment.as_mut().unwrap().targets[0]
            .as_mut()
            .unwrap()
            .blend = Some(source_blend());
        specialize_raw(&mut d).unwrap();
        assert_eq!(d, expected);
        assert!(actual_pipeline(&d, true));
        assert!(!actual_pipeline(&d, false));
        let mut wrong = d;
        wrong.vertex.shader_defs.push("PREMULTIPLY_ALPHA".into());
        assert!(!actual_pipeline(&wrong, true));
    }
    #[test]
    fn unsupported_variant_fails_before_mutation() {
        let mut cases = Vec::new();
        let mut d = pipe();
        d.multisample.count = 1;
        cases.push(d);
        let mut d = pipe();
        d.fragment.as_mut().unwrap().targets[0]
            .as_mut()
            .unwrap()
            .format = TextureFormat::Rgba8Unorm;
        cases.push(d);
        let mut d = pipe();
        d.depth_stencil = None;
        cases.push(d);
        let mut d = pipe();
        d.vertex.shader_defs.push("MAY_DISCARD".into());
        cases.push(d);
        let mut d = pipe();
        d.vertex.shader_defs[0] = ShaderDefVal::Bool("ALPHA_TO_COVERAGE".into(), false);
        cases.push(d);
        let mut d = pipe();
        d.fragment.as_mut().unwrap().targets.push(None);
        cases.push(d);
        let mut d = pipe();
        d.multisample.alpha_to_coverage_enabled = false;
        cases.push(d);
        let mut d = pipe();
        d.depth_stencil.as_mut().unwrap().depth_write_enabled = Some(false);
        cases.push(d);
        let mut d = pipe();
        d.fragment.as_mut().unwrap().shader_defs.clear();
        cases.push(d);
        let mut d = pipe();
        d.fragment
            .as_mut()
            .unwrap()
            .shader_defs
            .push("ALPHA_TO_COVERAGE".into());
        cases.push(d);
        for mut d in cases {
            let old = d.clone();
            assert!(specialize_raw(&mut d).is_err());
            assert_eq!(d, old);
        }
    }
    #[test]
    fn material_clone_only_routes_a2c_and_retains_original_asset() {
        let old = base();
        let text = format!("{old:?}");
        let mut new = raw_material(&old);
        assert_eq!(new.base.alpha_mode, AlphaMode::AlphaToCoverage);
        new.base.alpha_mode = AlphaMode::Opaque;
        assert_eq!(format!("{:?}", new.base), text);
        assert_eq!(format!("{old:?}"), text);
        let mut bad = old;
        bad.base_color = Color::srgba(1., 1., 1., 0.5);
        assert!(!admitted(&bad));
    }
    #[test]
    fn restoration_identity_and_original_marker_combinations() {
        let original = Handle::<StandardMaterial>::default();
        let replacement = Handle::<RawMaterial>::default();
        for no_batch in [false, true] {
            for no_shadow in [false, true] {
                let b = Backup {
                    original: original.clone(),
                    replacement: Some(replacement.id()),
                    no_batch,
                    no_shadow,
                };
                assert!(still_owned(&b, None, Some(replacement.id())));
                assert!(!still_owned(
                    &b,
                    Some(original.id()),
                    Some(replacement.id())
                ));
                assert!(!still_owned(&b, None, None));
                assert!(restored(
                    &b,
                    Some(original.id()),
                    None,
                    false,
                    no_batch,
                    no_shadow
                ));
                assert!(!restored(
                    &b,
                    Some(original.id()),
                    None,
                    true,
                    no_batch,
                    no_shadow
                ));
                assert!(!restored(
                    &b,
                    Some(original.id()),
                    None,
                    false,
                    !no_batch,
                    no_shadow
                ));
                assert!(!restored(
                    &b,
                    Some(original.id()),
                    None,
                    false,
                    no_batch,
                    !no_shadow
                ));
                let b = Backup {
                    replacement: None,
                    ..b
                };
                assert!(still_owned(&b, Some(original.id()), None));
                assert!(!still_owned(&b, None, None));
            }
        }
    }

    #[test]
    fn source_one_sample_main_and_camera_use_quarter_while_shadow_uses_source_half() {
        let mut main = pipe();
        main.multisample.count = 1;
        main.multisample.alpha_to_coverage_enabled = false;
        main.vertex.shader_defs = vec![
            "MAY_DISCARD".into(),
            "MOTION_VECTOR_PREPASS".into(),
            "DEFERRED_PREPASS".into(),
        ];
        main.fragment.as_mut().unwrap().shader_defs = main.vertex.shader_defs.clone();
        main.fragment.as_mut().unwrap().targets[0].as_mut().unwrap().format = TextureFormat::Rgba16Float;
        let mut expected = main.clone();
        let fragment = expected.fragment.as_mut().unwrap();
        fragment.shader_defs.push("OBJECT_COVERAGE_QUARTER".into());
        fragment.targets[0].as_mut().unwrap().blend = Some(source_blend());
        let mixed_view = MeshPipelineKey::MOTION_VECTOR_PREPASS | MeshPipelineKey::DEFERRED_PREPASS;
        specialize_source(&mut main, mixed_view).unwrap();
        assert_eq!(main, expected);

        let mut shadow = pipe();
        shadow.multisample.count = 1; shadow.multisample.alpha_to_coverage_enabled = false;
        shadow.vertex.shader_defs = vec!["PREPASS_PIPELINE".into(), "MAY_DISCARD".into()];
        let defs = shadow.vertex.shader_defs.clone();
        let f = shadow.fragment.as_mut().unwrap(); f.shader = AUX_SHADER; f.shader_defs = defs; f.targets.clear();
        shadow.depth_stencil.as_mut().unwrap().bias.constant = 17;
        shadow.depth_stencil.as_mut().unwrap().bias.slope_scale = 1.75;
        let before = shadow.clone();
        let key = MeshPipelineKey::DEPTH_PREPASS | MeshPipelineKey::VIEW_PROJECTION_ORTHOGRAPHIC | MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO;
        specialize_source(&mut shadow, key).unwrap();
        let mut expected = before; expected.fragment.as_mut().unwrap().shader_defs.push("OBJECT_AUX_CLIP_CSM_HALF".into());
        assert_eq!(shadow, expected);

        let mut camera = shadow.clone();
        let f = camera.fragment.as_mut().unwrap(); f.shader_defs.retain(|d| def_name(d) != "OBJECT_AUX_CLIP_CSM_HALF");
        f.shader_defs.push("PREPASS_FRAGMENT".into()); f.shader_defs.push("MOTION_VECTOR_PREPASS".into());
        f.targets = vec![None, Some(ColorTargetState { format: TextureFormat::Rg16Float, blend: None, write_mask: ColorWrites::ALL }), None, None];
        let mut gbuffer = camera.clone();
        gbuffer.vertex.shader_defs.push("DEFERRED_PREPASS".into());
        let gbuffer_fragment = gbuffer.fragment.as_mut().unwrap();
        gbuffer_fragment.shader_defs.push("DEFERRED_PREPASS".into());
        gbuffer_fragment.targets[2] = Some(ColorTargetState {
            format: TextureFormat::Rgba32Uint,
            blend: None,
            write_mask: ColorWrites::ALL,
        });
        let before_gbuffer = gbuffer.clone();
        assert_eq!(
            specialize_source(&mut gbuffer, mixed_view | MeshPipelineKey::DEPTH_PREPASS),
            Err("source coverage trial has no deferred G-buffer shader"),
        );
        assert_eq!(gbuffer, before_gbuffer);

        specialize_source(&mut camera, MeshPipelineKey::DEPTH_PREPASS | MeshPipelineKey::MOTION_VECTOR_PREPASS).unwrap();
        assert!(has_def(&camera.fragment.as_ref().unwrap().shader_defs, "OBJECT_AUX_CLIP_QUARTER"));
        let mut unsupported = camera.clone(); unsupported.multisample.count = 4;
        let before = unsupported.clone();
        assert!(specialize_source(&mut unsupported, MeshPipelineKey::MOTION_VECTOR_PREPASS).is_err());
        assert_eq!(unsupported, before);
    }

    #[test]
    fn source_factory_is_permanent_and_does_not_choose_a_track_or_panel() {
        let mut base = base(); base.alpha_mode = AlphaMode::Mask(0.5); base.cull_mode = None;
        let original = format!("{base:?}"); let mut made = source_material(&base).unwrap();
        assert_eq!(made.base.alpha_mode, AlphaMode::AlphaToCoverage);
        assert_eq!(made.base.opaque_render_method, bevy::material::OpaqueRendererMethod::Forward);
        made.base.alpha_mode = base.alpha_mode; made.base.opaque_render_method = base.opaque_render_method;
        assert_eq!(format!("{:?}", made.base), original);
        assert!(<RawPass as MaterialExtension>::enable_prepass());
        assert!(<RawPass as MaterialExtension>::enable_shadows());
        let mut unsupported = base.clone(); unsupported.emissive = LinearRgba::WHITE;
        assert!(source_material(&unsupported).is_err());
    }
    #[test]
    fn shared_forward_coverage_accepts_hdr4_and_retains_exact_raw_a2c_state() {
        for format in [TextureFormat::Rgba8UnormSrgb,TextureFormat::Rgba16Float] {
            let mut d=pipe();
            d.fragment.as_mut().unwrap().targets[0].as_mut().unwrap().format=format;
            // Real non-HDR meshes may tone-map in the fragment; HDR meshes must not.
            if format==TextureFormat::Rgba8UnormSrgb {
                d.vertex.shader_defs.push("TONEMAP_IN_SHADER".into());
                d.fragment.as_mut().unwrap().shader_defs.push("TONEMAP_IN_SHADER".into());
            }
            d.primitive.cull_mode=None;
            d.depth_stencil.as_mut().unwrap().bias.constant=17;
            let mut expected=d.clone();
            expected.vertex.shader_defs.retain(|v|def_name(v)!="ALPHA_TO_COVERAGE");
            expected.fragment.as_mut().unwrap().shader_defs.retain(|v|def_name(v)!="ALPHA_TO_COVERAGE");
            expected.fragment.as_mut().unwrap().targets[0].as_mut().unwrap().blend=Some(source_blend());
            specialize_source(&mut d,MeshPipelineKey::NONE).unwrap();
            assert_eq!(d,expected);
            assert!(d.multisample.alpha_to_coverage_enabled);
            assert!(actual_pipeline(&d,true));
            // No new colour conversion define, alpha remap, quarter discard or sample-mask backend.
            assert!(!has_def(&d.fragment.as_ref().unwrap().shader_defs,"OBJECT_COVERAGE_QUARTER"));
        }
    }

    #[test]
    fn msaa2_main_pass_takes_the_same_a2c_coverage_as_msaa4() {
        // F927: the phone's 2x MSAA row panicked in specialize (only 1x and 4x were routed).
        let mut four = pipe();
        specialize_source(&mut four, MeshPipelineKey::NONE).unwrap();
        let mut two = pipe();
        two.multisample.count = 2;
        specialize_source(&mut two, MeshPipelineKey::NONE).unwrap();
        four.multisample.count = 2;
        assert_eq!(two, four);
        assert!(actual_pipeline(&two, true));
    }

    #[test]
    fn hdr_colour_domain_mismatch_and_unsupported_targets_refuse_without_mutation() {
        for samples in [1,4] {
            let mut hdr=pipe();
            hdr.primitive.cull_mode=None;
            hdr.fragment.as_mut().unwrap().targets[0].as_mut().unwrap().format=TextureFormat::Rgba16Float;
            if samples==1 {
                hdr.multisample.count=1; hdr.multisample.alpha_to_coverage_enabled=false;
                hdr.vertex.shader_defs=vec!["MAY_DISCARD".into()];
                hdr.fragment.as_mut().unwrap().shader_defs=hdr.vertex.shader_defs.clone();
            }
            let mut admitted=hdr.clone();
            specialize_source(&mut admitted,MeshPipelineKey::NONE).unwrap();
            assert_eq!(admitted.fragment.as_ref().unwrap().targets[0].as_ref().unwrap().format,TextureFormat::Rgba16Float);
            assert_eq!(has_def(&admitted.fragment.as_ref().unwrap().shader_defs,"OBJECT_COVERAGE_QUARTER"),samples==1);
            let mut bad=hdr.clone(); bad.fragment.as_mut().unwrap().shader_defs.push("TONEMAP_IN_SHADER".into());
            let old=bad.clone(); assert!(specialize_source(&mut bad,MeshPipelineKey::NONE).is_err()); assert_eq!(bad,old);
            for format in [TextureFormat::Rgba8Unorm,TextureFormat::Rg16Float,TextureFormat::Bgra8UnormSrgb] {
                let mut bad=hdr.clone();bad.fragment.as_mut().unwrap().targets[0].as_mut().unwrap().format=format;
                let old=bad.clone(); assert!(specialize_source(&mut bad,MeshPipelineKey::NONE).is_err()); assert_eq!(bad,old);
            }
            let mut bad=hdr;bad.fragment.as_mut().unwrap().targets[0].as_mut().unwrap().write_mask=ColorWrites::RED;
            let old=bad.clone();assert!(specialize_source(&mut bad,MeshPipelineKey::NONE).is_err());assert_eq!(bad,old);
        }
    }

    /// The engine's lighting is left out only where the authored terms replace it for the whole race: a fixed
    /// light at full weight, or a clock with the original's night light. Row 903.
    #[test]
    fn engine_lighting_is_compiled_out_only_at_steady_full_weight() {
        let sample = |weight| crate::track_surface::InfieldLight {
            weight,
            ..crate::mapped_ornament::shared_timeline_tests::sample(1., true, true)
        };
        let terms = |weight| {
            let mut terms = crate::mapped_ornament::Terms::default();
            terms.apply_timeline(sample(weight));
            terms
        };
        let build = |base: &StandardMaterial, source| {
            apply_rgb(raw_material(base), source, None, Handle::default(), false, true)
        };
        assert!(build(&base(), Some((terms(1.), None))).extension.full_weight);
        assert!(!build(&base(), Some((terms(0.), None))).extension.full_weight);
        assert!(!build(&base(), None).extension.full_weight);
        assert!(!build(&StandardMaterial { unlit: true, ..base() }, Some((terms(1.), None))).extension.full_weight);

        // A clocked route starts at weight 0 and has no authored weight of its own.
        let mut materials = Assets::<RawMaterial>::default();
        let clocked = materials.add(build(&base(), Some((terms(0.), None))));
        let plain = materials.add(build(&base(), None));
        let full = |m: &Assets<RawMaterial>| [&clocked, &plain].map(|h| m.get(h).unwrap().extension.full_weight);
        for (weight, steady, wanted) in [(1., false, false), (1., true, true), (0.4, true, false), (1., true, true), (1., false, false)] {
            apply_timeline(&mut materials, sample(weight), true, steady);
            assert_eq!(full(&materials), [wanted, false], "weight {weight} steady {steady}");
        }
    }

    #[test]
    fn lighting_defs_follow_weight_mesh_and_developer_words() {
        let defs = |uv: bool, full, words: &str| {
            let mut defs: Vec<ShaderDefVal> = if uv { vec!["VERTEX_UVS_A".into()] } else { Vec::new() };
            lighting_defs(&mut defs, full, words);
            [has_def(&defs, "GRID_AUTHORED_ONLY"), has_def(&defs, "GRID_RAW_DECALS")]
        };
        assert_eq!(defs(true, true, ""), [true, false]);
        assert_eq!(defs(true, false, ""), [false, false]);
        assert_eq!(defs(false, true, ""), [false, false]);
        assert_eq!(defs(true, true, "twice"), [false, false]);
        assert_eq!(defs(true, true, "decals"), [true, true]);
        assert_eq!(defs(true, true, "twice, decals"), [false, true]);
    }

    /// Authored materials that read TIMELINE_LIGHT keep their uniform terms;
    /// the others still get the sample written, and only authored materials
    /// can read the buffer.
    #[test]
    fn shared_timeline_materials_are_not_rewritten() {
        let mut terms = crate::mapped_ornament::Terms::default();
        terms.apply_timeline(crate::mapped_ornament::shared_timeline_tests::sample(0.5, false, false));
        let mut materials = Assets::<RawMaterial>::default();
        let mut handles = Vec::new();
        for shared in [true, false] {
            let material = apply_rgb(raw_material(&base()), Some((terms.clone(), None)), None, Handle::default(), false, shared);
            assert_eq!(material.extension.shared_timeline, shared);
            handles.push(materials.add(material));
        }
        let unauthored = apply_rgb(raw_material(&base()), None, None, Handle::default(), false, true);
        assert!(!unauthored.extension.shared_timeline);
        let sample = crate::mapped_ornament::shared_timeline_tests::sample(1., true, true);
        let mut expected = terms.clone();
        expected.apply_timeline(sample);
        let sun = |materials: &Assets<RawMaterial>, i: usize| materials.get(&handles[i]).unwrap().extension.bindings.light.sun();
        apply_timeline(&mut materials, sample, true, false);
        assert_eq!(sun(&materials, 0), terms.sun());
        assert_eq!(sun(&materials, 1), expected.sun());
        // A device without the buffer: every authored material is written.
        apply_timeline(&mut materials, sample, false, false);
        assert_eq!(sun(&materials, 0), expected.sun());
    }

}
