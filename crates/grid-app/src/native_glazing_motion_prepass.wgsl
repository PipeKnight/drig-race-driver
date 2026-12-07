#import bevy_pbr::prepass_io::FragmentOutput

#ifdef PREPASS_FRAGMENT
@fragment
fn fragment() -> FragmentOutput {
    // Participation in Bevy's alpha-mask phase provides the prepared mesh
    // and material bindings. This companion does not write scene depth.
    discard;
}
#else
@fragment
fn fragment() {
    discard;
}
#endif
