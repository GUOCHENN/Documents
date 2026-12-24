//! Which part of a picture is the subject: GrabCut (Rother, Kolmogorov & Blake, 2004) with the maximum flow of
//! Boykov & Kolmogorov, on a reduced picture.
use crate::{Res, t};
use image::{GrayImage, Luma, RgbImage, imageops::{self, FilterType}};
use std::collections::VecDeque;

const SIDE: u32 = 520;
const GAMMA: f64 = 50.0;
type P = [f64; 3];

// ------------------------------------------------------------------------------------------------ maximum flow

#[derive(Clone)]
struct Node {
    parent: i32,
    first: u32,
    ts: u32,
    dist: u32,
    weight: f32,
    sink: bool,
    queued: bool,
}
struct Edge {
    to: u32,
    next: u32,
    weight: f32,
}
struct Graph {
    v: Vec<Node>,
    /// Edges come in pairs, so `e ^ 1` goes back. The first pair is empty: 0 means "none".
    e: Vec<Edge>,
}
const ROOT: i32 = -1;
const ORPHAN: i32 = -2;
impl Graph {
    fn new(n: usize) -> Graph {
        let none = || Edge { to: 0, next: 0, weight: 0.0 };
        Graph { v: vec![Node { parent: 0, first: 0, ts: 0, dist: 0, weight: 0.0, sink: false, queued: false }; n], e: vec![none(), none()] }
    }
    fn link(&mut self, a: usize, b: usize, w: f32) {
        for (a, b) in [(a, b), (b, a)] {
            let n = self.e.len() as u32;
            self.e.push(Edge { to: b as u32, next: self.v[a].first, weight: w });
            self.v[a].first = n;
        }
    }
    fn flow(&mut self) {
        let (v, e) = (&mut self.v, &mut self.e);
        let mut queue = VecDeque::new();
        for (i, x) in v.iter_mut().enumerate().filter(|x| x.1.weight != 0.0) {
            (x.dist, x.parent, x.sink, x.queued) = (1, ROOT, x.weight < 0.0, true);
            queue.push_back(i);
        }
        let mut orphans: Vec<usize> = vec![];
        let mut now = 0u32;
        loop {
            // both trees grow until they touch
            let mut bridge = 0usize;
            while let Some(&i) = queue.front() {
                if v[i].parent != 0 {
                    let s = usize::from(v[i].sink);
                    let mut k = v[i].first as usize;
                    while k != 0 {
                        if e[k ^ s].weight > 0.0 {
                            let u = e[k].to as usize;
                            let (ts, dist) = (v[i].ts, v[i].dist + 1);
                            if v[u].parent == 0 {
                                (v[u].sink, v[u].parent, v[u].ts, v[u].dist) = (s == 1, (k ^ 1) as i32, ts, dist);
                                if !v[u].queued {
                                    v[u].queued = true;
                                    queue.push_back(u);
                                }
                            } else if v[u].sink != (s == 1) {
                                bridge = k ^ s;
                                break;
                            } else if v[u].dist > dist && v[u].ts <= ts {
                                (v[u].parent, v[u].ts, v[u].dist) = ((k ^ 1) as i32, ts, dist);
                            }
                        }
                        k = e[k].next as usize;
                    }
                    if bridge != 0 {
                        break;
                    }
                }
                queue.pop_front();
                v[i].queued = false;
            }
            if bridge == 0 {
                return;
            }
            // as much as the way allows
            let mut least = e[bridge].weight;
            for k in [1usize, 0] {
                let mut i = e[bridge ^ k].to as usize;
                while v[i].parent > 0 {
                    let p = v[i].parent as usize;
                    least = least.min(e[p ^ k].weight);
                    i = e[p].to as usize;
                }
                least = least.min(v[i].weight.abs());
            }
            e[bridge].weight -= least;
            e[bridge ^ 1].weight += least;
            for k in [1usize, 0] {
                let mut i = e[bridge ^ k].to as usize;
                while v[i].parent > 0 {
                    let p = v[i].parent as usize;
                    e[p ^ k ^ 1].weight += least;
                    e[p ^ k].weight -= least;
                    if e[p ^ k].weight <= 0.0 {
                        e[p ^ k].weight = 0.0;
                        orphans.push(i);
                        v[i].parent = ORPHAN;
                    }
                    i = e[p].to as usize;
                }
                v[i].weight += if k == 1 { -least } else { least };
                if v[i].weight == 0.0 {
                    orphans.push(i);
                    v[i].parent = ORPHAN;
                }
            }
            // what was cut off looks for another way to its root
            now += 1;
            while let Some(i) = orphans.pop() {
                let s = usize::from(v[i].sink);
                let (mut best, mut by) = (u32::MAX, 0usize);
                let mut k = v[i].first as usize;
                while k != 0 {
                    let first = e[k].to as usize;
                    if e[k ^ s ^ 1].weight > 0.0 && v[first].sink == v[i].sink && v[first].parent != 0 {
                        let (mut u, mut d) = (first, 0u32);
                        let found = loop {
                            if v[u].ts == now {
                                d += v[u].dist;
                                break true;
                            }
                            d += 1;
                            match v[u].parent {
                                ORPHAN => break false,
                                ROOT => {
                                    (v[u].ts, v[u].dist) = (now, 1);
                                    break true;
                                }
                                p => u = e[p as usize].to as usize,
                            }
                        };
                        if found {
                            d += 1;
                            if d < best {
                                (best, by) = (d, k);
                            }
                            let mut u = first;
                            while v[u].ts != now {
                                d -= 1;
                                (v[u].ts, v[u].dist) = (now, d);
                                u = e[v[u].parent as usize].to as usize;
                            }
                        }
                    }
                    k = e[k].next as usize;
                }
                v[i].parent = by as i32;
                if by != 0 {
                    (v[i].ts, v[i].dist) = (now, best);
                    continue;
                }
                v[i].ts = 0;
                let mut k = v[i].first as usize;
                while k != 0 {
                    let u = e[k].to as usize;
                    let p = v[u].parent;
                    if v[u].sink == v[i].sink && p != 0 {
                        if e[k ^ s ^ 1].weight > 0.0 && !v[u].queued {
                            v[u].queued = true;
                            queue.push_back(u);
                        }
                        if p > 0 && e[p as usize].to as usize == i {
                            orphans.push(u);
                            v[u].parent = ORPHAN;
                        }
                    }
                    k = e[k].next as usize;
                }
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ colour models

#[derive(Clone, Copy, Default)]
struct Gauss {
    weight: f64,
    mean: P,
    inverse: [P; 3],
    /// weight / sqrt(det)
    scale: f64,
}
impl Gauss {
    fn at(&self, p: P) -> f64 {
        if self.weight <= 0.0 {
            return 0.0;
        }
        let d = [p[0] - self.mean[0], p[1] - self.mean[1], p[2] - self.mean[2]];
        let q: f64 = (0..3).map(|i| d[i] * (0..3).map(|j| self.inverse[i][j] * d[j]).sum::<f64>()).sum();
        self.scale * (-0.5 * q).exp()
    }
}
type Mix = [Gauss; 5];
fn learn(px: &[P], part: &[u8]) -> Mix {
    let mut out = Mix::default();
    for (k, g) in out.iter_mut().enumerate() {
        let (mut n, mut s, mut q) = (0f64, [0f64; 3], [[0f64; 3]; 3]);
        for p in px.iter().zip(part).filter(|x| usize::from(*x.1) == k).map(|x| x.0) {
            n += 1.0;
            for i in 0..3 {
                s[i] += p[i];
                for j in 0..3 {
                    q[i][j] += p[i] * p[j];
                }
            }
        }
        if n == 0.0 {
            continue;
        }
        let m = s.map(|x| x / n);
        // a little width keeps flat colours from becoming infinitely narrow
        let c: [P; 3] = std::array::from_fn(|i| std::array::from_fn(|j| q[i][j] / n - m[i] * m[j] + if i == j { 0.5 } else { 0.0 }));
        let co = |i: usize, j: usize| { let (a, b, x, y) = ((i + 1) % 3, (i + 2) % 3, (j + 1) % 3, (j + 2) % 3); c[a][x] * c[b][y] - c[a][y] * c[b][x] };
        let det = (0..3).map(|j| c[0][j] * co(0, j)).sum::<f64>().max(1e-9);
        *g = Gauss { weight: n / px.len() as f64, mean: m, inverse: std::array::from_fn(|i| std::array::from_fn(|j| co(j, i) / det)), scale: n / px.len() as f64 / det.sqrt() };
    }
    out
}
fn cluster(px: &[P]) -> Vec<u8> {
    let d = |a: &P, b: &P| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>();
    let mut c = vec![px[px.len() / 2]];
    while c.len() < 5 {
        let far = |p: &P| c.iter().map(|x| d(x, p)).fold(f64::MAX, f64::min);
        c.push(*px.iter().max_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(&px[0]));
    }
    let mut part = vec![0u8; px.len()];
    for _ in 0..8 {
        let mut s = [([0f64; 3], 0f64); 5];
        for (p, k) in px.iter().zip(&mut part) {
            *k = (0..5u8).min_by(|a, b| d(&c[*a as usize], p).total_cmp(&d(&c[*b as usize], p))).unwrap_or(0);
            let s = &mut s[*k as usize];
            (0..3).for_each(|i| s.0[i] += p[i]);
            s.1 += 1.0;
        }
        for (c, s) in c.iter_mut().zip(&s).filter(|x| x.1.1 > 0.0) {
            *c = s.0.map(|x| x / s.1);
        }
    }
    part
}

// ------------------------------------------------------------------------------------------------ the cut

/// 255 where the subject is. Works best for one whole subject on a calm background.
pub fn subject(rgb: &RgbImage) -> Res<GrayImage> {
    let (fw, fh) = rgb.dimensions();
    let unsure = || t("no se distingue bien el sujeto; dá una máscara con --mask", "无法可靠分出主体，请用 --mask 提供遮罩", "the subject cannot be told apart reliably; give a mask with --mask").to_string();
    if fw.min(fh) < 64 {
        return Err(unsure());
    }
    let (w, h) = crate::sheet::fit((fw, fh), SIDE.min(fw), SIDE.min(fh));
    let small = imageops::resize(rgb, w, h, FilterType::Triangle);
    let px: Vec<P> = small.pixels().map(|p| p.0.map(f64::from)).collect();
    let n = px.len();
    let (wi, hi) = (w as usize, h as usize);
    // outside this frame there is only background
    let outer: Vec<bool> = (0..n).map(|i| { let (x, y) = ((i % wi) as f64 / w as f64, (i / wi) as f64 / h as f64); !(0.04..0.96).contains(&x) || !(0.05..0.96).contains(&y) }).collect();
    let mut fore: Vec<bool> = outer.iter().map(|o| !o).collect();

    let steps = [(1usize, 0usize, 1.0), (0, 1, 1.0), (1, 1, std::f64::consts::SQRT_2), (usize::MAX, 1, std::f64::consts::SQRT_2)];
    let near = move |i: usize, (dx, dy, l): (usize, usize, f64)| {
        let (x, y) = ((i % wi).wrapping_add(dx), i / wi + dy);
        (x < wi && y < hi).then(|| (y * wi + x, l))
    };
    let diff = |a: usize, b: usize| (0..3).map(|k| (px[a][k] - px[b][k]).powi(2)).sum::<f64>();
    let (mut s, mut c) = (0.0, 0.0);
    for i in 0..n {
        for (j, _) in steps.iter().filter_map(|s| near(i, *s)) {
            s += diff(i, j);
            c += 1.0;
        }
    }
    let beta = if s > 0.0 { c / (2.0 * s) } else { 0.0 };

    let split = |fore: &[bool], want: bool| -> Vec<P> { px.iter().zip(fore).filter(|x| *x.1 == want).map(|x| *x.0).collect() };
    let (a, b) = (split(&fore, true), split(&fore, false));
    let (mut fg, mut bg) = (learn(&a, &cluster(&a)), learn(&b, &cluster(&b)));
    for _ in 0..5 {
        for (m, want) in [(&mut fg, true), (&mut bg, false)] {
            let l = split(&fore, want);
            if l.len() < 50 {
                return Err(unsure());
            }
            let part: Vec<u8> = l.iter().map(|p| (0..5u8).max_by(|a, b| m[*a as usize].at(*p).total_cmp(&m[*b as usize].at(*p))).unwrap_or(0)).collect();
            *m = learn(&l, &part);
        }
        let mut g = Graph::new(n);
        for i in 0..n {
            let cost = |m: &Mix| -(m.iter().map(|g| g.at(px[i])).sum::<f64>().max(1e-30)).ln();
            g.v[i].weight = if outer[i] { -9.0 * GAMMA as f32 } else { (cost(&bg) - cost(&fg)) as f32 };
            for (j, l) in steps.iter().filter_map(|s| near(i, *s)) {
                g.link(i, j, (GAMMA / l * (-beta * diff(i, j)).exp()) as f32);
            }
        }
        g.flow();
        let next: Vec<bool> = g.v.iter().map(|v| v.parent != 0 && !v.sink).collect();
        let same = next == fore;
        fore = next;
        if same {
            break;
        }
    }
    let mut m = GrayImage::from_fn(w, h, |x, y| Luma([if fore[y as usize * wi + x as usize] { 255 } else { 0 }]));
    // small holes close, crumbs go
    m = grow(&grow(&m, 2, true), 2, false);
    crumbs(&mut m);
    let share = m.pixels().filter(|p| p.0[0] > 0).count() as f64 / n as f64;
    if !(0.015..0.92).contains(&share) {
        return Err(unsure());
    }
    let soft = imageops::blur(&imageops::resize(&m, fw, fh, FilterType::Triangle), (fw as f32 / w as f32 * 0.6).max(0.3));
    Ok(GrayImage::from_fn(fw, fh, |x, y| Luma([if soft.get_pixel(x, y).0[0] > 127 { 255 } else { 0 }])))
}
/// A subject made of bright (`up`) or dark pixels, `r` wider on every side.
pub fn grow(m: &GrayImage, r: i64, up: bool) -> GrayImage {
    let (w, h) = (i64::from(m.width()), i64::from(m.height()));
    let pass = |m: &GrayImage, dx: i64, dy: i64| GrayImage::from_fn(m.width(), m.height(), |x, y| {
        let l = (-r..=r).map(|k| m.get_pixel((i64::from(x) + k * dx).clamp(0, w - 1) as u32, (i64::from(y) + k * dy).clamp(0, h - 1) as u32).0[0]);
        Luma([if up { l.max() } else { l.min() }.unwrap_or(0)])
    });
    pass(&pass(m, 1, 0), 0, 1)
}
/// Takes away pieces smaller than a fortieth of the largest one.
fn crumbs(m: &mut GrayImage) {
    let (w, h) = m.dimensions();
    let mut id = vec![0u32; (w * h) as usize];
    let mut sizes = vec![0usize];
    for s in 0..id.len() {
        if id[s] != 0 || m.as_raw()[s] == 0 {
            continue;
        }
        let k = sizes.len() as u32;
        let (mut todo, mut n) = (vec![s], 0);
        id[s] = k;
        while let Some(i) = todo.pop() {
            n += 1;
            let (x, y) = (i as u32 % w, i as u32 / w);
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < w && ny < h {
                    let j = (ny * w + nx) as usize;
                    if id[j] == 0 && m.as_raw()[j] != 0 {
                        id[j] = k;
                        todo.push(j);
                    }
                }
            }
        }
        sizes.push(n);
    }
    let most = sizes.iter().copied().max().unwrap_or(0);
    for (p, i) in m.pixels_mut().zip(&id) {
        if sizes[*i as usize] * 40 < most {
            p.0[0] = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Edmonds–Karp on a full matrix, slow and plain, as a second opinion.
    fn plain(n: usize, links: &[(usize, usize, f32)], w: &[f32]) -> f64 {
        let mut c = vec![vec![0f64; n + 2]; n + 2];
        for &(a, b, x) in links { c[a][b] += f64::from(x); c[b][a] += f64::from(x); }
        for (i, x) in w.iter().enumerate() { if *x > 0.0 { c[n][i] = f64::from(*x) } else { c[i][n + 1] = f64::from(-*x) } }
        let mut sum = 0.0;
        loop {
            let mut from = vec![usize::MAX; n + 2];
            let mut q = VecDeque::from([n]);
            from[n] = n;
            while let Some(i) = q.pop_front() { for j in 0..n + 2 { if from[j] == usize::MAX && c[i][j] > 1e-6 { from[j] = i; q.push_back(j); } } }
            if from[n + 1] == usize::MAX { return sum; }
            let (mut j, mut m) = (n + 1, f64::MAX);
            while j != n { m = m.min(c[from[j]][j]); j = from[j]; }
            j = n + 1;
            while j != n { c[from[j]][j] -= m; c[j][from[j]] += m; j = from[j]; }
            sum += m;
        }
    }
    #[test]
    fn the_flow_is_the_smallest_cut() {
        let mut r = 7u32;
        let mut rnd = move |n: u32| { r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (r >> 12) % n };
        for _ in 0..300 {
            let n = 2 + rnd(14) as usize;
            let links: Vec<_> = (0..rnd(40)).map(|_| (rnd(n as u32) as usize, rnd(n as u32) as usize, rnd(20) as f32)).filter(|l| l.0 != l.1).collect();
            let w: Vec<f32> = (0..n).map(|_| rnd(41) as f32 - 20.0).collect();
            let mut g = Graph::new(n);
            for (i, x) in w.iter().enumerate() { g.v[i].weight = *x; }
            for l in &links { g.link(l.0, l.1, l.2); }
            g.flow();
            let side: Vec<bool> = g.v.iter().map(|v| v.parent != 0 && !v.sink).collect();
            let cut: f64 = links.iter().filter(|l| side[l.0] != side[l.1]).map(|l| f64::from(l.2)).sum::<f64>() + w.iter().enumerate().filter(|(i, x)| (**x > 0.0) != side[*i]).map(|x| f64::from(x.1.abs())).sum::<f64>();
            assert!((cut - plain(n, &links, &w)).abs() < 1e-3);
        }
    }
    #[test]
    fn a_ball_on_a_table() {
        let inside = |x: u32, y: u32| (f64::from(x) - 330.0).hypot(f64::from(y) - 260.0) < 130.0;
        let i = RgbImage::from_fn(640, 480, |x, y| { let n = ((x * 31 + y * 17) % 13) as u8; image::Rgb(if inside(x, y) { [190 + n, 60 + n, 40] } else { [225 + n, 220 + n, 210 + n] }) });
        let m = subject(&i).unwrap();
        let wrong = m.enumerate_pixels().filter(|(x, y, p)| (p.0[0] > 0) != inside(*x, *y)).count();
        assert!(wrong < 640 * 480 / 150, "{wrong}");
        assert!(subject(&RgbImage::from_pixel(300, 300, image::Rgb([9, 9, 9]))).is_err());
        assert!(subject(&RgbImage::new(20, 300)).is_err());
    }
}
