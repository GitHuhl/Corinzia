//! Rasterizes a display list with tiny-skia: reference images for tests and
//! previews. Glyphs are drawn from the font's outlines, so any scale is sharp.

use crate::display::{DisplayList, Item, Point};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

struct Outline<'a>(&'a mut PathBuilder);
impl ttf_parser::OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// `scale`: pixels per staff space; `pad`: margin in staff spaces.
pub fn render(list: &DisplayList, scale: f32, pad: f32) -> Pixmap {
    let w = ((list.width + 2.0 * pad) * scale).ceil().max(1.0) as u32;
    let h = ((list.height + 2.0 * pad + 16.0) * scale).ceil().max(1.0) as u32; // 6 above, 10 below the staves
    let mut pm = Pixmap::new(w, h).expect("pixmap size");
    pm.fill(tiny_skia::Color::WHITE);
    let mut paint = Paint::default();
    paint.set_color_rgba8(0, 0, 0, 255);
    paint.anti_alias = true;
    // Staff space -> pixels, leaving room above the first staff for marks.
    let base = Transform::from_scale(scale, scale).pre_translate(pad, pad + 6.0);
    let faces = crate::font::MusicFont::faces();
    let byz = ttf_parser::Face::parse(crate::byz_font::BYZ_FONT_DATA, 0).expect("Byzantine font");
    let text_font: Option<Vec<u8>> = std::env::var("CORINZIA_TEXT_FONT").ok().and_then(|p| std::fs::read(p).ok());
    let p = |q: &Point| (q.x, q.y);
    let staff_lines = list.staves.iter().flat_map(|st| {
        st.line_ys().map(move |y| Item::line(st.left, y, st.right, y, st.line_width, 0))
    });
    let all: Vec<Item> = staff_lines.chain(list.items.iter().cloned()).collect();
    // Pictures under the music.
    for pic in &list.pictures {
        let premul: Vec<u8> = pic.rgba.chunks(4).flat_map(|c| {
            let a = c[3] as u16;
            [(c[0] as u16 * a / 255) as u8, (c[1] as u16 * a / 255) as u8, (c[2] as u16 * a / 255) as u8, c[3]]
        }).collect();
        if let Some(src) = tiny_skia::IntSize::from_wh(pic.width, pic.height).and_then(|s| Pixmap::from_vec(premul, s)) {
            let r = pic.rect;
            let t = base.pre_translate(r[0], r[1]).pre_scale((r[2] - r[0]) / pic.width.max(1) as f32, (r[3] - r[1]) / pic.height.max(1) as f32);
            pm.draw_pixmap(0, 0, src.as_ref(), &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, t, None);
        }
    }
    for item in &all {
        match item {
            Item::Text { text, at, size, anchor, angle, italic, bold, .. } => {
                // The list's text family, else the preview font
                // (CORINZIA_TEXT_FONT: a .ttf); without either, text is left
                // out. No shaping: Latin text only.
                let family = crate::display::text_family(&list.text_font).map(|f| f.face(*italic, *bold).0);
                let Some(tf) = family.or(text_font.as_deref()) else { continue };
                let Ok(tface) = ttf_parser::Face::parse(tf, 0) else { continue };
                let k = size / tface.units_per_em() as f32;
                let width: f32 = text.chars().filter_map(|c| tface.glyph_index(c)).filter_map(|g| tface.glyph_hor_advance(g)).map(|a| a as f32 * k).sum();
                let mut x = at.x - width * (*anchor as f32) / 2.0;
                for c in text.chars() {
                    let Some(gid) = tface.glyph_index(c) else { continue };
                    let mut pb = PathBuilder::new();
                    if tface.outline_glyph(gid, &mut Outline(&mut pb)).is_some() {
                        if let Some(path) = pb.finish() {
                            let t = base.pre_translate(at.x, at.y).pre_concat(tiny_skia::Transform::from_rotate(angle.to_degrees())).pre_translate(x - at.x, 0.0).pre_scale(k, -k);
                            pm.fill_path(&path, &paint, FillRule::Winding, t, None);
                        }
                    }
                    x += tface.glyph_hor_advance(gid).unwrap_or(0) as f32 * k;
                }
            }
            Item::Glyph { glyph, at, scale, .. } => {
                let face = if glyph & crate::byz_font::BYZ != 0 { &byz } else { &faces[crate::font::MusicFont::of_code(*glyph) as usize] };
                let ups = face.units_per_em() as f32 / 4.0;
                let Some(ch) = crate::byz_font::glyph_source(*glyph).1 else { continue };
                let Some(gid) = face.glyph_index(ch) else { continue };
                let mut pb = PathBuilder::new();
                if face.outline_glyph(gid, &mut Outline(&mut pb)).is_none() {
                    continue;
                }
                let Some(path) = pb.finish() else { continue };
                // Font units (y up) -> staff spaces (y down) at the glyph origin.
                let t = base.pre_translate(at.x, at.y).pre_scale(scale / ups, -scale / ups);
                pm.fill_path(&path, &paint, FillRule::Winding, t, None);
            }
            Item::Line { from, to, width, .. } => {
                let mut pb = PathBuilder::new();
                pb.move_to(from.x, from.y);
                pb.line_to(to.x, to.y);
                if let Some(path) = pb.finish() {
                    let stroke = Stroke { width: *width, ..Stroke::default() };
                    pm.stroke_path(&path, &paint, &stroke, base, None);
                }
            }
            Item::Quad { p: q, .. } => {
                let mut pb = PathBuilder::new();
                pb.move_to(q[0].x, q[0].y);
                for c in &q[1..] {
                    pb.line_to(c.x, c.y);
                }
                pb.close();
                if let Some(path) = pb.finish() {
                    pm.fill_path(&path, &paint, FillRule::Winding, base, None);
                }
            }
            Item::Crescent { from, c1, c2, to, d1, d2, .. } => {
                let mut pb = PathBuilder::new();
                let (a, b, c, d, e, f) = (p(from), p(c1), p(c2), p(to), p(d1), p(d2));
                pb.move_to(a.0, a.1);
                pb.cubic_to(b.0, b.1, c.0, c.1, d.0, d.1);
                pb.cubic_to(f.0, f.1, e.0, e.1, a.0, a.1);
                pb.close();
                if let Some(path) = pb.finish() {
                    pm.fill_path(&path, &paint, FillRule::Winding, base, None);
                }
            }
        }
    }
    pm
}
