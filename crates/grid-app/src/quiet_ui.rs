//! Bevy lays out every UI node and sorts the whole UI stack each frame. The
//! result depends only on the nodes' own components and their hierarchy, so
//! both systems run only in a frame in which one of those changed (row 758).
//! So does the pass that finds what the nodes clip of their children. And the
//! pointer is compared with all nodes only while one of them can be pointed
//! at: in a race none can.
//!
//! `GRID_QUIET_UI=0` runs them each frame, as Bevy does; `check` runs them
//! each frame as well and counts the frames in which a run that would have
//! been skipped changed something (`quiet_ui_check`, `wrong=0` expected).
use crate::columns::{any_added, any_changed};
use bevy::{
    ecs::schedule::ScheduleCleanupPolicy,
    prelude::*,
    ui::update::update_clipping_system as clip,
    ui::{CalculatedClip, OverrideClip, RelativeCursorPosition},
    ui::{ComputedNode, ComputedStackIndex, ComputedUiRenderTargetInfo, ContentSize, LayoutConfig, UiGlobalTransform, UiStack, UiSystems},
};

pub(crate) fn install(app: &mut App) {
    match crate::dev::var("GRID_QUIET_UI").as_deref() {
        Ok("0") => println!("quiet_ui mode=always"),
        Ok("check") => {
            app.init_resource::<Checked>().add_systems(
                PostUpdate,
                (
                    before.after(UiSystems::Content).before(UiSystems::Layout).before(UiSystems::Stack),
                    after.after(UiSystems::Layout).after(UiSystems::Stack).before(UiSystems::PostLayout),
                ),
            );
        }
        _ => run_when_changed(app),
    }
}

fn run_when_changed(app: &mut App) {
    app.configure_sets(
        PostUpdate,
        (UiSystems::Layout.run_if(layout_changed), UiSystems::Stack.run_if(stack_changed)),
    );
    app.configure_sets(PreUpdate, UiSystems::Focus.run_if(pointer_matters));
    crate::main_systems::remove_systems(app, |app| {
        if matches!(app.remove_systems_in_set(PostUpdate, clip, ScheduleCleanupPolicy::RemoveSystemsOnly), Ok(1)) {
            app.add_systems(PostUpdate, clip.in_set(UiSystems::PostLayout).run_if(clip_changed));
        } else {
            println!("quiet_ui clip=always");
        }
    });
}

/// Whether Bevy's `ui_focus_system` can change anything: it writes only to
/// nodes with one of these components, and to a hidden one only to end its
/// hovering or press.
#[allow(clippy::type_complexity)]
fn pointer_matters(
    nodes: Query<(Option<&Interaction>, Option<&InheritedVisibility>), Or<(With<Interaction>, With<RelativeCursorPosition>)>>,
) -> bool {
    nodes.iter().any(|(state, shown)| {
        shown.is_some_and(|shown| shown.get()) || state.is_some_and(|state| *state != Interaction::None)
    })
}

type ClipInputs<'w, 's> = Query<
    'w,
    's,
    (
        Ref<'static, Node>,
        Ref<'static, ComputedNode>,
        Ref<'static, UiGlobalTransform>,
        Option<Ref<'static, CalculatedClip>>,
        Option<Ref<'static, OverrideClip>>,
        Option<Ref<'static, Children>>,
        Option<Ref<'static, ChildOf>>,
    ),
>;

/// Whether an input of Bevy's `update_clipping_system` changed.
fn clip_changed(
    inputs: ClipInputs,
    node: Query<(), With<Node>>,
    mut gone: Removed,
    (mut clips, mut overrides): (RemovedComponents<CalculatedClip>, RemovedComponents<OverrideClip>),
) -> bool {
    let gone = removed(&mut gone, &node) | ([clips.read().count(), overrides.read().count()] != [0; 2]);
    let Ok(mut tables) = inputs.contiguous_iter() else {
        return true;
    };
    gone || tables.any(|(node, computed, place, clip, keep, children, parent)| {
        any_changed(&node)
            || any_changed(&computed)
            || any_changed(&place)
            || clip.is_some_and(|c| any_changed(&c))
            || keep.is_some_and(|c| any_changed(&c))
            || children.is_some_and(|c| any_changed(&c))
            || parent.is_some_and(|c| any_changed(&c))
    })
}

type LayoutInputs<'w, 's> = Query<
    'w,
    's,
    (
        Ref<'static, Node>,
        Option<Ref<'static, ContentSize>>,
        Option<Ref<'static, ComputedUiRenderTargetInfo>>,
        Option<Ref<'static, UiTransform>>,
        Option<Ref<'static, LayoutConfig>>,
        Option<Ref<'static, Outline>>,
        Option<Ref<'static, ScrollPosition>>,
        Option<Ref<'static, IgnoreScroll>>,
        Option<Ref<'static, Children>>,
        Option<Ref<'static, ChildOf>>,
    ),
>;

type Removed<'w, 's> = (
    RemovedComponents<'w, 's, Node>,
    RemovedComponents<'w, 's, Children>,
    RemovedComponents<'w, 's, ChildOf>,
);

/// Whether a node came or went, or left its place in the hierarchy. Every
/// despawned entity of the scene reports its `Children`; only nodes count.
fn removed((nodes, children, parents): &mut Removed, node: &Query<(), With<Node>>) -> bool {
    // Each reader is read to its end.
    let gone = nodes.read().count() > 0;
    let children = children.read().filter(|&e| node.contains(e)).count() > 0;
    let parents = parents.read().filter(|&e| node.contains(e)).count() > 0;
    gone || children || parents
}

type RemovedOptions<'w, 's> = (
    RemovedComponents<'w, 's, LayoutConfig>,
    RemovedComponents<'w, 's, Outline>,
    RemovedComponents<'w, 's, ScrollPosition>,
    RemovedComponents<'w, 's, IgnoreScroll>,
    RemovedComponents<'w, 's, ContentSize>,
    RemovedComponents<'w, 's, UiTransform>,
);

/// Whether an input of Bevy's `ui_layout_system` changed: text and images
/// reach it through [`ContentSize`], windows and scales through the target.
pub(crate) fn layout_changed(
    inputs: LayoutInputs,
    node: Query<(), With<Node>>,
    mut gone: Removed,
    (mut config, mut outline, mut scroll, mut ignore, mut content, mut place): RemovedOptions,
) -> bool {
    let gone = removed(&mut gone, &node);
    let options = [
        config.read().count(),
        outline.read().count(),
        scroll.read().count(),
        ignore.read().count(),
        content.read().count(),
        place.read().count(),
    ];
    if gone || options != [0; 6] {
        return true;
    }
    let Ok(tables) = inputs.contiguous_iter() else {
        return true;
    };
    for (node, content, target, place, config, outline, scroll, ignore, children, parent) in tables {
        if any_changed(&node)
            || content.is_some_and(|c| any_changed(&c))
            || target.is_some_and(|c| any_changed(&c))
            || place.is_some_and(|c| any_changed(&c))
            || config.is_some_and(|c| any_changed(&c))
            || outline.is_some_and(|c| any_changed(&c))
            || scroll.is_some_and(|c| any_changed(&c))
            || ignore.is_some_and(|c| any_changed(&c))
            || children.is_some_and(|c| any_changed(&c))
            || parent.is_some_and(|c| any_changed(&c))
        {
            return true;
        }
    }
    false
}

type StackInputs<'w, 's> = Query<
    'w,
    's,
    (
        Ref<'static, Node>,
        Option<Ref<'static, ZIndex>>,
        Option<Ref<'static, GlobalZIndex>>,
        Option<Ref<'static, Children>>,
        Option<Ref<'static, ChildOf>>,
    ),
>;

/// Whether an input of Bevy's `ui_stack_system` changed. One input is the
/// order in which the world lists the nodes the stack starts from: it decides
/// between equal z values, and any component a node gains or loses moves it.
pub(crate) fn stack_changed(
    inputs: StackInputs,
    roots: Query<Entity, (With<Node>, Without<ChildOf>)>,
    raised: Query<Entity, (With<GlobalZIndex>, With<ComputedStackIndex>)>,
    mut order: Local<Vec<Entity>>,
    node: Query<(), With<Node>>,
    mut gone: Removed,
    (mut z, mut global): (RemovedComponents<ZIndex>, RemovedComponents<GlobalZIndex>),
) -> bool {
    let gone = removed(&mut gone, &node) | ([z.read().count(), global.read().count()] != [0; 2]);
    let starts = || roots.iter().chain(&raised);
    if !starts().eq(order.iter().copied()) {
        order.clear();
        order.extend(starts());
        return true;
    }
    if gone {
        return true;
    }
    let Ok(tables) = inputs.contiguous_iter() else {
        return true;
    };
    for (node, z, global, children, parent) in tables {
        if any_added(&node)
            || z.is_some_and(|c| any_changed(&c))
            || global.is_some_and(|c| any_changed(&c))
            || children.is_some_and(|c| any_changed(&c))
            || parent.is_some_and(|c| any_changed(&c))
        {
            return true;
        }
    }
    false
}

/// `GRID_QUIET_UI=check`: what the systems had left before this frame's run.
#[derive(Resource, Default)]
struct Checked {
    nodes: Vec<(Entity, ComputedNode, UiGlobalTransform)>,
    stack: Vec<Entity>,
    quiet: [bool; 2],
    frames: u64,
    quiet_frames: [u64; 2],
    wrong: [u64; 2],
}

type Laid<'w, 's> = Query<'w, 's, (Entity, &'static ComputedNode, &'static UiGlobalTransform)>;

fn before(world: &mut World, laid: &mut QueryState<(Entity, &ComputedNode, &UiGlobalTransform)>) {
    let quiet = [
        !world.run_system_cached(layout_changed).unwrap_or(true),
        !world.run_system_cached(stack_changed).unwrap_or(true),
    ];
    let nodes = laid.iter(world).map(|(entity, node, place)| (entity, *node, *place)).collect();
    let stack = world.resource::<UiStack>().uinodes.clone();
    let mut checked = world.resource_mut::<Checked>();
    (checked.quiet, checked.nodes, checked.stack) = (quiet, nodes, stack);
}

fn after(mut checked: ResMut<Checked>, laid: Laid, stack: Res<UiStack>) {
    let checked = &mut *checked;
    let same = checked.nodes.len() == laid.iter().len()
        && checked.nodes.iter().all(|(entity, node, place)| laid.get(*entity).is_ok_and(|(_, n, p)| n == node && p == place));
    let wrong = [!same, checked.stack != stack.uinodes];
    checked.frames += 1;
    for ((quiet, wrong), (quiet_frames, wrong_frames)) in
        checked.quiet.into_iter().zip(wrong).zip(checked.quiet_frames.iter_mut().zip(&mut checked.wrong))
    {
        *quiet_frames += u64::from(quiet);
        *wrong_frames += u64::from(quiet && wrong);
    }
    if checked.frames.is_multiple_of(300) {
        println!(
            "quiet_ui_check frames={} nodes={} layout_quiet={} stack_quiet={} wrong={}",
            checked.frames, checked.nodes.len(), checked.quiet_frames[0], checked.quiet_frames[1],
            checked.wrong[0] + checked.wrong[1],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two apps get the same 400 frames of random edits and turned screens, one
    /// laid out each frame and one only after a change: every node and the
    /// stack are equal after every frame, and most frames without an edit are
    /// skipped.
    #[test]
    fn a_layout_only_after_changes_equals_one_each_frame() {
        compare([false, true]);
    }

    /// 600 frames of a pointer that moves, presses and lets go over three
    /// buttons and a panel that come and go: the buttons notice the same in
    /// every frame, and without a shown button the nodes are left alone.
    #[test]
    fn buttons_notice_the_pointer_as_with_a_pass_each_frame() {
        use bevy::{input::ButtonState, input::mouse::MouseButtonInput, window::PrimaryWindow};
        #[derive(Resource, Default)]
        struct Runs(u32);
        let size = UVec2::new(640, 360);
        let mut apps = [false, true].map(|quiet| {
            let (mut app, _) = crate::text_layers::tests::laid_out(size);
            app.init_resource::<Runs>().add_systems(PreUpdate, (|mut runs: ResMut<Runs>| runs.0 += 1).in_set(UiSystems::Focus));
            if quiet {
                run_when_changed(&mut app);
            }
            let window = app.world_mut().spawn((Window { resolution: size.into(), ..default() }, PrimaryWindow)).id();
            let place = |left: f32| Node {
                position_type: PositionType::Absolute,
                left: px(left),
                width: px(160.),
                height: px(300.),
                ..default()
            };
            let mut nodes = [0., 120., 400.].map(|left| app.world_mut().spawn((Button, place(left))).id()).to_vec();
            app.world_mut().entity_mut(nodes[2]).insert(RelativeCursorPosition::default());
            nodes.push(app.world_mut().spawn((place(60.), ZIndex(1))).id());
            (app, window, nodes)
        });
        let mut state = 5u32;
        let mut random = move |n: usize| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as usize % n
        };
        let mut seen = [0; 3];
        for frame in 0..600 {
            let (at, hide, button) = (Vec2::new(random(640) as f32, random(360) as f32), random(4), random(5));
            let noticed = apps.each_mut().map(|(app, window, nodes)| {
                let world = app.world_mut();
                world.get_mut::<Window>(*window).unwrap().set_cursor_position((frame % 90 < 80).then_some(at));
                // Every third stretch of 50 frames hides them all.
                let all = frame % 150 >= 100;
                for (i, &node) in nodes.iter().enumerate() {
                    let shown = if all || hide == i { Visibility::Hidden } else { Visibility::Inherited };
                    world.get_mut::<Visibility>(node).unwrap().set_if_neq(shown);
                }
                let state = [ButtonState::Pressed, ButtonState::Released].get(button).copied();
                if let Some(state) = state {
                    world.write_message(MouseButtonInput { button: MouseButton::Left, state, window: *window });
                }
                app.update();
                let world = app.world();
                let over = world.get::<RelativeCursorPosition>(nodes[2]).map(|c| (c.cursor_over, c.normalized));
                ([0, 1, 2].map(|i| *world.get::<Interaction>(nodes[i]).unwrap()), over)
            });
            assert_eq!(noticed[0], noticed[1], "frame {frame}");
            for state in noticed[0].0 {
                seen[state as usize] += 1;
            }
        }
        assert!(seen.iter().all(|&n| n > 20), "{seen:?}");
        let runs = apps.map(|(app, ..)| app.world().resource::<Runs>().0);
        assert!(runs[0] == 600 && (300..500).contains(&runs[1]), "{runs:?}");
    }

    /// No node that lost its parent is despawned while it has none: Bevy
    /// 0.19.1 can panic there (taffy keeps the node in the list of
    /// its viewport, but not the way back); the game detaches no UI node.
    fn compare(quiet: [bool; 2]) {
        #[derive(Resource, Default)]
        struct Runs(u32);
        let size = UVec2::new(1280, 720);
        let mut cameras = Vec::new();
        let mut apps = quiet.map(|quiet| {
            let (mut app, camera) = crate::text_layers::tests::laid_out(size);
            cameras.push(camera);
            app.init_resource::<Runs>()
                .add_systems(PostUpdate, (|mut runs: ResMut<Runs>| runs.0 += 1).in_set(UiSystems::Layout));
            if quiet {
                run_when_changed(&mut app);
            }
            app
        });
        let mut state = 9u32;
        let mut random = move |n: usize| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as usize % n
        };
        // Per node its entity in both apps.
        let mut nodes: Vec<[Entity; 2]> = Vec::new();
        let mut detached = std::collections::HashSet::new();
        let mut clipped = 0;
        for frame in 0..400 {
            let edits = if frame == 0 { 40 } else if frame % 4 == 0 { 1 + random(3) } else { 0 };
            for _ in 0..edits {
                let (kind, value) = (if nodes.len() < 20 { 0 } else { random(17) }, random(200) as f32);
                let at = if nodes.is_empty() { 0 } else { random(nodes.len()) };
                let other = if nodes.is_empty() { 0 } else { random(nodes.len()) };
                let mut spawned = [Entity::PLACEHOLDER; 2];
                for (i, app) in apps.iter_mut().enumerate() {
                    let world = app.world_mut();
                    if kind < 2 {
                        let node = Node { width: Val::Px(20. + value), height: Val::Percent(30.), ..default() };
                        let mut entity = world.spawn(node);
                        if value > 100. {
                            entity.insert((Text::new(format!("text {value}")), ZIndex(value as i32 % 5)));
                        }
                        spawned[i] = entity.id();
                        if !nodes.is_empty() && value > 20. {
                            entity.insert(ChildOf(nodes[at][i]));
                        }
                        continue;
                    }
                    let parent = nodes[other][i];
                    let mut entity = world.entity_mut(nodes[at][i]);
                    match kind {
                        2 => entity.get_mut::<Node>().unwrap().width = Val::Px(value),
                        3 => entity.get_mut::<Node>().unwrap().display = if value > 100. { Display::None } else { Display::Flex },
                        4 => entity.get_mut::<UiTransform>().unwrap().translation = Val2::px(value, 3.),
                        5 => drop(entity.insert(Outline::new(Val::Px(value), Val::Px(1.), Color::WHITE))),
                        6 => drop(entity.remove::<Outline>()),
                        7 => drop(entity.insert(ZIndex(value as i32 % 7))),
                        8 => drop(entity.remove::<ZIndex>()),
                        9 => drop(entity.insert(GlobalZIndex(value as i32 % 3))),
                        10 => drop(entity.remove::<GlobalZIndex>()),
                        11 => {
                            entity.remove::<ChildOf>();
                            detached.insert(nodes[at][0]);
                        }
                        12 => drop(entity.insert(Text::new(format!("words {value}")))),
                        13 => entity.get_mut::<Node>().unwrap().overflow = if value > 60. { Overflow::clip() } else { Overflow::visible() },
                        14 => drop(entity.insert(OverrideClip)),
                        15 => drop(entity.remove::<OverrideClip>()),
                        _ => {
                            // Under a childless root, so no node becomes its own ancestor.
                            if at != other && entity.get::<Children>().is_none() {
                                entity.insert(ChildOf(parent));
                            }
                        }
                    }
                }
                if kind < 2 {
                    nodes.push(spawned);
                }
            }
            if frame % 40 == 39 {
                let mut at = random(nodes.len());
                let world = apps[0].world();
                while detached.contains(&nodes[at][0]) && world.get::<ChildOf>(nodes[at][0]).is_none() {
                    at = (at + 1) % nodes.len();
                }
                for (i, app) in apps.iter_mut().enumerate() {
                    app.world_mut().entity_mut(nodes[at][i]).despawn();
                }
                nodes.retain(|n| apps[0].world().get_entity(n[0]).is_ok());
            }
            // A phone turned on its side, with nothing else edited.
            if frame % 50 == 26 {
                let upright = frame % 100 == 26;
                let info = bevy::camera::RenderTargetInfo {
                    physical_size: if upright { size.yx() } else { size },
                    scale_factor: if upright { 1.5 } else { 1. },
                };
                for (app, &camera) in apps.iter_mut().zip(&cameras) {
                    app.world_mut().get_mut::<Camera>(camera).unwrap().computed.target_info = Some(info.clone());
                }
            }
            for app in &mut apps {
                app.update();
            }
            let [each, quiet] = &apps;
            for [a, b] in &nodes {
                let mut of = |app: &App, e: Entity| {
                    let world = app.world();
                    let clip = world.get::<CalculatedClip>(e).map(|c| c.clip);
                    clipped += usize::from(clip.is_some());
                    (*world.get::<ComputedNode>(e).unwrap(), *world.get::<UiGlobalTransform>(e).unwrap(), clip)
                };
                assert_eq!(of(each, *a), of(quiet, *b), "frame {frame}");
            }
            let order = |app: &App, side: usize| -> Vec<Option<usize>> {
                app.world().resource::<UiStack>().uinodes.iter().map(|e| nodes.iter().position(|n| n[side] == *e)).collect()
            };
            assert_eq!(order(each, 0), order(quiet, 1), "frame {frame}");
        }
        assert!(clipped > 1000, "{clipped}");
        let runs = apps.map(|app| app.world().resource::<Runs>().0);
        assert!(runs[0] == 400 && (runs[1] < 200) == quiet[1], "{runs:?}");
    }
}
