//! From a picture to the way a pencil could travel over it.
use super::cut::grow;
use image::{GrayImage, RgbImage};
use rayon::prelude::*;

/// Smooths surfaces and keeps edges.
pub fn bilateral(i: &RgbImage, r: i32, colour: f32, space: f32) -> RgbImage {
    let (w, h) = (i.width() as i32, i.height() as i32);
    let raw = i.as_raw();
    let near: Vec<(i32, i32, f32)> = (-r..=r).flat_map(|y| (-r..=r).map(move |x| (x, y))).filter(|(x, y)| x * x + y * y <= r * r).map(|(x, y)| (x, y, (-((x * x + y * y) as f32) / (2.0 * space * space)).exp())).collect();
    let by: Vec<f32> = (0..766).map(|d| (-((d * d) as f32) / (2.0 * colour * colour)).exp()).collect();
    let mut out = vec![0u8; raw.len()];
    out.par_chunks_mut(w as usize * 3).enumerate().for_each(|(y, row)| {
        for (x, o) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let me = &raw[(y * w as usize + x) * 3..][..3];
            let (mut s, mut n) = ([0f32; 3], 0f32);
            for (dx, dy, k) in &near {
                let (px, py) = ((x as i32 + dx).clamp(0, w - 1), (y as i32 + dy).clamp(0, h - 1));
                let p = &raw[((py * w + px) * 3) as usize..][..3];
                let d: u32 = (0..3).map(|c| u32::from(p[c].abs_diff(me[c]))).sum();
                let k = k * by[d as usize];
                n += k;
                (0..3).for_each(|c| s[c] += k * f32::from(p[c]));
            }
            (0..3).for_each(|c| o[c] = (s[c] / n).round() as u8);
        }
    });
    RgbImage::from_raw(i.width(), i.height(), out).expect("same size")
}
/// Thin edges (Canny). Colour counts: a red apple on a green one of the same brightness still has an outline.
fn edges(i: &RgbImage, low: f32, high: f32) -> Vec<bool> {
    let (w, h) = (i.width() as usize, i.height() as usize);
    let raw = i.as_raw();
    let mut g = vec![(0f32, 0f32); w * h];
    g.par_chunks_mut(w).enumerate().filter(|r| r.0 > 0 && r.0 + 1 < h).for_each(|(y, row)| {
        for x in 1..w - 1 {
            let mut best = (0f32, 0f32);
            for c in 0..3 {
                let p = |dx: usize, dy: usize| f32::from(raw[((y + dy - 1) * w + x + dx - 1) * 3 + c]);
                let gx = p(2, 0) + 2.0 * p(2, 1) + p(2, 2) - p(0, 0) - 2.0 * p(0, 1) - p(0, 2);
                let gy = p(0, 2) + 2.0 * p(1, 2) + p(2, 2) - p(0, 0) - 2.0 * p(1, 0) - p(2, 0);
                if gx.abs() + gy.abs() > best.0.abs() + best.1.abs() {
                    best = (gx, gy);
                }
            }
            row[x] = best;
        }
    });
    let m = |i: usize| g[i].0.abs() + g[i].1.abs();
    let mut thin = vec![0u8; w * h];
    let mut strong = vec![];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w - 1 {
            let i = y * w + x;
            let v = m(i);
            if v < low {
                continue;
            }
            let (gx, gy) = g[i];
            let (a, b) = if gx.abs() > 2.414 * gy.abs() { (i - 1, i + 1) } else if gy.abs() > 2.414 * gx.abs() { (i - w, i + w) } else if gx * gy > 0.0 { (i - w - 1, i + w + 1) } else { (i - w + 1, i + w - 1) };
            if v > m(a) && v >= m(b) {
                thin[i] = 1;
                if v >= high {
                    thin[i] = 2;
                    strong.push(i);
                }
            }
        }
    }
    while let Some(i) = strong.pop() {
        for j in [i - w - 1, i - w, i - w + 1, i - 1, i + 1, i + w - 1, i + w, i + w + 1] {
            if thin[j] == 1 {
                thin[j] = 2;
                strong.push(j);
            }
        }
    }
    thin.into_iter().map(|x| x == 2).collect()
}
type Pt = (f32, f32);
fn dist(a: Pt, b: Pt) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
/// Follows each edge once, from one end to the other, preferring to go straight on.
fn follow(mut e: Vec<bool>, w: usize) -> Vec<Vec<Pt>> {
    let ring: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
    let step = |i: usize, d: (i32, i32)| (i as i64 + i64::from(d.1) * w as i64 + i64::from(d.0)) as usize; // edges never touch the border
    let count = |e: &[bool], i: usize| ring.iter().filter(|d| e[step(i, **d)]).count();
    let mut out = vec![];
    let ends: Vec<usize> = (0..e.len()).filter(|i| e[*i] && count(&e, *i) == 1).collect();
    let rest: Vec<usize> = (0..e.len()).filter(|i| e[*i]).collect();
    for s in ends.into_iter().chain(rest) {
        if !e[s] {
            continue;
        }
        let mut line = std::collections::VecDeque::from([s]);
        e[s] = false;
        for back in [false, true] {
            let (mut i, mut dir) = (s, None::<(f32, f32)>);
            while let Some(d) = ring.iter().filter(|d| e[step(i, **d)]).max_by(|a, b| {
                let f = |d: &(i32, i32)| dir.map_or(0.0, |v| (d.0 as f32 * v.0 + d.1 as f32 * v.1) / (d.0 as f32).hypot(d.1 as f32));
                f(a).total_cmp(&f(b))
            }).filter(|d| dir.is_none_or(|v| d.0 as f32 * v.0 + d.1 as f32 * v.1 > -0.4)) {
                i = step(i, *d);
                e[i] = false;
                let v = dir.unwrap_or((d.0 as f32, d.1 as f32));
                dir = Some((v.0 * 0.6 + d.0 as f32 * 0.4, v.1 * 0.6 + d.1 as f32 * 0.4));
                if back { line.push_front(i) } else { line.push_back(i) }
            }
        }
        // at 45° an edge can be two pixels wide; its shadow is no second line
        for i in &line {
            ring.iter().for_each(|d| e[step(*i, *d)] = false);
        }
        out.push(line.into_iter().map(|i| ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5)).collect());
    }
    out
}
/// Lines that stop a few pixels before another one goes on in the same direction are one line.
fn join(mut l: Vec<Vec<Pt>>, gap: f32) -> Vec<Vec<Pt>> {
    l.retain(|x| x.len() > 3);
    l.sort_by_key(|x| std::cmp::Reverse(x.len()));
    // which way a line looks at its end
    let out = |x: &[Pt]| { let (a, b) = (x[x.len().saturating_sub(7)], x[x.len() - 1]); let d = dist(a, b).max(1e-3); ((b.0 - a.0) / d, (b.1 - a.1) / d) };
    let (mut i, mut turned) = (0, false);
    while i < l.len() {
        let end = l[i][l[i].len() - 1];
        let dir = out(&l[i]);
        let next = (i + 1..l.len()).flat_map(|j| [(j, false), (j, true)]).filter_map(|(j, flip)| {
            let x = &l[j];
            let s = if flip { x[x.len() - 1] } else { x[0] };
            let d = dist(end, s);
            if d > gap {
                return None;
            }
            let v = if flip { out(x) } else { let b = x[6.min(x.len() - 1)]; let k = dist(s, b).max(1e-3); ((s.0 - b.0) / k, (s.1 - b.1) / k) };
            (dir.0 * v.0 + dir.1 * v.1 < -0.5).then_some((d, j, flip))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, j, flip)) = next {
            let mut x = l.remove(j);
            if flip {
                x.reverse();
            }
            l[i].extend(x);
        } else if !turned {
            // now the other end
            l[i].reverse();
            turned = true;
        } else {
            i += 1;
            turned = false;
        }
    }
    l
}
/// Takes the pixel steps out of a line.
fn smooth(l: &[Pt]) -> Vec<Pt> {
    let mut l = l.to_vec();
    for _ in 0..3 {
        let o = l.clone();
        for i in 1..l.len().saturating_sub(1) {
            l[i] = ((o[i - 1].0 + 2.0 * o[i].0 + o[i + 1].0) / 4.0, (o[i - 1].1 + 2.0 * o[i].1 + o[i + 1].1) / 4.0);
        }
    }
    l
}
/// Outlines of the subject, longest first, at most `most`; then in the order a hand would take them.
pub fn strokes(rgb: &RgbImage, mask: &GrayImage, most: usize) -> Vec<Vec<Pt>> {
    let unit = rgb.width().max(rgb.height()) as f32 / 1024.0;
    let calm = bilateral(rgb, 3 + unit as i32, 45.0, 3.0 * unit.max(0.5));
    let calm = image::imageops::blur(&calm, 0.9 * unit.max(0.6));
    let mut e = edges(&calm, 28.0 / unit.max(0.5), 75.0 / unit.max(0.5));
    let wide = grow(mask, (3.0 * unit).ceil() as i64, true);
    e.iter_mut().zip(wide.as_raw()).filter(|x| *x.1 == 0).for_each(|x| *x.0 = false);
    let mut l: Vec<(f32, Vec<Pt>)> = join(follow(e, rgb.width() as usize), 5.0 * unit).into_iter().map(|l| smooth(&l)).map(|l| (l.windows(2).map(|p| dist(p[0], p[1])).sum(), l)).filter(|x: &(f32, _)| x.0 > 18.0 * unit).collect();
    l.sort_by(|a, b| b.0.total_cmp(&a.0));
    l.truncate(most);
    let mut now = (rgb.width() as f32 * 0.5, rgb.height() as f32 * 0.15);
    let mut out = vec![];
    while !l.is_empty() {
        let score = |x: &(f32, Vec<Pt>)| dist(x.1[0], now).min(dist(x.1[x.1.len() - 1], now)) - x.0.min(400.0 * unit) * 0.12; // long lines a little earlier
        let Some(i) = (0..l.len()).min_by(|a, b| score(&l[*a]).total_cmp(&score(&l[*b]))) else { break };
        let mut s = l.swap_remove(i).1;
        if dist(s[s.len() - 1], now) < dist(s[0], now) {
            s.reverse();
        }
        now = s[s.len() - 1];
        out.push(s);
    }
    out
}

/// The way of the tip in equal steps, and the ink each pixel gets with the step at which it gets it.
pub struct Ink {
    pub way: Vec<(f32, f32, bool)>,
    pub step: Vec<u32>,
    pub dark: Vec<u8>,
}
pub fn ink(strokes: &[Vec<Pt>], w: u32, h: u32) -> Ink {
    let unit = w.max(h) as f32 / 1024.0;
    let n = (w * h) as usize;
    let mut o = Ink { way: vec![], step: vec![u32::MAX; n], dark: vec![0; n] };
    for s in strokes {
        // the raised pencil crosses the paper six times as fast
        if let Some(&(x, y, _)) = o.way.last() {
            let k = (dist((x, y), s[0]) / (12.0 * unit)).ceil().max(1.0) as u32;
            o.way.extend((1..=k).map(|i| { let f = i as f32 / k as f32; (x + (s[0].0 - x) * f, y + (s[0].1 - y) * f, false) }));
        } else {
            o.way.push((s[0].0, s[0].1, false));
        }
        let long: f32 = s.windows(2).map(|p| dist(p[0], p[1])).sum();
        let (mut done, mut last) = (0f32, s[0]);
        for p in &s[1..] {
            let d = dist(last, *p);
            if d < 2.0 * unit && p != &s[s.len() - 1] {
                continue;
            }
            done += d;
            // light at both ends, firm in the middle
            let press = (done.min(long - done).max(0.0) / (14.0 * unit)).min(1.0) * 0.5 + 0.5;
            o.line(last, *p, 1.0 * unit.max(0.7) * (0.6 + 0.4 * press), press, w, h);
            o.way.push((p.0, p.1, true));
            last = *p;
        }
    }
    o
}
impl Ink {
    fn line(&mut self, a: Pt, b: Pt, r: f32, press: f32, w: u32, h: u32) {
        let step = self.way.len() as u32;
        let m = r + 1.0;
        let (x0, x1) = ((a.0.min(b.0) - m).max(0.0) as u32, ((a.0.max(b.0) + m) as u32).min(w - 1));
        let (y0, y1) = ((a.1.min(b.1) - m).max(0.0) as u32, ((a.1.max(b.1) + m) as u32).min(h - 1));
        let v = (b.0 - a.0, b.1 - a.1);
        let l = (v.0 * v.0 + v.1 * v.1).max(1e-6);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let p = (x as f32 + 0.5, y as f32 + 0.5);
                let f = (((p.0 - a.0) * v.0 + (p.1 - a.1) * v.1) / l).clamp(0.0, 1.0);
                let cover = (r + 0.5 - dist(p, (a.0 + v.0 * f, a.1 + v.1 * f))).clamp(0.0, 1.0);
                // the grain of the paper
                let k = (cover * press * (0.72 + 0.28 * grain(x, y)) * 255.0) as u8;
                let i = (y * w + x) as usize;
                if k > 0 {
                    self.step[i] = self.step[i].min(step);
                    self.dark[i] = self.dark[i].max(k);
                }
            }
        }
    }
}
pub fn grain(x: u32, y: u32) -> f32 {
    let h = (x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77)).wrapping_mul(0xC2B2_AE3D);
    ((h ^ (h >> 15)) & 1023) as f32 / 1023.0
}
/// Distance to the nearest pixel that is not part of `m` (Felzenszwalb & Huttenlocher).
pub fn distance(m: &[bool], w: usize, h: usize) -> Vec<f32> {
    fn pass(f: &[f32]) -> Vec<f32> {
        let n = f.len();
        let (mut v, mut z) = (vec![0usize; n], vec![0f32; n + 1]);
        let mut k = 0;
        (z[0], z[1]) = (f32::MIN, f32::MAX);
        let at = |q: usize| f[q] + (q * q) as f32;
        for q in 1..n {
            loop {
                let s = (at(q) - at(v[k])) / (2 * (q - v[k])) as f32;
                if s > z[k] || k == 0 && s <= z[0] {
                    k += 1;
                    (v[k], z[k], z[k + 1]) = (q, s, f32::MAX);
                    break;
                }
                k -= 1;
            }
        }
        k = 0;
        (0..n).map(|q| { while z[k + 1] < q as f32 { k += 1; } (q as f32 - v[k] as f32).powi(2) + f[v[k]] }).collect()
    }
    let mut d: Vec<f32> = m.iter().map(|x| if *x { 1e10 } else { 0.0 }).collect();
    d.par_chunks_mut(w).for_each(|r| r.copy_from_slice(&pass(r)));
    let cols: Vec<Vec<f32>> = (0..w).into_par_iter().map(|x| pass(&(0..h).map(|y| d[y * w + x]).collect::<Vec<_>>())).collect();
    (0..w * h).into_par_iter().map(|i| cols[i % w][i / w].sqrt()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distances() {
        let (w, h) = (23, 17);
        let m: Vec<bool> = (0..w * h).map(|i| !matches!(i, 5 | 200 | 390)).collect();
        for (i, d) in distance(&m, w, h).iter().enumerate() {
            let want = [5usize, 200, 390].iter().map(|j| ((i % w) as f32 - (j % w) as f32).hypot((i / w) as f32 - (j / w) as f32)).fold(f32::MAX, f32::min);
            assert!((d - want).abs() < 1e-3, "{i}: {d} {want}");
        }
        assert!(distance(&[true; 12], 4, 3).iter().all(|d| d.is_finite()));
    }
    #[test]
    fn a_ring_becomes_one_line() {
        let i = RgbImage::from_fn(600, 600, |x, y| image::Rgb(if (x as f32 - 300.0).hypot(y as f32 - 300.0) < 180.0 { [200, 40, 40] } else { [250, 250, 250] }));
        let s = strokes(&i, &GrayImage::from_pixel(600, 600, image::Luma([255])), 100);
        assert_eq!(s.len(), 1, "{:?}", s.iter().map(|l| (l.len(), l[0], l[l.len() - 1])).collect::<Vec<_>>());
        let long: f32 = s[0].windows(2).map(|p| dist(p[0], p[1])).sum();
        assert!((long - 1131.0).abs() < 60.0, "{long}");
        assert!(s[0].iter().all(|p| ((p.0 - 300.0).hypot(p.1 - 300.0) - 180.0).abs() < 2.5));
        // the pencil never leaves a mark on its way through the air
        let ink = ink(&[vec![(10.0, 10.0), (50.0, 10.0), (90.0, 10.0)], vec![(10.0, 80.0), (50.0, 80.0), (90.0, 80.0)]], 100, 100);
        assert!((0..100).all(|x| ink.dark[45 * 100 + x] == 0) && ink.dark[10 * 100 + 50] > 60 && ink.dark[80 * 100 + 50] > 60);
        // firm all the way, light only at the ends
        let round: Vec<Pt> = (0..900).map(|i| { let a = i as f32 / 900.0 * 6.0; (512.0 + 300.0 * a.cos(), 512.0 + 300.0 * a.sin()) }).collect();
        let o = super::ink(&[round], 1024, 1024);
        assert!((3..57).all(|k| { let a = k as f32 / 10.0; let (x, y) = ((512.0 + 300.0 * a.cos()) as usize, (512.0 + 300.0 * a.sin()) as usize); (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).any(|(i, j)| o.dark[(y + i - 1) * 1024 + x + j - 1] > 170) }));
        assert!(ink.step[10 * 100 + 50] < ink.step[80 * 100 + 50]);
    }
}
