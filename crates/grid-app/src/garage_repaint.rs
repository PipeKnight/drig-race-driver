//! The cars parked in the garage take the livery that Team Branding shows
//! (`StateEditGarageCarLivery` [D]). The body picture of both cars is drawn
//! anew in a thread, goes through the steps it went through at the start
//! (`main.rs`: the number, the filled borders, the baked shading), and its
//! texels replace those on the GPU, so that no material changes.
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{Extent3d, TexelCopyBufferLayout, TextureUsages},
        renderer::RenderQueue,
        texture::GpuImage,
    },
};
use grid_formats::car_decals::Number;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
};

use crate::{CarModel, car_baked_shading, car_numbers, car_reflection_overlay, livery_borders, team_livery, texture_upload};

/// What a car's body picture goes through after the livery and its number.
struct Coat {
    /// Its key among the car's textures.
    key: String,
    borders: Option<livery_borders::Plan>,
    shading: Option<car_baked_shading::Body>,
}

/// What the cars wear: the livery and the number of each car.
pub(crate) type Wear = (team_livery::Design, [Number; 2]);

/// Where the painted pictures arrive; `None` when a step failed.
type Painted = Mutex<mpsc::Receiver<Option<Vec<Image>>>>;

struct Shop {
    root: PathBuf,
    car: CarModel,
    /// The player's and the team-mate's.
    coats: Vec<Coat>,
    canvas: std::sync::OnceLock<Option<team_livery::Canvas>>,
}

impl Shop {
    /// The body pictures as they are uploaded, by the car.
    fn paint(&self, (design, numbers): &Wear) -> Option<Vec<Image>> {
        let start = std::time::Instant::now();
        let canvas = self.canvas.get_or_init(|| {
            team_livery::Canvas::read(&self.root, &self.car)
                .inspect_err(|error| warn!("garage repaint: {error}"))
                .ok()
        });
        let plain = canvas.as_ref()?.paint(&self.root, design).inspect_err(|error| warn!("garage repaint: {error}")).ok()?;
        let plain = &plain;
        let images = std::thread::scope(|scope| {
            let cars: Vec<_> = self.coats.iter().zip(numbers)
                .map(|(coat, number)| scope.spawn(move || self.finish(coat, plain, *number)))
                .collect();
            cars.into_iter().map(|car| car.join().ok()?).collect::<Option<Vec<_>>>()
        });
        println!("garage_repaint design={} cars={} ms={:.0}", design.write(), self.coats.len(), start.elapsed().as_secs_f64() * 1e3);
        images
    }

    fn finish(&self, coat: &Coat, plain: &[u8], number: Number) -> Option<Image> {
        let mut dds = car_numbers::prepared(&self.root, &self.car, plain, number)
            .inspect_err(|error| warn!("garage repaint: {error}"))
            .ok()?;
        if let Some(filled) = coat.borders.as_ref().and_then(|plan| livery_borders::filled(&dds, plan)) {
            dds = filled;
        }
        if let Some(shaded) = coat.shading.as_ref().and_then(|body| body.shade(&coat.key, &dds)) {
            dds = shaded;
        }
        texture_upload::image_car(&coat.key, &dds, ImageSampler::Default, RenderAssetUsages::default()).ok()
    }
}

/// The parked cars' body pictures and what they are to show.
#[derive(Resource)]
pub(crate) struct Repaint {
    shop: Arc<Shop>,
    images: Vec<Handle<Image>>,
    wanted: Option<Wear>,
    shown: Wear,
    /// The wear that is being painted, and where its pictures arrive.
    job: Option<(Wear, Painted)>,
}

impl Repaint {
    pub(crate) fn want(&mut self, wear: Wear) {
        self.wanted = Some(wear);
    }

    /// The cars' pictures, once they are uploaded.
    pub(crate) fn bind(&mut self, handles: &BTreeMap<String, Handle<Image>>) {
        self.images = self.shop.coats.iter().filter_map(|coat| handles.get(&coat.key).cloned()).collect();
    }
}

/// New texels for a texture on the GPU, every level of them.
struct Fresh {
    image: AssetId<Image>,
    size: Extent3d,
    texels: Arc<Vec<u8>>,
}

/// On their way to the render world.
#[derive(Resource, Clone, Default)]
struct Deliveries(Arc<Mutex<Vec<Fresh>>>);

/// `keys` are the body pictures of the player's and the team-mate's car.
/// Called once the pictures have gone through all their steps.
pub(crate) fn install(
    app: &mut App,
    root: &Path,
    model: &CarModel,
    shown: Wear,
    keys: Vec<String>,
    car: &crate::Car,
    mut shading: BTreeMap<String, car_baked_shading::Body>,
) {
    let coats = keys.into_iter()
        .filter(|key| car.textures.contains_key(key))
        .map(|key| Coat { borders: livery_borders::plan(car, &key), shading: shading.remove(&key), key })
        .collect();
    let deliveries = Deliveries::default();
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    render.insert_resource(deliveries.clone()).add_systems(Render, deliver.in_set(RenderSystems::PrepareResources));
    app.insert_resource(deliveries)
        .insert_resource(Repaint {
            shop: Arc::new(Shop { root: root.to_owned(), car: model.clone(), coats, canvas: Default::default() }),
            images: Vec::new(),
            wanted: None,
            shown,
            job: None,
        })
        .add_systems(PostUpdate, work);
}

/// Starts on the newest wish when the last one is done.
fn work(
    mut repaint: ResMut<Repaint>,
    deliveries: Res<Deliveries>,
    mut images: ResMut<Assets<Image>>,
    copies: Option<Res<car_reflection_overlay::OverlayCache>>,
) {
    let repaint = &mut *repaint;
    if let Some((wear, painted)) = &repaint.job {
        let painted = match painted.lock().map(|painted| painted.try_recv()) {
            Ok(Err(mpsc::TryRecvError::Empty)) => return,
            Ok(Ok(painted)) => painted,
            _ => None,
        };
        repaint.shown = wear.clone();
        repaint.job = None;
        for (handle, new) in repaint.images.iter().zip(painted.into_iter().flatten()) {
            let Some(texels) = new.data else { continue };
            let texels = Arc::new(texels);
            // The car's paint program reads a copy with encoded texels.
            let same = copies.iter().flat_map(|copies| copies.of(handle.id()));
            for id in std::iter::once(handle.id()).chain(same) {
                let Some(old) = images.get_mut_untracked(id) else { continue };
                let fits = old.texture_descriptor.size == new.texture_descriptor.size
                    && old.texture_descriptor.mip_level_count == new.texture_descriptor.mip_level_count
                    && old.texture_descriptor.format.remove_srgb_suffix() == new.texture_descriptor.format.remove_srgb_suffix()
                    && old.texture_descriptor.usage.contains(TextureUsages::COPY_DST);
                if !fits {
                    warn!("garage repaint: the body picture is of another kind");
                    continue;
                }
                // For whoever copies the picture later.
                if old.data.is_some() {
                    old.data = Some(texels.to_vec());
                }
                if let Ok(mut queue) = deliveries.0.lock() {
                    queue.push(Fresh { image: id, size: new.texture_descriptor.size, texels: texels.clone() });
                }
            }
        }
    }
    let Some(wear) = repaint.wanted.take_if(|_| !repaint.images.is_empty()).filter(|wear| *wear != repaint.shown) else {
        return;
    };
    let (send, painted) = mpsc::channel();
    let (shop, new) = (repaint.shop.clone(), wear.clone());
    let started = std::thread::Builder::new().name("garage-repaint".into()).spawn(move || {
        let _ = send.send(shop.paint(&new));
    });
    match started {
        Ok(_) => repaint.job = Some((wear, Mutex::new(painted))),
        Err(error) => warn!("garage repaint: {error}"),
    }
}

/// The bytes of each level, from the largest.
fn levels(size: Extent3d, block: (u32, u32), bytes: u32) -> impl Iterator<Item = (u32, Extent3d, u32, u32)> {
    let across = |texels: u32, block: u32| texels.div_ceil(block);
    (0..size.max_mips(wgpu::TextureDimension::D2)).map(move |level| {
        let size = Extent3d { width: (size.width >> level).max(1), height: (size.height >> level).max(1), depth_or_array_layers: 1 };
        (level, size, across(size.width, block.0) * bytes, across(size.height, block.1))
    })
}

fn deliver(deliveries: Res<Deliveries>, images: Res<RenderAssets<GpuImage>>, queue: Res<RenderQueue>) {
    let Ok(mut waiting) = deliveries.0.lock() else { return };
    for fresh in waiting.drain(..) {
        let Some(image) = images.get(fresh.image) else { continue };
        let format = image.texture_descriptor.format;
        let Some(bytes) = format.block_copy_size(None) else { continue };
        let block = format.block_dimensions();
        let mut from = 0;
        for (level, size, row, rows) in levels(fresh.size, block, bytes).take(image.texture_descriptor.mip_level_count as usize) {
            let length = (row * rows) as usize;
            let Some(texels) = fresh.texels.get(from..from + length) else { break };
            from += length;
            let mut target = image.texture.as_image_copy();
            target.mip_level = level;
            // A copy covers whole blocks, also of a level smaller than one.
            let size = Extent3d {
                width: size.width.next_multiple_of(block.0),
                height: size.height.next_multiple_of(block.1),
                ..size
            };
            let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(rows) };
            queue.write_texture(target, texels, layout, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_delivered_level_by_level() {
        let size = Extent3d { width: 16, height: 8, depth_or_array_layers: 1 };
        let plain: Vec<_> = levels(size, (1, 1), 4).map(|(level, size, row, rows)| (level, size.width, size.height, row * rows)).collect();
        assert_eq!(plain, [(0, 16, 8, 512), (1, 8, 4, 128), (2, 4, 2, 32), (3, 2, 1, 8), (4, 1, 1, 4)]);
        let blocks: Vec<_> = levels(size, (4, 4), 8).map(|(_, _, row, rows)| row * rows).collect();
        assert_eq!(blocks, [64, 16, 8, 8, 8]);
    }
}
