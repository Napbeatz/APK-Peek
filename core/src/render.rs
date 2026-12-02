//! Draws the launcher icon: plain bitmaps, adaptive icons (background +
//! foreground layers), vector drawables, insets, layer lists and shapes.

use std::io::Cursor;

use image::imageops::FilterType;
use image::{ImageReader, Limits, RgbaImage};
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, Rect, Shader, SpreadMode, Stroke, Transform,
};

use crate::arsc::{Entry, Table};
use crate::axml::{self, Element};
use crate::value::Value;

/// A square icon in premultiplied RGBA.
pub struct Icon {
    pub size: u32,
    pixmap: Pixmap,
}

impl Icon {
    /// Straight (non-premultiplied) RGBA pixels.
    pub fn rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixmap.data().len());
        for p in self.pixmap.pixels() {
            let c = p.demultiply();
            out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
        }
        out
    }

    /// Premultiplied BGRA, top-down — what a Windows 32-bit DIB with alpha wants.
    pub fn bgra_premultiplied(&self) -> Vec<u8> {
        let mut out = self.pixmap.data().to_vec();
        for px in out.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        out
    }

    pub fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let img = RgbaImage::from_raw(self.size, self.size, self.rgba()).expect("size matches");
        let _ = img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png);
        out
    }
}

/// Files are fetched lazily (base APK first, then splits).
pub type Files<'a> = dyn FnMut(&str) -> Option<Vec<u8>> + 'a;

struct Ctx<'t, 'f, 'a> {
    table: &'t Table,
    files: &'f mut Files<'a>,
    depth: u32,
}

pub fn icon(table: &Table, files: &mut Files, id: u32, size: u32, prefer_xml: bool) -> Option<Icon> {
    let mut ctx = Ctx { table, files, depth: 0 };
    let entries = table.get(id);
    if entries.is_empty() {
        return None;
    }
    // Rank: daytime over night; then bitmaps by density, then XML (adaptive/vector).
    let mut bitmaps: Vec<(&Entry, String)> = Vec::new();
    let mut xmls: Vec<(&Entry, String)> = Vec::new();
    for e in entries.iter().filter(|e| !e.config.night).chain(entries.iter().filter(|e| e.config.night)) {
        let path = match ctx.resolve(&e.value) {
            Value::Str(s) => s,
            _ => continue,
        };
        if path.ends_with(".xml") {
            xmls.push((e, path));
        } else {
            bitmaps.push((e, path));
        }
    }
    bitmaps.sort_by_key(|(e, _)| std::cmp::Reverse(density_rank(e.config.density)));
    let best_bitmap = bitmaps.first().map(|(e, p)| (density_rank(e.config.density), p.clone()));

    // A sharp bitmap (xxhdpi or better) is the most faithful; otherwise draw the XML.
    if let Some((d, p)) = &best_bitmap {
        if (*d >= 480 && !prefer_xml) || xmls.is_empty() {
            if let Some(i) = ctx.file_image(p, size) {
                return Some(i);
            }
        }
    }
    for (_, p) in &xmls {
        if let Some(i) = ctx.render_xml_icon(p, size) {
            return Some(i);
        }
    }
    best_bitmap.and_then(|(_, p)| ctx.file_image(&p, size))
}

fn density_rank(d: u16) -> u16 {
    match d {
        0 => 160,      // default bucket = mdpi
        0xfffe => 1,   // anydpi
        0xffff => 0,   // nodpi
        d => d,
    }
}

pub fn from_image_bytes(bytes: &[u8], size: u32) -> Option<Icon> {
    let img = decode(bytes)?;
    let img = fit_square(img, size);
    to_icon(img)
}

fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    let mut r = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut lim = Limits::default();
    lim.max_image_width = Some(4096);
    lim.max_image_height = Some(4096);
    lim.max_alloc = Some(96 * 1024 * 1024);
    r.limits(lim);
    Some(r.decode().ok()?.to_rgba8())
}

fn fit_square(img: RgbaImage, size: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let scale = size as f32 / w.max(h).max(1) as f32;
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(&img, nw, nh, FilterType::Lanczos3);
    let mut out = RgbaImage::new(size, size);
    image::imageops::overlay(&mut out, &resized, ((size - nw) / 2) as i64, ((size - nh) / 2) as i64);
    out
}

fn to_icon(img: RgbaImage) -> Option<Icon> {
    let size = img.width();
    let pixmap = to_pixmap(&img)?;
    Some(Icon { size, pixmap })
}

fn to_pixmap(img: &RgbaImage) -> Option<Pixmap> {
    let (w, h) = img.dimensions();
    let mut data = img.as_raw().clone();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u16;
        for c in &mut px[..3] {
            *c = ((*c as u16 * a + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
}

impl Ctx<'_, '_, '_> {
    /// Follows references, picking the best drawable entry (density-aware) at each hop.
    fn resolve(&self, v: &Value) -> Value {
        let mut cur = v.clone();
        for _ in 0..8 {
            match &cur {
                Value::Ref(id) if *id != 0 => {
                    let list = self.table.get(*id);
                    if list.is_empty() {
                        return framework_color(*id).map(Value::Color).unwrap_or(Value::Null);
                    }
                    let pick = list
                        .iter()
                        .filter(|e| !e.config.night)
                        .max_by_key(|e| density_rank(e.config.density))
                        .or_else(|| list.first());
                    match pick {
                        Some(e) => cur = e.value.clone(),
                        None => return Value::Null,
                    }
                }
                _ => return cur,
            }
        }
        Value::Null
    }

    fn file_image(&mut self, path: &str, size: u32) -> Option<Icon> {
        let bytes = (self.files)(path)?;
        from_image_bytes(&bytes, size)
    }

    fn render_xml_icon(&mut self, path: &str, size: u32) -> Option<Icon> {
        let bytes = (self.files)(path)?;
        let root = axml::parse(&bytes)?;
        let mut pm = Pixmap::new(size, size)?;
        let s = size as f32;
        if root.name == "adaptive-icon" {
            // Layers are 108dp; the visible part is the centre 72dp, masked.
            let layer = s * 108.0 / 72.0;
            let off = (s - layer) / 2.0;
            let rect = Rect::from_xywh(off, off, layer, layer)?;
            let mut layers = Pixmap::new(size, size)?;
            for part in ["background", "foreground"] {
                if let Some(el) = root.child(part) {
                    self.draw_slot(el, &mut layers, rect, layer / 108.0);
                }
            }
            let mask = squircle_mask(size)?;
            pm.draw_pixmap(0, 0, layers.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&mask));
        } else {
            let rect = Rect::from_xywh(0.0, 0.0, s, s)?;
            self.draw(&root, &mut pm, rect, s / 48.0);
        }
        if pm.pixels().iter().all(|p| p.alpha() == 0) {
            return None;
        }
        Some(Icon { size, pixmap: pm })
    }

    /// An element that holds a drawable either as an attribute or as its child.
    fn draw_slot(&mut self, el: &Element, pm: &mut Pixmap, rect: Rect, dp: f32) {
        if let Some(v) = el.attr(0x0101_0199, "drawable") {
            self.draw_value(&v.clone(), pm, rect, dp);
        } else if let Some(child) = el.children.first() {
            self.draw(child, pm, rect, dp);
        }
    }

    fn draw_value(&mut self, v: &Value, pm: &mut Pixmap, rect: Rect, dp: f32) {
        if self.depth > 12 {
            return;
        }
        match self.resolve(v) {
            Value::Color(c) => fill_rect(pm, rect, argb(c)),
            Value::Str(path) if path.ends_with(".xml") => {
                if let Some(root) = (self.files)(&path).and_then(|b| axml::parse(&b)) {
                    self.depth += 1;
                    self.draw(&root, pm, rect, dp);
                    self.depth -= 1;
                }
            }
            Value::Str(path) => {
                if let Some(img) = (self.files)(&path).and_then(|b| decode(&b)) {
                    draw_image(pm, &img, rect);
                }
            }
            _ => {}
        }
    }

    fn draw(&mut self, el: &Element, pm: &mut Pixmap, rect: Rect, dp: f32) {
        if self.depth > 12 {
            return;
        }
        self.depth += 1;
        match el.name.as_str() {
            "vector" => self.vector(el, pm, rect),
            "inset" => {
                let r = inset_rect(el, rect, dp);
                if let Some(r) = r {
                    self.draw_slot(el, pm, r, dp);
                }
            }
            "layer-list" => {
                for item in el.children.iter().filter(|c| c.name == "item") {
                    let side = |id, name| item.attr(id, name).and_then(|v| v.as_f32()).unwrap_or(0.0) * dp;
                    let r = Rect::from_ltrb(
                        rect.left() + side(0x0101_01ad, "left"),
                        rect.top() + side(0x0101_01ae, "top"),
                        rect.right() - side(0x0101_01af, "right"),
                        rect.bottom() - side(0x0101_01b0, "bottom"),
                    );
                    if let Some(r) = r {
                        self.draw_slot(item, pm, r, dp);
                    }
                }
            }
            "bitmap" | "nine-patch" => {
                if let Some(v) = el.attr(0x0101_0119, "src").cloned() {
                    self.draw_value(&v, pm, rect, dp);
                }
            }
            "shape" => self.shape(el, pm, rect, dp),
            "selector" | "level-list" | "animated-selector" => {
                if let Some(item) = el.children.iter().find(|c| c.name == "item") {
                    self.draw_slot(item, pm, rect, dp);
                }
            }
            "color" => {
                if let Some(c) = el.attr(0x0101_01a5, "color").and_then(|v| self.color(v)) {
                    fill_rect(pm, rect, c);
                }
            }
            "animated-vector" => {
                if let Some(v) = el.attr(0x0101_0199, "drawable").cloned() {
                    self.draw_value(&v, pm, rect, dp);
                }
            }
            "adaptive-icon" => {
                for part in ["background", "foreground"] {
                    if let Some(c) = el.child(part) {
                        self.draw_slot(c, pm, rect, dp);
                    }
                }
            }
            _ => {}
        }
        self.depth -= 1;
    }

    fn shape(&mut self, el: &Element, pm: &mut Pixmap, rect: Rect, dp: f32) {
        let oval = el.attr(0x0101_01a1, "shape").and_then(|v| v.as_i64()) == Some(1);
        let radius = el.child("corners").and_then(|c| c.attr(0, "radius")).and_then(|v| v.as_f32()).unwrap_or(0.0) * dp;
        let path = if oval {
            PathBuilder::from_oval(rect)
        } else {
            rounded_rect(rect, radius.min(rect.width() / 2.0))
        };
        let Some(path) = path else { return };
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        if let Some(c) = el.child("solid").and_then(|s| s.attr(0x0101_01a5, "color")).and_then(|v| self.color(v)) {
            paint.set_color(c);
        } else if let Some(g) = el.child("gradient") {
            match self.gradient(g, (rect.left(), rect.top(), rect.width(), rect.height()), true) {
                Some(s) => paint.shader = s,
                None => return,
            }
        } else {
            return;
        }
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    fn vector(&mut self, el: &Element, pm: &mut Pixmap, rect: Rect) {
        let vw = el.attr(0x0101_0402, "viewportWidth").and_then(|v| v.as_f32()).unwrap_or(24.0).max(0.001);
        let vh = el.attr(0x0101_0403, "viewportHeight").and_then(|v| v.as_f32()).unwrap_or(24.0).max(0.001);
        let alpha = el.attr(0x0101_031f, "alpha").and_then(|v| v.as_f32()).unwrap_or(1.0);
        let ts = Transform::from_row(rect.width() / vw, 0.0, 0.0, rect.height() / vh, rect.left(), rect.top());
        self.vector_children(el, pm, ts, alpha, None);
    }

    fn vector_children(&mut self, el: &Element, pm: &mut Pixmap, ts: Transform, alpha: f32, clip: Option<&Mask>) {
        // A clip-path applies to the siblings after it inside the same group.
        let mut local: Option<Mask> = None;
        for c in &el.children {
            match c.name.as_str() {
                "group" => {
                    let g = |id, name, d: f32| c.attr(id, name).and_then(|v| v.as_f32()).unwrap_or(d);
                    let (px, py) = (g(0x0101_01b5, "pivotX", 0.0), g(0x0101_01b6, "pivotY", 0.0));
                    let local_ts = Transform::from_translate(-px, -py)
                        .post_scale(g(0x0101_0324, "scaleX", 1.0), g(0x0101_0325, "scaleY", 1.0))
                        .post_rotate(g(0x0101_0326, "rotation", 0.0))
                        .post_translate(g(0x0101_045a, "translateX", 0.0) + px, g(0x0101_045b, "translateY", 0.0) + py);
                    let m = local.as_ref().or(clip);
                    let m = m.cloned();
                    self.vector_children(c, pm, local_ts.post_concat(ts), alpha, m.as_ref());
                }
                "clip-path" => {
                    if let Some(path) = c.attr(0x0101_0405, "pathData").and_then(|v| v.as_str()).and_then(parse_path) {
                        let mut m = match local.take().or_else(|| clip.cloned()) {
                            Some(m) => m,
                            None => {
                                let mut m = match Mask::new(pm.width(), pm.height()) {
                                    Some(m) => m,
                                    None => continue,
                                };
                                m.fill_path(&full_rect(pm), FillRule::Winding, false, Transform::identity());
                                m
                            }
                        };
                        m.intersect_path(&path, FillRule::Winding, true, ts);
                        local = Some(m);
                    }
                }
                "path" => {
                    let m = local.as_ref().or(clip);
                    self.vector_path(c, pm, ts, alpha, m);
                }
                _ => {}
            }
        }
    }

    fn vector_path(&mut self, el: &Element, pm: &mut Pixmap, ts: Transform, alpha: f32, mask: Option<&Mask>) {
        let Some(path) = el.attr(0x0101_0405, "pathData").and_then(|v| v.as_str()).and_then(parse_path) else { return };
        let rule = match el.attr(0x0101_051e, "fillType") {
            Some(Value::Int(1)) => FillRule::EvenOdd,
            Some(Value::Str(s)) if s.eq_ignore_ascii_case("evenOdd") => FillRule::EvenOdd,
            _ => FillRule::Winding,
        };
        let f = |id, name, d: f32| el.attr(id, name).and_then(|v| v.as_f32()).unwrap_or(d);
        let b = path.bounds();
        let bounds = (b.left(), b.top(), b.width(), b.height());
        if let Some(v) = el.attr(0x0101_0404, "fillColor").cloned() {
            if let Some(mut paint) = self.paint(&v, bounds) {
                apply_alpha(&mut paint, alpha * f(0x0101_04cc, "fillAlpha", 1.0));
                pm.fill_path(&path, &paint, rule, ts, mask);
            }
        }
        if let Some(v) = el.attr(0x0101_0406, "strokeColor").cloned() {
            let width = f(0x0101_0407, "strokeWidth", 0.0);
            if width > 0.0 {
                if let Some(mut paint) = self.paint(&v, bounds) {
                    apply_alpha(&mut paint, alpha * f(0x0101_04cb, "strokeAlpha", 1.0));
                    let cap = match el.attr(0, "strokeLineCap").and_then(|v| v.as_i64()) {
                        Some(1) => tiny_skia::LineCap::Round,
                        Some(2) => tiny_skia::LineCap::Square,
                        _ => tiny_skia::LineCap::Butt,
                    };
                    let join = match el.attr(0, "strokeLineJoin").and_then(|v| v.as_i64()) {
                        Some(1) => tiny_skia::LineJoin::Round,
                        Some(2) => tiny_skia::LineJoin::Bevel,
                        _ => tiny_skia::LineJoin::Miter,
                    };
                    let stroke = Stroke { width, line_cap: cap, line_join: join, ..Default::default() };
                    pm.stroke_path(&path, &paint, &stroke, ts, mask);
                }
            }
        }
    }

    fn paint(&mut self, v: &Value, bounds: (f32, f32, f32, f32)) -> Option<Paint<'static>> {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        match self.resolve(v) {
            Value::Color(c) => paint.set_color(argb(c)),
            Value::Str(p) if p.ends_with(".xml") => {
                let root = (self.files)(&p).and_then(|b| axml::parse(&b))?;
                if root.name == "gradient" {
                    paint.shader = self.gradient(&root, bounds, false)?;
                } else {
                    paint.set_color(self.state_list_color(&root)?);
                }
            }
            _ => return None,
        }
        Some(paint)
    }

    fn color(&mut self, v: &Value) -> Option<Color> {
        match self.resolve(v) {
            Value::Color(c) => Some(argb(c)),
            Value::Str(p) if p.ends_with(".xml") => {
                let root = (self.files)(&p).and_then(|b| axml::parse(&b))?;
                self.state_list_color(&root)
            }
            _ => None,
        }
    }

    /// res/color/*.xml selector: the last item is the default state.
    fn state_list_color(&mut self, root: &Element) -> Option<Color> {
        let item = root.children.iter().rev().find(|c| c.name == "item")?;
        let v = item.attr(0x0101_01a5, "color")?.clone();
        let mut c = match self.resolve(&v) {
            Value::Color(c) => argb(c),
            _ => return None,
        };
        if let Some(a) = item.attr(0x0101_031f, "alpha").and_then(|v| v.as_f32()) {
            c.apply_opacity(a);
        }
        Some(c)
    }

    /// <gradient>: in vectors coordinates are absolute; in shapes they are relative (0..1).
    fn gradient(&mut self, g: &Element, bounds: (f32, f32, f32, f32), relative: bool) -> Option<Shader<'static>> {
        let (bx, by, bw, bh) = bounds;
        let num = |id, name| g.attr(id, name).and_then(|v| v.as_f32());
        let mut stops: Vec<GradientStop> = Vec::new();
        let mut first_item: Option<Color> = None;
        let mut first_color: Option<Color> = None;
        for item in g.children.iter().filter(|c| c.name == "item") {
            let off = item.attr(0x0101_0514, "offset").and_then(|v| v.as_f32()).unwrap_or(0.0);
            if let Some(c) = item.attr(0x0101_01a5, "color").cloned().and_then(|v| self.color(&v)) {
                first_item.get_or_insert(c);
                stops.push(GradientStop::new(off.clamp(0.0, 1.0), c));
            }
        }
        if stops.is_empty() {
            let mut add = |pos: f32, id: u32, name: &str| {
                if let Some(c) = g.attr(id, name).cloned().and_then(|v| self.color(&v)) {
                    first_color.get_or_insert(c);
                    stops.push(GradientStop::new(pos, c));
                }
            };
            add(0.0, 0x0101_019d, "startColor");
            add(0.5, 0x0101_020b, "centerColor");
            add(1.0, 0x0101_019e, "endColor");
        }
        if stops.is_empty() {
            return None;
        }
        let first = first_color.or(first_item)?;
        let mode = match g.attr(0x0101_0201, "tileMode").and_then(|v| v.as_i64()) {
            Some(1) => SpreadMode::Repeat,
            Some(2) => SpreadMode::Reflect,
            _ => SpreadMode::Pad,
        };
        let typ = g.attr(0x0101_01a1, "type").and_then(|v| v.as_i64()).unwrap_or(0);
        if typ == 1 {
            let (cx, cy) = if relative {
                (bx + bw * num(0x0101_01a2, "centerX").unwrap_or(0.5), by + bh * num(0x0101_01a3, "centerY").unwrap_or(0.5))
            } else {
                (num(0x0101_01a2, "centerX").unwrap_or(bx + bw / 2.0), num(0x0101_01a3, "centerY").unwrap_or(by + bh / 2.0))
            };
            let r = num(0x0101_01a4, "gradientRadius").unwrap_or(bw.max(bh) / 2.0).max(0.01);
            let c = Point::from_xy(cx, cy);
            return RadialGradient::new(c, 0.0, c, r, stops, mode, Transform::identity());
        }
        if typ == 2 {
            // Sweep gradients are rare in icons: use the first colour.
            return Some(Shader::SolidColor(first));
        }
        let (start, end) = if relative {
            let angle = num(0x0101_01a0, "angle").unwrap_or(0.0).to_radians();
            let (dx, dy) = (angle.cos(), -angle.sin());
            let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
            let half = (bw * dx.abs() + bh * dy.abs()) / 2.0;
            (Point::from_xy(cx - dx * half, cy - dy * half), Point::from_xy(cx + dx * half, cy + dy * half))
        } else {
            (
                Point::from_xy(num(0x0101_0510, "startX").unwrap_or(bx), num(0x0101_0511, "startY").unwrap_or(by)),
                Point::from_xy(num(0x0101_0512, "endX").unwrap_or(bx + bw), num(0x0101_0513, "endY").unwrap_or(by)),
            )
        };
        LinearGradient::new(start, end, stops, mode, Transform::identity())
    }
}

/// Colours apps borrow from Android itself (android:color/…), which are not in the APK.
fn framework_color(id: u32) -> Option<u32> {
    Some(match id {
        0x0106_0000 => 0xffaa_aaaa,
        0x0106_000b | 0x0106_000f => 0xffff_ffff,
        0x0106_000c | 0x0106_000e => 0xff00_0000,
        0x0106_000d => 0x0000_0000,
        0x0106_0012 => 0xff33_b5e5,
        0x0106_0013 => 0xff00_99cc,
        0x0106_0014 => 0xff99_cc00,
        0x0106_0015 => 0xff66_9900,
        0x0106_0016 => 0xffff_4444,
        0x0106_0017 => 0xffcc_0000,
        0x0106_0018 => 0xffff_bb33,
        0x0106_0019 => 0xffff_8800,
        0x0106_001a => 0xffaa_66cc,
        0x0106_001b => 0xff00_ddff,
        _ => return None,
    })
}

fn inset_rect(el: &Element, rect: Rect, dp: f32) -> Option<Rect> {
    let get = |id: u32, name: &str| -> Option<(f32, bool)> {
        match el.attr(id, name)? {
            Value::Fraction(f) => Some((*f, true)),
            v => v.as_f32().map(|d| (d, false)),
        }
    };
    let all = get(0x0101_04b5, "inset");
    let side = |id, name, extent: f32| -> f32 {
        match get(id, name).or(all) {
            Some((f, true)) => f * extent,
            Some((d, false)) => d * dp,
            None => 0.0,
        }
    };
    let (w, h) = (rect.width(), rect.height());
    Rect::from_ltrb(
        rect.left() + side(0x0101_01b7, "insetLeft", w),
        rect.top() + side(0x0101_01b9, "insetTop", h),
        rect.right() - side(0x0101_01b8, "insetRight", w),
        rect.bottom() - side(0x0101_01ba, "insetBottom", h),
    )
}

fn apply_alpha(p: &mut Paint, a: f32) {
    let a = a.clamp(0.0, 1.0);
    if a >= 1.0 {
        return;
    }
    match &mut p.shader {
        Shader::SolidColor(c) => c.apply_opacity(a),
        s => s.apply_opacity(a),
    }
}

fn argb(c: u32) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8)
}

fn fill_rect(pm: &mut Pixmap, rect: Rect, c: Color) {
    let mut paint = Paint::default();
    paint.set_color(c);
    pm.fill_rect(rect, &paint, Transform::identity(), None);
}

fn full_rect(pm: &Pixmap) -> Path {
    PathBuilder::from_rect(Rect::from_xywh(0.0, 0.0, pm.width() as f32, pm.height() as f32).expect("non-empty"))
}

fn draw_image(pm: &mut Pixmap, img: &RgbaImage, rect: Rect) {
    let (w, h) = img.dimensions();
    let tw = rect.width().round().max(1.0) as u32;
    let th = rect.height().round().max(1.0) as u32;
    let scaled = if (w, h) != (tw, th) { image::imageops::resize(img, tw, th, FilterType::Lanczos3) } else { img.clone() };
    if let Some(src) = to_pixmap(&scaled) {
        let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() };
        pm.draw_pixmap(rect.left().round() as i32, rect.top().round() as i32, src.as_ref(), &paint, Transform::identity(), None);
    }
}

fn rounded_rect(r: Rect, rad: f32) -> Option<Path> {
    if rad <= 0.0 {
        return Some(PathBuilder::from_rect(r));
    }
    let (l, t, rt, b) = (r.left(), r.top(), r.right(), r.bottom());
    let k = rad * 0.447_715; // 1 - 0.5523 (cubic circle approximation)
    let mut p = PathBuilder::new();
    p.move_to(l + rad, t);
    p.line_to(rt - rad, t);
    p.cubic_to(rt - k, t, rt, t + k, rt, t + rad);
    p.line_to(rt, b - rad);
    p.cubic_to(rt, b - k, rt - k, b, rt - rad, b);
    p.line_to(l + rad, b);
    p.cubic_to(l + k, b, l, b - k, l, b - rad);
    p.line_to(l, t + rad);
    p.cubic_to(l, t + k, l + k, t, l + rad, t);
    p.close();
    p.finish()
}

/// Rounded square mask used for adaptive icons (close to common launcher shapes).
fn squircle_mask(size: u32) -> Option<Mask> {
    let s = size as f32;
    let path = rounded_rect(Rect::from_xywh(0.0, 0.0, s, s)?, s * 0.3)?;
    let mut m = Mask::new(size, size)?;
    m.fill_path(&path, FillRule::Winding, true, Transform::identity());
    Some(m)
}

fn parse_path(d: &str) -> Option<Path> {
    use svgtypes::SimplePathSegment as S;
    let mut b = PathBuilder::new();
    for seg in svgtypes::SimplifyingPathParser::from(d) {
        // Android draws what it parsed before a bad command; so do we.
        let Ok(seg) = seg else { break };
        match seg {
            S::MoveTo { x, y } => b.move_to(x as f32, y as f32),
            S::LineTo { x, y } => b.line_to(x as f32, y as f32),
            S::CurveTo { x1, y1, x2, y2, x, y } => b.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32),
            S::Quadratic { x1, y1, x, y } => b.quad_to(x1 as f32, y1 as f32, x as f32, y as f32),
            S::ClosePath => b.close(),
        }
    }
    b.finish()
}
