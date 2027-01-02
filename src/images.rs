//! Image loading: visible images only, decoded off the UI thread, with a bounded
//! disk cache and a bounded set of textures.

use crate::api::{Api, ImageKind, ImageRef, is_safe_id};
use crate::config;
use egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

const WORKERS: usize = 4;
/// Several screens' worth. Anything older comes back from disk in milliseconds.
const TEXTURE_BUDGET: usize = 48 * 1024 * 1024;
const DISK_BUDGET: u64 = 256 * 1024 * 1024;
pub const MAX_DIMENSION: usize = 4096;
const RETRY_AFTER: Duration = Duration::from_secs(30);
const FADE: f32 = 0.15;

type Key = u64;

struct Job {
    key: Key,
    image: ImageRef,
    width: u32,
}

#[derive(Default)]
struct Queue {
    api: Option<Arc<Api>>,
    /// What the last frame needed but didn't have. Replaced every frame, so
    /// images that were scrolled past are never fetched.
    wanted: Vec<Job>,
    in_flight: HashSet<Key>,
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Loaded {
    texture: TextureHandle,
    bytes: usize,
    last_used: u64,
    since: Instant,
}

enum Slot {
    Loaded(Loaded),
    Failed(Instant),
}

pub struct Images {
    shared: Arc<Shared>,
    results: Receiver<(Key, Option<TextureHandle>)>,
    slots: HashMap<Key, Slot>,
    wanted: Vec<Job>,
    had_wanted: bool,
    bytes: usize,
    frame: u64,
}

impl Images {
    pub fn new(ctx: &egui::Context) -> Self {
        let shared = Arc::new(Shared { queue: Mutex::default(), ready: Condvar::new() });
        let (sender, results) = channel();
        for i in 0..WORKERS {
            let (shared, sender, ctx) = (Arc::clone(&shared), sender.clone(), ctx.clone());
            std::thread::Builder::new()
                .name(format!("image-{i}"))
                .spawn(move || worker(&shared, &sender, &ctx))
                .expect("failed to start a thread");
        }
        // Nobody waits for this, so failing to start it is harmless.
        let _ = std::thread::Builder::new().name("cache-trim".into()).spawn(trim_disk_cache);
        Self { shared, results, slots: HashMap::new(), wanted: Vec::new(), had_wanted: false, bytes: 0, frame: 0 }
    }

    /// Switches accounts, or signs out with `None`. Forgets all textures.
    pub fn set_api(&mut self, api: Option<Arc<Api>>) {
        let mut queue = self.shared.lock();
        queue.api = api;
        queue.wanted.clear();
        drop(queue);
        self.forget();
    }

    /// Forgets all textures. Those in view are loaded again.
    pub fn forget(&mut self) {
        self.slots.clear();
        self.bytes = 0;
    }

    /// Returns the texture with its fade-in opacity, or queues it for loading.
    /// `points` is the width it's drawn at.
    pub fn get(&mut self, ui: &egui::Ui, image: &ImageRef, points: f32) -> Option<(egui::TextureId, egui::Vec2, f32)> {
        // Steps keep small layout changes from causing new downloads.
        let pixels = points * ui.pixels_per_point();
        let width = ((pixels / 80.0).ceil() as u32).clamp(1, 32) * 80;
        let mut hasher = DefaultHasher::new();
        (image, width).hash(&mut hasher);
        let key = hasher.finish();

        match self.slots.get_mut(&key) {
            Some(Slot::Loaded(loaded)) => {
                loaded.last_used = self.frame;
                let age = loaded.since.elapsed().as_secs_f32();
                if age < FADE {
                    ui.ctx().request_repaint();
                }
                return Some((loaded.texture.id(), loaded.texture.resolution_vec2(), (age / FADE).min(1.0)));
            }
            Some(Slot::Failed(at)) if at.elapsed() < RETRY_AFTER => return None,
            _ => {}
        }
        self.wanted.push(Job { key, image: image.clone(), width });
        None
    }

    /// Returns whether new images have arrived.
    pub fn begin_frame(&mut self) -> bool {
        self.frame += 1;
        let mut arrived = false;
        while let Ok((key, texture)) = self.results.try_recv() {
            arrived = true;
            let slot = match texture {
                Some(texture) => {
                    let [w, h] = texture.resolution();
                    let bytes = w * h * 4;
                    self.bytes += bytes;
                    Slot::Loaded(Loaded { texture, bytes, last_used: self.frame, since: Instant::now() })
                }
                None => Slot::Failed(Instant::now()),
            };
            if let Some(Slot::Loaded(old)) = self.slots.insert(key, slot) {
                self.bytes -= old.bytes;
            }
        }
        arrived
    }

    pub fn end_frame(&mut self) {
        if !self.wanted.is_empty() || self.had_wanted {
            self.had_wanted = !self.wanted.is_empty();
            // Workers take jobs from the back; load from the top of the page down.
            self.wanted.reverse();
            let mut queue = self.shared.lock();
            std::mem::swap(&mut queue.wanted, &mut self.wanted);
            drop(queue);
            self.wanted.clear();
            self.shared.ready.notify_all();
        }
        if self.bytes > TEXTURE_BUDGET {
            self.evict(TEXTURE_BUDGET / 4 * 3);
        }
    }

    /// Keeps only what the last page showed, for while a video covers it.
    pub fn shrink(&mut self) {
        self.evict(0);
    }

    /// Drops the least recently used textures until at most `target` bytes are left.
    fn evict(&mut self, target: usize) {
        let mut old: Vec<(u64, Key, usize)> = self
            .slots
            .iter()
            .filter_map(|(key, slot)| match slot {
                Slot::Loaded(l) if l.last_used < self.frame => Some((l.last_used, *key, l.bytes)),
                _ => None,
            })
            .collect();
        old.sort_unstable();
        for (_, key, bytes) in old {
            if self.bytes <= target {
                break;
            }
            self.slots.remove(&key);
            self.bytes -= bytes;
        }
    }
}

fn worker(shared: &Shared, results: &Sender<(Key, Option<TextureHandle>)>, ctx: &egui::Context) {
    loop {
        let (api, job) = {
            let mut queue = shared.lock();
            loop {
                if let Some(api) = queue.api.clone()
                    && let Some(job) = queue.wanted.pop()
                {
                    if queue.in_flight.insert(job.key) {
                        break (api, job);
                    }
                    continue;
                }
                queue = shared.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let texture = load(&api, &job).map(|image| {
            let options = TextureOptions::LINEAR;
            ctx.load_texture(format!("{}-{}", job.image.item_id, job.width), image, options)
        });
        // Results for an account that has since signed out are dropped.
        let mut queue = shared.lock();
        queue.in_flight.remove(&job.key);
        let current = queue.api.as_ref().is_some_and(|now| Arc::ptr_eq(now, &api));
        drop(queue);
        if current {
            if results.send((job.key, texture)).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    }
}

fn load(api: &Api, job: &Job) -> Option<ColorImage> {
    let path = cache_path(&job.image, job.width);
    if let Some(path) = &path
        && let Ok(bytes) = std::fs::read(path)
    {
        if let Some(image) = decode(&bytes) {
            return Some(image);
        }
        let _ = std::fs::remove_file(path);
    }
    let bytes = api.image(&job.image, job.width).ok()?;
    let image = decode(&bytes)?;
    if let Some(path) = &path {
        let _ = config::write_private(path, &bytes);
    }
    Some(image)
}

/// The tag is a content hash, so cached files never go stale. Both parts are
/// checked because they come from the server and become a file name.
fn cache_path(image: &ImageRef, width: u32) -> Option<PathBuf> {
    if !is_safe_id(&image.item_id) || !is_safe_id(&image.tag) {
        return None;
    }
    let kind = match image.kind {
        ImageKind::Primary => 'p',
        ImageKind::Still => 's',
        ImageKind::Backdrop => 'b',
    };
    Some(config::image_cache_dir().join(format!("{}-{kind}{width}-{}.jpg", image.item_id, image.tag)))
}

pub fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGBA)
        .set_max_width(MAX_DIMENSION)
        .set_max_height(MAX_DIMENSION);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().ok()?;
    let info = decoder.info()?;
    let size = [usize::from(info.width), usize::from(info.height)];
    if size[0] == 0 || size[1] == 0 || decoder.output_buffer_size()? != size[0] * size[1] * 4 {
        return None;
    }
    // Decodes straight into the final buffer instead of converting a copy.
    let mut pixels = vec![Color32::BLACK; size[0] * size[1]];
    decoder.decode_into(bytemuck::cast_slice_mut(&mut pixels)).ok()?;
    Some(ColorImage::new(size, pixels))
}

/// Deletes the oldest files once the cache exceeds its budget.
fn trim_disk_cache() {
    let Ok(entries) = std::fs::read_dir(config::image_cache_dir()) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((meta.modified().ok()?, meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= DISK_BUDGET {
        return;
    }
    files.sort_unstable();
    for (_, size, path) in files {
        if total <= DISK_BUDGET / 4 * 3 {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= size;
        }
    }
}

/// Artwork shows what somebody watches, so signing out removes it.
pub fn clear_disk_cache() {
    let _ = std::fs::remove_dir_all(config::image_cache_dir());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_garbage_images() {
        assert!(decode(b"").is_none());
        assert!(decode(b"<html>not an image</html>").is_none());
        assert!(decode(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 16]).is_none());
    }

    #[test]
    fn cache_names_cannot_escape_the_directory() {
        let image = |id: &str, tag: &str| ImageRef { item_id: id.into(), kind: ImageKind::Primary, tag: tag.into() };
        let good = cache_path(&image("abc", "def"), 320).unwrap();
        assert_eq!(good.parent().unwrap(), config::image_cache_dir());
        assert!(cache_path(&image("../../x", "def"), 320).is_none());
        assert!(cache_path(&image("abc", "../x"), 320).is_none());
    }
}
