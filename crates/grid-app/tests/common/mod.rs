use bevy::{
    app::{PluginGroup, PluginGroupBuilder},
    audio::AudioPlugin,
    prelude::{DefaultPlugins, WindowPlugin, default},
    render::pipelined_rendering::PipelinedRenderingPlugin,
    window::ExitCondition,
    winit::WinitPlugin,
};

/// Minimal unwindowed fixture for testing Bevy renderer internals without the
/// game's AA integration.
pub fn headless_plugins() -> PluginGroupBuilder {
    let plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        })
        .disable::<WinitPlugin>()
        .disable::<AudioPlugin>()
        .disable::<PipelinedRenderingPlugin>();

    // With the optional SDK enabled, Bevy's two DLSS plugins expect the game
    // to configure NGX. Neither DLSS nor any other AA plugin is used here.
    #[cfg(feature = "dlaa")]
    let plugins = plugins
        .disable::<bevy::anti_alias::dlss::DlssInitPlugin>()
        .disable::<bevy::anti_alias::AntiAliasPlugin>();

    plugins
}
