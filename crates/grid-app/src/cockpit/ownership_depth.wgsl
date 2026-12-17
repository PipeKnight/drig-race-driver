#import bevy_pbr::prepass_io::VertexOutput
#import grid::cockpit_ownership::test_shell

@fragment
fn fragment(
    in: VertexOutput,
#ifdef GRID_COCKPIT_MSAA
    @builtin(sample_index) sample: u32,
#endif
) {
#ifndef GRID_COCKPIT_MSAA
    let sample = 0u;
#endif
    test_shell(in.position, in.instance_index, sample);
}
