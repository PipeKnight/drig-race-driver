//! Encoded views for fixed-light scenery. The source handles belong to
//! the scene, after device selection, texture overrides and mip reduction.
use crate::{texture_upload, track_surface::TrackFilter};
use bevy::prelude::*;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
pub(super) struct Pair {
    diffuse: Option<Map>,
    specular: Option<Map>,
}

struct Map {
    key: String,
    filter: Option<TrackFilter>,
}

impl Pair {
    pub(super) fn set(&mut self, slot: &[u8], bank: &[u8], texture: &[u8]) {
        let dest = match slot {
            b"TDiffuseAlphaMap" => &mut self.diffuse,
            b"TSpecularMap" => &mut self.specular,
            _ => return,
        };
        if let (Ok(bank), Ok(texture)) = (std::str::from_utf8(bank), std::str::from_utf8(texture)) {
            *dest = Some(Map { key: format!("{bank}#{texture}"), filter: None });
        }
    }

    pub(super) fn external(&self) -> bool {
        [&self.diffuse, &self.specular].into_iter().flatten()
            .any(|map| !map.key.starts_with("objectstextures.pssg#"))
    }

    pub(super) fn resolve(&mut self, bank: &str, filters: &BTreeMap<&[u8], TrackFilter>) {
        for map in [&mut self.diffuse, &mut self.specular].into_iter().flatten() {
            if let Some((owner, id)) = map.key.split_once('#')
                && owner == bank
            {
                map.filter = filters.get(id.as_bytes()).copied();
            }
        }
    }

    pub(super) fn bind(
        &self,
        textures: &BTreeMap<String, Handle<Image>>,
        views: &mut Views,
        images: &mut Assets<Image>,
    ) -> Option<[Handle<Image>; 2]> {
        let input = |map: &Map| Some((textures.get(&map.key)?, map.filter?, None));
        views.bind(images, [input(self.diffuse.as_ref()?)?, input(self.specular.as_ref()?)?])
    }
}

#[derive(PartialEq, Eq)]
struct Key {
    source: AssetId<Image>,
    filter: TrackFilter,
    prefix: Option<Arc<[u8]>>,
}

/// One cache per scene setup. A repeated handle can need different
/// samplers or a reconstructed mip chain only in the emission slot.
#[derive(Default)]
pub(crate) struct Views(Vec<(Key, Handle<Image>)>);

type Input<'a> = (&'a Handle<Image>, TrackFilter, Option<&'a Arc<[u8]>>);

impl Views {
    pub(crate) fn bind<const N: usize>(
        &mut self,
        images: &mut Assets<Image>,
        inputs: [Input<'_>; N],
    ) -> Option<[Handle<Image>; N]> {
        let mut pending = Vec::new();
        let mut indices = [0; N];
        for ((handle, filter, prefix), index) in inputs.into_iter().zip(&mut indices) {
            let source = images.get(handle)?;
            let key = Key { source: handle.id(), filter, prefix: prefix.cloned() };
            if let Some(i) = self.0.iter().position(|(k, _)| k == &key) {
                *index = i;
            } else if let Some(i) = pending.iter().position(|(k, _)| k == &key) {
                *index = self.0.len() + i;
            } else {
                let mip_chain;
                let input = if let Some(dds) = prefix {
                    mip_chain = texture_upload::image(dds, filter.sampler(), default()).ok()?;
                    &mip_chain
                } else {
                    source
                };
                let mut encoded = texture_upload::encoded_colour_copy(input)?;
                encoded.sampler = filter.sampler();
                *index = self.0.len() + pending.len();
                pending.push((key, encoded));
            }
        }
        // A missing second or third map must not publish the earlier ones.
        self.0.extend(pending.into_iter().map(|(key, image)| (key, images.add(image))));
        Some(indices.map(|i| self.0[i].1.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::image::{ImageAddressMode, ImageSampler};
    use bevy::render::render_resource::TextureFormat;
    use grid_formats::texture::Wrap;

    #[test]
    fn bank_identity_and_complete_pairs_gate_publication() {
        let mut images = Assets::<Image>::default();
        let mut image = Image::default();
        image.texture_descriptor.format = TextureFormat::Bgra8UnormSrgb;
        let first = images.add(image.clone());
        let mut textures = BTreeMap::from([("a#same".into(), first.clone())]);
        let mut views = Views::default();
        let mut pair = Pair::default();
        pair.set(b"TDiffuseAlphaMap", b"a", b"same");
        pair.set(b"TSpecularMap", b"b", b"same");
        let policy = |n| BTreeMap::from([(b"same".as_slice(),
            TrackFilter { anisotropy: n, wrap: [Wrap::Clamp, Wrap::Repeat] })]);
        pair.resolve("a", &policy(4));
        pair.resolve("c", &policy(8));
        assert!(pair.bind(&textures, &mut views, &mut images).is_none());
        pair.resolve("b", &policy(1));
        assert!(pair.bind(&textures, &mut views, &mut images).is_none());
        let mut invalid = image.clone();
        invalid.data = None;
        textures.insert("b#same".into(), images.add(invalid));
        assert!(pair.bind(&textures, &mut views, &mut images).is_none());
        assert!(views.0.is_empty());
        assert_eq!(images.len(), 2);
        image.data.as_mut().unwrap()[0] = 51;
        textures.insert("b#same".into(), images.add(image));
        let bound = pair.bind(&textures, &mut views, &mut images).unwrap();
        assert_ne!(bound[0], bound[1]);
        for ((id, key), filter) in bound.iter().zip(["a#same", "b#same"]).zip([4, 1]) {
            let image = images.get(id).unwrap();
            let source = images.get(&textures[key]).unwrap();
            assert_eq!(image.texture_descriptor.format, TextureFormat::Bgra8Unorm);
            assert!(source.texture_descriptor.format.is_srgb());
            assert_eq!(image.data, source.data);
            let ImageSampler::Descriptor(s) = &image.sampler else { panic!("missing sampler") };
            assert_eq!(s.anisotropy_clamp, filter);
            assert_eq!(s.address_mode_u, ImageAddressMode::ClampToEdge);
            assert_eq!(s.address_mode_v, ImageAddressMode::Repeat);
        }
        // Same pixels, two filters: neither slot may silently inherit the other.
        textures.insert("b#same".into(), first);
        let other = pair.bind(&textures, &mut views, &mut images).unwrap();
        assert_eq!(other[0], bound[0]);
        assert_ne!(other[1], bound[1]);
        assert_ne!(other[0], other[1]);
        pair.resolve("b", &policy(4));
        assert_eq!(pair.bind(&textures, &mut views, &mut images), Some([bound[0].clone(), bound[0].clone()]));
        assert_eq!(images.len(), 6);
    }
}
