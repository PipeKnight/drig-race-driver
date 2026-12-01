//! Private ETC2 texture cache for GPUs without BC (P8, docs/PLATFORMS_AND_INPUT_RESEARCH.md 7.2).
//! The first load of each BC texture decodes its levels, encodes them as
//! ETC2 RGB8 (or ETC2 RGBA8 with EAC alpha when any texel is not opaque)
//! and appends the KTX2 file to one pack file. Later loads read it from there. Files are a
//! derivative of the user's own installation and stay in
//! `<data dir>/texture-cache` (`local/texture-cache` in the owner's checkout).
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

/// Bump when the encoder output changes, so old cache files are not used.
const ENCODER_VERSION: u32 = 1;

static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);
static ENCODE_NANOS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn dir() -> PathBuf {
    crate::settings::data_dir().join("texture-cache")
}

pub(crate) fn summary() -> String {
    format!(
        "etc2_cache_hits={} etc2_cache_misses={} etc2_encode_ms={:.1}",
        HITS.load(Ordering::Relaxed),
        MISSES.load(Ordering::Relaxed),
        ENCODE_NANOS.load(Ordering::Relaxed) as f64 / 1e6
    )
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// KTX2 bytes of the ETC2 form of one DDS whose BC levels are `bc`.
pub(crate) fn ktx2(
    dds: &[u8],
    bc: &[u8],
    width: u32,
    height: u32,
    levels: u32,
    bc_alpha: bool,
) -> Result<Vec<u8>, String> {
    let key = (fnv1a(dds), dds.len() as u64);
    if let Some(bytes) = with_pack(|pack| pack.get(key)) {
        HITS.fetch_add(1, Ordering::Relaxed);
        return Ok(bytes);
    }
    let start = Instant::now();
    let rgba = crate::texture_upload::decode_levels(bc, width, height, levels, bc_alpha)
        .ok_or("truncated BC levels")?;
    let alpha = rgba.as_chunks::<4>().0.iter().any(|t| t[3] != 255);
    let mut encoded = Vec::with_capacity(levels as usize);
    let mut offset = 0;
    for level in 0..levels {
        let w = (width >> level).max(1) as usize;
        let h = (height >> level).max(1) as usize;
        encoded.push(encode_level(&rgba[offset..offset + w * h * 4], w, h, alpha));
        offset += w * h * 4;
    }
    let bytes = write_ktx2(width, height, &encoded, alpha);
    ENCODE_NANOS.fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
    MISSES.fetch_add(1, Ordering::Relaxed);
    if let Some(Err(error)) = with_pack(|pack| Some(pack.put(key, &bytes))) {
        bevy::log::warn!("texture cache {}: {error}", dir().display());
    }
    Ok(bytes)
}

/// The cache's one pack file, opened on first use; None when the folder
/// cannot be created (the texture is then encoded on every load).
fn with_pack<T>(f: impl FnOnce(&mut Pack) -> Option<T>) -> Option<T> {
    static PACK: Mutex<Option<Option<Pack>>> = Mutex::new(None);
    let mut pack = PACK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let pack = pack.get_or_insert_with(|| match Pack::open(&dir()) {
        Ok(pack) => Some(pack),
        Err(error) => {
            bevy::log::warn!("texture cache {}: {error}", dir().display());
            None
        }
    });
    f(pack.as_mut()?)
}

/// All cached textures in one append-only file, `etc2-v<version>.pack`
/// (backlog row 130: few files per install, so deleting the data folder is
/// quick). Each record is a 24-byte header (`DRT1`, the FNV-1a hash and the
/// length of the source DDS, the KTX2 length, all little-endian) and the KTX2 bytes. A
/// record cut short by a crash is dropped when the pack opens. Earlier builds
/// wrote one `<hash>-<len>-v1.ktx2` file per texture; the first open
/// moves those into the pack and deletes them, with any other version's files.
struct Pack {
    path: PathBuf,
    index: HashMap<(u64, u64), (u64, u32)>,
}

const RECORD: [u8; 4] = *b"DRT1";
const HEADER: u64 = 24;

impl Pack {
    fn open(dir: &Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("etc2-v{ENCODER_VERSION}.pack"));
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path)?;
        let len = file.metadata()?.len();
        let mut index = HashMap::new();
        let mut at = 0;
        let mut header = [0u8; HEADER as usize];
        while at + HEADER <= len {
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut header)?;
            let size = u32::from_le_bytes(header[20..24].try_into().unwrap());
            if header[..4] != RECORD || at + HEADER + u64::from(size) > len {
                break;
            }
            let hash = u64::from_le_bytes(header[4..12].try_into().unwrap());
            let source = u64::from_le_bytes(header[12..20].try_into().unwrap());
            index.entry((hash, source)).or_insert((at + HEADER, size));
            at += HEADER + u64::from(size);
        }
        if at < len {
            println!("texture_cache pack={} dropped_tail_bytes={}", path.display(), len - at);
            file.set_len(at)?;
        }
        let mut pack = Self { path, index };
        pack.tidy(dir);
        Ok(pack)
    }

    /// Moves the old one-file-per-texture cache into the pack and deletes
    /// what this version cannot use.
    fn tidy(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let (mut moved, mut removed) = (0, 0);
        let current = format!("-v{ENCODER_VERSION}.ktx2");
        for entry in entries.flatten() {
            let path = entry.path();
            if path == self.path {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let old_file = name
                .strip_suffix(&current)
                .and_then(|stem| stem.split_once('-'))
                .and_then(|(hash, len)| Some((u64::from_str_radix(hash, 16).ok()?, len.parse().ok()?)));
            if let Some(key) = old_file
                && let Ok(bytes) = std::fs::read(&path)
                && self.put(key, &bytes).is_ok()
            {
                moved += 1;
            }
            let stale = old_file.is_some()
                || name.ends_with(".ktx2")
                || name.ends_with(".tmp")
                || (name.starts_with("etc2-v") && name.ends_with(".pack"));
            if stale && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        if moved + removed > 0 {
            println!("texture_cache pack={} moved={moved} removed={removed}", self.path.display());
        }
    }

    fn get(&self, key: (u64, u64)) -> Option<Vec<u8>> {
        let &(at, size) = self.index.get(&key)?;
        let mut file = File::open(&self.path).ok()?;
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut bytes = vec![0; size as usize];
        file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    }

    /// Appends one record in a single write, at the file's current end.
    fn put(&mut self, key: (u64, u64), bytes: &[u8]) -> std::io::Result<()> {
        if self.index.contains_key(&key) {
            return Ok(());
        }
        let size = u32::try_from(bytes.len()).map_err(std::io::Error::other)?;
        let mut record = Vec::with_capacity(HEADER as usize + bytes.len());
        record.extend_from_slice(&RECORD);
        record.extend_from_slice(&key.0.to_le_bytes());
        record.extend_from_slice(&key.1.to_le_bytes());
        record.extend_from_slice(&size.to_le_bytes());
        record.extend_from_slice(bytes);
        let mut file = OpenOptions::new().write(true).open(&self.path)?;
        let at = file.seek(SeekFrom::End(0))?;
        file.write_all(&record)?;
        self.index.insert(key, (at + HEADER, size));
        Ok(())
    }
}

/// One level, block rows split over the available threads.
fn encode_level(rgba: &[u8], width: usize, height: usize, alpha: bool) -> Vec<u8> {
    let rows = height.div_ceil(4);
    let row_bytes = width.div_ceil(4) * grid_formats::etc2::block_bytes(alpha);
    let mut out = vec![0; rows * row_bytes];
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(rows);
    let per = rows.div_ceil(threads.max(1));
    if threads <= 1 || rows * width < 4096 {
        grid_formats::etc2::encode_level_rows(rgba, width, height, alpha, 0..rows, &mut out);
        return out;
    }
    std::thread::scope(|scope| {
        for (i, chunk) in out.chunks_mut(per * row_bytes).enumerate() {
            let first = i * per;
            let count = chunk.len() / row_bytes;
            scope.spawn(move || {
                grid_formats::etc2::encode_level_rows(
                    rgba,
                    width,
                    height,
                    alpha,
                    first..first + count,
                    chunk,
                );
            });
        }
    });
    out
}

/// KTX2 container (no supercompression) for sRGB ETC2 levels, level 0 first.
pub(crate) fn write_ktx2(width: u32, height: u32, levels: &[Vec<u8>], alpha: bool) -> Vec<u8> {
    // VK_FORMAT_ETC2_R8G8B8_SRGB_BLOCK / VK_FORMAT_ETC2_R8G8B8A8_SRGB_BLOCK.
    let vk_format: u32 = if alpha { 152 } else { 148 };
    let block = grid_formats::etc2::block_bytes(alpha) as u32;
    let samples: &[(u16, u8)] = if alpha {
        &[(0, 15), (64, 2)]
    } else {
        &[(0, 2)]
    };
    let mut dfd = Vec::new();
    let block_size = 24 + 16 * samples.len() as u32;
    dfd.extend((4 + block_size).to_le_bytes());
    dfd.extend(0u32.to_le_bytes()); // vendor 0 (Khronos), basic descriptor type 0
    dfd.extend(2u16.to_le_bytes()); // version 1.3
    dfd.extend((block_size as u16).to_le_bytes());
    // KHR_DF_MODEL_ETC2, BT709 primaries, sRGB transfer, straight alpha.
    dfd.extend([161, 1, 2, 0]);
    dfd.extend([3, 3, 0, 0]); // 4x4x1x1 texel block
    dfd.extend([block as u8, 0, 0, 0, 0, 0, 0, 0]);
    for &(offset, channel) in samples {
        dfd.extend(offset.to_le_bytes());
        dfd.extend([63, channel, 0, 0, 0, 0]);
        dfd.extend(0u32.to_le_bytes());
        dfd.extend(u32::MAX.to_le_bytes());
    }
    let count = levels.len();
    let dfd_offset = 80 + 24 * count;
    let mut out = Vec::new();
    out.extend([
        0xAB, b'K', b'T', b'X', b' ', b'2', b'0', 0xBB, b'\r', b'\n', 0x1A, b'\n',
    ]);
    for value in [vk_format, 1, width, height, 0, 0, 1, count as u32, 0] {
        out.extend(value.to_le_bytes());
    }
    out.extend((dfd_offset as u32).to_le_bytes());
    out.extend((dfd.len() as u32).to_le_bytes());
    out.extend([0u8; 8]); // no key/value data
    out.extend([0u8; 16]); // no supercompression global data
    // Level data from the smallest level up, each 8- or 16-byte aligned.
    let mut at = dfd_offset + dfd.len();
    let mut placed = vec![0usize; count];
    for level in (0..count).rev() {
        at = at.next_multiple_of(block as usize);
        placed[level] = at;
        at += levels[level].len();
    }
    for (level, data) in levels.iter().enumerate() {
        for value in [placed[level], data.len(), data.len()] {
            out.extend((value as u64).to_le_bytes());
        }
    }
    out.extend(&dfd);
    for level in (0..count).rev() {
        out.resize(placed[level], 0);
        out.extend(&levels[level]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        asset::RenderAssetUsages,
        image::{CompressedImageFormats, Image, ImageSampler, ImageType},
        render::render_resource::TextureFormat,
    };

    #[test]
    fn bevy_reads_the_ktx2_container() {
        for alpha in [false, true] {
            let size = grid_formats::etc2::block_bytes(alpha);
            // 8x4 with four levels: 2, 1, 1 and 1 blocks.
            let levels = vec![
                vec![1u8; 2 * size],
                vec![2; size],
                vec![3; size],
                vec![4; size],
            ];
            let bytes = write_ktx2(8, 4, &levels, alpha);
            let image = Image::from_buffer(
                &bytes,
                ImageType::Extension("ktx2"),
                CompressedImageFormats::ETC2,
                true,
                ImageSampler::Default,
                RenderAssetUsages::RENDER_WORLD,
            )
            .unwrap();
            assert_eq!(
                image.texture_descriptor.format,
                if alpha {
                    TextureFormat::Etc2Rgba8UnormSrgb
                } else {
                    TextureFormat::Etc2Rgb8UnormSrgb
                }
            );
            assert_eq!(image.texture_descriptor.mip_level_count, 4);
            assert_eq!(image.texture_descriptor.size.width, 8);
            let data = image.data.unwrap();
            let expected: Vec<u8> = levels.concat();
            assert_eq!(data, expected);
        }
    }

    /// One pack holds every texture, survives a reopen, drops a cut record
    /// and takes over the old per-texture files.
    #[test]
    fn pack_stores_reopens_and_migrates() {
        let dir = std::env::temp_dir().join(format!("drig-texture-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("00000000000000ab-77-v{ENCODER_VERSION}.ktx2")), b"old file").unwrap();
        std::fs::write(dir.join("00000000000000cd-5-v0.ktx2"), b"other version").unwrap();
        std::fs::write(dir.join("x.12-3.tmp"), b"temp").unwrap();
        let mut pack = Pack::open(&dir).unwrap();
        assert_eq!(pack.get((0xab, 77)).as_deref(), Some(&b"old file"[..]));
        pack.put((1, 2), b"first").unwrap();
        pack.put((3, 4), b"second").unwrap();
        pack.put((1, 2), b"ignored").unwrap();
        assert_eq!(pack.get((1, 2)).as_deref(), Some(&b"first"[..]));
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, [std::ffi::OsString::from(format!("etc2-v{ENCODER_VERSION}.pack"))]);
        // A crash in the middle of a record: the reopen keeps the whole ones.
        let path = pack.path.clone();
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"DRT1 cut").unwrap();
        drop(file);
        let good = std::fs::metadata(&path).unwrap().len() - 8;
        let pack = Pack::open(&dir).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), good);
        assert_eq!(pack.get((3, 4)).as_deref(), Some(&b"second"[..]));
        assert_eq!(pack.get((0xab, 77)).as_deref(), Some(&b"old file"[..]));
        assert_eq!(pack.index.len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn encoding_splits_rows_across_threads_identically() {
        let (w, h) = (64, 128);
        let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
        let mut single = vec![0; (h / 4) * (w / 4) * 8];
        grid_formats::etc2::encode_level_rows(&rgba, w, h, false, 0..h / 4, &mut single);
        assert_eq!(encode_level(&rgba, w, h, false), single);
    }

    /// Base-level ETC2 quality against the decoded BC source, per texture,
    /// for the Lacetti, one livery and the Donington track and objects.
    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn etc2_quality_on_installed_textures() {
        use grid_formats::texture::Format;
        let root = PathBuf::from(std::env::var("GRID_GAME_ROOT").unwrap());
        let psnr = |se: f64, n: f64| 10.0 * (255.0f64.powi(2) * n / se.max(1e-9)).log10();
        let (mut total_se, mut total_n, mut worst, mut count) =
            (0f64, 0f64, (f64::MAX, String::new()), 0);
        let mut encode_seconds = 0.0;
        for file in [
            "cars/lac/lac_gen_high.pssg",
            "cars/lac/livery_00/textures_high/lac_tex_high_00.pssg",
            "tracks/europe/donington/tracksplit.pssg",
            "tracks/europe/donington/objectstextures.pssg",
        ] {
            let bytes = grid_formats::game_fs::read(root.join(file)).unwrap();
            let tree = grid_formats::pssg::read_tree(&bytes).unwrap();
            for t in grid_formats::texture::read_textures(&tree).unwrap() {
                if t.format == Format::Bgra8 {
                    continue;
                }
                let (w, h) = (t.width as usize, t.height as usize);
                let rgba =
                    crate::texture_upload::decode_format_levels(t.base_blocks, t.width, t.height, 1, t.format).unwrap();
                let alpha = rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255);
                let start = Instant::now();
                let mut blocks =
                    vec![0; w.div_ceil(4) * h.div_ceil(4) * grid_formats::etc2::block_bytes(alpha)];
                grid_formats::etc2::encode_level_rows(
                    &rgba,
                    w,
                    h,
                    alpha,
                    0..h.div_ceil(4),
                    &mut blocks,
                );
                encode_seconds += start.elapsed().as_secs_f64();
                let back = grid_formats::etc2::decode_level(&blocks, w, h, alpha);
                let channels = if alpha { 4 } else { 3 };
                let se: f64 = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(back.as_chunks::<4>().0)
                    .map(|(a, b)| {
                        (0..channels)
                            .map(|c| (f64::from(a[c]) - f64::from(b[c])).powi(2))
                            .sum::<f64>()
                    })
                    .sum();
                let n = (w * h * channels) as f64;
                let value = psnr(se, n);
                let name = format!("{file}#{}", String::from_utf8_lossy(t.id));
                println!("etc2 psnr {value:6.2} dB {w}x{h} alpha={alpha} {name}");
                if value < worst.0 {
                    worst = (value, name);
                }
                total_se += se;
                total_n += n;
                count += 1;
            }
        }
        let overall = psnr(total_se, total_n);
        println!("etc2 base-level encode, single-threaded: {encode_seconds:.2} s");
        println!(
            "etc2 textures={count} overall_psnr={overall:.2} worst={:.2} {}",
            worst.0, worst.1
        );
        assert!(count > 100);
        assert!(overall > 35.0 && worst.0 > 25.0);
    }
}
