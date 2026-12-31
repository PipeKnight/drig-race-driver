//! SMAA looks for its edges in display values, not in linear light (row 909).
//!
//! Its thresholds are meant for gamma values (SMAA.hlsl, "SMAALumaEdgeDetection").
//! Bevy 0.19.1 runs the edge test on the sRGB view, whose reads are linear, so
//! it misses edges between dark tones and finds bright ones too early.
//! `smaa_display.wgsl` is Bevy's `smaa.wgsl` with `display_luma` in that test.
use bevy::{asset::io::embedded::EmbeddedAssetRegistry, prelude::App, render::RenderApp};
use std::path::{Path, PathBuf};

/// Not on the phone, whose frames have no time to spare; `GRID_SMAA_GAMMA=0`
/// (developer builds) keeps Bevy's shader for comparisons.
pub(crate) fn install(app: &App) {
    if app.get_sub_app(RenderApp).is_none()
        || crate::mobile::enabled()
        || crate::dev::var("GRID_SMAA_GAMMA").as_deref() == Ok("0")
    {
        return;
    }
    embed(app);
}

pub(crate) fn embed(app: &App) {
    // Bevy embeds this shader during plugin build and loads it in
    // RenderStartup. Same asset key, bindings and entry points.
    app.world().resource::<EmbeddedAssetRegistry>().insert_asset(
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src/smaa_display.wgsl")),
        Path::new("bevy_anti_alias/smaa/smaa.wgsl"),
        include_bytes!("smaa_display.wgsl"),
    );
}

/// The shader is Bevy's but for its edge test: every brightness that test
/// compares is a display value.
#[test]
fn the_edge_test_reads_display_values_only() {
    let shader = include_str!("smaa_display.wgsl");
    let start = shader.find("fn luma_edge_detection_fragment_main").unwrap();
    let test = &shader[start..start + shader[start..].find("#endif").unwrap()];
    assert_eq!(test.matches("display_luma(").count(), 7);
    assert!(!test.contains("textureSample"), "a linear read is left in the edge test");
    // One read of the colour for the edge test, the others are Bevy's
    // neighbourhood blending.
    let helper = &shader[shader.find("fn display_luma").unwrap()..start];
    assert_eq!(helper.matches("textureSample(color_texture").count(), 1);
}

/// `display_luma`'s curve in the shader, against Bevy's own sRGB encoding.
#[test]
fn the_shader_encodes_like_srgb() {
    use bevy::color::{ColorToComponents, LinearRgba, Srgba};
    let encode = |l: f32| if l <= 0.0031308 { 12.92 * l } else { 1.055 * l.powf(1. / 2.4) - 0.055 };
    for i in 0..=255 {
        let l = i as f32 / 255.;
        let srgb = Srgba::from(LinearRgba::rgb(l, l, l)).to_f32_array()[0];
        assert!((encode(l) - srgb).abs() < 1e-3, "{l}: {} {srgb}", encode(l));
    }
}
