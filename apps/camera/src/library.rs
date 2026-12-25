//! The last photo in ~/Pictures/Camera and its square thumbnail, cached in ~/.cache/larks-camera/thumbnails and made on a
//! thread of its own so the window never waits for a JPEG.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::RenderImage;
use image::{Frame, RgbImage, RgbaImage};

/// Side of a thumbnail, px: a third of the Ace 3's width.
const THUMBNAIL: u32 = 420;
const THUMBNAIL_QUALITY: u8 = 85;

pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Pictures/Camera"))
}

/// The last photo taken: their names are their date and time.
pub fn newest() -> Option<PathBuf> {
    std::fs::read_dir(folder()?)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jpg"))
        .max()
}

fn thumbnail_path(photo: &Path) -> Option<PathBuf> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(cache.join("larks-camera/thumbnails").join(photo.file_name()?))
}

/// `path` as a file address, for whichever app opens it.
pub fn address(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut address = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            address.push(byte.into());
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
}

/// Makes the thumbnails asked for until the window goes away.
pub fn run(requests: async_channel::Receiver<PathBuf>, loaded: async_channel::Sender<(PathBuf, Arc<RenderImage>)>) {
    while let Ok(photo) = requests.recv_blocking() {
        let Some(image) = thumbnail(&photo) else {
            eprintln!("camera: cannot show {}", photo.display());
            continue;
        };
        if loaded.send_blocking((photo, image)).is_err() {
            return;
        }
    }
}

/// The middle square of `photo`, from the cache when it is as new as the
/// photo.
fn thumbnail(photo: &Path) -> Option<Arc<RenderImage>> {
    let cached = thumbnail_path(photo);
    let modified = |path: &Path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
    if let Some(cached) = &cached
        && modified(cached) >= modified(photo)
        && let Ok(image) = image::open(cached)
    {
        return Some(render(&image.into_rgb8()));
    }
    let rgb = image::open(photo).ok()?.into_rgb8();
    let (width, height) = rgb.dimensions();
    let side = width.min(height);
    let square = image::imageops::crop_imm(&rgb, (width - side) / 2, (height - side) / 2, side, side).to_image();
    let small = image::imageops::thumbnail(&square, THUMBNAIL, THUMBNAIL);
    if let Some(cached) = cached {
        let saved = cached
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .map(|()| forget_others(&cached))
            .and_then(|()| std::fs::File::create(&cached))
            .and_then(|file| {
                image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), THUMBNAIL_QUALITY)
                    .encode_image(&small)
                    .map_err(std::io::Error::other)
            });
        if let Err(error) = saved {
            eprintln!("camera: caching the thumbnail of {}: {error}", photo.display());
        }
    }
    Some(render(&small))
}

/// Only the last photo's thumbnail is of use.
fn forget_others(cached: &Path) {
    let others = cached.parent().and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    for other in others.filter(|other| other.path() != cached) {
        let _ = std::fs::remove_file(other.path());
    }
}

/// GPUI takes BGRA.
fn render(rgb: &RgbImage) -> Arc<RenderImage> {
    let (width, height) = rgb.dimensions();
    let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
    for pixel in rgb.pixels() {
        let [r, g, b] = pixel.0;
        bgra.extend_from_slice(&[b, g, r, 255]);
    }
    Arc::new(RenderImage::new([Frame::new(
        RgbaImage::from_raw(width, height, bgra).expect("image size"),
    )]))
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses() {
        let address = |path: &str| super::address(std::path::Path::new(path));
        assert_eq!(address("/home/a b/IMG_1.jpg"), "file:///home/a%20b/IMG_1.jpg");
        assert_eq!(address("/ñ%"), "file:///%C3%B1%25");
    }
}
