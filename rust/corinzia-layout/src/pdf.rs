//! Engraved pages as a vector PDF: every glyph and text run is written as
//! its outline, so the file needs no embedded fonts and matches the screen
//! exactly. Text uses the fonts given to `display::set_text_font`; without
//! them text is left out (as in the raster previews).

use crate::display::{text_fonts, DisplayList, Item};
use pdf_writer::types::LineCapStyle;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, TextStr};

/// Points per staff space: the page's own, or as wide as A4.
fn pt_per_space(page: &DisplayList) -> f32 {
    if page.space_pt > 0.0 {
        page.space_pt
    } else {
        595.28 / page.width.max(1.0)
    }
}

/// Writes outlines through a mapping from font units to page points.
struct Outline<'a, F: Fn(f32, f32) -> (f32, f32)> {
    c: &'a mut Content,
    map: F,
    last: (f32, f32),
}
impl<F: Fn(f32, f32) -> (f32, f32)> ttf_parser::OutlineBuilder for Outline<'_, F> {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = (self.map)(x, y);
        self.c.move_to(p.0, p.1);
        self.last = p;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = (self.map)(x, y);
        self.c.line_to(p.0, p.1);
        self.last = p;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        // Quadratic -> cubic.
        let (q, p) = ((self.map)(x1, y1), (self.map)(x, y));
        let c1 = (self.last.0 + 2.0 / 3.0 * (q.0 - self.last.0), self.last.1 + 2.0 / 3.0 * (q.1 - self.last.1));
        let c2 = (p.0 + 2.0 / 3.0 * (q.0 - p.0), p.1 + 2.0 / 3.0 * (q.1 - p.1));
        self.c.cubic_to(c1.0, c1.1, c2.0, c2.1, p.0, p.1);
        self.last = p;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = ((self.map)(x1, y1), (self.map)(x2, y2), (self.map)(x, y));
        self.c.cubic_to(a.0, a.1, b.0, b.1, p.0, p.1);
        self.last = p;
    }
    fn close(&mut self) {
        self.c.close_path();
    }
}

fn page_content(page: &DisplayList) -> Vec<u8> {
    let k = pt_per_space(page);
    let height = page.height * k;
    // Staff spaces (y down) -> points (y up).
    let to = move |x: f32, y: f32| (x * k, height - y * k);
    let mut c = Content::new();
    c.set_line_cap(LineCapStyle::ButtCap);
    c.set_fill_gray(0.0);
    c.set_stroke_gray(0.0);
    let faces = crate::font::MusicFont::faces();
    let byz = ttf_parser::Face::parse(crate::byz_font::BYZ_FONT_DATA, 0).expect("Byzantine font");
    let (regular, bold) = text_fonts();
    let regular = regular.and_then(|b| ttf_parser::Face::parse(b, 0).ok());
    let bold = bold.and_then(|b| ttf_parser::Face::parse(b, 0).ok());
    let stroke = |c: &mut Content, a: (f32, f32), b: (f32, f32), w: f32| {
        c.set_line_width(w * k);
        c.move_to(a.0, a.1);
        c.line_to(b.0, b.1);
        c.stroke();
    };
    // Pictures first, under the music: image k is /Im<k> (see `to_pdf`).
    for (i, p) in page.pictures.iter().enumerate() {
        let (x0, y1) = to(p.rect[0], p.rect[3]);
        let (x1, y0) = to(p.rect[2], p.rect[1]);
        c.save_state();
        c.transform([x1 - x0, 0.0, 0.0, y0 - y1, x0, y1]);
        c.x_object(Name(format!("Im{i}").as_bytes()));
        c.restore_state();
    }
    for st in &page.staves {
        for y in st.line_ys() {
            stroke(&mut c, to(st.left, y), to(st.right, y), st.line_width);
        }
    }
    for item in &page.items {
        match item {
            Item::Glyph { glyph, at, scale, .. } => {
                let music = if glyph & crate::byz_font::BYZ != 0 { &byz } else { &faces[crate::font::MusicFont::of_code(*glyph) as usize] };
                let ups = music.units_per_em() as f32 / 4.0;
                let Some(gid) = crate::byz_font::glyph_source(*glyph).1.and_then(|ch| music.glyph_index(ch)) else { continue };
                let s = scale / ups;
                let (ax, ay) = (at.x, at.y);
                let mut o = Outline { c: &mut c, map: |x: f32, y: f32| to(ax + x * s, ay - y * s), last: (0.0, 0.0) };
                if music.outline_glyph(gid, &mut o).is_some() {
                    c.fill_nonzero();
                }
            }
            Item::Text { text, at, size, italic, bold: is_bold, anchor, angle, .. } => {
                let (sn, cs) = angle.sin_cos();
                let (ox, oy) = (at.x, at.y);
                // A point of the text turned about its baseline point.
                let turn = move |x: f32, y: f32| (ox + (x - ox) * cs - (y - oy) * sn, oy + (x - ox) * sn + (y - oy) * cs);
                // The page's text family (its own italic and bold where it
                // has them), else the system serif set at startup.
                let family = crate::display::text_family(&page.text_font);
                let chosen = family.map(|f| f.face(*italic, *is_bold));
                let own_face = chosen.and_then(|(d, _, _)| ttf_parser::Face::parse(d, 0).ok());
                let Some(face) = own_face.as_ref().or(if *is_bold { bold.as_ref().or(regular.as_ref()) } else { regular.as_ref() }) else { continue };
                let real_italic = chosen.is_some_and(|c| c.1);
                let u = size / face.units_per_em() as f32;
                let width: f32 = text.chars().filter_map(|ch| face.glyph_index(ch)).filter_map(|g| face.glyph_hor_advance(g)).map(|a| a as f32 * u).sum();
                let mut x = at.x - width * (*anchor as f32) / 2.0;
                let slant = if *italic && !real_italic { 0.2 } else { 0.0 };
                for ch in text.chars() {
                    let Some(gid) = face.glyph_index(ch) else { continue };
                    let (gx, gy) = (x, at.y);
                    let mut o = Outline {
                        c: &mut c,
                        map: |fx: f32, fy: f32| {
                            let (px, py) = turn(gx + (fx + fy * slant) * u, gy - fy * u);
                            to(px, py)
                        },
                        last: (0.0, 0.0),
                    };
                    if face.outline_glyph(gid, &mut o).is_some() {
                        c.fill_nonzero();
                    }
                    x += face.glyph_hor_advance(gid).unwrap_or(0) as f32 * u;
                }
            }
            Item::Line { from, to: end, width, .. } => stroke(&mut c, to(from.x, from.y), to(end.x, end.y), *width),
            Item::Quad { p, .. } => {
                let a = to(p[0].x, p[0].y);
                c.move_to(a.0, a.1);
                for q in &p[1..] {
                    let b = to(q.x, q.y);
                    c.line_to(b.0, b.1);
                }
                c.close_path();
                c.fill_nonzero();
            }
            Item::Crescent { from, c1, c2, to: end, d1, d2, .. } => {
                let pts = [from, c1, c2, end, d2, d1].map(|p| to(p.x, p.y));
                c.move_to(pts[0].0, pts[0].1);
                c.cubic_to(pts[1].0, pts[1].1, pts[2].0, pts[2].1, pts[3].0, pts[3].1);
                c.cubic_to(pts[4].0, pts[4].1, pts[5].0, pts[5].1, pts[0].0, pts[0].1);
                c.close_path();
                c.fill_nonzero();
            }
        }
    }
    c.finish()
}

/// A PDF with one page per display list (A4 width; height from the list).
pub fn to_pdf(pages: &[DisplayList], title: &str) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let (catalog, tree, info) = (Ref::new(1), Ref::new(2), Ref::new(3));
    let ids: Vec<(Ref, Ref)> = (0..pages.len() as i32).map(|i| (Ref::new(10 + 2 * i), Ref::new(11 + 2 * i))).collect();
    // Pictures: an image (RGB) and its alpha (a soft mask) each, compressed.
    let mut next = 10 + 2 * pages.len() as i32;
    let mut images: Vec<Vec<Ref>> = Vec::new();
    for page in pages {
        let mut refs = Vec::new();
        for p in &page.pictures {
            let (img, mask) = (Ref::new(next), Ref::new(next + 1));
            next += 2;
            let rgb: Vec<u8> = p.rgba.chunks(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
            let alpha: Vec<u8> = p.rgba.chunks(4).map(|c| c[3]).collect();
            let opaque = alpha.iter().all(|&a| a == 255);
            let rgb = miniz_oxide::deflate::compress_to_vec_zlib(&rgb, 6);
            let mut x = pdf.image_xobject(img, &rgb);
            x.filter(Filter::FlateDecode);
            x.width(p.width as i32);
            x.height(p.height as i32);
            x.color_space().device_rgb();
            x.bits_per_component(8);
            if !opaque {
                x.s_mask(mask);
            }
            x.finish();
            if !opaque {
                let alpha = miniz_oxide::deflate::compress_to_vec_zlib(&alpha, 6);
                let mut m = pdf.image_xobject(mask, &alpha);
                m.filter(Filter::FlateDecode);
                m.width(p.width as i32);
                m.height(p.height as i32);
                m.color_space().device_gray();
                m.bits_per_component(8);
                m.finish();
            }
            refs.push(img);
        }
        images.push(refs);
    }
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree).kids(ids.iter().map(|p| p.0)).count(pages.len() as i32);
    pdf.document_info(info).title(TextStr(title)).creator(TextStr("Corinzia"));
    for ((page, (page_id, content_id)), imgs) in pages.iter().zip(&ids).zip(&images) {
        let k = pt_per_space(page);
        let mut p = pdf.page(*page_id);
        p.media_box(Rect::new(0.0, 0.0, page.width * k, page.height * k));
        p.parent(tree);
        p.contents(*content_id);
        if !imgs.is_empty() {
            let names: Vec<String> = (0..imgs.len()).map(|i| format!("Im{i}")).collect();
            let mut res = p.resources();
            let mut xo = res.x_objects();
            for (n, r) in names.iter().zip(imgs) {
                xo.pair(Name(n.as_bytes()), *r);
            }
        }
        p.finish();
        pdf.stream(*content_id, &page_content(page));
    }
    pdf.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{layout_pages, notation, Options, PageSpec};

    #[test]
    fn writes_a_pdf_page_per_page() {
        let score = notation::score(&[("treble", &["c'4 d' e' f' g'1"]), ("bass", &["c1 g,1"])], (4, 4), 0);
        let pages = layout_pages(&score, &Options::default(), &PageSpec::default());
        let bytes = to_pdf(&pages, "Test");
        assert!(bytes.starts_with(b"%PDF-"));
        let s = String::from_utf8_lossy(&bytes);
        let page_objects = s.matches("/Type /Page").count() - s.matches("/Type /Pages").count();
        assert_eq!(page_objects, pages.len());
        assert!(s.contains("/MediaBox"));
        assert!(bytes.len() > 4000, "outlines written: {} bytes", bytes.len());
    }

    #[test]
    fn text_is_drawn_in_each_shipped_family() {
        // Every family has letters, and its text reaches the PDF as outlines
        // without any system font.
        for fam in crate::display::TEXT_FAMILIES.iter().filter(|f| !f.regular.is_empty()) {
            for (italic, bold) in [(false, false), (true, false), (false, true), (true, true)] {
                let face = ttf_parser::Face::parse(fam.face(italic, bold).0, 0).expect(fam.name);
                for ch in "AZaz09".chars() {
                    assert!(face.glyph_index(ch).is_some(), "{} lacks {ch}", fam.name);
                }
            }
            let mut list = DisplayList { width: 200.0, height: 100.0, text_font: fam.name.into(), ..Default::default() };
            let blank = page_content(&list).len();
            list.items.push(Item::Text { text: "Title".into(), at: crate::display::pt(20.0, 50.0), size: 20.0, italic: false, bold: false, anchor: 0, id: 0, angle: 0.0 });
            assert!(page_content(&list).len() > blank + 200, "{}: text drawn", fam.name);
        }
    }
}
