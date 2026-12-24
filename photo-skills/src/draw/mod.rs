//! A simulated drawing process from one finished picture: outlines, then the subject in colour, then the background.
//! It never claims to be a recording: the file, its notes and its sheet all say so.
pub mod cut;
pub mod trace;

use crate::{Res, at, photo, sheet, t};
use image::{GrayImage, RgbImage, imageops::{self, FilterType}};
use rayon::prelude::*;
use resvg::tiny_skia as sk;
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

#[derive(clap::Args, Debug, Clone)]
pub struct Options {
    /// Finished picture / Imagen terminada / 完成的图片
    pub input: PathBuf,
    /// Video to write (.mp4)
    #[arg(short, long)]
    pub out: PathBuf,
    /// White subject on black, same proportions as the picture
    #[arg(long, alias = "foreground-mask")]
    pub mask: Option<PathBuf>,
    /// Longer side of the video
    #[arg(long, default_value_t = 3840)]
    pub long_edge: u32,
    #[arg(long, default_value_t = 60)]
    pub fps: u32,
    /// Seconds
    #[arg(long, default_value_t = 16.0)]
    pub duration: f64,
    /// Longer side while drawing [default: that of the picture, 1024 to 2048]
    #[arg(long)]
    pub work_long_edge: Option<u32>,
    #[arg(long, default_value_t = 400)]
    pub max_strokes: usize,
    /// Quality, 0 (best) to 51
    #[arg(long, default_value_t = 20)]
    pub crf: u32,
    /// Only write the mask and a picture to check it
    #[arg(long)]
    pub mask_only: bool,
    /// Also write a small video for web pages
    #[arg(long)]
    pub preview: bool,
}
const SKETCH: f64 = 0.40;
const SUBJECT: f64 = 0.75;
const GROUND: f64 = 0.90;

fn even(size: (u32, u32), long: u32) -> (u32, u32) {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let side = |a: f64, b: f64| ((a * f64::from(long) / b / 2.0).round() as u32 * 2).max(2);
    if w >= h { (long, side(h, w)) } else { (side(w, h), long) }
}

/// Everything a frame needs; each one is made from it alone, so they can be made at the same time.
pub struct Scene {
    pub size: (u32, u32),
    target: RgbImage,
    calm: RgbImage,
    pub mask: GrayImage,
    ink: trace::Ink,
    /// When a pixel gets its colour, 0…1 within its stage.
    rank: Vec<f32>,
}
impl Scene {
    pub fn new(rgb: RgbImage, mask: GrayImage, most: usize) -> Res<Scene> {
        let (w, h) = rgb.dimensions();
        let strokes = trace::strokes(&rgb, &mask, most);
        if strokes.is_empty() {
            return Err(t("no se encontraron contornos", "没有找到可用的轮廓", "no outlines were found").into());
        }
        let inside: Vec<bool> = mask.pixels().map(|p| p.0[0] > 127).collect();
        let outside: Vec<bool> = inside.iter().map(|x| !x).collect();
        let far = |m: &[bool]| { let d = trace::distance(m, w as usize, h as usize); let most = d.iter().zip(m).filter(|x| *x.1).map(|x| *x.0).fold(1.0, f32::max); (d, most) };
        let ((a, am), (b, bm)) = rayon::join(|| far(&inside), || far(&outside));
        // from the outline inwards, and for the background from the borders of the picture towards the subject, with the uneven edge of a brush
        let cloud = clouds(w, h);
        let rank = (0..inside.len()).into_par_iter().map(|i| ((if inside[i] { a[i] / am } else { 1.0 - b[i] / bm }) * 0.9 + cloud[i] * 0.1).clamp(0.0, 1.0)).collect();
        let calm = trace::bilateral(&rgb, 5, 60.0, 5.0);
        Ok(Scene { size: (w, h), ink: trace::ink(&strokes, w, h), rank, calm, target: rgb, mask })
    }
    /// The picture at `at`, 0…1 of the whole film.
    pub fn frame(&self, at: f64) -> RgbImage {
        if at > GROUND {
            return self.target.clone();
        }
        let tip = ((at / SKETCH).min(1.0) * (self.ink.way.len() - 1) as f64) as usize;
        let p = |a: f64, b: f64| ((at - a) / (b - a)).clamp(0.0, 1.0) as f32;
        let (p1, p2) = (p(SKETCH, SUBJECT), p(SUBJECT, GROUND));
        let detail = ((p1 - 0.65) / 0.35).clamp(0.0, 1.0);
        const SOFT: f32 = 0.09;
        let mut o = vec![0u8; self.target.as_raw().len()];
        o.as_chunks_mut::<3>().0.iter_mut().enumerate().for_each(|(i, o)| {
            let mine = self.mask.as_raw()[i] > 127;
            let k = (((if mine { p1 } else { p2 }) * (1.0 + SOFT) - self.rank[i]) / SOFT).clamp(0.0, 1.0);
            let paper = if self.ink.step[i] as usize <= tip { 255.0 - f32::from(self.ink.dark[i]) * 0.75 } else { 255.0 };
            for (c, o) in o.iter_mut().enumerate() {
                let full = f32::from(self.target.as_raw()[i * 3 + c]);
                let colour = if mine { let s = f32::from(self.calm.as_raw()[i * 3 + c]); s + (full - s) * detail } else { full };
                *o = (paper + (colour - paper) * k).round() as u8;
            }
        });
        let mut f = RgbImage::from_raw(self.size.0, self.size.1, o).expect("same size");
        if at < SKETCH {
            let (x, y, down) = self.ink.way[tip];
            pencil(&mut f, x, y, down);
        }
        f
    }
}
/// Soft noise, 0…1, the same for the same size.
fn clouds(w: u32, h: u32) -> Vec<f32> {
    let cell = (w.max(h) as f32 / 26.0).max(2.0);
    let v = |x: f32, y: f32| {
        let (ix, iy) = (x as u32, y as u32);
        let (fx, fy) = (x.fract(), y.fract());
        let (fx, fy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let g = |a, b| trace::grain(ix + a, iy + b);
        (g(0, 0) * (1.0 - fx) + g(1, 0) * fx) * (1.0 - fy) + (g(0, 1) * (1.0 - fx) + g(1, 1) * fx) * fy
    };
    (0..w * h).into_par_iter().map(|i| { let (x, y) = ((i % w) as f32 / cell, (i / w) as f32 / cell); v(x, y) * 0.6 + v(x * 4.0, y * 4.0) * 0.4 }).collect()
}
fn pencil(f: &mut RgbImage, x: f32, y: f32, down: bool) {
    let k = f.width().max(f.height()) as f32 / 1024.0;
    let side = (130.0 * k).ceil() as u32 + 4;
    let Some(mut p) = sk::Pixmap::new(side, side) else { return };
    // the tip sits near the lower left corner; a raised pencil floats a little
    let (ox, oy) = (6.0 * k, side as f32 - 8.0 * k);
    let lift = if down { 0.0 } else { 5.0 * k };
    let (u, v) = ((0.62f32, -0.785f32), (0.785f32, 0.62f32));
    let mut shape = |pts: &[(f32, f32)], c: [u8; 4], shift: (f32, f32)| {
        let mut b = sk::PathBuilder::new();
        for (i, (a, s)) in pts.iter().enumerate() {
            let (px, py) = (ox + (u.0 * a + v.0 * s) * k + shift.0, oy + (u.1 * a + v.1 * s) * k - lift + shift.1);
            if i == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
        }
        b.close();
        if let Some(path) = b.finish() {
            let mut paint = sk::Paint::default();
            paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
            p.fill_path(&path, &paint, sk::FillRule::Winding, sk::Transform::identity(), None);
        }
    };
    let s = if down { 3.0 * k } else { 8.0 * k };
    shape(&[(1.0, 0.0), (16.0, 5.0), (122.0, 5.0), (122.0, -5.0), (16.0, -5.0)], [0, 0, 0, 26], (s, s + lift));
    shape(&[(16.0, 5.0), (112.0, 5.0), (112.0, 1.6), (16.0, 1.6)], [44, 74, 104, 255], (0.0, 0.0));
    shape(&[(16.0, 1.8), (112.0, 1.8), (112.0, -2.0), (16.0, -2.0)], [66, 104, 142, 255], (0.0, 0.0));
    shape(&[(16.0, -1.8), (112.0, -1.8), (112.0, -5.0), (16.0, -5.0)], [92, 134, 172, 255], (0.0, 0.0));
    shape(&[(112.0, 5.0), (116.0, 5.0), (116.0, -5.0), (112.0, -5.0)], [196, 170, 110, 255], (0.0, 0.0));
    shape(&[(116.0, 5.0), (122.0, 4.4), (122.0, -4.4), (116.0, -5.0)], [205, 120, 112, 255], (0.0, 0.0));
    shape(&[(4.5, 1.4), (17.0, 5.0), (17.0, -5.0), (4.5, -1.4)], [226, 193, 146, 255], (0.0, 0.0));
    shape(&[(0.0, 0.0), (5.5, 1.7), (5.5, -1.7)], [48, 48, 50, 255], (0.0, 0.0));
    let (left, top) = ((x - ox).round() as i64, (y - oy).round() as i64);
    for (i, q) in p.pixels().iter().enumerate().filter(|q| q.1.alpha() > 0) {
        let (px, py) = (left + i64::from(i as u32 % side), top + i64::from(i as u32 / side));
        if (0..i64::from(f.width())).contains(&px) && (0..i64::from(f.height())).contains(&py) {
            let o = f.get_pixel_mut(px as u32, py as u32);
            let a = 255 - u32::from(q.alpha());
            for (o, n) in o.0.iter_mut().zip([q.red(), q.green(), q.blue()]) {
                *o = (u32::from(n) + (u32::from(*o) * a + 127) / 255).min(255) as u8;
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ the film

/// Finds a program on PATH. The standard library would do, but one stray quotation mark in PATH, which Windows itself
/// ignores, hides everything behind it.
fn tool(name: &str) -> Res<PathBuf> {
    let path = std::env::var("PATH").unwrap_or_default();
    find(name, &path).ok_or_else(|| format!("{name}: {}", t("no está instalado (winget install Gyan.FFmpeg)", "未安装（winget install Gyan.FFmpeg）", "is not installed (winget install Gyan.FFmpeg / brew install ffmpeg)")))
}
fn find(name: &str, path: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    path.split(if cfg!(windows) { ';' } else { ':' }).map(|d| d.trim_matches('"')).filter(|d| !d.is_empty()).map(|d| Path::new(d).join(&file)).find(|p| p.is_file())
}
struct Encoder(Option<Child>, PathBuf);
impl Drop for Encoder {
    /// A film that was not finished leaves nothing behind.
    fn drop(&mut self) {
        if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
            let _ = std::fs::remove_file(&self.1);
        }
    }
}
fn beside(out: &Path, end: &str) -> PathBuf {
    out.with_file_name(format!("{}{end}", out.file_stem().unwrap_or_default().to_string_lossy()))
}
fn probe(p: &Path) -> Res<Value> {
    let o = Command::new(tool("ffprobe")?).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name,width,height,avg_frame_rate,pix_fmt,color_space,nb_frames:format=duration", "-of", "json"]).arg(p).output().map_err(|e| e.to_string())?;
    serde_json::from_slice(&o.stdout).map_err(|e| format!("ffprobe: {e}"))
}
/// Makes the film, checks what was really encoded, and returns its notes.
pub fn render(o: &Options, mut tell: impl FnMut(usize, usize)) -> Res<Value> {
    if o.fps == 0 || o.fps > 240 || !(64..=7680).contains(&o.long_edge) || o.long_edge % 2 == 1 || !(2.0..=600.0).contains(&o.duration) || o.crf > 51 {
        return Err(t("revisá los valores: lado par de 64 a 7680, 1–240 fps, 2–600 s", "参数超出范围：长边须为 64–7680 的偶数，1–240 fps，2–600 秒", "values out of range: even side 64–7680, 1–240 fps, 2–600 s").into());
    }
    if !o.mask_only {
        tool("ffmpeg")?;
        tool("ffprobe")?;
        if o.out.extension().is_none_or(|e| !e.eq_ignore_ascii_case("mp4")) {
            return Err(format!("{}: .mp4", o.out.display()));
        }
    }
    crate::fresh(&o.out)?;
    let original = photo::rgb(&photo::open(&o.input)?);
    let size = original.dimensions();
    let long = o.work_long_edge.unwrap_or(size.0.max(size.1).clamp(1024, 2048)).clamp(128, 4096);
    let (w, h) = even(size, long / 2 * 2);
    let (tw, th) = even(size, o.long_edge);
    let rgb = imageops::resize(&original, w, h, FilterType::Lanczos3);
    let mask = match &o.mask {
        Some(m) => {
            let m = photo::open(m)?.to_luma8();
            let (a, b) = (f64::from(m.width()) / f64::from(m.height()), f64::from(size.0) / f64::from(size.1));
            if (a / b - 1.0).abs() > 0.02 {
                return Err(t("la máscara no tiene las proporciones de la imagen", "遮罩与图片的宽高比不一致", "the mask does not have the proportions of the picture").into());
            }
            let mut m = imageops::resize(&m, w, h, FilterType::Triangle);
            m.pixels_mut().for_each(|p| p.0[0] = if p.0[0] > 127 { 255 } else { 0 });
            m
        }
        None => cut::subject(&rgb)?,
    };
    let evidence = beside(&o.out, "-evidence");
    std::fs::create_dir_all(&evidence).map_err(at(&evidence))?;
    let p = evidence.join("foreground-mask.png");
    mask.save(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    // the background in grey: what stays in colour is painted first
    let seen = RgbImage::from_fn(w, h, |x, y| { let p = rgb.get_pixel(x, y).0; if mask.get_pixel(x, y).0[0] > 127 { image::Rgb(p) } else { image::Rgb([((p.iter().map(|c| u32::from(*c)).sum::<u32>() / 3 + 2 * 235) / 3) as u8; 3]) } });
    sheet::write(&seen, &evidence.join("mask-check.jpg"))?;
    if o.mask_only {
        return Ok(json!({ "mask": p, "check": evidence.join("mask-check.jpg") }));
    }
    let scene = Scene::new(rgb, mask, o.max_strokes)?;
    let total = (o.duration * f64::from(o.fps)).round() as usize;
    let when = |i: usize| i as f64 / (total - 1) as f64;

    let part = beside(&o.out, ".part.mp4");
    let log = evidence.join("encoder.log");
    let mut enc = Encoder(Some(Command::new(tool("ffmpeg")?).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-r", &o.fps.to_string(), "-i", "-", "-an"])
        // without these notes players take an HD picture for another colour space and shift its reds and greens
        .args(["-vf", &format!("scale={tw}:{th}:flags=lanczos:out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709")])
        .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", &o.crf.to_string(), "-movflags", "+faststart", "-metadata", "comment=Simulated drawing process, not a recording"])
        .arg(&part).stdin(Stdio::piped()).stderr(std::fs::File::create(&log).map_err(at(&log))?).spawn().map_err(|e| e.to_string())?), part.clone());
    let failed = || format!("ffmpeg: {}", std::fs::read_to_string(&log).unwrap_or_default().trim());
    let mut pipe = enc.0.as_mut().and_then(|c| c.stdin.take()).ok_or("ffmpeg")?;
    let batch = rayon::current_num_threads() * 2;
    let still = (total - 1).min((GROUND * (total - 1) as f64) as usize + 1);
    let last = scene.frame(1.0);
    for from in (0..total).step_by(batch) {
        let frames: Vec<Option<RgbImage>> = (from..(from + batch).min(total)).into_par_iter().map(|i| (i < still).then(|| scene.frame(when(i)))).collect();
        for f in &frames {
            pipe.write_all(f.as_ref().unwrap_or(&last).as_raw()).map_err(|_| failed())?;
        }
        tell((from + batch).min(total), total);
    }
    drop(pipe);
    let ok = enc.0.as_mut().is_some_and(|c| c.wait().is_ok_and(|s| s.success()));
    if !ok {
        return Err(failed());
    }
    enc.0 = None;

    let mut info = probe(&part)?;
    let s = &info["streams"][0];
    let rate = s["avg_frame_rate"].as_str().and_then(|r| r.split_once('/')).and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?));
    let right = s["codec_name"] == "h264" && s["pix_fmt"] == "yuv420p" && s["width"] == tw && s["height"] == th && rate == Some(f64::from(o.fps)) && s["nb_frames"].as_str() == Some(&total.to_string());
    if !right {
        return Err(format!("{}: {s}", t("el vídeo no es el pedido", "编码结果与要求不符", "the video is not what was asked for")));
    }
    std::fs::rename(&part, &o.out).map_err(at(&o.out))?;
    let _ = std::fs::remove_file(&log);

    let shots: Vec<RgbImage> = [SKETCH * 0.65, SKETCH * 0.999, SUBJECT, 1.0].iter().map(|x| scene.frame(*x)).collect();
    for (i, n) in shots.iter().zip(["01-lines", "02-drawing", "03-subject", "04-final"]) {
        sheet::write(i, &evidence.join(format!("{n}.jpg")))?;
    }
    let words = sheet::Words { title: t("PROCESO DE DIBUJO SIMULADO", "模拟绘画过程", "SIMULATED DRAWING PROCESS"), before: t("ORIGINAL", "原图", "ORIGINAL"), after: t("RESULTADO · TRAZO, SUJETO, FINAL (SIMULACIÓN)", "结果 · 描线、主体、完成（模拟）", "RESULT · LINES, SUBJECT, FINAL (SIMULATION)") };
    sheet::write(&sheet::compare(&original, &[shots[0].clone(), shots[2].clone(), shots[3].clone()], &words, false)?, &beside(&o.out, "-comparison.jpg"))?;
    if o.preview {
        let small = beside(&o.out, "-preview.mp4");
        let (pw, ph) = even(size, 960);
        let ok = Command::new(tool("ffmpeg")?).args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(&o.out).args(["-vf", &format!("scale={pw}:{ph}"), "-r", &o.fps.min(30).to_string(), "-c:v", "libx264", "-crf", "26", "-movflags", "+faststart"]).arg(&small).status().is_ok_and(|s| s.success());
        if !ok {
            return Err(format!("ffmpeg: {}", small.display()));
        }
    }
    if let Some(m) = info.as_object_mut() {
        m.remove("programs");
        m.remove("stream_groups");
        m.extend(json!({
            "simulation": true, "input_size": [size.0, size.1], "render_working_size": [w, h], "upscaled": o.long_edge > size.0.max(size.1),
            "stage_seconds": { "sketch_end": o.duration * SKETCH, "subject_end": o.duration * SUBJECT, "background_end": o.duration * GROUND, "total": o.duration },
            "notes": "Inferred outlines and a simulated colour reveal, not an artist's recording. The encoded size does not add detail to the source.",
        }).as_object().cloned().unwrap_or_default());
    }
    let notes = o.out.with_extension("json");
    std::fs::write(&notes, serde_json::to_vec_pretty(&info).unwrap_or_default()).map_err(at(&notes))?;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        assert_eq!(even((1086, 1448), 3840), (2880, 3840));
        assert_eq!(even((1600, 1067), 1920), (1920, 1280));
        assert_eq!(even((3000, 1), 640), (640, 2));
    }
    #[test]
    fn programs_are_found_behind_a_stray_quote() {
        let me = std::env::current_exe().unwrap();
        let (dir, name) = (me.parent().unwrap().to_str().unwrap(), me.file_stem().unwrap().to_str().unwrap());
        let sep = if cfg!(windows) { ";" } else { ":" };
        assert_eq!(find(name, &["/nowhere\"", "", dir].join(sep)), Some(me.clone()));
        assert_eq!(find("no-such-program", dir), None);
    }
    #[test]
    fn the_stages_come_in_order() {
        let inside = |x: u32, y: u32| (f64::from(x) - 200.0).hypot(f64::from(y) - 150.0) < 90.0;
        let rgb = RgbImage::from_fn(400, 300, |x, y| image::Rgb(if inside(x, y) { [180, 40, 40] } else { [150, 170, 220] }));
        let mask = GrayImage::from_fn(400, 300, |x, y| image::Luma([if inside(x, y) { 255 } else { 0 }]));
        let s = Scene::new(rgb.clone(), mask, 100).unwrap();
        let coloured = |f: &RgbImage, want: bool| f.enumerate_pixels().filter(|(x, y, p)| inside(*x, *y) == want && p.0[0].abs_diff(p.0[2]) > 30).count();
        let a = s.frame(0.0);
        assert!(a.pixels().filter(|p| p.0 == [255; 3]).count() > 100_000);
        let lines = s.frame(SKETCH);
        assert_eq!((coloured(&lines, true), coloured(&lines, false)), (0, 0));
        assert!(lines.pixels().filter(|p| p.0[0] < 200).count() > 400);
        let mid = s.frame(SUBJECT);
        assert!(coloured(&mid, true) > 25_000 && coloured(&mid, false) == 0);
        assert!(s.frame(1.0) == rgb && s.frame(GROUND).pixels().zip(rgb.pixels()).all(|(a, b)| a.0[1].abs_diff(b.0[1]) < 3));
        // colour only ever spreads
        let n: Vec<usize> = (40..=90).step_by(5).map(|k| { let f = s.frame(f64::from(k) / 100.0); coloured(&f, true) + coloured(&f, false) }).collect();
        assert!(n.windows(2).all(|p| p[0] <= p[1]), "{n:?}");
    }
}
