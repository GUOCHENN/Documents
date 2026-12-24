//! Sheets made of whole pictures: nothing is cropped, stretched or redrawn.
use crate::{Res, photo};
use image::{DynamicImage, ImageEncoder, Rgb, RgbImage, imageops::{self, FilterType}};
use resvg::{tiny_skia, usvg};
use std::{path::Path, sync::{Arc, OnceLock}};

pub const PAPER: Rgb<u8> = Rgb([0xF3, 0xEF, 0xE6]);
const INK: &str = "#262626";

fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts(); // for Chinese
        db.load_font_data(include_bytes!("../assets/Inter-Bold.ttf").to_vec());
        Arc::new(db)
    })
    .clone()
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
/// One line of text with its left edge and baseline at `x`, `y`; shrinks when it is wider than `room`.
pub fn text(on: &mut RgbImage, s: &str, x: u32, y: u32, size: f32, room: u32, colour: &str) -> Res<()> {
    let face = if s.chars().any(|c| c as u32 > 0x2E7F) { "Microsoft YaHei, PingFang SC, Noto Sans CJK SC, Source Han Sans SC, Inter" } else { "Inter" };
    let draw = |size: f32| {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}"><text x="{x}" y="{y}" font-family="{face}" font-weight="700" font-size="{size}" fill="{colour}">{}</text></svg>"#, on.width(), on.height(), escape(s));
        usvg::Tree::from_str(&svg, &usvg::Options { fontdb: fonts(), ..Default::default() }).map_err(|e| e.to_string())
    };
    let mut tree = draw(size)?;
    let wide = tree.root().abs_bounding_box().width();
    if wide > room as f32 {
        tree = draw(size * room as f32 / wide)?;
    }
    // only the strip that has text
    let b = tree.root().abs_bounding_box();
    let (top, high) = (b.top().floor().max(0.0) as u32, (b.height().ceil() as u32 + 2).max(1));
    let mut p = tiny_skia::Pixmap::new(on.width(), high).ok_or("no memory")?;
    resvg::render(&tree, tiny_skia::Transform::from_translate(0.0, -(top as f32)), &mut p.as_mut());
    for (i, q) in p.pixels().iter().enumerate().filter(|q| q.1.alpha() > 0) {
        let (px, py) = (i as u32 % on.width(), top + i as u32 / on.width());
        if py < on.height() {
            let k = 255 - u32::from(q.alpha());
            let o = on.get_pixel_mut(px, py);
            o.0 = [q.red(), q.green(), q.blue()].iter().zip(o.0).map(|(n, b)| (u32::from(*n) + (u32::from(b) * k + 127) / 255).min(255) as u8).collect::<Vec<_>>().try_into().unwrap_or(o.0);
        }
    }
    Ok(())
}
/// The largest size with the same proportions inside `w` × `h`.
pub fn fit(size: (u32, u32), w: u32, h: u32) -> (u32, u32) {
    let k = (f64::from(w) / f64::from(size.0)).min(f64::from(h) / f64::from(size.1));
    (((f64::from(size.0) * k).round() as u32).clamp(1, w), ((f64::from(size.1) * k).round() as u32).clamp(1, h))
}
fn place(on: &mut RgbImage, i: &RgbImage, x: u32, y: u32, w: u32, h: u32) -> (u32, u32, u32, u32) {
    let (fw, fh) = fit(i.dimensions(), w, h);
    let (px, py) = (x + (w - fw) / 2, y + (h - fh) / 2);
    let s = if (fw, fh) == i.dimensions() { i.clone() } else { imageops::resize(i, fw, fh, FilterType::Lanczos3) };
    imageops::replace(on, &s, i64::from(px), i64::from(py));
    (px, py, fw, fh)
}
pub struct Words<'a> {
    pub title: &'a str,
    pub before: &'a str,
    pub after: &'a str,
}
/// Original and result on one sheet, both complete. Above each other, or side by side.
pub fn compare(before: &RgbImage, after: &[RgbImage], w: &Words, beside: bool) -> Res<RgbImage> {
    const M: u32 = 48;
    const LABEL: u32 = 62;
    if after.is_empty() {
        return Err("nothing to compare with".into());
    }
    let width = if beside { 2000 } else { 1200 };
    let room = width - 2 * M;
    let head = if w.title.is_empty() { M / 2 } else { M + 70 };
    let gap = 16;
    let n = after.len() as u32;
    // heights follow the pictures, so no sheet has empty halves
    let tall = |i: &RgbImage, w: u32| fit(i.dimensions(), w, 1500).1;
    let sheet = if beside {
        let col = (room - gap * 2) / 2;
        let h = tall(before, col).max(after.iter().map(|a| tall(a, (col - gap * (n - 1)) / n)).max().unwrap_or(1));
        let mut s = RgbImage::from_pixel(width, head + LABEL + h + M, PAPER);
        place(&mut s, before, M, head + LABEL, col, h);
        for (i, a) in (0..).zip(after) {
            let cw = (col - gap * (n - 1)) / n;
            place(&mut s, a, M + col + gap * 2 + i * (cw + gap), head + LABEL, cw, h);
        }
        text(&mut s, w.before, M, head + LABEL - 20, 26.0, col, "#625B52")?;
        text(&mut s, w.after, M + col + gap * 2, head + LABEL - 20, 26.0, col, "#625B52")?;
        s
    } else {
        let cw = (room - gap * (n - 1)) / n;
        let (h1, h2) = (tall(before, room), after.iter().map(|a| tall(a, cw)).max().unwrap_or(1));
        let mut s = RgbImage::from_pixel(width, head + 2 * LABEL + h1 + h2 + M, PAPER);
        place(&mut s, before, M, head + LABEL, room, h1);
        for (i, a) in (0..).zip(after) {
            place(&mut s, a, M + i * (cw + gap), head + 2 * LABEL + h1, cw, h2);
        }
        text(&mut s, w.before, M, head + LABEL - 20, 26.0, room, "#625B52")?;
        text(&mut s, w.after, M, head + 2 * LABEL + h1 - 18, 26.0, room, "#625B52")?;
        s
    };
    let mut sheet = sheet;
    if !w.title.is_empty() {
        text(&mut sheet, w.title, M, M + 38, 42.0, room, INK)?;
    }
    Ok(sheet)
}
/// The poster of two exact halves: the photo above, untouched, and the made picture below.
/// Returns the poster and the rectangle of the photo in it.
pub fn poster(photo: &RgbImage, print: &RgbImage, ratio: (u32, u32), width: Option<u32>, edge: Option<Rgb<u8>>) -> Res<(RgbImage, (u32, u32, u32, u32))> {
    if ratio.0 == 0 || ratio.1 == 0 {
        return Err("0".into());
    }
    let high = |w: u32| (u64::from(w) * u64::from(ratio.1) / u64::from(ratio.0) / 2 * 2) as u32;
    // wide enough to keep every pixel of the photo, unless a width was asked for
    let w = width.unwrap_or_else(|| photo.width().max((u64::from(photo.height()) * 2 * u64::from(ratio.0)).div_ceil(u64::from(ratio.1)) as u32)).clamp(64, 12_000);
    let half = high(w) / 2;
    let edge = edge.unwrap_or(PAPER);
    let mut p = RgbImage::from_pixel(w, half * 2, edge);
    let at = if photo.width() <= w && photo.height() <= half && width.is_none() {
        let (x, y) = ((w - photo.width()) / 2, (half - photo.height()) / 2);
        imageops::replace(&mut p, photo, i64::from(x), i64::from(y));
        (x, y, photo.width(), photo.height())
    } else {
        place(&mut p, photo, 0, 0, w, half)
    };
    // the lower half takes its margin colour from the print itself
    let c = [(0, 0), (print.width() - 1, 0), (0, print.height() - 1), (print.width() - 1, print.height() - 1)].map(|(x, y)| print.get_pixel(x, y).0);
    let paper = Rgb([0, 1, 2].map(|n| { let mut v = c.map(|p| p[n]); v.sort_unstable(); ((u16::from(v[1]) + u16::from(v[2])) / 2) as u8 }));
    for y in half..half * 2 {
        for x in 0..w {
            p.put_pixel(x, y, paper);
        }
    }
    place(&mut p, print, 0, half, w, half);
    Ok((p, at))
}
/// JPEG 4:4:4 quality 90 or PNG, by the name of the file.
pub fn save(i: &RgbImage, path: &Path) -> Res<()> {
    crate::fresh(path)?;
    write(i, path)
}
pub fn write(i: &RgbImage, path: &Path) -> Res<()> {
    let e = |e: image::ImageError| format!("{}: {e}", path.display());
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("jpg" | "jpeg") => {
            let f = std::io::BufWriter::new(std::fs::File::create(path).map_err(crate::at(path))?);
            image::codecs::jpeg::JpegEncoder::new_with_quality(f, 90).write_image(i.as_raw(), i.width(), i.height(), image::ExtendedColorType::Rgb8).map_err(e)
        }
        Some("png" | "webp") => DynamicImage::ImageRgb8(i.clone()).save(path).map_err(e),
        _ => Err(format!("{}: .jpg / .png / .webp", path.display())),
    }
}
pub fn load(path: &Path) -> Res<RgbImage> {
    Ok(photo::rgb(&photo::open(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn noise(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| Rgb([(x * 7 + y * 13) as u8, (x ^ y) as u8, (x * y) as u8]))
    }
    #[test]
    fn a_poster_keeps_every_pixel_of_the_photo() {
        for (w, h) in [(300, 200), (200, 300), (1000, 90), (333, 777)] {
            let (photo, print) = (noise(w, h), RgbImage::from_pixel(400, 300, Rgb([240, 230, 210])));
            let (p, (x, y, pw, ph)) = poster(&photo, &print, (3, 4), None, None).unwrap();
            assert_eq!(p.height() % 2, 0);
            assert!((f64::from(p.width()) / f64::from(p.height()) - 0.75).abs() < 0.006, "{:?}", p.dimensions());
            assert_eq!((pw, ph), (w, h));
            assert!(y + ph <= p.height() / 2);
            assert_eq!(imageops::crop_imm(&p, x, y, pw, ph).to_image(), photo);
            assert_eq!(p.get_pixel(0, p.height() - 1).0, [240, 230, 210]);
            assert_eq!(p.get_pixel(0, p.height() / 2).0, [240, 230, 210]);
        }
        assert_eq!(poster(&noise(3000, 2000), &noise(10, 10), (3, 4), Some(1200), None).unwrap().0.dimensions(), (1200, 1600));
    }
    #[test]
    fn a_comparison_shows_both_whole() {
        let w = Words { title: "03 · CONSTRUCCIÓN 皮影 & <más>", before: "ORIGINAL", after: "RESULTADO" };
        let (a, b) = (RgbImage::from_pixel(1600, 900, Rgb([255, 0, 0])), RgbImage::from_pixel(600, 800, Rgb([0, 0, 255])));
        for beside in [false, true] {
            let s = compare(&a, &[b.clone(), b.clone()], &w, beside).unwrap();
            let (mut r, mut bl) = ((u32::MAX, u32::MAX, 0, 0), 0);
            for (x, y, p) in s.enumerate_pixels() {
                if p.0 == [255, 0, 0] { r = (r.0.min(x), r.1.min(y), r.2.max(x), r.3.max(y)); }
                bl += u32::from(p.0 == [0, 0, 255]);
            }
            let k = f64::from(r.2 - r.0 + 1) / f64::from(r.3 - r.1 + 1);
            assert!((k - 16.0 / 9.0).abs() < 0.01 && bl > 100_000, "{k}");
            assert!(s.enumerate_pixels().any(|(_, y, p)| y < 100 && p.0[0] < 60));
        }
    }
}
