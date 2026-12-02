//! DRIG patch (F1111 step 5): a persistent wgpu pipeline cache
//! (third_party/README.md, docs/PIPELINE_WARMUP.md 2.4).
//!
//! Bevy 0.19.1 creates every pipeline with `cache: None`. When the app has set
//! a cache folder ([`drig_set_pipeline_cache_dir`]) and the device has
//! `Features::PIPELINE_CACHE` (wgpu 29: Vulkan only; Metal's is a no-op and
//! DX12 and GLES have none), one process-wide `wgpu::PipelineCache` is created
//! from the previous run's file and passed to every render and compute
//! pipeline. Its data is written back on a background thread once no pipeline
//! has finished for [`SAVE_QUIET_SECS`].
//!
//! The file `<dir>/<wgpu::util::pipeline_cache_key>.bin` is [`MAGIC`], the
//! payload length (u64 LE), the payload's FNV-1a 64 hash (u64 LE), the adapter
//! fingerprint's length (u32 LE) and the fingerprint (backend, vendor, device,
//! driver, driver info, name), then the payload of `PipelineCache::get_data`
//! (wgpu adds its own header with the driver's cache UUID). A wrong magic,
//! length, hash or fingerprint discards the file. wgpu then checks its own
//! header and, with `fallback: true`, starts empty when the data is outdated or
//! corrupt; a validation error on creation (a device mismatch) also starts
//! empty. Writes go to a temporary file renamed over the old one, so a crash
//! mid-write leaves the previous file.
#![allow(
    clippy::print_stdout,
    reason = "DRIG's trace tools read the `pipeline_cache` lines from stdout"
)]

use crate::renderer::{RenderAdapter, RenderDevice};
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::Instant,
};

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Sets the folder of the persistent pipeline cache. Call once before the
/// renderer starts; without it no cache is used.
pub fn drig_set_pipeline_cache_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

static STATUS: Mutex<Option<&'static str>> = Mutex::new(None);
static SAVES: AtomicU32 = AtomicU32::new(0);

/// The status of the last cache opened in this process (`loaded`, `missing`,
/// `unsupported`, `bad_hash`, ...), `None` before any; for tests.
pub fn drig_pipeline_cache_status() -> Option<&'static str> {
    *STATUS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Cache files written by this process so far; for tests.
pub fn drig_pipeline_cache_saves() -> u32 {
    SAVES.load(Ordering::Acquire)
}

fn set_status(status: &'static str) {
    *STATUS.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(status);
}

const MAGIC: &[u8; 8] = b"DRIGPC01";
/// Seconds without a newly finished pipeline before the cache is saved, so a
/// loading burst is written once.
const SAVE_QUIET_SECS: f32 = 2.0;

fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn fingerprint(info: &wgpu::AdapterInfo) -> Vec<u8> {
    format!(
        "{:?}|{}|{}|{}|{}|{}",
        info.backend, info.vendor, info.device, info.driver, info.driver_info, info.name
    )
    .into_bytes()
}

fn encode(fingerprint: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(28 + fingerprint.len() + payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&fnv1a(payload).to_le_bytes());
    out.extend_from_slice(&(fingerprint.len() as u32).to_le_bytes());
    out.extend_from_slice(fingerprint);
    out.extend_from_slice(payload);
    out
}

/// The payload of a cache file, or why it is not usable.
fn decode<'a>(file: &'a [u8], fingerprint: &[u8]) -> Result<&'a [u8], &'static str> {
    let rest = file.strip_prefix(MAGIC.as_slice()).ok_or("bad_magic")?;
    let u64_at = |at: usize| -> Option<u64> {
        Some(u64::from_le_bytes(rest.get(at..at + 8)?.try_into().ok()?))
    };
    let (len, hash) = (u64_at(0).ok_or("truncated")?, u64_at(8).ok_or("truncated")?);
    let fp_len = u32::from_le_bytes(rest.get(16..20).ok_or("truncated")?.try_into().unwrap()) as usize;
    let fp = rest.get(20..20 + fp_len).ok_or("truncated")?;
    if fp != fingerprint {
        return Err("other_adapter");
    }
    let payload = &rest[20 + fp_len..];
    if payload.len() as u64 != len {
        return Err("bad_length");
    }
    if fnv1a(payload) != hash {
        return Err("bad_hash");
    }
    Ok(payload)
}

/// The process-wide cache and its file.
pub(crate) struct DiskCache {
    pub(crate) cache: Arc<wgpu::PipelineCache>,
    path: PathBuf,
    fingerprint: Arc<Vec<u8>>,
    /// Pipelines finished since the last save.
    pending: u32,
    last_finished: Option<Instant>,
    saving: Arc<AtomicBool>,
}

impl DiskCache {
    /// Opens the cache when a folder is set and the device supports it;
    /// prints one `pipeline_cache` line either way.
    pub(crate) fn open(device: &RenderDevice, adapter: &RenderAdapter) -> Option<Self> {
        let dir = DIR.get()?;
        let info = adapter.get_info();
        let key = wgpu::util::pipeline_cache_key(&info)
            .filter(|_| device.features().contains(wgpu::Features::PIPELINE_CACHE));
        let Some(key) = key else {
            println!("pipeline_cache status=unsupported backend={:?}", info.backend);
            set_status("unsupported");
            return None;
        };
        let path = dir.join(format!("{key}.bin"));
        let fingerprint = fingerprint(&info);
        let started = Instant::now();
        let file = std::fs::read(&path);
        let (data, mut status) = match &file {
            Ok(file) => match decode(file, &fingerprint) {
                Ok(payload) => (Some(payload), "loaded"),
                Err(why) => (None, why),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, "missing"),
            Err(_) => (None, "unreadable"),
        };
        let wgpu_device = device.wgpu_device();
        let create = |data: Option<&[u8]>| {
            let scope = wgpu_device.push_error_scope(wgpu::ErrorFilter::Validation);
            // SAFETY: the data is the payload of `get_data` from an earlier
            // cache, checked by length, hash and adapter fingerprint above;
            // wgpu checks its own header (version, adapter, driver cache UUID)
            // and falls back to an empty cache when it is outdated or corrupt.
            let cache = unsafe {
                wgpu_device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                    label: Some("drig_pipeline_cache"),
                    data,
                    fallback: true,
                })
            };
            (cache, bevy_tasks::block_on(scope.pop()))
        };
        let (mut cache, error) = create(data);
        let loaded_kb = data.map_or(0, <[u8]>::len) / 1024;
        if error.is_some() {
            status = "rejected";
            cache = create(None).0;
        }
        set_status(status);
        println!(
            "pipeline_cache status={status} kb={} ms={:.1} path={}",
            if status == "loaded" { loaded_kb } else { 0 },
            started.elapsed().as_secs_f64() * 1000.0,
            path.display()
        );
        Some(Self {
            cache: Arc::new(cache),
            path,
            fingerprint: Arc::new(fingerprint),
            pending: 0,
            last_finished: None,
            saving: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Once per pipeline-queue pass with the pipelines that finished in it:
    /// saves on a background thread once a burst has gone quiet.
    pub(crate) fn frame(&mut self, finished: u32) {
        if finished > 0 {
            self.pending += finished;
            self.last_finished = Some(Instant::now());
        }
        if self.pending == 0
            || self.saving.load(Ordering::Acquire)
            || self
                .last_finished
                .is_some_and(|t| t.elapsed().as_secs_f32() < SAVE_QUIET_SECS)
        {
            return;
        }
        let pipelines = core::mem::take(&mut self.pending);
        self.saving.store(true, Ordering::Release);
        let (cache, path, fingerprint, saving) = (
            self.cache.clone(),
            self.path.clone(),
            self.fingerprint.clone(),
            self.saving.clone(),
        );
        let spawned = std::thread::Builder::new()
            .name("drig_pipeline_cache".into())
            .spawn(move || {
                let started = Instant::now();
                let result = cache
                    .get_data()
                    .ok_or("no_data")
                    .and_then(|payload| save(&path, &encode(&fingerprint, &payload)).map(|()| payload.len()));
                match result {
                    Ok(len) => {
                        SAVES.fetch_add(1, Ordering::AcqRel);
                        println!(
                            "pipeline_cache saved kb={} pipelines={pipelines} ms={:.1}",
                            len / 1024,
                            started.elapsed().as_secs_f64() * 1000.0
                        );
                    }
                    Err(why) => println!("pipeline_cache save_failed reason={why}"),
                }
                saving.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            self.saving.store(false, Ordering::Release);
        }
    }
}

/// Writes `bytes` to a temporary file beside `path`, then renames it over
/// `path`.
fn save(path: &Path, bytes: &[u8]) -> Result<(), &'static str> {
    let dir = path.parent().ok_or("no_dir")?;
    std::fs::create_dir_all(dir).map_err(|_| "create_dir")?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|_| "write")?;
    std::fs::rename(&tmp, path).map_err(|_| "rename")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cache_file_round_trips_and_rejects_damage() {
        let (fp, payload) = (b"Vulkan|1|2|drv|1.0|GPU".as_slice(), b"wgpu payload".as_slice());
        let file = encode(fp, payload);
        assert_eq!(decode(&file, fp), Ok(payload));
        assert_eq!(decode(&file, b"Vulkan|1|3|drv|1.0|GPU"), Err("other_adapter"));
        assert_eq!(decode(&file[..file.len() - 1], fp), Err("bad_length"));
        let mut flipped = file.clone();
        *flipped.last_mut().unwrap() ^= 1;
        assert_eq!(decode(&flipped, fp), Err("bad_hash"));
        assert_eq!(decode(&file[..12], fp), Err("truncated"));
        assert_eq!(decode(b"something else", fp), Err("bad_magic"));
    }
}
