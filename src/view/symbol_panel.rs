//! Panel para insertar caracteres que no están en el teclado.

use super::letters::INK;
use super::{View, theme};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::document::OpenDocument;
use crate::model::fonts;
use crate::model::symbols::{self, GROUPS};
use crate::model::text::{Size, Style};
use eframe::egui::{self, Color32, Id, Key, Rect, Sense, TextEdit, pos2, vec2};

/// Lado de cada casilla, y cuántas van en un renglón al costado de la ventana.
const SIDE: f32 = 32.0;
const COLUMNS: usize = 8;
/// Ancho del panel: las casillas y la barra para desplazarse.
pub(super) const WIDTH: f32 = SIDE * COLUMNS as f32 + 12.0;
/// Lo que ocupa abajo la muestra del que se está por insertar.
const SAMPLE: f32 = 74.0;

impl View {
    pub fn focus_symbols(&mut self) {
        self.focus_symbols = true;
    }

    pub(super) fn symbol_panel(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        ui.horizontal(|ui| {
            ui.strong("Caracteres especiales");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close = ui.button("✖").on_hover_text("Cerrar (Ctrl+Mayús+I)");
                if close.clicked() {
                    out.push(Command::ToggleSymbols);
                }
            });
        });
        let id = Id::unique("buscar un símbolo");
        let field = TextEdit::singleline(&mut self.symbol_filter)
            .id(id)
            .hint_text("Buscar: flecha, euro, grado…")
            .margin(vec2(8.0, 5.0))
            .desired_width(f32::INFINITY);
        let field = ui
            .add(field)
            .on_hover_text("Por su nombre, o por su código: por ejemplo, 20AC para el euro");
        if std::mem::take(&mut self.focus_symbols) {
            field.request_focus();
        }
        let style = Style {
            size: Size::from_points(15.0),
            family: document.editor.style().family,
            ..Style::default()
        };
        let searching = !self.symbol_filter.trim().is_empty();
        let found = if searching {
            symbols::search(&self.symbol_filter)
        } else {
            Vec::new()
        };
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            // Entrar pone el primero, y se sigue escribiendo en el documento.
            if let Some(first) = found.iter().find(|c| available(style, **c)) {
                out.push(Command::InsertSymbol(*first));
                self.symbol_filter.clear();
            }
        }
        self.typing_symbol = field.has_focus();
        ui.add_space(2.0);

        let mut over = None;
        let height = (ui.available_height() - SAMPLE).max(SIDE * 2.0);
        egui::ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if searching {
                    let shown = self.grid(ui, model, "", style, &found, &mut over, out);
                    if !shown {
                        ui.weak("No hay ninguno con ese nombre");
                    }
                    return;
                }
                if !model.preferences.symbols.is_empty() {
                    ui.weak("Últimos usados");
                    let recent = &model.preferences.symbols;
                    self.grid(ui, model, "últimos", style, recent, &mut over, out);
                }
                for group in &GROUPS {
                    ui.weak(group.name);
                    let own: Vec<char> = group.symbols.iter().map(|(ch, _)| *ch).collect();
                    self.grid(ui, model, group.name, style, &own, &mut over, out);
                }
            });
        self.sample(ui, style, over);
    }

    #[expect(clippy::too_many_arguments)]
    /// Las casillas. Devuelve si había alguna: no muestra los que ninguna tipografía tiene.
    fn grid(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        section: &str,
        style: Style,
        symbols: &[char],
        over: &mut Option<char>,
        out: &mut Commands,
    ) -> bool {
        let shown: Vec<char> = symbols
            .iter()
            .copied()
            .filter(|c| available(style, *c))
            .collect();
        // Abajo de la ventana entran más que al costado.
        let columns = ((ui.available_width() / SIDE) as usize).max(1);
        let rows = shown.len().div_ceil(columns);
        let size = vec2(columns as f32, rows as f32) * SIDE;
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        if !ui.is_rect_visible(rect) {
            return !shown.is_empty();
        }
        let paper = theme::color(theme::current(model.preferences.theme, ui).field);
        for (i, ch) in shown.iter().enumerate() {
            let place = vec2((i % columns) as f32, (i / columns) as f32) * SIDE;
            let cell = Rect::from_min_size(rect.min + place, vec2(SIDE, SIDE)).shrink(1.0);
            if !ui.is_rect_visible(cell) {
                continue;
            }
            let id = Id::unique(("símbolo", section, *ch));
            let response = ui.interact(cell, id, Sense::click());
            let visuals = ui.visuals();
            let (fill, line) = if response.hovered() {
                *over = Some(*ch);
                (visuals.selection.bg_fill, visuals.selection.stroke.color)
            } else {
                (paper, visuals.text_color())
            };
            ui.painter().rect_filled(cell, 3.0, fill);
            self.glyph(ui, cell, *ch, style, line);
            let name = symbols::name(*ch).unwrap_or_else(|| code(*ch));
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
            if response.clicked() {
                out.push(Command::InsertSymbol(*ch));
            }
        }
        true
    }

    /// Un carácter en el medio de un lugar, con la tipografía con la que se va a insertar.
    fn glyph(&mut self, ui: &egui::Ui, place: Rect, ch: char, style: Style, color: Color32) {
        if ch.is_whitespace() {
            // No se ve: se marca cuánto ocupa.
            let size = style.points() * 1.3;
            let width = width(ch, style) * size;
            let (y, x) = (place.center().y + 5.0, place.center().x);
            let (left, right) = (x - width / 2.0, x + width / 2.0);
            let line = egui::Stroke::new(1.5, color);
            for points in [
                [pos2(left, y - 5.0), pos2(left, y)],
                [pos2(left, y), pos2(right, y)],
                [pos2(right, y), pos2(right, y - 5.0)],
            ] {
                ui.painter().line_segment(points, line);
            }
            return;
        }
        let style = Style {
            family: family(style, ch),
            color: Some(crate::model::color::Color([
                color.r(),
                color.g(),
                color.b(),
            ])),
            ..style
        };
        let scale = 1.3;
        let size = style.points() * scale;
        // Uno muy ancho se achica para que entre.
        let wide = width(ch, style) * size;
        let scale = scale * ((place.width() - 4.0) / wide).min(1.0);
        let x = place.center().x - wide.min(place.width() - 4.0) / 2.0;
        let base = pos2(x, place.center().y + size * 0.33);
        let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
        let text = ch.to_string();
        self.letters.draw(&painter, base, &text, style, scale);
    }

    /// El que está bajo el puntero, más grande, con su nombre y su código.
    fn sample(&mut self, ui: &mut egui::Ui, style: Style, over: Option<char>) {
        ui.separator();
        let Some(ch) = over else {
            ui.weak("Un clic lo inserta donde está el cursor.");
            return;
        };
        let room = vec2(ui.available_width(), SAMPLE - 14.0);
        let (rect, _) = ui.allocate_exact_size(room, Sense::hover());
        let paper = Rect::from_min_size(rect.min, vec2(52.0, 52.0));
        ui.painter().rect_filled(paper, 3.0, Color32::WHITE);
        let big = Style {
            size: Size::from_points(26.0),
            ..style
        };
        self.glyph(ui, paper, ch, big, INK);
        let text = Rect::from_min_max(paper.right_top() + vec2(8.0, 0.0), rect.max);
        let builder = egui::UiBuilder::new().max_rect(text);
        ui.scope_builder(builder, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            if let Some(name) = symbols::name(ch) {
                ui.label(capitalized(&name));
            }
            let own = family(style, ch);
            let from = if own == style.family {
                String::new()
            } else {
                format!(" — {}", own.name())
            };
            ui.weak(egui::RichText::new(code(ch) + &from).small());
        });
    }
}

fn code(ch: char) -> String {
    format!("U+{:04X}", u32::from(ch))
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// La del texto si lo tiene; si no, otra que lo tenga.
fn family(style: Style, ch: char) -> fonts::Family {
    if fonts::has(style, ch) {
        style.family
    } else {
        fonts::family_with(ch).unwrap_or(style.family)
    }
}

fn available(style: Style, ch: char) -> bool {
    fonts::has(style, ch) || fonts::family_with(ch).is_some()
}

/// Lo que ocupa, en relación al tamaño de la letra.
fn width(ch: char, style: Style) -> f32 {
    let style = Style {
        family: family(style, ch),
        ..style
    };
    let glyphs = fonts::shape(ch.encode_utf8(&mut [0; 4]), fonts::face(style));
    glyphs.iter().map(|g| g.advance).sum()
}
