//! Covers, cut to the size they are drawn at off the screen's thread, and the page's background
//! and colors from the playing one (as `analyse` and what follows it in raspi/web/app.js).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use image::RgbImage;
use image::imageops::FilterType;
use slint::{Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};

use crate::api::Api;

/// All covers kept, those out of sight too. Drawn by the graphics chip they are twice in memory.
const CACHE: usize = if cfg!(feature = "gpu") { 20 << 20 } else { 30 << 20 };
/// How long one that didn't come is left alone.
pub const AGAIN: Duration = Duration::from_secs(15);
/// And how often it is asked for, until a page is opened: some songs have none.
const TRIES: u8 = 5;
/// How wide the player's own are, unless it is asked for a large one.
const USUAL: u32 = 226;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    /// What the player knows it by; a second one on its own line is tried when the first has none.
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub radius: u32,
    /// Darker toward the foot, for the name on an artist's picture.
    pub shade: bool,
}

pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;
type Wanted = Arc<(Mutex<Vec<Key>>, Condvar)>;

struct Kept {
    image: slint::Image,
    bytes: usize,
    used: u64,
}

pub struct Covers {
    kept: HashMap<Key, Kept>,
    /// Those that didn't come, and when.
    failed: HashMap<Key, (Instant, u8)>,
    loading: HashSet<Key>,
    wanted: Wanted,
    turn: u64,
}

/// Where the player has a cover, for the size it is drawn at.
pub fn path(id: &str, width: u32) -> String {
    let large = if width > USUAL * 5 / 4 && !id.starts_with("banner-") { if id.contains('?') { "&size=large" } else { "?size=large" } } else { "" };
    format!("cover/{id}{large}")
}

impl Covers {
    /// `done` gets each cover, or None, on a thread of its own.
    pub fn new(api: &Api, done: fn(Key, Option<Pixels>)) -> Self {
        let wanted = Wanted::default();
        // Two: one waiting on the network leaves the other to decode.
        for _ in 0..2 {
            let (api, wanted) = (api.clone(), wanted.clone());
            std::thread::spawn(move || {
                loop {
                    let key = {
                        let (list, more) = &*wanted;
                        let mut list = more.wait_while(list.lock().unwrap(), |l| l.is_empty()).unwrap();
                        list.remove(0)
                    };
                    let pixels = key.id.split('\n').filter(|id| !id.is_empty()).find_map(|id| api.bytes(&path(id, key.width), None).ok()).and_then(|b| cut(&b, &key));
                    done(key, pixels);
                }
            });
        }
        Self { kept: HashMap::new(), failed: HashMap::new(), loading: HashSet::new(), wanted, turn: 0 }
    }

    /// The cover if it is there.
    pub fn get(&mut self, key: &Key) -> Option<slint::Image> {
        self.turn += 1;
        let kept = self.kept.get_mut(key)?;
        kept.used = self.turn;
        Some(kept.image.clone())
    }

    /// What the screen is missing now, nearest first. Older wishes nobody began on are dropped.
    /// True when some of them failed a moment ago, and wait for another try.
    pub fn want(&mut self, mut keys: Vec<Key>) -> bool {
        let (list, more) = &*self.wanted;
        let mut list = list.lock().unwrap();
        for old in list.drain(..) {
            self.loading.remove(&old);
        }
        let mut waits = false;
        keys.retain(|k| {
            let failed = self.failed.get(k).is_some_and(|(at, tries)| {
                let early = at.elapsed() < AGAIN;
                waits |= early && *tries < TRIES;
                early || *tries >= TRIES
            });
            !k.id.is_empty() && !failed && !self.kept.contains_key(k) && self.loading.insert(k.clone())
        });
        *list = keys;
        more.notify_all();
        waits
    }

    pub fn put(&mut self, key: Key, pixels: Option<Pixels>) -> Option<slint::Image> {
        self.loading.remove(&key);
        let Some(pixels) = pixels else {
            let tries = self.failed.get(&key).map_or(0, |f| f.1) + 1;
            self.failed.insert(key, (Instant::now(), tries));
            return None;
        };
        self.failed.remove(&key);
        let bytes = pixels.as_bytes().len();
        let image = slint::Image::from_rgba8_premultiplied(pixels);
        self.turn += 1;
        self.kept.insert(key, Kept { image: image.clone(), bytes, used: self.turn });
        while self.kept.values().map(|k| k.bytes).sum::<usize>() > CACHE {
            let Some(old) = self.kept.iter().min_by_key(|(_, k)| k.used).map(|(key, _)| key.clone()) else { break };
            self.kept.remove(&old);
        }
        Some(image)
    }

    /// Covers that failed get another try now.
    pub fn forgive(&mut self) {
        self.failed.clear();
    }
}

/// The picture filling `key`'s size, its corners rounded.
pub fn cut(bytes: &[u8], key: &Key) -> Option<Pixels> {
    let (w, h) = (key.width.max(1), key.height.max(1));
    let picture = image::load_from_memory(bytes).ok()?.resize_to_fill(w, h, FilterType::Triangle).to_rgb8();
    let mut out = Pixels::new(w, h);
    let radius = key.radius as f32;
    for (i, (p, to)) in picture.pixels().zip(out.make_mut_slice()).enumerate() {
        let (x, y) = (i as u32 % w, i as u32 / w);
        let edge = |v: u32, n: u32| (radius - (v.min(n - 1 - v) as f32 + 0.5)).max(0.0);
        let (dx, dy) = (edge(x, w), edge(y, h));
        let alpha = if dx > 0.0 && dy > 0.0 { (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) } else { 1.0 };
        let light = if key.shade { 1.0 - 0.85 * ((y as f32 / h as f32 - 0.4) / 0.6).max(0.0) } else { 1.0 };
        let [r, g, b] = p.0.map(|v| (f32::from(v) * alpha * light) as u8);
        *to = Rgba8Pixel { r, g, b, a: (255.0 * alpha) as u8 };
    }
    Some(out)
}

type Rgb = [f32; 3];

/// The page's background for a song, and the colors on it.
pub struct Look {
    /// At the screen's size with its shade in it; or small and undimmed, for the graphics chip to
    /// draw large. None then: no cover.
    pub backdrop: Option<SharedPixelBuffer<Rgb8Pixel>>,
    /// How strongly it shows behind the pages and in Now playing.
    pub dims: [f32; 2],
    pub knob: [u8; 3],
    pub accent: [u8; 3],
    pub on_accent: [u8; 3],
    /// The playing title, on the pages and in Now playing.
    pub lit: [[u8; 3]; 2],
}

const BG: Rgb = [12.0, 10.0, 14.0];
const SIDE: usize = 64;

fn luma(c: Rgb) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Relative luminance, 0 to 1 (WCAG).
fn glow(c: Rgb) -> f32 {
    let [r, g, b] = c.map(|v| if v / 255.0 <= 0.040_45 { v / 255.0 / 12.92 } else { ((v / 255.0 + 0.055) / 1.055).powf(2.4) });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: Rgb, b: Rgb) -> f32 {
    (glow(a).max(glow(b)) + 0.05) / (glow(a).min(glow(b)) + 0.05)
}

/// The accent, and how colorful the cover is (0 to 1): the strongest hue of its bright, vivid
/// pixels; without one its mean, faded to gray as the color drains.
fn analyse(px: &[Rgb]) -> (Rgb, f32) {
    let n = px.len() as f32;
    let (mut sum, mut bins, mut chroma, mut vivid) = ([0.0; 3], [[0.0f32; 5]; 12], 0.0, 0.0);
    for p in px {
        let [r, g, b] = p.map(|v| v / 255.0);
        let max = r.max(g).max(b);
        let d = max - r.min(g).min(b);
        for (s, v) in sum.iter_mut().zip([r, g, b]) {
            *s += v;
        }
        chroma += d;
        if max <= 0.45 {
            continue;
        }
        let score = (d / max).powi(2) * (1.0 - (max - 0.75).abs()) * smooth(0.45, 0.6, max);
        if score <= 0.05 {
            continue;
        }
        let hue = if max == r { ((g - b) / d + 6.0) % 6.0 } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        for (s, v) in bins[((hue * 2.0) as usize).min(11)].iter_mut().zip([r * score, g * score, b * score, score, 1.0]) {
            *s += v;
        }
        vivid += 1.0;
    }
    let mean = sum.map(|v| v / n * 255.0);
    let color = smooth(0.05, 0.26, (chroma / n + vivid / n * 0.35).min(1.0));
    let lift = |c: Rgb, cap: f32| {
        let k = (220.0 / c.into_iter().fold(1.0, f32::max)).max(1.0).min(cap);
        c.map(|v| (v * k).min(255.0))
    };
    let best = (0..12)
        .filter_map(|i| {
            let group: [f32; 5] = std::array::from_fn(|c| bins[i][c] + bins[(i + 11) % 12][c] + bins[(i + 1) % 12][c]);
            (group[3] > 0.0 && bins[i][3] * 4.0 >= group[3] && group[4] / n >= 0.015).then_some(group)
        })
        .max_by(|a, b| a[3].total_cmp(&b[3]));
    if let Some(g) = best {
        return (lift([g[0], g[1], g[2]].map(|v| v / g[3] * 255.0), 3.5), color);
    }
    let gray = if luma(mean) > 153.0 { 140.0 } else { 210.0 };
    (mix([gray; 3], lift(mean, 3.0), (color * 2.0).min(1.0)), color)
}

fn blur(px: &[Rgb]) -> Vec<Rgb> {
    const R: isize = 6;
    let mut px = px.to_vec();
    for (step, line) in [(1, SIDE), (SIDE, 1)] {
        let mut out = px.clone();
        for l in 0..SIDE {
            let at = |i: isize| px[l * line + i.clamp(0, SIDE as isize - 1) as usize * step];
            let mut sum = [0.0; 3];
            for i in -R..=R {
                sum = std::array::from_fn(|c| sum[c] + at(i)[c]);
            }
            for i in 0..SIDE as isize {
                out[l * line + i as usize * step] = sum.map(|v| v / (2 * R + 1) as f32);
                sum = std::array::from_fn(|c| sum[c] + at(i + R + 1)[c] - at(i - R)[c]);
            }
        }
        px = out;
    }
    px
}

/// The cover tinted toward its own accent, blurred and dimmed, under a shade that deepens downward.
/// Without a cover: the usual red, faintly, from the top. `size`: None for the graphics chip.
pub fn look(cover: Option<&[u8]>, size: Option<(u32, u32)>) -> Look {
    let picture: Option<RgbImage> = cover.and_then(|b| image::load_from_memory(b).ok()).map(|i| i.resize_exact(SIDE as u32, SIDE as u32, FilterType::Triangle).to_rgb8());
    let Some(picture) = picture else {
        let red = [255.0, 48.0, 72.0];
        let backdrop = size.map(|(width, height)| paint(width, height, |_, y| mix(mix(BG, red, 0.18), BG, y)));
        return Look { backdrop, dims: [0.0; 2], accent: [255, 48, 72], on_accent: [255; 3], knob: [255; 3], lit: [lighten(red, mix(BG, red, 0.18)); 2] };
    };
    let px: Vec<Rgb> = picture.pixels().map(|p| p.0.map(f32::from)).collect();
    let n = px.len() as f32;
    let (accent, color) = analyse(&px);
    // An accent needs some light to read on the dark page.
    let shown = mix(accent, [255.0; 3], ((90.0 - luma(accent)) / (255.0 - luma(accent)).max(1.0)).clamp(0.0, 1.0));

    let bright = px.iter().map(|p| luma(*p)).sum::<f32>() / n / 255.0;
    let peak = |c: Rgb| c.into_iter().fold(0.0, f32::max);
    let level = px.iter().map(|p| peak(*p)).sum::<f32>() / n;
    let k = 1f32.min(110.0 / luma(accent).max(1.0)).min(level / peak(accent).max(1.0));
    let mut soft: Vec<Rgb> = px
        .iter()
        .map(|p| {
            let pull = (1.0 - smooth(0.0, 0.5, luma(*p) / 255.0)) * 0.45 * color;
            mix(*p, accent.map(|v| v * k), pull).map(|v| (v / 255.0).max(0.0).powf(2.2))
        })
        .collect();
    for _ in 0..3 {
        soft = blur(&soft);
    }
    for p in &mut soft {
        let c = p.map(|v| 255.0 * v.max(0.0).powf(1.0 / 2.2));
        *p = c.map(|v| (luma(c) + (v - luma(c)) * 1.5).clamp(0.0, 255.0));
    }
    // A bright cover is dimmed further, for the white text.
    let dims = [0.5, 0.85].map(|dim| {
        let shine = bright * dim * 0.7;
        dim * if shine > 0.2 { (0.2 + 0.1 * (1.0 - ((0.2 - shine) / 0.1).exp())) / shine } else { 1.0 }
    });
    let mut light: Vec<Rgb> = soft.clone();
    light.sort_by(|a, b| glow(*a).total_cmp(&glow(*b)));
    let light = light[(light.len() - 1) * 9 / 10];
    let lit = [lighten(shown, light.map(|v| v * dims[0] * 0.88)), lighten(shown, light.map(|v| v * dims[1] * 0.82))];

    let large = |(width, height)| paint(width, height, |x, y| {
        // The middle of it, as large as the web page draws it.
        let place = |v: f32| ((v - 0.5) / 1.3 + 0.5) * (SIDE - 1) as f32;
        let (x, y0) = (place(x), place(y));
        let (i, j) = (x as usize, y0 as usize);
        let at = |i: usize, j: usize| soft[j.min(SIDE - 1) * SIDE + i.min(SIDE - 1)];
        let (fx, fy) = (x.fract(), y0.fract());
        let c = mix(mix(at(i, j), at(i + 1, j), fx), mix(at(i, j + 1), at(i + 1, j + 1), fx), fy);
        mix(BG, c, dims[0]).map(|v| v * (0.88 - 0.43 * y))
    });
    let small = || {
        let mut out = SharedPixelBuffer::<Rgb8Pixel>::new(SIDE as u32, SIDE as u32);
        for (to, [r, g, b]) in out.make_mut_slice().iter_mut().zip(soft.iter().map(|p| p.map(|v| v.round() as u8))) {
            *to = Rgb8Pixel { r, g, b };
        }
        out
    };
    let backdrop = Some(size.map_or_else(small, large));
    let accent = shown.map(|v| v.round() as u8);
    // As the web page: a switch's knob, white on all but a bright accent.
    let knob = if shown.iter().sum::<f32>() > 620.0 { [24; 3] } else { [255; 3] };
    Look { backdrop, dims, accent, on_accent: if luma(shown) > 125.0 { [15; 3] } else { [255; 3] }, knob, lit }
}

/// The accent with only as much white as it takes to read on its row over `behind` (4.5:1).
fn lighten(accent: Rgb, behind: Rgb) -> [u8; 3] {
    let row = mix(behind, [255.0; 3], 0.12);
    let all = (0..=64).map(|n| mix(accent, [255.0; 3], n as f32 / 64.0));
    all.into_iter().find(|c| contrast(*c, row) >= 4.5).unwrap_or([255.0; 3]).map(|v| v.round() as u8)
}

fn paint(width: u32, height: u32, color: impl Fn(f32, f32) -> Rgb) -> SharedPixelBuffer<Rgb8Pixel> {
    // Half a step of noise in an even pattern, or the slow gradients show as bands.
    const NOISE: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
    let mut out = SharedPixelBuffer::<Rgb8Pixel>::new(width.max(1), height.max(1));
    for (y, line) in out.make_mut_slice().chunks_mut(width.max(1) as usize).enumerate() {
        // Every fourth column is worked out, those between follow from it: nothing here changes faster.
        let v = y as f32 / height as f32;
        let mut from = color(0.0, v);
        for (n, four) in line.chunks_mut(4).enumerate() {
            let to = color(((n + 1) * 4) as f32 / width as f32, v);
            for (i, p) in four.iter_mut().enumerate() {
                let [r, g, b] = mix(from, to, i as f32 / 4.0).map(|c| (c + NOISE[y % 4 * 4 + i] / 16.0) as u8);
                *p = Rgb8Pixel { r, g, b };
            }
            from = to;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(color: [u8; 3]) -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        RgbImage::from_pixel(8, 8, image::Rgb(color)).write_to(&mut png, image::ImageFormat::Png).unwrap();
        png.into_inner()
    }

    fn key(id: &str, radius: u32) -> Key {
        Key { id: id.into(), width: 100, height: 100, radius, shade: false }
    }

    fn none() -> Covers {
        Covers { kept: HashMap::new(), failed: HashMap::new(), loading: HashSet::new(), wanted: Wanted::default(), turn: 0 }
    }

    #[test]
    fn a_cover_that_did_not_come_is_asked_for_again_later() {
        let mut covers = none();
        let k = key("a", 0);
        assert!(!covers.want(vec![k.clone()]));
        covers.wanted.0.lock().unwrap().clear();
        assert!(covers.put(k.clone(), None).is_none());
        // Not on every scroll.
        assert!(covers.want(vec![k.clone()]) && covers.wanted.0.lock().unwrap().is_empty());
        covers.failed.get_mut(&k).unwrap().0 -= AGAIN;
        assert!(!covers.want(vec![k.clone()]));
        assert_eq!(*covers.wanted.0.lock().unwrap(), std::slice::from_ref(&k));
        // Not for good either, until a page is opened.
        for _ in 1..TRIES {
            covers.wanted.0.lock().unwrap().clear();
            covers.put(k.clone(), None);
        }
        covers.failed.get_mut(&k).unwrap().0 -= AGAIN;
        assert!(!covers.want(vec![k.clone()]) && covers.wanted.0.lock().unwrap().is_empty());
        covers.forgive();
        covers.want(vec![k.clone()]);
        assert_eq!(*covers.wanted.0.lock().unwrap(), [k]);
    }

    #[test]
    fn only_a_large_cover_is_asked_for_large() {
        assert_eq!([path("a", 180), path("a", 400), path("account?n=1", 400), path("banner-a", 900)], ["cover/a", "cover/a?size=large", "cover/account?n=1&size=large", "cover/banner-a"]);
    }

    #[test]
    fn a_cover_is_cut_to_a_circle() {
        let pixels = cut(&png([44, 87, 220]), &key("a", 50)).unwrap();
        let alpha = |x: usize, y: usize| pixels.as_slice()[y * 100 + x].a;
        assert_eq!((alpha(0, 0), alpha(50, 0) > 250, alpha(50, 50), alpha(99, 99)), (0, true, 255, 0));
    }

    #[test]
    fn text_reads_on_any_covers_colors() {
        for color in [[44, 87, 220], [255, 255, 255], [0, 0, 0], [250, 220, 30]] {
            let look = look(Some(&png(color)), Some((64, 36)));
            for p in look.backdrop.as_ref().unwrap().as_slice() {
                let behind = [p.r, p.g, p.b].map(f32::from);
                assert!(contrast([242.0, 240.0, 245.0], behind) > 5.5, "{color:?} {behind:?}");
                assert!(contrast(look.lit[0].map(f32::from), behind) >= 4.5, "{color:?} {behind:?} {:?}", look.lit[0]);
            }
        }
    }

    #[test]
    fn the_covers_kept_stay_under_their_limit() {
        let mut covers = none();
        let mb = || Some(Pixels::new(512, 512));
        for i in 0..40 {
            covers.put(key(&i.to_string(), 0), mb());
            covers.get(&key("0", 0));
        }
        assert!(covers.kept.values().map(|k| k.bytes).sum::<usize>() <= CACHE);
        // The one looked at all along is still there, one never looked at again is not.
        assert!(covers.get(&key("0", 0)).is_some() && covers.get(&key("1", 0)).is_none());
        // Only what is missing is asked for, and an older wish makes way.
        covers.want(vec![key("0", 0), key("1", 0)]);
        covers.want(vec![key("2", 0)]);
        assert_eq!(*covers.wanted.0.lock().unwrap(), [key("2", 0)]);
    }
}
