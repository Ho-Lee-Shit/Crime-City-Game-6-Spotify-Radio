//! Draws the phone app's picture on the CPU (tiny-skia): the Luau script sends its drawing
//! as text, one shape a line, only when something changed. No VISE drawing call is involved,
//! so the 3D phone does not depend on VISE's version.
//!
//! Lines (numbers separated by spaces, colour RRGGBBAA):
//!   r x y w h colour rounding            filled rectangle
//!   o x y w h colour rounding thickness  outlined rectangle
//!   l x1 y1 x2 y2 colour thickness       line
//!   t x y size bold colour text...       text, y = top of the line (as ImGui draws it)
//!   i x y w h alpha path                 png / jpg under the scripts folder

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;
use tiny_skia::{FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};

pub const W: u32 = 512;
pub const H: u32 = 1024;
const MAX_IMAGES: usize = 12;
const MAX_IMAGE_BYTES: u64 = 8 << 20;

struct Font {
    data: Vec<u8>,
    glyphs: HashMap<char, (Option<tiny_skia::Path>, f32)>, // outline and advance, in font units
    ascent: f32,
    height: f32, // ascent - descent: ImGui's font size is this height in pixels
}

struct Outline(PathBuilder);

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y)
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, -b, x, -y)
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, -b, c, -d, x, -y)
    }
    fn close(&mut self) {
        self.0.close()
    }
}

impl Font {
    fn load(path: &Path) -> Option<Font> {
        let data = std::fs::read(path).ok()?;
        let f = ttf_parser::Face::parse(&data, 0).ok()?;
        let (ascent, height) = (f.ascender() as f32, f.ascender() as f32 - f.descender() as f32);
        (height > 0.0).then(|| Font { data: data.clone(), glyphs: HashMap::new(), ascent, height })
    }

    /// A missing glyph is an empty one, half a line wide.
    fn glyph(&mut self, c: char) -> &(Option<tiny_skia::Path>, f32) {
        let (data, height) = (&self.data, self.height);
        self.glyphs.entry(c).or_insert_with(|| {
            let made = ttf_parser::Face::parse(data, 0).ok().and_then(|f| {
                let g = f.glyph_index(c)?;
                let mut o = Outline(PathBuilder::new());
                let _ = f.outline_glyph(g, &mut o);
                Some((o.0.finish(), f.glyph_hor_advance(g)? as f32))
            });
            made.unwrap_or((None, height * 0.5))
        })
    }
}

struct Image {
    modified: Option<SystemTime>,
    pix: Option<Pixmap>,
    used: u64,
}

pub struct Raster {
    root: PathBuf, // the scripts folder: images are read under it only
    fonts: [Option<Font>; 2], // regular, bold
    images: HashMap<String, Image>,
    clock: u64,
    pix: Pixmap,
}

fn paint(c: [u8; 4]) -> Paint<'static> {
    let mut p = Paint { anti_alias: true, ..Default::default() };
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    p
}

fn colour(s: &str) -> Option<[u8; 4]> {
    (s.len() == 8).then_some(())?;
    Some(u32::from_str_radix(s, 16).ok()?.to_be_bytes())
}

fn num(s: Option<&str>) -> Option<f32> {
    s?.parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() < 16384.0)
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let rect = Rect::from_xywh(x, y, w, h)?;
    if r < 0.5 {
        return Some(PathBuilder::from_rect(rect));
    }
    let k = r * 0.447_715; // distance from the corner to a cubic's control point
    let (x2, y2) = (x + w, y + h);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x2 - r, y);
    p.cubic_to(x2 - k, y, x2, y + k, x2, y + r);
    p.line_to(x2, y2 - r);
    p.cubic_to(x2, y2 - k, x2 - k, y2, x2 - r, y2);
    p.line_to(x + r, y2);
    p.cubic_to(x + k, y2, x, y2 - k, x, y2 - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish()
}

/// A path the script may read: relative, inside the scripts folder.
fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    (!rel.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))).then(|| root.join(p))
}

fn decode(path: &Path) -> Option<Pixmap> {
    if std::fs::metadata(path).ok()?.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    if data.starts_with(b"\x89PNG") {
        return Pixmap::decode_png(&data).ok();
    }
    if !data.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};
    let options = DecoderOptions::default().set_max_width(4096).set_max_height(4096).jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(&data, options);
    let px = d.decode().ok()?;
    let (w, h) = d.dimensions()?;
    Pixmap::from_vec(px, tiny_skia::IntSize::from_wh(w as u32, h as u32)?)
}

/// Halves a picture while it is at least twice the size it is drawn at (bilinear alone would shimmer).
fn shrink(mut src: Pixmap, w: f32, h: f32) -> Pixmap {
    while src.width() as f32 >= 2.0 * w && src.height() as f32 >= 2.0 * h && src.width() > 3 && src.height() > 3 {
        let (nw, nh) = (src.width() as usize / 2, src.height() as usize / 2);
        let Some(mut out) = Pixmap::new(nw as u32, nh as u32) else { break };
        let stride = src.width() as usize * 4;
        let (s, o) = (src.data(), out.data_mut());
        for y in 0..nh {
            for x in 0..nw {
                let a = 2 * y * stride + 8 * x;
                for c in 0..4 {
                    let sum = [a, a + 4, a + stride, a + stride + 4].iter().map(|i| s[i + c] as u16).sum::<u16>();
                    o[(y * nw + x) * 4 + c] = (sum / 4) as u8;
                }
            }
        }
        src = out;
    }
    src
}

impl Raster {
    pub fn new(root: PathBuf) -> Raster {
        let dir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into()).join("Fonts");
        Raster {
            root,
            fonts: [Font::load(&dir.join("segoeui.ttf")), Font::load(&dir.join("segoeuib.ttf"))],
            images: HashMap::new(),
            clock: 0,
            pix: Pixmap::new(W, H).expect("a fixed size"),
        }
    }

    /// Glyph widths for the script's layout: "code:width,..." per font, width in 1/10000 of
    /// the font size, in pieces that fit VISE's 4 KB event strings.
    pub fn widths(&mut self, bold: bool) -> Vec<String> {
        let Some(f) = self.fonts[bold as usize].as_mut() else { return Vec::new() };
        let mut out = vec![String::new()];
        for c in (0x20..0x250).chain(0x370..0x500).filter_map(char::from_u32).chain("‘’“”–—…€•".chars()) {
            let w = (f.glyph(c).1 / f.height * 10000.0).round() as u32;
            if out[out.len() - 1].len() > 3900 {
                out.push(String::new());
            }
            let last = out.len() - 1;
            out[last].push_str(&format!("{}:{w},", c as u32));
        }
        out
    }

    fn image(&mut self, rel: &str, w: f32, h: f32) -> Option<Pixmap> {
        let path = inside(&self.root, rel)?;
        let key = format!("{rel}|{}x{}", w as u32, h as u32);
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        self.clock += 1;
        if self.images.get(&key).is_none_or(|i| i.modified != modified || modified.is_none()) {
            if self.images.len() >= MAX_IMAGES {
                if let Some(old) = self.images.iter().min_by_key(|(_, v)| v.used).map(|(k, _)| k.clone()) {
                    self.images.remove(&old);
                }
            }
            let pix = decode(&path).map(|p| shrink(p, w, h));
            self.images.insert(key.clone(), Image { modified, pix, used: 0 });
        }
        let e = self.images.get_mut(&key)?;
        e.used = self.clock;
        e.pix.clone()
    }

    fn shape(&mut self, line: &str) -> Option<()> {
        let (kind, rest) = line.split_once(' ')?;
        let id = Transform::identity();
        let stroke = |w: f32| Stroke { width: w.max(0.5), ..Default::default() };
        match kind {
            "r" | "o" => {
                let mut p = rest.split(' ');
                let (x, y, w, h) = (num(p.next())?, num(p.next())?, num(p.next())?, num(p.next())?);
                let c = paint(colour(p.next()?)?);
                let path = rounded(x, y, w, h, num(p.next())?)?;
                if kind == "r" {
                    self.pix.fill_path(&path, &c, FillRule::Winding, id, None);
                } else {
                    self.pix.stroke_path(&path, &c, &stroke(num(p.next())?), id, None);
                }
            }
            "l" => {
                let mut p = rest.split(' ');
                let (x1, y1, x2, y2) = (num(p.next())?, num(p.next())?, num(p.next())?, num(p.next())?);
                let c = paint(colour(p.next()?)?);
                let mut b = PathBuilder::new();
                b.move_to(x1, y1);
                b.line_to(x2, y2);
                self.pix.stroke_path(&b.finish()?, &c, &stroke(num(p.next())?), id, None);
            }
            "t" => {
                let mut p = rest.splitn(6, ' ');
                let (mut x, y, size) = (num(p.next())?, num(p.next())?, num(p.next())?);
                let bold = p.next()? == "1";
                let c = paint(colour(p.next()?)?);
                let text = p.next()?;
                let font = self.fonts[bold as usize].as_mut()?;
                let k = size / font.height;
                let base = y + font.ascent * k;
                for ch in text.chars().take(300) {
                    let (path, advance) = font.glyph(ch);
                    if let Some(path) = path {
                        self.pix.fill_path(path, &c, FillRule::Winding, Transform::from_row(k, 0.0, 0.0, k, x, base), None);
                    }
                    x += advance * k;
                    if x > W as f32 {
                        break;
                    }
                }
            }
            "i" => {
                let mut p = rest.splitn(6, ' ');
                let (x, y, w, h, a) = (num(p.next())?, num(p.next())?, num(p.next())?, num(p.next())?, num(p.next())?);
                if w < 1.0 || h < 1.0 {
                    return None;
                }
                let img = self.image(p.next()?, w, h)?;
                let t = Transform::from_row(w / img.width() as f32, 0.0, 0.0, h / img.height() as f32, x, y);
                let pp = PixmapPaint { opacity: a.clamp(0.0, 1.0), quality: FilterQuality::Bilinear, ..Default::default() };
                self.pix.draw_pixmap(0, 0, img.as_ref(), &pp, t, None);
            }
            _ => return None,
        }
        Some(())
    }

    /// One picture: 512x1024 RGBA, opaque. A line it cannot read is skipped.
    pub fn draw<'a>(&mut self, lines: impl Iterator<Item = &'a str>) -> &[u8] {
        self.pix.fill(tiny_skia::Color::BLACK);
        for line in lines.take(2000) {
            let _ = self.shape(line);
        }
        self.pix.data()
    }

    /// The last picture, for tests and previews.
    pub fn png(&self) -> Vec<u8> {
        self.pix.encode_png().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_shapes_text_and_images() {
        let dir = std::env::temp_dir().join(format!("phone-raster-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("app")).unwrap();
        let mut img = Pixmap::new(64, 64).unwrap();
        img.fill(tiny_skia::Color::from_rgba8(0, 0, 255, 255));
        let png = img.encode_png().unwrap();
        std::fs::write(dir.join("app/a.png"), &png).unwrap();
        std::fs::write(dir.parent().unwrap().join("phone-raster-secret.png"), &png).unwrap();
        let mut r = Raster::new(dir.clone());
        let at = |px: &[u8], x: usize, y: usize| <[u8; 4]>::try_from(&px[(y * W as usize + x) * 4..][..4]).unwrap();
        let lines = [
            "r 0 0 512 1024 000000fa 0", "r 10 10 100 50 ff0000ff 0", "i 200 10 32 32 1 app/a.png",
            "o 10 100 100 50 00ff00ff 8 4", "l 0 300 512 300 ffffffff 3", "t 20 400 44 1 ffffffff Été « L’amour »",
            "i 0 500 32 32 1 ../phone-raster-secret.png", "i 0 500 32 32 1 C:\\x.png", "r nan 0 1 1 ffffffff 0",
            "r 0 600 9 9 zzzzzzzz 0", "??", "",
        ];
        let px = r.draw(lines.into_iter()).to_vec();
        assert_eq!(px.len(), 512 * 1024 * 4);
        assert_eq!(at(&px, 50, 30), [255, 0, 0, 255]);
        assert_eq!(at(&px, 216, 26), [0, 0, 255, 255]);
        assert_eq!(at(&px, 60, 100), [0, 255, 0, 255]);
        assert_eq!(at(&px, 60, 125), [0, 0, 0, 255], "an outline is hollow");
        assert_eq!(at(&px, 256, 300), [255, 255, 255, 255]);
        assert_eq!(at(&px, 10, 510), [0, 0, 0, 255], "nothing is read outside the scripts folder");
        let lit = (400..444).flat_map(|y| (20..400).map(move |x| (x, y))).filter(|&(x, y)| at(&px, x, y)[0] > 128).count();
        assert!(lit > 300, "text drawn: {lit}");
        assert!(px.chunks(4).all(|p| p[3] == 255), "the picture is opaque");
        for bold in [false, true] {
            let w = r.widths(bold);
            assert!(!w.is_empty() && w.iter().all(|s| s.len() < 4096));
            assert!(w[0].starts_with("32:"));
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(dir.parent().unwrap().join("phone-raster-secret.png"));
    }
}
