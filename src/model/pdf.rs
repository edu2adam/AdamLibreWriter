//! Exportar como PDF. Usa las mismas páginas y renglones que se ven en la pantalla, y lleva
//! adentro la tipografía, así que se ve igual en todos lados. El texto se puede buscar y
//! copiar.

use super::fonts::{Face, Glyph};
use super::layout::{Layout, MARGIN, PAGE_HEIGHT, PAGE_WIDTH, Piece, TEXT_WIDTH};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use std::collections::{BTreeMap, BTreeSet};
use subsetter::GlyphRemapper;

pub struct Exported {
    pub data: Vec<u8>,
    /// Letras que la tipografía no tiene: en el PDF queda un espacio vacío.
    pub missing: BTreeSet<char>,
}

/// Lo que se va usando de una variante de la tipografía.
#[derive(Default)]
struct Used {
    glyphs: GlyphRemapper,
    /// Qué letras representa cada figura, ya con su número nuevo.
    letters: BTreeMap<u16, String>,
}

const SYSTEM: SystemInfo = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

pub fn export(layout: &Layout, title: &str) -> Result<Exported, String> {
    let mut pdf = Pdf::new();
    let mut next = Ref::new(1);
    let (catalog, tree, info) = (next.bump(), next.bump(), next.bump());
    let mut used: [Used; 4] = Default::default();
    let mut missing = BTreeSet::new();

    let mut contents = Vec::new();
    for page in 0..layout.page_count() {
        let mut content = Content::new();
        for (_, line, top) in layout.page_lines(page) {
            let baseline = PAGE_HEIGHT - top - line.ascent;
            for piece in &line.pieces {
                write_piece(&mut content, piece, baseline, &mut used, &mut missing);
            }
            underline(&mut content, &line.pieces, baseline);
        }
        contents.push(content.finish());
    }

    let page_refs: Vec<Ref> = contents.iter().map(|_| next.bump()).collect();
    let fonts: Vec<(Face, Ref)> = Face::ALL
        .into_iter()
        .filter(|f| !used[*f as usize].letters.is_empty())
        .map(|f| (f, next.bump()))
        .collect();

    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(page_refs.iter().copied())
        .count(page_refs.len() as i32);
    pdf.document_info(info)
        .title(TextStr(title))
        .creator(TextStr(crate::APP_NAME))
        .producer(TextStr(crate::APP_NAME));
    for (id, content) in page_refs.into_iter().zip(contents) {
        let content_id = next.bump();
        let mut page = pdf.page(id);
        page.media_box(Rect::new(0.0, 0.0, PAGE_WIDTH, PAGE_HEIGHT))
            .parent(tree)
            .contents(content_id);
        let mut resources = page.resources();
        let mut dict = resources.fonts();
        for (face, font) in &fonts {
            dict.pair(Name(face.name().as_bytes()), *font);
        }
        dict.finish();
        resources.finish();
        page.finish();
        pdf.stream(content_id, &compress(&content))
            .filter(Filter::FlateDecode);
    }
    for (face, id) in fonts {
        write_font(&mut pdf, &mut next, id, face, &used[face as usize])?;
    }
    Ok(Exported {
        data: pdf.finish(),
        missing,
    })
}

fn compress(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

fn write_piece(
    content: &mut Content,
    piece: &Piece,
    baseline: f32,
    used: &mut [Used; 4],
    missing: &mut BTreeSet<char>,
) {
    if piece.glyphs.is_empty() {
        return;
    }
    let face = Face::of(piece.style);
    let size = piece.style.size.points();
    let used = &mut used[face as usize];
    let parsed = ttf_parser::Face::parse(face.data(), 0).ok();
    let natural = |glyph: &Glyph| {
        let width = parsed
            .as_ref()
            .and_then(|f| f.glyph_hor_advance(ttf_parser::GlyphId(glyph.id)));
        let units = parsed.as_ref().map_or(1.0, |f| f32::from(f.units_per_em()));
        width.map_or(glyph.advance, |w| f32::from(w) / units)
    };

    content.begin_text();
    content.set_font(Name(face.name().as_bytes()), size);
    let mut x = MARGIN + piece.x;
    // Tramos seguidos de figuras sobre la línea de base; el resto se ubica una por una.
    let mut pending: Vec<(u16, f32)> = Vec::new();
    let mut start = x;
    let flush = |content: &mut Content, start: f32, pending: &mut Vec<(u16, f32)>, y: f32| {
        if pending.is_empty() {
            return;
        }
        content.set_text_matrix([1.0, 0.0, 0.0, 1.0, start, y]);
        let mut shown = content.show_positioned();
        let mut items = shown.items();
        let mut bytes: Vec<u8> = Vec::new();
        for (id, adjust) in pending.drain(..) {
            bytes.extend(id.to_be_bytes());
            if adjust.abs() > 0.0001 {
                items.show(Str(&bytes));
                bytes.clear();
                // En milésimas, y positivo acerca.
                items.adjust(-adjust * 1000.0);
            }
        }
        if !bytes.is_empty() {
            items.show(Str(&bytes));
        }
    };
    for (i, glyph) in piece.glyphs.iter().enumerate() {
        let next = piece.glyphs[i + 1..]
            .iter()
            .find(|g| g.cluster != glyph.cluster);
        let end = next.map_or(piece.text.len(), |g| g.cluster);
        let letters = &piece.text[glyph.cluster..end];
        if glyph.id == 0 {
            flush(content, start, &mut pending, baseline);
            missing.extend(letters.chars().filter(|c| !is_invisible(*c)));
            x += glyph.advance * size;
            start = x;
            continue;
        }
        let id = used.glyphs.remap(glyph.id);
        let first = i == 0 || piece.glyphs[i - 1].cluster != glyph.cluster;
        // Si varias figuras forman una letra, la letra se anota una sola vez.
        let letters = if first { letters } else { "" };
        used.letters.entry(id).or_insert_with(|| letters.to_owned());
        if glyph.shift == (0.0, 0.0) {
            pending.push((id, glyph.advance - natural(glyph)));
        } else {
            flush(content, start, &mut pending, baseline);
            let (dx, dy) = glyph.shift;
            pending.push((id, 0.0));
            let at = (x + dx * size, baseline + dy * size);
            flush(content, at.0, &mut pending, at.1);
        }
        x += glyph.advance * size;
        if pending.is_empty() {
            start = x;
        }
    }
    flush(content, start, &mut pending, baseline);
    content.end_text();
}

/// Partes de un emoji compuesto que por sí solas no se ven.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' | '\u{2060}')
}

/// Una sola línea por debajo de todo lo subrayado que esté seguido.
fn underline(content: &mut Content, pieces: &[Piece], baseline: f32) {
    let (offset, thickness) = Face::Regular.metrics().underline;
    for run in pieces
        .chunk_by(|a, b| a.style.underline == b.style.underline && a.style.size == b.style.size)
    {
        if !run[0].style.underline {
            continue;
        }
        let size = run[0].style.size.points();
        let last = &run[run.len() - 1];
        let start = run[0].x;
        // Los espacios que quedan fuera del margen no se subrayan.
        let end = (last.x + last.width).min(TEXT_WIDTH);
        if end > start {
            let y = baseline - (offset + thickness / 2.0) * size;
            content.rect(MARGIN + start, y, end - start, thickness * size);
            content.fill_nonzero();
        }
    }
}

fn write_font(
    pdf: &mut Pdf,
    next: &mut Ref,
    id: Ref,
    face: Face,
    used: &Used,
) -> Result<(), String> {
    const ERROR: &str = "No se pudo incluir la tipografía";
    let (cid, descriptor, file, cmap) = (next.bump(), next.bump(), next.bump(), next.bump());
    let parsed = ttf_parser::Face::parse(face.data(), 0).map_err(|e| format!("{ERROR}: {e}"))?;
    let subset =
        subsetter::subset(face.data(), 0, &used.glyphs).map_err(|e| format!("{ERROR}: {e}"))?;
    let scale = |v: f32| v * 1000.0 / f32::from(parsed.units_per_em());
    // El prefijo indica que solo están las letras usadas.
    let name = format!("{}+{}", tag(used), face.name());
    let name = Name(name.as_bytes());

    pdf.type0_font(id)
        .base_font(name)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(cmap);

    let mut font = pdf.cid_font(cid);
    font.subtype(CidFontType::Type2)
        .base_font(name)
        .system_info(SYSTEM)
        .font_descriptor(descriptor)
        .default_width(0.0)
        .cid_to_gid_map_predefined(Name(b"Identity"));
    let width = |old: u16| {
        let advance = parsed.glyph_hor_advance(ttf_parser::GlyphId(old));
        scale(f32::from(advance.unwrap_or(0)))
    };
    font.widths()
        .consecutive(0, used.glyphs.remapped_gids().map(width));
    font.finish();

    let mut flags = FontFlags::SERIF | FontFlags::SYMBOLIC;
    flags.set(FontFlags::ITALIC, parsed.is_italic());
    let bbox = parsed.global_bounding_box();
    pdf.font_descriptor(descriptor)
        .name(name)
        .flags(flags)
        .bbox(Rect::new(
            scale(bbox.x_min.into()),
            scale(bbox.y_min.into()),
            scale(bbox.x_max.into()),
            scale(bbox.y_max.into()),
        ))
        .italic_angle(parsed.italic_angle())
        .ascent(scale(parsed.ascender().into()))
        .descent(scale(parsed.descender().into()))
        .cap_height(scale(parsed.capital_height().unwrap_or(1341).into()))
        .stem_v(if parsed.is_bold() { 140.0 } else { 80.0 })
        .font_file2(file);

    pdf.stream(file, &compress(&subset))
        .filter(Filter::FlateDecode)
        .pair(Name(b"Length1"), subset.len() as i32);

    // Para poder buscar y copiar el texto.
    let mut map = UnicodeCmap::new(Name(b"Adobe-Identity-UCS"), SYSTEM);
    for (glyph, letters) in &used.letters {
        if !letters.is_empty() {
            map.pair_with_multiple(*glyph, letters.chars());
        }
    }
    pdf.cmap(cmap, &map.finish());
    Ok(())
}

/// Seis letras que dependen de lo que se usó.
fn tag(used: &Used) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for id in used.glyphs.remapped_gids() {
        hash = (hash ^ u64::from(id)).wrapping_mul(0x0100_0000_01b3);
    }
    (0..6)
        .map(|i| (b'A' + (hash >> (i * 8)) as u8 % 26) as char)
        .collect()
}
