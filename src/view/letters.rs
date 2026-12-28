//! Las letras del documento: le da a egui las tipografías que hacen falta y las dibuja.

use super::theme;
use crate::model::fonts::{Face, SLANT, THICKENING, face};
use crate::model::text::Style;
use eframe::egui::emath::TSTransform;
use eframe::egui::epaint::TextShape;
use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, vec2};
use std::sync::Arc;

/// Color de lo que no tiene uno elegido. Es negro con cualquier tema, como en el PDF.
pub const INK: Color32 = Color32::BLACK;
/// Tamaño, en píxeles, hasta el que egui dibuja bien cada letra. Las más grandes se dibujan
/// con este y se amplían: si no, no aparecerían.
const MAX_PIXELS: f32 = 256.0;

/// Con qué nombre conoce egui a una tipografía del documento.
pub fn family(face: &Face) -> FontFamily {
    FontFamily::Name(face.key.as_str().into())
}

fn add(fonts: &mut FontDefinitions, face: &Face) {
    let mut data = FontData::from_static(face.data);
    data.index = face.index;
    if let Some(weight) = face.weight {
        data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
    }
    fonts.font_data.insert(face.key.clone(), Arc::new(data));
    // Las de la interfaz quedan para lo que esta no tenga, como los emojis.
    let mut names = vec![face.key.clone()];
    let others = fonts.families.get(&FontFamily::Proportional);
    names.extend(others.into_iter().flatten().cloned());
    fonts.families.insert(family(face), names);
}

/// Prepara las cuatro variantes de la tipografía común, que se usan siempre.
pub fn start(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
        let style = Style {
            bold,
            italic,
            ..Style::default()
        };
        add(&mut fonts, face(style));
    }
    ctx.set_fonts(fonts);
}

/// Dibuja las letras, y anota las tipografías que egui todavía no tiene.
#[derive(Default)]
pub struct Letters {
    missing: Vec<&'static Face>,
}

impl Letters {
    /// Escribe un texto con el principio de su línea de base en `pos`. Devuelve su ancho.
    pub fn draw(
        &mut self,
        painter: &egui::Painter,
        pos: Pos2,
        text: &str,
        style: Style,
        scale: f32,
    ) -> f32 {
        let face = face(style);
        let mut name = family(face);
        let known = painter
            .ctx()
            .fonts(|f| f.definitions().families.contains_key(&name));
        if !known {
            self.missing.push(face);
            name = FontFamily::Proportional; // por este cuadro
        }
        let ink = style.color.map_or(INK, |c| theme::color(c.0));
        let size = style.points() * scale;
        let limit = MAX_PIXELS / painter.pixels_per_point();
        let galley =
            painter.layout_no_wrap(text.to_owned(), FontId::new(size.min(limit), name), ink);
        let mut shape = TextShape::new(Pos2::ZERO, galley, ink);
        if size > limit {
            shape.transform(TSTransform::from_scaling(size / limit));
        }
        let first = shape.galley.rows.first();
        let baseline = first.and_then(|r| Some(r.pos.y + r.row.glyphs.first()?.pos.y));
        let baseline = baseline.unwrap_or(0.0);
        if face.fake_italic {
            lean(&mut shape, baseline);
        }
        shape.pos = pos - vec2(0.0, baseline);
        let width = shape.galley.size().x;
        if face.fake_bold {
            // Dos veces, apenas corrida: queda más gruesa.
            let shift = vec2(THICKENING * size / 2.0, 0.0);
            let mut left = shape.clone();
            left.pos -= shift;
            painter.add(left);
            shape.pos += shift;
        }
        painter.add(shape);
        width
    }

    /// Le da a egui las tipografías que faltaron, y pide dibujar de nuevo este cuadro.
    pub fn finish(&mut self, ctx: &egui::Context) {
        if self.missing.is_empty() {
            return;
        }
        let mut fonts = ctx.fonts(|f| f.definitions().clone());
        for face in self.missing.drain(..) {
            add(&mut fonts, face);
        }
        ctx.set_fonts(fonts);
        ctx.request_discard("tipografía nueva");
        ctx.request_repaint();
    }
}

/// Inclina las letras, sin mover la línea de base.
fn lean(shape: &mut TextShape, baseline: f32) {
    let galley = Arc::make_mut(&mut shape.galley);
    for placed in &mut galley.rows {
        let baseline = baseline - placed.pos.y;
        let row = Arc::make_mut(&mut placed.row);
        for vertex in &mut row.visuals.mesh.vertices {
            vertex.pos.x += (baseline - vertex.pos.y) * SLANT;
        }
        row.visuals.mesh_bounds = row.visuals.mesh.calc_bounds();
    }
}
