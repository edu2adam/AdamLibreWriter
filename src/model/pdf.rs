//! Exportar como PDF. Usa las mismas páginas y renglones que se ven en la pantalla, y lleva
//! adentro la tipografía, así que se ve igual en todos lados. El texto se puede buscar y
//! copiar.

use super::color::Color;
use super::editor::Editor;
use super::fonts::{self, Face, Glyph, SLANT, THICKENING};
use super::layout::{BORDER, Bar, Layout, Piece, Row};
use super::page::Part;
use super::picture::Picture;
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

pub fn export(editor: &Editor, title: &str) -> Result<Exported, String> {
    let mut pdf = Pdf::new();
    let mut next = Ref::new(1);
    let (catalog, tree, info) = (next.bump(), next.bump(), next.bump());
    let mut used = Fonts::new();
    let mut missing = BTreeSet::new();

    let sheet = *editor.body_layout().frame();
    // Cada archivo de imagen va una sola vez, aunque se repita.
    let mut pictures: BTreeMap<usize, (Picture, Ref)> = BTreeMap::new();
    let mut contents = Vec::new();
    for page in 0..editor.page_count() {
        let mut content = Content::new();
        let mut write = |layout: &Layout, page: usize| {
            for (_, line, left, top) in layout.page_lines(page) {
                let start = (left, sheet.page_height - top - line.above);
                write_bars(&mut content, &line.highlights(), start);
                for piece in line.label.iter().chain(&line.pieces) {
                    if let Some(picture) = piece.picture {
                        let known = pictures.entry(picture.id());
                        known.or_insert_with(|| (picture, next.bump()));
                        write_picture(&mut content, picture, start.0 + piece.x, start.1);
                    }
                    write_piece(&mut content, piece, start, &mut used, &mut missing);
                }
                write_bars(&mut content, &line.strokes(), start);
            }
            let frame = layout.frame();
            let corner = (frame.left, sheet.page_height - frame.top);
            for row in layout.page_rows(page).filter(|r| r.borders) {
                write_borders(&mut content, row, corner);
            }
        };
        write(editor.body_layout(), page);
        for part in [Part::Header, Part::Footer] {
            if let Some(band) = editor.band(part, page) {
                write(&band, 0);
            }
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
        page.media_box(Rect::new(0.0, 0.0, sheet.page_width, sheet.page_height))
            .parent(tree)
            .contents(content_id);
        let mut resources = page.resources();
        let mut dict = resources.fonts();
        for (used, font) in &fonts {
            dict.pair(Name(used.name.as_bytes()), *font);
        }
        dict.finish();
        let mut dict = resources.x_objects();
        for (id, (_, object)) in &pictures {
            dict.pair(Name(format!("I{id}").as_bytes()), *object);
        }
        dict.finish();
        resources.finish();
        page.finish();
        pdf.stream(content_id, &compress(&content))
            .filter(Filter::FlateDecode);
    }
    for (picture, id) in pictures.into_values() {
        embed_picture(&mut pdf, &mut next, id, picture)?;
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
    (left, baseline): (f32, f32),
    used: &mut Fonts,
    missing: &mut BTreeSet<char>,
) {
    if piece.glyphs.is_empty() {
        return;
    }
    let face = fonts::face(piece.style);
    let size = piece.style.points();
    let baseline = baseline + piece.rise;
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

    let [r, g, b] = channels(piece.style.color.unwrap_or(Color::BLACK));
    content.set_fill_rgb(r, g, b);
    content.begin_text();
    content.set_font(Name(used.name.as_bytes()), size);
    // Sin negrita propia, se le agrega un contorno.
    let mode = if face.fake_bold {
        content.set_stroke_rgb(r, g, b);
        content.set_line_width(THICKENING * size);
        TextRenderingMode::FillStroke
    } else {
        TextRenderingMode::Fill
    };
    content.set_text_rendering_mode(mode);
    let mut x = left + piece.x;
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

fn channels(color: Color) -> [f32; 3] {
    color.0.map(|c| f32::from(c) / 255.0)
}

fn write_bars(content: &mut Content, bars: &[Bar], (left, baseline): (f32, f32)) {
    for bar in bars {
        let [r, g, b] = channels(bar.color);
        let y = baseline - bar.top - bar.height;
        content.set_fill_rgb(r, g, b);
        content.rect(left + bar.from, y, bar.to - bar.from, bar.height);
        content.fill_nonzero();
    }
}

/// Las líneas de una fila: las de los costados de cada celda, la de abajo y la de arriba, que
/// comparte con la fila anterior.
fn write_borders(content: &mut Content, row: &Row, (left, top): (f32, f32)) {
    content.set_stroke_rgb(0.0, 0.0, 0.0);
    content.set_line_width(BORDER);
    // Que las esquinas queden cerradas.
    content.set_line_cap(pdf_writer::types::LineCapStyle::ProjectingSquareCap);
    let (above, below) = (top - row.top, top - row.bottom);
    let first = left + row.edges[0];
    let last = left + row.edges[row.edges.len() - 1];
    for edge in &row.edges {
        content.move_to(left + edge, above);
        content.line_to(left + edge, below);
    }
    for y in [above, below] {
        content.move_to(first, y);
        content.line_to(last, y);
    }
    content.stroke();
}

fn write_picture(content: &mut Content, picture: Picture, x: f32, baseline: f32) {
    let (width, height) = (picture.width.points(), picture.height.points());
    content.save_state();
    content.transform([width, 0.0, 0.0, height, x, baseline]);
    content.x_object(Name(format!("I{}", picture.id()).as_bytes()));
    content.restore_state();
}

/// Pone el archivo de una imagen. Las fotos JPEG van como están; las demás, sin comprimir con
/// pérdida y con su transparencia aparte.
fn embed_picture(pdf: &mut Pdf, next: &mut Ref, id: Ref, picture: Picture) -> Result<(), String> {
    let source = picture.source();
    let (width, height) = (source.width as i32, source.height as i32);
    let components = jpeg_components(&source.data);
    if source.format == image::ImageFormat::Jpeg
        && let Some(components @ (1 | 3)) = components
    {
        let mut object = pdf.image_xobject(id, &source.data);
        object.filter(Filter::DctDecode);
        object.width(width).height(height).bits_per_component(8);
        if components == 1 {
            object.color_space().device_gray();
        } else {
            object.color_space().device_rgb();
        }
        return Ok(());
    }
    let pixels = source.decode();
    let pixels = pixels
        .ok_or("Una de las imágenes está dañada.")?
        .into_rgba8();
    let colors: Vec<u8> = pixels.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let alpha: Vec<u8> = pixels.pixels().map(|p| p[3]).collect();
    let mask = alpha.iter().any(|a| *a < 255).then(|| next.bump());
    let data = compress(&colors);
    let mut object = pdf.image_xobject(id, &data);
    object.filter(Filter::FlateDecode);
    object.width(width).height(height).bits_per_component(8);
    object.color_space().device_rgb();
    if let Some(mask) = mask {
        object.s_mask(mask);
    }
    object.finish();
    if let Some(mask) = mask {
        let data = compress(&alpha);
        let mut object = pdf.image_xobject(mask, &data);
        object.filter(Filter::FlateDecode);
        object.width(width).height(height).bits_per_component(8);
        object.color_space().device_gray();
    }
    Ok(())
}

/// Cuántos colores tiene un JPEG: 1 si es en grises, 3 en colores y 4 si es para imprenta.
fn jpeg_components(data: &[u8]) -> Option<u8> {
    let mut i = 2;
    loop {
        // Cada parte: FF, de qué es, y cuánto mide.
        while *data.get(i)? != 0xff {
            i += 1;
        }
        let kind = *data.get(i + 1)?;
        if kind == 0xff {
            i += 1;
            continue;
        }
        let start_of_frame = matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc);
        if start_of_frame {
            // Más de 8 bits por color no todos los lectores lo muestran.
            return (*data.get(i + 4)? == 8).then_some(*data.get(i + 9)?);
        }
        let length = u16::from_be_bytes([*data.get(i + 2)?, *data.get(i + 3)?]);
        i += 2 + usize::from(length);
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
