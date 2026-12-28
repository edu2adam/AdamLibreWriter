//! Exportar como PDF. Usa las mismas páginas y renglones que se ven en la pantalla, y lleva
//! adentro la tipografía, así que se ve igual en todos lados. El texto se puede buscar y
//! copiar.

use super::fonts::{self, Face, Glyph, SLANT, THICKENING};
use super::layout::{Layout, MARGIN, PAGE_HEIGHT, PAGE_WIDTH, Piece, TEXT_WIDTH};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, TextRenderingMode, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use std::collections::{BTreeMap, BTreeSet};
use subsetter::GlyphRemapper;

pub struct Exported {
    pub data: Vec<u8>,
    /// Letras que la tipografía no tiene: en el PDF queda un espacio vacío.
    pub missing: BTreeSet<char>,
}

/// Lo que se va usando de una tipografía.
struct Used {
    face: &'static Face,
    /// Nombre dentro de las páginas.
    name: String,
    parsed: Option<ttf_parser::Face<'static>>,
    glyphs: GlyphRemapper,
    /// Qué letras representa cada figura, ya con su número nuevo.
    letters: BTreeMap<u16, String>,
}

/// Las tipografías usadas, por su nombre único.
type Fonts = BTreeMap<&'static str, Used>;

const SYSTEM: SystemInfo = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

pub fn export(layout: &Layout, title: &str) -> Result<Exported, String> {
    let mut pdf = Pdf::new();
    let mut next = Ref::new(1);
    let (catalog, tree, info) = (next.bump(), next.bump(), next.bump());
    let mut used = Fonts::new();
    let mut missing = BTreeSet::new();

    let mut contents = Vec::new();
    for page in 0..layout.page_count() {
        let mut content = Content::new();
        for (_, line, top) in layout.page_lines(page) {
            let baseline = PAGE_HEIGHT - top - line.extent.ascent;
            for piece in &line.pieces {
                write_piece(&mut content, piece, baseline, &mut used, &mut missing);
            }
            underline(&mut content, &line.pieces, baseline);
        }
        contents.push(content.finish());
    }

    let page_refs: Vec<Ref> = contents.iter().map(|_| next.bump()).collect();
    let fonts: Vec<(&Used, Ref)> = used
        .values()
        .filter(|u| !u.letters.is_empty())
        .map(|u| (u, next.bump()))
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
        for (used, font) in &fonts {
            dict.pair(Name(used.name.as_bytes()), *font);
        }
        dict.finish();
        resources.finish();
        page.finish();
        pdf.stream(content_id, &compress(&content))
            .filter(Filter::FlateDecode);
    }
    for (used, id) in fonts {
        write_font(&mut pdf, &mut next, id, used).map_err(|e| {
            let name = &used.face.name;
            format!("No se pudo incluir la tipografía {name}: {e}\n\nProbá con otra.")
        })?;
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
    used: &mut Fonts,
    missing: &mut BTreeSet<char>,
) {
    if piece.glyphs.is_empty() {
        return;
    }
    let face = fonts::face(piece.style);
    let size = piece.style.size.points();
    let count = used.len();
    let used = used.entry(&face.key).or_insert_with(|| Used {
        face,
        name: format!("F{}", count + 1),
        parsed: face.parsed(),
        glyphs: GlyphRemapper::new(),
        letters: BTreeMap::new(),
    });
    let parsed = used.parsed.as_ref();
    let natural = |glyph: &Glyph| {
        let width = parsed.and_then(|f| f.glyph_hor_advance(ttf_parser::GlyphId(glyph.id)));
        let units = parsed.map_or(1.0, |f| f32::from(f.units_per_em()));
        width.map_or(glyph.advance, |w| f32::from(w) / units)
    };
    let slant = if face.fake_italic { SLANT } else { 0.0 };

    content.begin_text();
    content.set_font(Name(used.name.as_bytes()), size);
    // Sin negrita propia, se le agrega un contorno.
    let mode = if face.fake_bold {
        content.set_line_width(THICKENING * size);
        TextRenderingMode::FillStroke
    } else {
        TextRenderingMode::Fill
    };
    content.set_text_rendering_mode(mode);
    let mut x = MARGIN + piece.x;
    // Tramos seguidos de figuras sobre la línea de base; el resto se ubica una por una.
    let mut pending: Vec<(u16, f32)> = Vec::new();
    let mut start = x;
    let flush = |content: &mut Content, start: f32, pending: &mut Vec<(u16, f32)>, y: f32| {
        if pending.is_empty() {
            return;
        }
        content.set_text_matrix([1.0, 0.0, slant, 1.0, start, y]);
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
    for run in pieces.chunk_by(|a, b| a.style.same_line(b.style)) {
        if !run[0].style.underline {
            continue;
        }
        let (offset, thickness) = fonts::underline(run[0].style);
        let last = &run[run.len() - 1];
        let start = run[0].x;
        // Los espacios que quedan fuera del margen no se subrayan.
        let end = (last.x + last.width).min(TEXT_WIDTH);
        if end > start {
            let y = baseline - offset - thickness / 2.0;
            content.rect(MARGIN + start, y, end - start, thickness);
            content.fill_nonzero();
        }
    }
}

fn write_font(pdf: &mut Pdf, next: &mut Ref, id: Ref, used: &Used) -> Result<(), String> {
    let face = used.face;
    let (cid, descriptor, file, cmap) = (next.bump(), next.bump(), next.bump(), next.bump());
    let parsed = used.parsed.as_ref().ok_or("el archivo está dañado")?;
    if parsed.permissions() == Some(ttf_parser::Permissions::Restricted) {
        return Err("su licencia no permite ponerla dentro de un PDF".into());
    }
    let mut subset = match face.weight {
        Some(weight) => {
            let weight = [(subsetter::Tag::new(b"wght"), weight)];
            subsetter::subset_with_variations(face.data, face.index, &weight, &used.glyphs)
        }
        None if parsed.is_variable() => {
            subsetter::subset_with_variations(face.data, face.index, &[], &used.glyphs)
        }
        None => subsetter::subset(face.data, face.index, &used.glyphs),
    }
    .map_err(|e| e.to_string())?;
    // Las .otf guardan sus figuras de otra forma: de esas va solo la parte que las tiene.
    let outlines = ttf_parser::RawFace::parse(&subset, 0)
        .ok()
        .and_then(|f| f.table(ttf_parser::Tag::from_bytes(b"CFF ")))
        .map(<[u8]>::to_vec);
    let is_cff = outlines.is_some();
    if let Some(outlines) = outlines {
        subset = outlines;
    }
    let scale = |v: f32| v * 1000.0 / f32::from(parsed.units_per_em());
    // El prefijo indica que solo están las letras usadas.
    let name = format!("{}+{}", tag(used), face.name);
    let name = Name(name.as_bytes());

    pdf.type0_font(id)
        .base_font(name)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(cmap);

    let mut font = pdf.cid_font(cid);
    font.subtype(if is_cff {
        CidFontType::Type0
    } else {
        CidFontType::Type2
    })
    .base_font(name)
    .system_info(SYSTEM)
    .font_descriptor(descriptor)
    .default_width(0.0);
    if !is_cff {
        font.cid_to_gid_map_predefined(Name(b"Identity"));
    }
    let width = |old: u16| {
        let advance = parsed.glyph_hor_advance(ttf_parser::GlyphId(old));
        scale(f32::from(advance.unwrap_or(0)))
    };
    font.widths()
        .consecutive(0, used.glyphs.remapped_gids().map(width));
    font.finish();

    let mut flags = FontFlags::SYMBOLIC;
    flags.set(FontFlags::ITALIC, parsed.is_italic());
    flags.set(FontFlags::FIXED_PITCH, parsed.is_monospaced());
    let bbox = parsed.global_bounding_box();
    let mut info = pdf.font_descriptor(descriptor);
    info.name(name)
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
        .cap_height(scale(
            parsed.capital_height().unwrap_or(parsed.ascender()).into(),
        ))
        .stem_v(if parsed.is_bold() { 140.0 } else { 80.0 });
    if is_cff {
        info.font_file3(file);
    } else {
        info.font_file2(file);
    }
    info.finish();

    let data = compress(&subset);
    let mut stream = pdf.stream(file, &data);
    stream.filter(Filter::FlateDecode);
    if is_cff {
        stream.pair(Name(b"Subtype"), Name(b"CIDFontType0C"));
    } else {
        stream.pair(Name(b"Length1"), subset.len() as i32);
    }
    stream.finish();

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
