//! Per-frame driving presentation moved out of main.rs (FIDELITY_BACKLOG row 143): shown shots, the drive_present system, the terminal damage message and lap time text.

use super::*;

/// The camera's shots of the last two ticks: a frame draws between them by
/// the same `alpha` as the cars ([`ShownPoses`]), so the camera and the car it
/// follows move together on every frame.
#[derive(Default)]
pub(crate) struct ShownShots {
    /// The segment, tick and fixed step of `now`.
    pub(crate) clock: Option<(u64, u64, u64)>,
    pub(crate) previous: Option<camera::Shot>,
    pub(crate) now: Option<camera::Shot>,
}

impl ShownShots {
    /// `clock`: the segment, the tick and the fixed steps run
    /// ([`ShownPoses::steps`]).
    pub(crate) fn show(&mut self, shot: camera::Shot, clock: (u64, u64, u64), view_change: bool, alpha: f32) -> camera::Shot {
        let (segment, ticks, steps) = clock;
        let lerp = |a: &camera::Shot, b: &camera::Shot, t: f32| camera::Shot {
            eye: a.eye.lerp(b.eye, t),
            rotation: a.rotation.slerp(b.rotation, t),
            fov: a.fov + (b.fov - a.fov) * t,
            near: b.near,
        };
        let cut = |a: &camera::Shot| a.eye.distance(shot.eye) > ornament_lod::CUT_METRES;
        match (self.clock, self.now) {
            (Some((s, t, _)), Some(now)) if s == segment && ticks > t && !view_change && !cut(&now) => {
                // Several ticks in one frame: the shot one tick back lies on
                // the line from the last frame's.
                let k = (ticks - t) as f32;
                self.previous = Some(lerp(&now, &shot, (k - 1.) / k));
            }
            // No fixed step since the last frame: between the same two ticks.
            (Some((s, t, n)), Some(_)) if s == segment && ticks == t && steps == n && !view_change => {}
            // A step that did not advance (pause, race over, scripted end:
            // drawn still, as the cars are), a reset or a view change.
            _ => self.previous = Some(shot),
        }
        self.clock = Some(clock);
        self.now = Some(shot);
        let previous = self.previous.unwrap_or(shot);
        if alpha >= 1. || cut(&previous) { shot } else { lerp(&previous, &shot, alpha) }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)] // Explicit Bevy resource/component ownership.
pub(crate) fn drive_present(
    driving: Res<Driving>,
    (mut parts, mut deforming): (
        Query<(&MovingPart, &mut Transform, Option<&crate::Caliper>), (With<Mesh3d>, Without<ViewerCamera>)>,
        PlayerDentMeshes,
    ),
    mut opponent_parts: Query<
        (
            Entity,
            &OpponentPart,
            &mut Transform,
            Option<&OpponentDeforming>,
            &Mesh3d,
            &mut Aabb,
            Has<car_batch::Unposed>,
            Option<&bevy::camera::visibility::RenderLayers>,
            Option<&crate::Caliper>,
        ),
        (Without<MovingPart>, Without<ViewerCamera>),
    >,
    mut camera: Single<(&mut Transform, Option<&mut Projection>), With<ViewerCamera>>,
    mut windows: Query<&mut Window>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut presentation: ResMut<DeformationPresentation>,
    mut hud: Query<&mut Text, With<DrivingHud>>,
    sound: Option<Res<engine_sound::EngineSound>>,
    trial: Option<Res<time_trial::Trial>>,
    actions: Option<Res<input::Actions>>,
    mut look_back: Local<Option<bool>>,
    (mut free_look, mut cameras, warmup): (
        Option<ResMut<free_look::FreeLook>>,
        Option<ResMut<camera::Cameras>>,
        Option<Res<pipeline_warmup::Warmup>>,
    ),
    mut refused: Local<Option<&'static str>>,
    (mut dent_fast, mut dent_counts, mut demoted, mut shots, stream, mut dent_spread): (
        Local<Option<bool>>,
        Local<[u64; 6]>,
        Option<ResMut<car_batch::Demoted>>,
        Local<ShownShots>,
        Option<Res<mesh_stream::MeshStream>>,
        Local<DentSpread>,
    ),
    render_clock: (
        Option<Res<Time<Fixed>>>,
        Option<Res<graphics::Settings>>,
        Option<Res<pause_menu::PauseMenu>>,
        Option<Res<race_hud::Active>>,
        Option<Res<drift_event::DriftEvent>>,
        headlight_pilot::Context<'_, '_>,
        source_projector_request::Context<'_, '_>,
        Option<Res<Time<Real>>>,
        Option<ResMut<frame_pacing::Drawn>>,
        Option<Res<race_start::Presentation>>,
        Option<Res<touch_controls::Mobile>>,
        (
            Option<Res<post_race::PostRace>>,
            Option<ResMut<post_race::ResultsCamera>>,
            Local<bool>,
            Option<ResMut<post_race::StatsCamera>>,
            Option<Res<post_race::drift_scene::DriftScene>>,
            Option<Res<career_tree::Backdrop>>,
            Option<Res<cine::Cine>>,
        ),
    ),
) {
    let _lap = frame_split::Lap::new(frame_split::lap::DRIVE_PRESENT);
    let (fixed, graphics, menu, race_hud, drift, mut headlight_context, mut source_projector_context, real, mut drawn, grid_presentation, mobile,
        (post_race, mut results_camera, mut results_shown, mut stats_camera, drift_scene, backdrop, cine)) = render_clock;
    headlight_pilot::begin(&mut headlight_context);
    source_projector_request::begin(&mut source_projector_context);
    // Pause menu Screen Setup (lap timer, race position, speed unit).
    let osd = menu
        .as_ref()
        .map_or_else(pause_menu::Options::default, |m| m.values);
    // `GRID_DENT_FAST=0` projects the dents of every car one by one on this
    // thread and writes every opponent part as before (comparisons).
    let fast = *dent_fast.get_or_insert_with(|| crate::dev::var("GRID_DENT_FAST").map_or(true, |v| v != "0"));
    let defer_opponent_dents = dent_spread.defer(driving.runtime.ticks);
    if driving.runtime.deformation_enabled && driving.failure.is_none() {
        let update = (|| -> Result<(), &'static str> {
            let owner = &driving.runtime.state.car.owner.vehicle;
            if presentation
                .0
                .as_ref()
                .is_some_and(|key| grid_tools::body_deformation::Field::unchanged(owner, key))
            {
                return Ok(());
            }
            let field = grid_tools::body_deformation::Field::read(owner).map_err(|e| e.0)?;
            let key = field.key();
            if presentation.0.as_ref() == Some(&key) {
                return Ok(());
            }
            // A refused field is not projected again until it changes.
            presentation.0 = Some(key);
            let start = Instant::now();
            let _lap = frame_split::Lap::new(frame_split::lap::OWN_DENTS);
            let mut sources: Vec<(&Handle<Mesh>, &DeformingPart, Entity, bool)> = Vec::new();
            for (source, handle, _, entity, layers) in &deforming {
                if meshes.get(&handle.0).is_none() || sources.iter().any(|(h, ..)| *h == &handle.0) {
                    return Err("body damage mesh ownership differs");
                }
                sources.push((&handle.0, source, entity, car_batch::hidden(layers)));
            }
            // The parts are projected on the compute pool, as the
            // opponents' are: the same bits as one by one, without holding
            // this thread for the whole car (about 4 ms in a derby contact).
            // A part keeps where its points sample the lattice (F864), so a
            // field samples only the current nodes; its projection is none
            // when its mesh already shows it. Fast: a part whose mesh
            // already holds the rest of its projection gets only new
            // positions and normals, written in place, as an opponent's
            // (F1581; `GRID_DENT_IN_PLACE=0` writes whole meshes).
            let drawn: &Assets<Mesh> = &meshes;
            let in_place = fast && dents_in_place();
            let project = |&(handle, source, ..): &(&Handle<Mesh>, &DeformingPart, Entity, bool)| {
                if in_place {
                    return source.dents.edit(&source.source, source.raw_bind, &field, drawn.get(handle));
                }
                if fast {
                    return source.dents.project(&source.source, source.raw_bind, &field, drawn.get(handle)).map(|p| {
                        body_damage::Edit { change: p.mesh.map(body_damage::Change::Mesh), bounds: p.bounds, moved: p.moved }
                    });
                }
                let mesh = body_damage::project(&source.source, source.raw_bind, &field)?;
                let moved = mesh.attribute(Mesh::ATTRIBUTE_POSITION) != source.source.attribute(Mesh::ATTRIBUTE_POSITION);
                let bounds = mesh.compute_aabb().ok_or("invalid projected body bounds")?;
                let mesh = (!drawn.get(handle).is_some_and(|m| body_damage::same_shape(m, &mesh))).then_some(mesh);
                Ok::<_, &'static str>(body_damage::Edit { change: mesh.map(body_damage::Change::Mesh), bounds, moved })
            };
            let projected = if fast {
                on_compute_pool(&sources, project)
            } else {
                sources.iter().map(project).collect()
            };
            // The first refusal in part order refuses the field.
            let mut staged = Vec::with_capacity(sources.len());
            let mut changed = 0;
            for (source, result) in sources.iter().zip(projected) {
                let edit = result?;
                changed += usize::from(edit.moved);
                staged.push((source, edit));
            }
            let count = staged.len();
            // A part the change left as drawn keeps its mesh: rewriting it
            // would upload it again.
            let mut bounds_of = Vec::with_capacity(count);
            let writes = Instant::now();
            for (&(handle, source, entity, hidden), body_damage::Edit { change, bounds: next, moved }) in staged {
                bounds_of.push((handle.id(), next));
                match change {
                    None => {}
                    Some(body_damage::Change::Mesh(mesh)) => {
                        write_dent(&mut meshes, handle, mesh, entity, hidden, demoted.as_deref_mut(), stream.as_deref(), next, fast);
                    }
                    Some(body_damage::Change::Vertices(p, n)) => write_dent_vertices(
                        &mut meshes,
                        handle,
                        (p, n),
                        (&source.source, moved),
                        entity,
                        hidden,
                        demoted.as_deref_mut(),
                        stream.as_deref(),
                        next,
                    ),
                }
            }
            drop(sources);
            for (_, handle, mut bounds, ..) in &mut deforming {
                if let Some(&(_, next)) = bounds_of.iter().find(|(id, _)| *id == handle.0.id()) {
                    *bounds = next;
                }
            }
            let write_ms = writes.elapsed().as_secs_f64() * 1e3;
            log_line!(
                "drive_body_projection event=update tick={} meshes={count} changed_meshes={changed} policy=independent-current-minus-rest ms={:.3} write_ms={write_ms:.3}",
                driving.runtime.ticks,
                start.elapsed().as_secs_f64() * 1e3
            );
            Ok(())
        })();
        // Presentation never stops physics: a refused field keeps the
        // previous mesh, as for the opponents, with one log line.
        match update {
            Ok(()) => *refused = None,
            Err(error) if *refused != Some(error) => {
                *refused = Some(error);
                log_line!(
                    "drive_body_projection event=refused tick={} error={error:?} policy=keep-previous-mesh",
                    driving.runtime.ticks
                );
            }
            Err(_) => {}
        }
    }
    let pose = driving.shown_pose(0).unwrap_or_else(|| Mat4::from_cols_array(&driving.runtime.pose()));
    headlight_pilot::present(&mut headlight_context, 0, pose);
    source_projector_request::present(&mut source_projector_context, 0, pose);
    let remainder = if graphics.is_some_and(|g| g.enhanced() && g.smooth_wheel_motion)
        && !driving.paused
        && driving.failure.is_none()
        && !driving
            .scripted_ticks
            .is_some_and(|n| driving.runtime.ticks >= n)
    {
        fixed.map_or(0., |t| t.overstep().as_secs_f32())
    } else {
        0.
    };
    let shown_wheels = |slot: usize, car: &grid_tools::source_vehicle::Runtime| {
        let lock = driving.shown.stage.as_ref().and_then(|s| s.lock(slot));
        let mut poses = wheel_presentation::wheels(car, if lock.is_some() { 0. } else { remainder });
        if let Some(lock) = lock {
            wheel_presentation::stage_steering(&mut poses, car.maximum_steering_angle(), lock);
        }
        poses
    };
    let poses = shown_wheels(0, &driving.runtime);
    let (wheels, calipers) = (poses.map(wheel_motion), poses.map(caliper_motion));
    for (part, mut transform, caliper) in &mut parts {
        let motion = part_motion(part.wheel, caliper, &wheels, &calipers);
        *transform = Transform::from_matrix(pose * motion * part.rest);
    }
    if let Some(opponents) = &driving.opponents {
        let cars: Vec<(Mat4, [Mat4; 4], [Mat4; 4])> = opponents
            .multi
            .cars
            .iter()
            .enumerate()
            .map(|(k, car)| {
                let poses = shown_wheels(k, car);
                (
                    driving.shown_pose(k).unwrap_or_else(|| Mat4::from_cols_array(&car.pose())),
                    poses.map(wheel_motion),
                    poses.map(caliper_motion),
                )
            })
            .collect();
        for (slot, (pose, ..)) in cars.iter().enumerate().skip(1) {
            headlight_pilot::present(&mut headlight_context, slot, *pose);
            source_projector_request::present(&mut source_projector_context, slot, *pose);
        }
        // Opponent body dents: re-project a car's parts when its field
        // changes. The parts are projected on the compute pool (the same
        // bits as one by one), and a projection equal to the mesh a part
        // has is not written: that would re-upload the mesh and rebuild its
        // car batch for nothing. A batched part's own buffer is written when
        // the part leaves its batch (car_batch::Demoted).
        let opponent_keys = &mut presentation.1;
        opponent_keys.resize(opponents.multi.cars.len(), None);
        let mut dirty = Vec::new();
        let mut deferred = false;
        for (car, runtime) in opponents.multi.cars.iter().enumerate().skip(1) {
            if !runtime.deformation_enabled {
                continue;
            }
            let owner = &runtime.state.car.owner.vehicle;
            if opponent_keys[car]
                .as_ref()
                .is_some_and(|key| grid_tools::body_deformation::Field::unchanged(owner, key))
            {
                continue;
            }
            // Its key stays: the next frame finds the change again and shows it.
            if defer_opponent_dents {
                deferred = true;
                continue;
            }
            if let Ok(field) = grid_tools::body_deformation::Field::read(owner)
                && opponent_keys[car].as_ref() != Some(&field.key())
            {
                opponent_keys[car] = Some(field.key());
                dirty.push((car, field));
            }
        }
        dent_spread.deferred = deferred;
        let mut jobs = Vec::new();
        for (entity, part, mut transform, deforming, _, _, unposed, _, caliper) in &mut opponent_parts {
            let (pose, wheels, calipers) = &cars[part.car];
            let motion = part_motion(part.wheel, caliper, wheels, calipers);
            // A part car_batch does not draw on its own keeps no pose.
            if !unposed {
                *transform = Transform::from_matrix(*pose * motion * part.rest);
            }
            if deforming.is_some()
                && let Some(field) = dirty.iter().position(|(car, _)| *car == part.car)
            {
                jobs.push((entity, field));
            }
        }
        if !jobs.is_empty() {
            let start = Instant::now();
            let _lap = frame_split::Lap::new(frame_split::lap::OPPONENT_DENTS);
            let drawn: &Assets<Mesh> = &meshes;
            let inputs: Vec<(Entity, &DeformingPart, &grid_tools::body_deformation::Field, Option<&Mesh>)> = jobs
                .iter()
                .filter_map(|&(entity, field)| match opponent_parts.get(entity) {
                    Ok((_, _, _, Some(OpponentDeforming(source)), handle, ..)) => {
                        Some((entity, source, &dirty[field].1, drawn.get(&handle.0)))
                    }
                    _ => None,
                })
                .collect();
            // Projected from each part's fixed data (F864); none when its
            // mesh already shows the projection.
            // Fast: a part whose mesh already holds the rest of its
            // projection gets only new positions and normals, written in
            // place (F1581).
            let results: Vec<(Entity, Option<(Option<body_damage::Change>, Aabb, bool)>)> = if fast {
                let in_place = dents_in_place();
                on_compute_pool(&inputs, |&(entity, source, field, drawn)| {
                    let edit = if in_place {
                        source.dents.edit(&source.source, source.raw_bind, field, drawn)
                    } else {
                        source.dents.project(&source.source, source.raw_bind, field, drawn).map(|p| body_damage::Edit {
                            change: p.mesh.map(body_damage::Change::Mesh),
                            bounds: p.bounds,
                            moved: p.moved,
                        })
                    };
                    (entity, edit.ok().map(|e| (e.change, e.bounds, e.moved)))
                })
            } else {
                inputs
                    .iter()
                    .map(|&(entity, source, field, _)| {
                        let (entity, projected) = project_dent(&(entity, source, field));
                        (entity, projected.map(|(mesh, bounds)| (Some(body_damage::Change::Mesh(mesh)), bounds, false)))
                    })
                    .collect()
            };
            dent_counts[1] += inputs.len() as u64;
            drop(inputs);
            // The projections' share; the rest is the writes and the drops of
            // the meshes they replace (main thread).
            dent_counts[4] += start.elapsed().as_micros() as u64;
            let writes = Instant::now();
            for (entity, projected) in results {
                let Some((Some(change), next, moved)) = projected else { continue };
                let Ok((_, _, _, deforming, handle, mut bounds, _, layers, _)) = opponent_parts.get_mut(entity) else {
                    continue;
                };
                if meshes.contains(&handle.0) {
                    dent_counts[2] += 1;
                    *bounds = next;
                    let hidden = car_batch::hidden(layers);
                    let handle = handle.0.clone();
                    let mesh = match change {
                        body_damage::Change::Mesh(mesh) => mesh,
                        // Only from a part with its source (`inputs`).
                        body_damage::Change::Vertices(p, n) => {
                            if let Some(OpponentDeforming(source)) = deforming {
                                write_dent_vertices(
                                    &mut meshes,
                                    &handle,
                                    (p, n),
                                    (&source.source, moved),
                                    entity,
                                    hidden,
                                    demoted.as_deref_mut(),
                                    stream.as_deref(),
                                    next,
                                );
                            }
                            continue;
                        }
                    };
                    write_dent(&mut meshes, &handle, mesh, entity, hidden, demoted.as_deref_mut(), stream.as_deref(), next, fast);
                }
            }
            dent_counts[5] += writes.elapsed().as_micros() as u64;
            dent_counts[0] += start.elapsed().as_micros() as u64;
            dent_counts[3] += 1;
            if dent_counts[3].is_power_of_two() || dent_counts[3].is_multiple_of(500) {
                log_line!(
                    "opponent_dents version=1 updates={} parts_projected={} meshes_written={} total_ms={:.1} project_ms={:.1} write_ms={:.1} fast={fast}",
                    dent_counts[3],
                    dent_counts[1],
                    dent_counts[2],
                    dent_counts[0] as f64 / 1e3,
                    dent_counts[4] as f64 / 1e3,
                    dent_counts[5] as f64 / 1e3
                );
            }
        }
    }
    // Change View (C, pad LB) cycles the car's views; Look Back (End, pad Y)
    // holds the view's reverse camera; diagnostics look_back forces it.
    let mut results_camera = results_camera.as_deref_mut().filter(|_| post_race.as_ref().is_some_and(|post| post.shows_results()));
    if let Some(results) = &mut results_camera {
        results.advance(real.as_ref().map_or(0., |r| r.delta_secs()));
    }
    let results_camera = results_camera.as_deref();
    // Behind the tree of a career knockout.
    let backdrop = backdrop.as_deref().filter(|_| post_race.as_ref().is_some_and(|post| post.stage == post_race::Stage::Tree));
    let results_camera = backdrop.map(|backdrop| &backdrop.0).or(results_camera);
    let drift_scene = drift_scene.as_deref().zip(post_race.as_deref()).and_then(|(scene, post)| scene.shot(post));
    let grid_presentation = grid_presentation.as_deref();
    let mut fallback = None;
    let cameras = match cameras.as_deref_mut() {
        Some(c) => c,
        None => fallback.insert(camera::Cameras::new(camera::Views::fallback(), "", None)),
    };
    // The stats screen's replay views (post_race/stats_camera.rs) turn Look
    // and Change View off while they hold the view.
    let stats_view = stats_camera.as_mut().is_some_and(|s| s.update(post_race.as_deref(), cameras));
    let camera_locked =
        grid_presentation.is_some_and(|p| p.camera_locked()) || results_camera.is_some() || stats_view || drift_scene.is_some();
    let back = !camera_locked && (actions.as_ref().is_some_and(|a| a.down(input::Action::LookBack))
        || cine.as_ref().is_some_and(|c| c.looks_back(driving.runtime.ticks))
        || *look_back.get_or_insert_with(|| crate::settings::diagnostics().look_back));
    let grid_pan = grid_presentation.filter(|p| p.uses_pan_camera(cameras.is_head_cam()));
    // [I] The cameras restart their history at a reset placement, as at a
    // new segment: the car moved in the dark of the fade (row 43).
    let continuity = driving.segment << 32 | u64::from(driving.auto_reset.placements);
    // The views frame the player's car where it is drawn: its smoothed
    // position-only correction (driving_state::Correction) at the latest tick
    // goes into the sample, before the shot is blended between ticks. (Added
    // to the blended eye instead, a frame of k ticks laid the camera's line
    // through (k-1)/k of a correction made in the last tick: a 0.77 m step.)
    let mut sample = camera::Sample::of(&driving.runtime, continuity);
    sample.pose.w_axis += driving.correction_now(0).extend(0.);
    let view_change = !camera_locked && actions.as_ref().is_some_and(|a| a.pressed(input::Action::ChangeView));
    let mut cut_on_press = false;
    if view_change {
        // The blend's lift clears the car's collision box (0x7F9CA0).
        // The shared field updates the vehicle owner, leaving the single-car
        // world's body at the start. Keep the box in the shot's drawn frame.
        let car = driving.geometry.as_ref().and_then(|geometry| {
            let mut bounds = geometry.car_box(&driving.runtime.state.car.owner.physical).ok()?;
            let shift = driving.correction_now(0);
            for (dst, offset) in bounds.centre[..3].iter_mut().zip(shift.to_array()) {
                *dst += offset;
            }
            Some(bounds)
        });
        if let Some(t) = cameras.change_view(&sample, car.as_ref()) {
            cut_on_press = cameras.starts_with_cut(&t);
            log_line!(
                "drive_camera event=change view={} from={} duration={} lift={} tick={}",
                cameras.views.0[t.to].ident,
                cameras.views.0[t.from].ident,
                t.duration,
                t.lift,
                driving.runtime.ticks
            );
        }
    }
    // Look Left/Right/Up/Down (Delete/PageDown, pad right stick) turn the
    // view as in the original (0x8348F0, docs/CAMERA_VIEWS.md "Look input").
    let look = actions.as_ref().filter(|_| !camera_locked).map_or_else(camera::Look::default, |a| camera::Look {
        x: a.value(input::Action::LookLeft) - a.value(input::Action::LookRight),
        y: a.value(input::Action::LookUp) - a.value(input::Action::LookDown),
    });
    // Right mouse button orbits a chase view (AUTHORED free look).
    let side = if back { -1. } else { 1. };
    let shot = cameras.frame(&sample, back, look, |o| {
        if camera_locked { o } else { free_look::offset(free_look.as_deref(), o, side) }
    });
    let clock = (driving.segment, driving.runtime.ticks, driving.shown.steps);
    // Never blend across rigs on a cut. The destination still needs
    // the same fractional tick as the body, even at high speed.
    if let Some(previous) = cameras.cut_history {
        shots.previous = Some(previous);
        shots.now = Some(previous);
    }
    // Keep an animated change (and a press ignored during it) on the
    // car's fractional tick. Snapping to the latest tick for one frame
    // moves the camera ahead of the car, then back on the next frame.
    let shot = shots.show(shot, clock, cut_on_press && cameras.cut_history.is_none(), driving.shown.alpha);
    let aspect = match camera.1.as_deref() {
        Some(Projection::Perspective(lens)) => lens.aspect_ratio,
        _ => 0.,
    };
    let (shot, view) = if warmup.is_some_and(|warm| warm.cockpit())
        && let Some(interior) = cameras.warm_cockpit()
    {
        (interior, "warm_cockpit")
    } else if let Some(results) = results_camera {
        if !*results_shown {
            log_line!("drive_camera event=results tick={} eye={:?}", driving.runtime.ticks, results.eye.to_array());
        }
        (results.shot(cameras.exterior_view().unwrap_or(shot), aspect), "results_screen_camera_instant")
    } else if let Some(scene) = drift_scene {
        let _ = cameras.exterior_view();
        (camera::front_end_scene(scene, aspect), "drift_results_sequence")
    } else if let Some(reveal) = grid_presentation.and_then(|grid| grid.framed_reveal(aspect)) {
        // The reveal is outside the car even if the player saved head-cam.
        let _ = cameras.exterior_view();
        (reveal, "intro_reveal")
    } else if let Some(pan) = grid_pan {
        (pan.shot(cameras.grid_view().unwrap_or(shot)), "pan_to_car")
    } else {
        (shot, cameras.ident())
    };
    // Publish the final camera before crowd, foliage and other view-dependent
    // systems run. Changing it only in PostUpdate left them using the chase view.
    let cinematic = cine.as_ref().and_then(|c| {
        c.shot(driving.runtime.ticks, driving.shown.alpha, pose.w_axis.truncate(), shot)
    });
    let (shot, view) = cinematic.map_or((shot, view), |s| (s, "cine"));
    *results_shown = results_camera.is_some();
    frame_pacing::drawn(
        drawn.as_deref_mut(),
        frame_pacing::Frame {
            frame_ms: real.as_ref().map_or(0., |r| r.delta_secs_f64() * 1e3),
            ticks: driving.runtime.ticks,
            alpha: driving.shown.alpha,
            view,
            car: driving.shown_pose(0),
            eye: shot.eye,
            rotation: shot.rotation,
        },
    );
    // The same gesture turns the driver's view in the head-cam (AUTHORED,
    // owner request: backlog row 101), up to 90 degrees either way.
    let inside = cinematic.is_none() && !camera_locked && cameras.own_car() == camera::OwnCar::Interior;
    if inside && let Some(l) = free_look.as_mut().filter(|l| l.yaw.abs() > free_look::HEAD_YAW) {
        free_look::hold_head(l);
    }
    let rotation = match inside {
        true => free_look::turn_head(free_look.as_deref(), sample.pose.y_axis.truncate().normalize(), shot.rotation),
        false => shot.rotation,
    };
    let (transform, projection) = &mut *camera;
    **transform = Transform::from_translation(shot.eye).with_rotation(rotation);
    if let Some(Projection::Perspective(p)) = projection.as_deref_mut() {
        p.fov = shot.fov;
        p.near = shot.near.unwrap_or(PerspectiveProjection::default().near);
    }
    let v = driving.runtime.velocity();
    let speed = Vec3::new(v[0], v[1], v[2]).length() * 3.6;
    let gear = driving.runtime.state.car.owner.vehicle[0x196c / 4];
    let gear = match gear {
        0 => "N".into(),
        9 => "R".into(),
        n => n.to_string(),
    };
    let handbrake = if driving.last_controls.is_some_and(|c| c.handbrake) {
        " | HB"
    } else {
        ""
    };
    let mut geometry = if driving.geometry.is_some() {
        format!(" | BODY {}", driving.runtime.last_body_contacts)
    } else {
        String::new()
    };
    if driving.runtime.body_events.is_some() {
        geometry.push_str(" | EVENTS");
    }
    if driving.runtime.deformation_enabled {
        geometry.push_str(" | DAMAGE");
    }
    // One side alone cannot restart an online race.
    let online = driving.opponents.as_ref().is_some_and(|o| o.online.is_some());
    let mut terminal = terminal_damage_message(&driving.runtime);
    if let Some(message) = terminal.as_mut().filter(|_| online) {
        message.truncate(message.trim_end_matches("; R resets").len());
    }

    let lap = driving
        .runtime
        .lap
        .as_ref()
        .map_or_else(String::new, |lap| {
            let time = lap.elapsed().map_or_else(
                || "Cross start line".into(),
                |s| {
                    format!(
                        "LAP {} {} | SECTOR {}/{}{}",
                        lap.lap_number(),
                        lap_time(s),
                        lap.passed_gates(),
                        driving.runtime.lap_required_gate_count(),
                        if lap.current_valid { "" } else { " INVALID" }
                    )
                },
            );
            format!(
                " | {time}{}",
                lap.best_lap
                    .map_or_else(String::new, |s| format!(" | BEST {}", lap_time(s)))
            )
        });
    let progress = driving
        .runtime
        .lap
        .as_ref()
        .map_or_else(String::new, |lap| {
            let current = lap.elapsed().map_or_else(
                || "Cross the start line".into(),
                |s| {
                    format!(
                        "Lap {}   {}\nSector {}/{}{}",
                        lap.lap_number(),
                        lap_time(s),
                        lap.passed_gates(),
                        driving.runtime.lap_required_gate_count(),
                        if lap.current_valid {
                            ""
                        } else {
                            " - invalid lap"
                        }
                    )
                },
            );
            let last = lap.last_lap.as_ref().map_or_else(
                || "Last  --".into(),
                |s| {
                    format!(
                        "Last  {}{}",
                        lap_time(s.seconds),
                        if s.valid { "" } else { " (invalid)" }
                    )
                },
            );
            let best = lap
                .best_lap
                .map_or_else(|| "Best  --".into(), |s| format!("Best  {}", lap_time(s)));
            format!("{current}\n{last}\n{best}")
        });
    // On a touch screen no key helps: the box then shows only what happened
    // (owner request), and `driving_overlay_visibility` hides it when empty.
    let touch = mobile.is_some_and(|m| !m.pad);
    let restart = !online && !menu.as_ref().is_some_and(|menu| menu.pro_mode);
    let keys = if touch {
        String::new()
    } else {
        bindings::race_keys(actions.as_deref().map(input::Actions::map), restart)
    };
    let status = if let Some(failure) = &driving.failure {
        format!("Simulation paused: {failure}")
    } else if driving.paused {
        String::new()
    } else {
        terminal.clone().unwrap_or_else(|| keys.clone())
    };
    // The latest retirements after a car's own tick stage failed.
    let skip = driving.notices.len().saturating_sub(3);
    let status: String = driving.notices[skip..]
        .iter()
        .map(|n| format!("{n}\n"))
        .chain(std::iter::once(status))
        .collect();
    let audio = sound.filter(|_| !touch).map_or("", |s| {
        if s.muted {
            "\nSound muted - M enables"
        } else {
            "\nM: mute engine sound"
        }
    });
    let heading = format!(
        "{} / {} {}",
        driving.runtime.car().label(),
        track_label(driving.runtime.route()),
        if let Some(d) = &drift {
            match d.format {
                grid_tools::virtual_race::Format::DriftGrandPrix => "drift gp",
                _ => "drift battle",
            }
        } else if trial.as_ref().is_some_and(|t| t.race) {
            "race"
        } else if trial.is_some() {
            "time trial"
        } else {
            "practice"
        }
    );
    // Race position or classification above the event HUD.
    let race = match (&driving.opponents, &trial) {
        (Some(o), Some(t)) if t.finished() || o.standings.over() => format!(
            "RACE RESULT{}\n{}\n\n",
            if o.standings.over() {
                ""
            } else {
                " - racing on, F: finish race"
            },
            o.standings.classification(&o.names).join("\n")
        ),
        (Some(_), Some(t)) if !osd.position && t.driving() => String::new(),
        (Some(o), Some(t)) if t.driving() => {
            // Gaps as time at the player's speed (floor 10 m/s).
            let v = driving.runtime.velocity();
            let speed = f64::from((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()).max(10.);
            let (ahead, behind) = o.standings.neighbour_gaps(0);
            let gap = |label: &str, sign: &str, d: Option<f64>| {
                d.map_or_else(String::new, |d| {
                    format!("\n{label} {sign}{:.1} s", d / speed)
                })
            };
            format!(
                "Position {}/{}{}{}{}\n",
                o.standings.position(0),
                o.standings.len(),
                gap("Ahead ", "-", ahead),
                gap("Behind", "+", behind),
                if o.yellow_flag {
                    "\nYellow flag"
                } else if o.standings.leader_flag().is_some() {
                    "\nChequered flag"
                } else {
                    ""
                }
            )
        }
        (Some(o), Some(_)) => format!("Grid {}/{}\n", o.standings.position(0), o.standings.len()),
        _ => String::new(),
    };
    let progress = trial.as_ref().map_or_else(
        || progress.clone(),
        |t| {
            if t.finished() || !t.driving() {
                format!("{race}{}", t.hud())
            } else if !osd.lap_timer {
                race
            } else {
                format!("{race}{}\n\n{progress}", t.hud())
            }
        },
    );
    let progress = if osd.lap_timer || trial.is_some() {
        progress
    } else {
        String::new()
    };
    let (shown_speed, unit) = if osd.mph {
        (speed / 1.609_344, "mph")
    } else {
        (speed, "km/h")
    };
    // The original-layout HUD shows speed, laps and position itself.
    let text = if race_hud.is_some() && touch {
        status.trim().to_owned()
    } else if race_hud.is_some() {
        format!("{heading}{handbrake}\n{status}{audio}")
    } else {
        format!(
            "{heading}\n{shown_speed:.0} {unit}   Gear {gear}{handbrake}\n\n{progress}\n\n{status}{audio}"
        )
    };
    for mut value in &mut hud {
        if value.0 != text {
            value.0.clone_from(&text);
        }
    }
    let lap = trial.as_ref().map_or(lap.clone(), |t| t.title());
    for mut window in &mut windows {
        // The measurements in the title are for developers.
        if !dev::ENABLED {
            if window.title != "DRIG" {
                window.title = "DRIG".into();
            }
            continue;
        }
        window.title = format!(
            "GRID prototype {BUILD_REVISION} | {speed:.1} km/h | gear {gear}{handbrake}{geometry}{lap} | tick {} | {}",
            driving.runtime.ticks,
            driving.failure.as_deref().unwrap_or(if driving.paused {
                "Paused"
            } else if let Some(message) = terminal.as_deref() {
                message
            } else {
                keys.as_str()
            })
        );
    }
}

/// These text overlays are independent UI roots, outside the OSD scene.
/// Apply the same visibility rule after replay restores its saved roots.
#[allow(clippy::type_complexity)]
pub(crate) fn driving_overlay_visibility(
    presentation: Option<Res<race_start::Presentation>>,
    menu: Option<Res<pause_menu::PauseMenu>>,
    results: Option<Res<post_race::PostRace>>,
    replay: Option<Res<replay::Replay>>,
    front: Option<Res<front_end::FrontEnd>>,
    mut overlays: Query<
        (&mut Visibility, Has<le_mans_event::LeMansHud>, Option<(&DrivingHud, &Text)>),
        Or<(With<DrivingHud>, With<le_mans_event::LeMansHud>, With<drift_event::Panel>)>,
    >,
) {
    let hidden = race_hud::osd_hidden(
        presentation.as_deref(),
        menu.as_deref(),
        results.as_deref(),
        replay.as_deref(),
        front.as_deref(),
    );
    let timer_off = menu.is_some_and(|m| !m.values.lap_timer);
    for (mut current, clock, help) in &mut overlays {
        let empty = help.is_some_and(|(_, text)| text.0.is_empty());
        current.set_if_neq(if hidden || empty || (clock && timer_off) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

pub(crate) fn terminal_damage_message(runtime: &grid_tools::source_vehicle::Runtime) -> Option<String> {
    if runtime.engine_failed() {
        return Some("The engine is destroyed; controls disabled; R resets".into());
    }
    runtime.terminal_wheel().map(|i| {
        let wheel = ["rear-left", "rear-right", "front-left", "front-right"]
            .get(i)
            .copied()
            .unwrap_or("unknown");
        if runtime.lost_wheel() {
            format!("Lost the {wheel} wheel; controls disabled; R resets")
        } else {
            format!("Terminal {wheel} wheel damage; controls disabled; R resets")
        }
    })
}

pub(crate) fn lap_time(seconds: f64) -> String {
    let milliseconds = (seconds.max(0.) * 1000.).round() as u64;
    format!(
        "{}:{:02}.{:03}",
        milliseconds / 60000,
        milliseconds / 1000 % 60,
        milliseconds % 1000
    )
}

/// Whether opponent dents write only positions and normals in place where
/// they can (`GRID_DENT_IN_PLACE=0` writes whole meshes, for timing
/// comparisons) (F1581).
fn dents_in_place() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_DENT_IN_PLACE").map_or(true, |v| v != "0"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driving_overlays_follow_pause_timer_settings_and_post_race_screens() {
        let mut app = App::new();
        let help = app.world_mut().spawn((DrivingHud, Visibility::Inherited)).id();
        let clock = app.world_mut().spawn((le_mans_event::LeMansHud, Visibility::Inherited)).id();
        let score = app.world_mut().spawn((drift_event::Panel, Visibility::Inherited)).id();
        app.add_systems(PostUpdate, driving_overlay_visibility);
        // Bevy validates the complete set of driving presentation queries
        // during initialization, even on a track without active headlights.
        IntoSystem::into_system(drive_present).initialize(app.world_mut());
        app.update();
        assert_eq!(app.world().get::<Visibility>(help), Some(&Visibility::Inherited));

        let mut menu = pause_menu::PauseMenu::new(pause_menu::Variant::FreeRace, false, false, default());
        menu.open = true;
        app.insert_resource(menu);
        app.update();
        assert_eq!(app.world().get::<Visibility>(help), Some(&Visibility::Hidden));
        assert_eq!(app.world().get::<Visibility>(clock), Some(&Visibility::Hidden));
        assert_eq!(app.world().get::<Visibility>(score), Some(&Visibility::Hidden));
        let mut menu = app.world_mut().resource_mut::<pause_menu::PauseMenu>();
        menu.open = false;
        menu.values.lap_timer = false;
        app.update();
        assert_eq!(app.world().get::<Visibility>(help), Some(&Visibility::Inherited));
        assert_eq!(app.world().get::<Visibility>(clock), Some(&Visibility::Hidden));
        assert_eq!(app.world().get::<Visibility>(score), Some(&Visibility::Inherited));
        app.world_mut().resource_mut::<pause_menu::PauseMenu>().values.lap_timer = true;
        app.update();
        assert_eq!(app.world().get::<Visibility>(clock), Some(&Visibility::Inherited));

        let mut results = post_race::PostRace::new(pause_menu::Variant::FreeRace);
        results.on_retire();
        app.insert_resource(results);
        app.update();
        assert_eq!(app.world().get::<Visibility>(help), Some(&Visibility::Hidden));
        assert_eq!(app.world().get::<Visibility>(clock), Some(&Visibility::Hidden));
        app.world_mut().remove_resource::<post_race::PostRace>();
        app.update();
        assert_eq!(app.world().get::<Visibility>(help), Some(&Visibility::Inherited));

        // On a touch screen the help has no text while nothing happened.
        for (text, shown) in [("", Visibility::Hidden), ("Lost a wheel", Visibility::Inherited)] {
            app.world_mut().entity_mut(help).insert(Text::new(text));
            app.update();
            assert_eq!(app.world().get::<Visibility>(help), Some(&shown));
        }

        use post_race::Stage;
        app.insert_resource(post_race::PostRace::new(pause_menu::Variant::FreeRace));
        for stage in [Stage::Stats, Stage::Scoreboard, Stage::DriftScene, Stage::Wreck] {
            app.world_mut().resource_mut::<post_race::PostRace>().stage = stage;
            app.update();
            assert_eq!(app.world().get::<Visibility>(help), Some(&Visibility::Hidden));
            assert_eq!(app.world().get::<Visibility>(clock), Some(&Visibility::Hidden));
            assert_eq!(app.world().get::<Visibility>(score), Some(&Visibility::Hidden));
        }
    }
}
