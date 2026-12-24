//! The pages of a PDF, drawn by poppler's own programs: a broken or hostile
//! file ends one of those, not Files.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use gpui::RenderImage;

use crate::pictures;

/// The longest side a page is drawn at, px.
const LONGEST: u32 = 8000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// It asks for a password.
    Locked,
    Broken,
    /// poppler-utils is not there.
    Missing,
}

/// How large each page is, in points, turned as it is read.
pub fn pages(path: &Path) -> Result<Vec<(f32, f32)>, Fault> {
    let output = Command::new("pdfinfo")
        .args(["-f", "1", "-l", "-1"])
        .arg(path)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| Fault::Missing)?;
    if String::from_utf8_lossy(&output.stderr).contains("Incorrect password") {
        return Err(Fault::Locked);
    }
    let sizes = sizes(&String::from_utf8_lossy(&output.stdout));
    if sizes.is_empty() { Err(Fault::Broken) } else { Ok(sizes) }
}

/// Reads "Page    3 size: 595.28 x 841.89 pts (A4)" and "Page    3 rot:  90".
fn sizes(said: &str) -> Vec<(f32, f32)> {
    let mut sizes = Vec::new();
    for line in said.lines().filter(|line| line.starts_with("Page ")) {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            [_, _, "size:", width, "x", height, ..] => {
                let side = |text: &str| text.parse::<f32>().ok().filter(|side| *side > 0.0);
                sizes.push(side(width).zip(side(height)).unwrap_or((595.0, 842.0)));
            }
            [_, _, "rot:", turned] => {
                if let (Some(size), "90" | "270") = (sizes.last_mut(), turned) {
                    *size = (size.1, size.0);
                }
            }
            _ => {}
        }
    }
    sizes
}

/// Page `index`, `width` px wide.
pub fn page(path: &Path, index: usize, width: u32, size: (f32, f32)) -> Option<Arc<RenderImage>> {
    let height = (width as f32 * size.1 / size.0).max(1.0);
    let width = (width as f32 * (LONGEST as f32 / height).min(1.0)).max(1.0) as u32;
    let number = (index + 1).to_string();
    let output = Command::new("pdftoppm")
        .args(["-f", &number, "-l", &number, "-singlefile", "-scale-to-x", &width.to_string(), "-scale-to-y", "-1"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let image = image::load_from_memory_with_format(&output.stdout, image::ImageFormat::Pnm).ok()?;
    Some(pictures::render(image.into_rgba8()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_sizes_are_read_as_the_pages_are_turned() {
        let said = "Title:  Page 1 size: 3 x 4\nPages:           2\nPage    1 size:  595.28 x 841.89 pts (A4)\n\
                    Page    1 rot:   0\nPage    2 size:  612 x 792 pts (letter)\nPage    2 rot:   90\n";
        assert_eq!(sizes(said), [(595.28, 841.89), (792., 612.)]);
        assert_eq!(sizes("Pages: 0\n"), []);
    }

    /// The smallest PDF with `pages` pages, each 200 by 100 points.
    fn small(pages: usize) -> String {
        let kids: Vec<String> = (0..pages).map(|page| format!("{} 0 R", page + 3)).collect();
        let mut text = format!(
            "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
             2 0 obj<</Type/Pages/Kids[{}]/Count {pages}>>endobj\n",
            kids.join(" ")
        );
        for page in 0..pages {
            text += &format!("{} 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]>>endobj\n", page + 3);
        }
        text + "trailer<</Root 1 0 R>>\n%%EOF\n"
    }

    #[test]
    fn a_page_is_drawn_as_wide_as_asked() {
        let path = std::env::temp_dir().join(format!("larks-files-{}.pdf", std::process::id()));
        std::fs::write(&path, small(3)).unwrap();
        let sizes = pages(&path).unwrap();
        assert_eq!(sizes, [(200., 100.); 3]);
        let size = page(&path, 2, 400, sizes[2]).unwrap().size(0);
        assert_eq!((size.width.0, size.height.0), (400, 200));
        std::fs::write(&path, "no pdf").unwrap();
        assert_eq!(pages(&path), Err(Fault::Broken));
        std::fs::remove_file(path).unwrap();
    }
}
