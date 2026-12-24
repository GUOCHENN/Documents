//! Looking at a photo the way the skills ask for it: format, colours, light, and what should not be published.
use crate::{Res, t};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage, imageops::FilterType};
use std::path::Path;

/// Opens a picture upright, as every viewer shows it, whatever its name says it is.
pub fn open(path: &Path) -> Res<DynamicImage> {
    let bad = |e: String| format!("{}: {e}", path.display());
    let r = ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|e| bad(e.to_string()))?;
    let mut d = r.into_decoder().map_err(|e| bad(e.to_string()))?;
    let o = d.orientation().map_err(|e| bad(e.to_string()))?;
    let mut i = DynamicImage::from_decoder(d).map_err(|e| bad(e.to_string()))?;
    i.apply_orientation(o);
    Ok(i)
}
/// On white: transparent parts must not turn black.
pub fn rgb(i: &DynamicImage) -> RgbImage {
    if !i.color().has_alpha() {
        return i.to_rgb8();
    }
    let a = i.to_rgba8();
    RgbImage::from_fn(a.width(), a.height(), |x, y| {
        let p = a.get_pixel(x, y).0;
        let k = u32::from(p[3]);
        image::Rgb([0, 1, 2].map(|c| ((u32::from(p[c]) * k + 255 * (255 - k) + 127) / 255) as u8))
    })
}

/// sRGB to OKLab, where distances are what the eye sees.
pub fn lab(p: [u8; 3]) -> [f32; 3] {
    let l = p.map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    });
    let m = [0.412_221_46 * l[0] + 0.536_332_55 * l[1] + 0.051_445_995 * l[2], 0.211_903_5 * l[0] + 0.680_699_5 * l[1] + 0.107_396_96 * l[2], 0.088_302_46 * l[0] + 0.281_718_85 * l[1] + 0.629_978_7 * l[2]].map(f32::cbrt);
    [0.210_454_26 * m[0] + 0.793_617_8 * m[1] - 0.004_072_047 * m[2], 1.977_998_5 * m[0] - 2.428_592_2 * m[1] + 0.450_593_7 * m[2], 0.025_904_037 * m[0] + 0.782_771_77 * m[1] - 0.808_675_77 * m[2]]
}
fn far(a: [f32; 3], b: [f32; 3]) -> f32 {
    // colour counts more than brightness: a shadow of the same red is no new colour
    0.5 * (a[0] - b[0]).powi(2) + 2.5 * ((a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2))
}
#[derive(Debug, Clone)]
pub struct Colour {
    pub hex: String,
    pub share: f32,
    pub lab: [f32; 3],
}
#[derive(Debug)]
pub struct Look {
    pub size: (u32, u32),
    pub palette: Vec<Colour>,
    /// The dark colour that carries the drawing.
    pub structure: Colour,
    /// Two or three colours worth keeping.
    pub themes: Vec<Colour>,
    /// Where the light comes from: -1 left … 1 right, -1 top … 1 bottom.
    pub light: (f32, f32),
    pub sharp: f32,
    pub located: bool,
}

/// k-means with fixed, spread-out starting points: the same photo gives the same colours every time.
fn palette(i: &RgbImage, k: usize) -> Vec<Colour> {
    let px: Vec<([f32; 3], [u8; 3])> = i.pixels().map(|p| (lab(p.0), p.0)).collect();
    let mut c = vec![px[px.len() / 2].0];
    while c.len() < k {
        let Some(n) = px.iter().map(|p| (c.iter().map(|x| far(*x, p.0)).fold(f32::MAX, f32::min), p.0)).max_by(|a, b| a.0.total_cmp(&b.0)) else { break };
        if n.0 < 0.0008 {
            break;
        }
        c.push(n.1);
    }
    let nearest = |c: &[[f32; 3]], p: [f32; 3]| (0..c.len()).min_by(|a, b| far(c[*a], p).total_cmp(&far(c[*b], p))).unwrap_or(0);
    let mut sums = vec![];
    for _ in 0..12 {
        sums = vec![([0f64; 3], [0f64; 3], 0f64); c.len()];
        for (l, p) in &px {
            let s = &mut sums[nearest(&c, *l)];
            for n in 0..3 {
                s.0[n] += f64::from(l[n]);
                s.1[n] += f64::from(p[n]);
            }
            s.2 += 1.0;
        }
        for (x, s) in c.iter_mut().zip(&sums).filter(|x| x.1.2 > 0.0) {
            *x = s.0.map(|v| (v / s.2) as f32);
        }
    }
    let mut out: Vec<Colour> = c.iter().zip(&sums).filter(|x| x.1.2 > 0.0).map(|(l, s)| {
        let [r, g, b] = s.1.map(|v| (v / s.2).round() as u8);
        Colour { hex: format!("#{r:02X}{g:02X}{b:02X}"), share: (s.2 / px.len() as f64) as f32, lab: *l }
    }).collect();
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out
}
pub fn look(path: &Path) -> Res<Look> {
    let full = rgb(&open(path)?);
    let small = image::imageops::resize(&full, 160.min(full.width()), (160 * full.height() / full.width()).clamp(1, 400), FilterType::Triangle);
    let palette = palette(&small, 8);
    let chroma = |c: &Colour| c.lab[1].hypot(c.lab[2]);
    let structure = palette.iter().filter(|c| c.share > 0.015).min_by(|a, b| a.lab[0].total_cmp(&b.lab[0])).unwrap_or(&palette[0]).clone();
    // colourful and not tiny; two of the same hue say nothing twice
    let mut by: Vec<&Colour> = palette.iter().filter(|c| c.share > 0.006 && c.hex != structure.hex).collect();
    by.sort_by(|a, b| (chroma(b) * b.share.powf(0.25)).total_cmp(&(chroma(a) * a.share.powf(0.25))));
    let mut themes: Vec<Colour> = vec![];
    for c in by {
        if themes.len() < 3 && themes.iter().chain([&structure]).all(|x| far(x.lab, c.lab) > 0.012) {
            themes.push(c.clone());
        }
    }
    let (w, h) = (small.width() as f32, small.height() as f32);
    let (mut sum, mut sx, mut sy) = (0f32, 0f32, 0f32);
    for (x, y, p) in small.enumerate_pixels() {
        let l = lab(p.0)[0].powi(2);
        sum += l;
        sx += l * (x as f32 / (w - 1.0).max(1.0) * 2.0 - 1.0);
        sy += l * (y as f32 / (h - 1.0).max(1.0) * 2.0 - 1.0);
    }
    Ok(Look { size: full.dimensions(), light: (sx / sum.max(1e-6), sy / sum.max(1e-6)), sharp: sharpness(&full), located: located(path), palette, structure, themes })
}
/// Variance of the Laplacian at a common size; below about 40 a photo looks soft.
fn sharpness(i: &RgbImage) -> f32 {
    let k = (1000.0 / i.width().max(i.height()) as f32).min(1.0);
    let g = image::imageops::grayscale(&image::imageops::resize(i, ((i.width() as f32 * k) as u32).max(3), ((i.height() as f32 * k) as u32).max(3), FilterType::Triangle));
    let at = |x: u32, y: u32| f32::from(g.get_pixel(x, y).0[0]);
    let (mut n, mut s, mut q) = (0f32, 0f32, 0f32);
    for y in 1..g.height() - 1 {
        for x in 1..g.width() - 1 {
            let v = at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1) - 4.0 * at(x, y);
            n += 1.0;
            s += v;
            q += v * v;
        }
    }
    q / n - (s / n).powi(2)
}
/// Does the file say where it was taken?
pub fn located(path: &Path) -> bool {
    std::fs::File::open(path).ok().and_then(|f| exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)).ok()).is_some_and(|e| e.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY).is_some())
}
impl Look {
    pub fn shape(&self) -> &'static str {
        let r = self.size.0 as f32 / self.size.1 as f32;
        if r > 1.08 { t("horizontal", "横幅", "landscape") } else if r < 0.92 { t("vertical", "竖幅", "portrait") } else { t("cuadrada", "方形", "square") }
    }
    pub fn from(&self) -> &'static str {
        let (x, y) = self.light;
        if x.abs().max(y.abs()) < 0.05 { return t("pareja", "较均匀", "even") }
        if x.abs() > y.abs() { if x < 0.0 { t("más clara a la izquierda", "左侧较亮", "brighter on the left") } else { t("más clara a la derecha", "右侧较亮", "brighter on the right") } }
        else if y < 0.0 { t("más clara arriba", "上方较亮", "brighter at the top") } else { t("más clara abajo", "下方较亮", "brighter at the bottom") }
    }
    /// The facts a prompt needs. What the photo shows is for whoever looks at it to say.
    pub fn facts(&self) -> String {
        let list = |c: &[Colour]| c.iter().map(|c| c.hex.as_str()).collect::<Vec<_>>().join(", ");
        format!("- {}: {}×{} px, {}\n- {}: {}\n- {}: {}\n- {}: {}\n",
            t("Foto", "原照", "Photo"), self.size.0, self.size.1, self.shape(),
            t("Color de estructura", "深结构色", "Structure colour"), self.structure.hex,
            t("Colores del tema", "主题色", "Theme colours"), if self.themes.is_empty() { t("ninguno, foto neutra", "无，画面偏中性", "none, the photo is neutral").into() } else { list(&self.themes) },
            t("Luz", "光线", "Light"), self.from())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn save(name: &str, i: &RgbImage) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("photo-skills-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        i.save(&p).unwrap();
        p
    }
    #[test]
    fn colours_and_light() {
        // dark band, red, blue, and grey getting brighter to the right
        let i = RgbImage::from_fn(300, 200, |x, y| image::Rgb(match (x, y) { (_, 170..) => [20, 18, 30], (0..100, 0..60) => [210, 40, 30], (100..180, 0..60) => [30, 60, 190], _ => [(x / 2 + 80) as u8; 3] }));
        let l = look(&save("a.png", &i)).unwrap();
        assert_eq!(l.size, (300, 200));
        // the borders between the colours are mixed, so nearly the same is right
        let like = |c: &Colour, rgb: [u8; 3]| far(c.lab, lab(rgb)) < 0.002;
        assert!(like(&l.structure, [20, 18, 30]), "{:?}", l.structure);
        assert!([[210, 40, 30], [30, 60, 190]].iter().all(|x| l.themes.iter().any(|c| like(c, *x))), "{:?}", l.themes);
        assert!(l.light.0 > 0.0 && !l.located);
        assert_eq!(look(&save("a.png", &i)).unwrap().facts(), l.facts());
    }
    #[test]
    fn odd_pictures_do_not_break_it() {
        for (w, h) in [(1, 1), (1, 900), (900, 1), (3, 2)] {
            look(&save(&format!("{w}x{h}.png"), &RgbImage::new(w, h))).unwrap();
        }
        let a = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 0]));
        assert_eq!(rgb(&DynamicImage::from(a)).get_pixel(0, 0).0, [255; 3]);
    }
}
