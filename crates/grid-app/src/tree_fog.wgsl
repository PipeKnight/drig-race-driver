// The last step of every tree program of the original: from 30 m on the lit
// colour fades into fogColour, on display values like every other surface.
#define_import_path grid::tree_fog

// `fog`: fogColour and fogParams.w, the cap; `inverse`: fogParams.z.
fn faded(lit: vec4<f32>, range: f32, fog: vec4<f32>, inverse: f32) -> vec4<f32> {
    let amount = saturate((range - 30.0) * inverse) * fog.w;
    if amount <= 0.0 {
        return lit;
    }
    let c = max(lit.rgb, vec3(0.0));
    let code = select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
    let mixed = mix(code, fog.rgb, amount);
    return vec4(select(pow((mixed + 0.055) / 1.055, vec3(2.4)), mixed / 12.92, mixed <= vec3(0.04045)), lit.a);
}
