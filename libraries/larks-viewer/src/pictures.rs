//! Thumbnails and whole pictures, made on threads of their own and kept in
//! ~/.cache/larks-files, which the apps share, so a folder never waits for its photos.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use gpui::RenderImage;
use image::{DynamicImage, Frame, ImageDecoder, ImageReader, Limits, RgbaImage};

use crate::entries::{Entry, Kind};
use crate::places::home;
use crate::player::{HARDWARE, TRIES};

/// Side of a thumbnail and longest side of a picture on the whole screen, px.
const THUMBNAIL: u32 = 320;
const SCREEN: u32 = 2688;
const COVER: u32 = 1080;

/// Whether a picture can be made of `entry`.
pub fn pictured(entry: &Entry) -> bool {
    matches!(entry.kind, Kind::Image | Kind::Video) && entry.size > 0
}

fn cache() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"))
        .join("larks-files")
}

/// A name of its own for `entry` as it is now: changed, it gets another.
fn key(entry: &Entry) -> String {
    let mut hasher = DefaultHasher::new();
    (&entry.path, entry.size, entry.modified).hash(&mut hasher);
    format!("{:016x}-square.png", hasher.finish())
}

fn decode(path: &Path) -> Option<DynamicImage> {
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(800 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turned) = turned {
        image.apply_orientation(turned);
    }
    Some(image)
}

/// A frame of `path` as ffmpeg sees it, `longest` px at most: videos, and
/// pictures of kinds that are not read here.
fn frame(path: &Path, second: &str, longest: u32) -> Option<DynamicImage> {
    frame_by("ffmpeg", "png", path, second, longest)
}

/// The first picture of a video, by the phone's own decoder.
fn frame_by_hardware(path: &Path, longest: u32) -> Option<DynamicImage> {
    if !Path::new(HARDWARE).exists() {
        return None;
    }
    (0..TRIES).find_map(|_| frame_by(HARDWARE, "ppm", path, "0", longest))
}

fn frame_by(program: &str, codec: &str, path: &Path, second: &str, longest: u32) -> Option<DynamicImage> {
    // Going to the very start would pass over a song's cover.
    let from = if second == "0" { &[][..] } else { &["-ss", second][..] };
    let output = Command::new(program)
        .args(["-v", "error"])
        // FFmpeg's own is what failed; HEVC is all this one is needed for.
        .args(if program == HARDWARE { &["-c:v", "hevc_v4l2m2m"][..] } else { &[] })
        .args(from)
        .arg("-i")
        .arg(path)
        .args(["-frames:v", "1", "-an", "-vf"])
        .arg(format!(
            "scale='min({longest},iw)':'min({longest},ih)':force_original_aspect_ratio=decrease"
        ))
        .args(["-f", "image2pipe", "-c:v", codec, "-"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    image::load_from_memory(&output.stdout).ok()
}

fn shrink(image: DynamicImage, longest: u32) -> RgbaImage {
    if image.width().max(image.height()) > longest {
        image.thumbnail(longest, longest).into_rgba8()
    } else {
        image.into_rgba8()
    }
}

/// GPUI takes blue first.
pub fn render(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(image)]))
}

pub fn thumbnail(entry: &Entry) -> Option<Arc<RenderImage>> {
    let kept = cache().join(key(entry));
    if let Ok(image) = image::open(&kept) {
        return Some(render(image.into_rgba8()));
    }
    let image = match entry.kind {
        Kind::Video => frame(&entry.path, "1", 2 * THUMBNAIL)
            .or_else(|| frame(&entry.path, "0", 2 * THUMBNAIL))
            // Those the processor has no decoder for.
            .or_else(|| frame_by_hardware(&entry.path, 2 * THUMBNAIL)),
        _ => decode(&entry.path).or_else(|| frame(&entry.path, "0", 2 * THUMBNAIL)),
    }?;
    // The middle square: every place it is drawn in is one.
    let side = image.width().min(image.height());
    let image = image.crop_imm((image.width() - side) / 2, (image.height() - side) / 2, side, side);
    let small = shrink(image, THUMBNAIL);
    // Whole or not at all, for whoever reads it next.
    let part = kept.with_extension(format!("{:?}", std::thread::current().id()));
    let _ = fs::create_dir_all(cache());
    if small.save_with_format(&part, image::ImageFormat::Png).is_ok() {
        let _ = fs::rename(&part, &kept);
    }
    Some(render(small))
}

/// The cover in a song, and the file it is kept in for others to show.
pub fn cover(entry: &Entry) -> Option<(PathBuf, Arc<RenderImage>)> {
    let kept = cache().join(key(entry).replace("-square", "-cover"));
    if let Ok(image) = image::open(&kept) {
        return Some((kept, render(image.into_rgba8())));
    }
    let small = shrink(frame(&entry.path, "0", COVER)?, COVER);
    let part = kept.with_extension(format!("{:?}", std::thread::current().id()));
    fs::create_dir_all(cache()).ok()?;
    small.save_with_format(&part, image::ImageFormat::Png).ok()?;
    fs::rename(&part, &kept).ok()?;
    Some((kept, render(small)))
}

/// `entry` as large as the screen shows it, or `closer` twice that; of a
/// video, its first picture.
pub fn whole(entry: &Entry, closer: bool) -> Option<Arc<RenderImage>> {
    let longest = if closer { 2 * SCREEN } else { SCREEN };
    let path = &entry.path;
    let image = if entry.kind == Kind::Video {
        frame_by("ffmpeg", "ppm", path, "0", longest).or_else(|| frame_by_hardware(path, longest))
    } else {
        decode(path).or_else(|| frame(path, "0", longest))
    }?;
    Some(render(shrink(image, longest)))
}

/// Whether `image`, as `whole` made it, may have lost some of what was there.
pub fn shrunk(image: &RenderImage) -> bool {
    let size = image.size(0);
    size.width.0.max(size.height.0) as u32 == SCREEN
}
