//! The route's lighting read into the graphics settings (source sun, enhanced sun level and AO scale, haze, track grade), moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The route's lighting in the graphics settings: the source sun and its
/// fill and specular, the enhanced scene's sun level, AO scale and emissive
/// unit, the source haze and the track grade with its motion blur.
#[allow(clippy::too_many_arguments)]
pub(crate) fn load_route_lighting(
    graphics: &mut graphics::Settings,
    root: &Path,
    route: &Route,
    track: bool,
    drive: bool,
    collision: bool,
    headless: bool,
    sun_authored: bool,
    source_haze: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if graphics.source_sun {
        if !graphics.enhanced() || (!track && !drive) {
            return Err("--sun source requires an enhanced track scene".into());
        }
        // The route's own lighting file where it has one (Haruna's night
        // routes), as the sky and water read it.
        let environment = grid_tools::environment::Environment::for_route(root, route)?;
        let bytes = read(&root.join(&environment.lighting_file))?;
        let sun = grid_formats::track_lighting::read_sun(&bytes)?;
        println!("source_sun angles={sun:?} direction_to_light={:?} mapping=source-basis radiometry=authored", sun.direction_to_light());
        graphics.saved_sun = Some(sun);
        if graphics.source_sun_colour {
            let rgb = environment.lighting.rgb("backlight_suncolour")
                .and_then(graphics::relative_sun_colour)
                .ok_or("source sun colour absent or outside supported range")?;
            println!("source_sun_colour normalized_rgb={rgb:?} radiometry=authored colour_space=assumed-linear");
            graphics.saved_sun_colour = Some(rgb);
        }
    } else if !graphics.enhanced() && !sun_authored && (track || drive) && !collision {
        // Baseline track scenes light from the track's own sun direction
        // (lighting.xml), not one authored direction for every track: faces
        // the original lights stood in shade (row 109, the Washington kerb).
        // Direction only; colour and lux stay the baseline's.
        // The route's own lighting.xml where it has one (Haruna's night
        // routes), with the lighting the fill also reads.
        let environment = grid_tools::environment::Environment::for_route(root, route)?;
        let [height_degrees, rotation_degrees] = environment.lighting.sun().ok_or("lighting.xml sun angles missing")?;
        let sun = grid_formats::track_lighting::Sun { height_degrees, rotation_degrees };
        println!("baseline_sun angles={sun:?} direction_to_light={:?} source={} radiometry=baseline", sun.direction_to_light(), environment.lighting_file);
        graphics.saved_sun = Some(sun);
        // GRID_BASELINE_FILL: linear (default), gamma or off (owner review);
        // linear-bevy is the fill before row 125, at Bevy's 0.45 ambient response.
        // `default_fill` names the scenes that decode it with gamma.
        let default = default_fill(graphics.garage, environment.mode());
        let mode = crate::dev::var("GRID_BASELINE_FILL").unwrap_or_else(|_| default.into());
        graphics.baseline_fill = match mode.as_str() {
            "off" => None,
            "linear" | "gamma" => graphics::Fill::from_lighting(&environment.lighting, graphics.sun_illuminance(), mode == "gamma"),
            "linear-bevy" => graphics::Fill::from_lighting(&environment.lighting, graphics.sun_illuminance(), false)
                .map(|f| graphics::Fill { ambient_brightness: f.ambient_brightness * graphics::BEVY_DIFFUSE_AMBIENT, ..f }),
            _ => return Err("GRID_BASELINE_FILL needs linear, gamma, linear-bevy or off".into()),
        };
        println!("baseline_fill mode={mode} fill={:?}", graphics.baseline_fill);
        // GRID_SURFACE_AO_SCALE=N overrides it for review (1: the earlier full AO).
        let review_ao = crate::dev::var("GRID_SURFACE_AO_SCALE")
            .ok().and_then(|v| v.parse::<f32>().ok());
        graphics.surface_ao_scale = graphics::surface_ao_scale(&environment.lighting, review_ao);
        println!("surface_ao_scale sao_scale={}", graphics.surface_ao_scale);
        // GRID_BASELINE_SPECULAR: source (default) or bevy, Bevy's own
        // reflectance (owner review). Same colour decoding as the fill.
        graphics.baseline_specular = match crate::dev::var("GRID_BASELINE_SPECULAR").as_deref() {
            Ok("bevy") => None,
            Ok("source") | Err(_) => graphics::Phong::from_lighting(&environment.lighting, graphics.sun_illuminance(), mode == "gamma"),
            _ => return Err("GRID_BASELINE_SPECULAR needs source or bevy".into()),
        };
        println!("baseline_specular phong={:?}", graphics.baseline_specular);
        if mode != "off" {
            graphics.emissive_unit = graphics::light_unit(&environment.lighting, graphics.sun_illuminance(), mode == "gamma");
            graphics.sun_level = graphics::sun_level(&environment.lighting, mode == "gamma").unwrap_or(1.);
            println!("baseline_sun_level level={:.4} reference={:.3}", graphics.sun_level,
                environment.lighting.rgb("backlight_suncolour").map_or(0., |sun| graphics::sun_reference(sun, false)));
        }
    }
    if graphics.enhanced() && (track || drive) && !collision && !headless {
        let environment = grid_tools::environment::Environment::for_route(root, route)?;
        // The source publishes the route's macro AO scale to track materials.
        // Le Mans also retains this static lane while the light colours follow time.
        graphics.surface_ao_scale = graphics::surface_ao_scale(&environment.lighting, None);
        println!("surface_ao_scale sao_scale={}", graphics.surface_ao_scale);
        // The lighting preset can be dark even when the route has no
        // time-of-day controller or forced headlight projectors.
        graphics.sun_level = graphics::sun_level(&environment.lighting, false).unwrap_or(1.);
        if !sun_authored {
            graphics.apply_route_sun_direction(&environment.lighting);
        }
        println!(
            "enhanced_sun_level level={:.4} illuminance={:.1} source={}",
            graphics.sun_level,
            graphics.sun_illuminance() * graphics.sun_level,
            environment.lighting_file,
        );
        if !graphics.source_sun && let Some(sun) = graphics.saved_sun {
            println!("enhanced_route_sun direction_to_light={:?} source={}",
                sun.direction_to_light(), environment.lighting_file);
        }
        if environment.mode() != grid_tools::time_of_day::Mode::None {
            graphics.emissive_unit = graphics::light_unit(&environment.lighting, graphics.sun_illuminance(), false);
        }
    }
    if source_haze {
        if !graphics.enhanced() || (!track && !drive) {
            return Err("--haze source requires an enhanced track scene".into());
        }
        let environment = grid_tools::environment::Environment::for_route(root, route)?;
        graphics.saved_fog = Some(grid_formats::track_lighting::Fog::from_lighting(&environment.lighting)?);
    }
    if graphics.track_grade {
        graphics.saved_grade = Some(if graphics.garage {
            track_grade::load_menu(root)?
        } else {
            track_grade::load(root, route)?
        });
        if graphics.motion_shutter.is_none() && !graphics.type2_zero_motion {
            // `[graphics] motion_blur = off` (row 92) wins over the install's
            // `postprocess blur`, as the original's option writes that key.
            graphics.type2_motion_blur = graphics.options.motion_blur && track_grade::load_motion_blur(root)?;
        }
    }
    Ok(())
}

/// How baseline scenes decode the file's sun, back and ambient light. A garage's
/// few generic surfaces stand beside ones shaded in display space, and a night
/// route's weak light came out several times too bright in linear light on cars,
/// mountains, signs and markings (row 955). Le Mans' clock needs the linear fill.
fn default_fill(garage: bool, mode: grid_tools::time_of_day::Mode) -> &'static str {
    if garage || mode == grid_tools::time_of_day::Mode::ForcedNight { "gamma" } else { "linear" }
}

#[cfg(test)]
mod tests {
    use grid_tools::time_of_day::Mode;

    #[test]
    fn night_routes_and_garages_decode_the_fill_with_gamma() {
        assert_eq!(super::default_fill(false, Mode::ForcedNight), "gamma");
        assert_eq!(super::default_fill(true, Mode::None), "gamma");
        assert_eq!(super::default_fill(false, Mode::None), "linear");
        assert_eq!(super::default_fill(false, Mode::Timeline), "linear");
    }
}
