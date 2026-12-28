//! Color de letra y de resaltado: un botón que aplica el último y una paleta para elegir.

use super::{View, icons, theme};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::color::Color;
use crate::model::document::OpenDocument;
use eframe::egui::color_picker::{Alpha, color_picker_color32};
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{
    self, Align2, Button, Color32, FontId, PopupCloseBehavior, Rect, Sense, Stroke, vec2,
};

const COLUMNS: usize = 8;
const SWATCH: f32 = 22.0;

/// Grises, vivos, oscuros y claros.
const INKS: [u32; 32] = [
    0x000000, 0x333333, 0x555555, 0x777777, 0x999999, 0xbbbbbb, 0xdddddd, 0xffffff, //
    0xc00000, 0xff0000, 0xff8000, 0xffc000, 0x00a933, 0x008080, 0x2a6099, 0x800080, //
    0x7b1010, 0xb85c00, 0x806000, 0x1e6a39, 0x0b5345, 0x1f3864, 0x4b1f6f, 0x8b1a5c, //
    0xf4a6a6, 0xffcc99, 0xfff2a8, 0xb6e2b6, 0xa8ddd9, 0xa9c7ec, 0xd3b5e8, 0xf5b5d8,
];
const HIGHLIGHTS: [u32; 16] = [
    0xffff00, 0x80ff80, 0x00ffff, 0x66b2ff, 0xff80ff, 0xff8080, 0xffb000, 0xcccccc, //
    0xfff2a8, 0xb6e2b6, 0xa8ddd9, 0xa9c7ec, 0xd3b5e8, 0xf5b5d8, 0xffcc99, 0xe6e6e6,
];

/// Qué color se elige.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Use {
    Ink,
    Highlight,
}

impl Use {
    fn command(self, color: Option<Color>, adjusting: bool) -> Command {
        match self {
            Self::Ink => Command::SetColor(color, adjusting),
            Self::Highlight => Command::SetHighlight(color, adjusting),
        }
    }
}

fn color32(color: Color) -> Color32 {
    theme::color(color.0)
}

impl View {
    pub(super) fn color_controls(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        for what in [Use::Ink, Use::Highlight] {
            let (last, current, name) = match what {
                Use::Ink => (
                    model.preferences.ink,
                    document.editor.color(),
                    "Color de letra",
                ),
                Use::Highlight => (
                    model.preferences.highlight,
                    document.editor.highlight(),
                    "Resaltado",
                ),
            };
            let size = egui::TextStyle::Button.resolve(ui.style()).size;
            let button = icons::button(ui, false, 28.0, name, |painter, rect, color| match what {
                Use::Ink => {
                    let font = FontId::proportional(size);
                    let top = rect.center_top() - vec2(0.0, 5.0);
                    painter.text(top, Align2::CENTER_TOP, "A", font, color);
                    let bar = Rect::from_min_max(rect.left_bottom() - vec2(0.0, 1.0), rect.max);
                    painter.rect_filled(bar.expand2(vec2(0.0, 1.5)), 1.0, color32(last));
                }
                Use::Highlight => {
                    painter.rect_filled(rect.expand2(vec2(2.0, 1.0)), 2.0, color32(last));
                    let font = FontId::proportional(size * 0.9);
                    let ink = Color32::BLACK;
                    painter.text(rect.center(), Align2::CENTER_CENTER, "ab", font, ink);
                }
            });
            if button.on_hover_text(name).clicked() {
                // Un segundo clic en el resaltado lo quita.
                let same = what == Use::Highlight && current == Some(Some(last));
                out.push(what.command((!same).then_some(last), false));
            }

            let arrow = Button::new("⏷").min_size(vec2(16.0, 0.0));
            let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
            let padding = std::mem::replace(&mut ui.spacing_mut().button_padding.x, 2.0);
            let (response, menu) = MenuButton::from_button(arrow)
                .config(config)
                .ui(ui, |ui| self.palette(ui, what, last, current, out));
            ui.spacing_mut().button_padding.x = padding;
            if menu.is_none() && self.palette == Some(what) {
                self.palette = None;
                self.custom_color = None;
            }
            response.on_hover_text(format!("{name}: elegir"));
        }
    }

    fn palette(
        &mut self,
        ui: &mut egui::Ui,
        what: Use,
        last: Color,
        current: Option<Option<Color>>,
        out: &mut Commands,
    ) {
        if self.palette != Some(what) {
            self.palette = Some(what);
            self.custom_color = None;
            // Lo que se pruebe acá se deshace aparte de lo anterior.
            out.push(Command::Seal);
        }
        ui.spacing_mut().button_padding.x = 8.0;
        let (none, colors) = match what {
            Use::Ink => ("Automático", &INKS[..]),
            Use::Highlight => ("Sin resaltado", &HIGHLIGHTS[..]),
        };
        if ui.selectable_label(current == Some(None), none).clicked() {
            out.push(what.command(None, false));
            ui.close();
        }
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for row in colors.chunks(COLUMNS) {
            ui.horizontal(|ui| {
                for rgb in row {
                    let [_, r, g, b] = rgb.to_be_bytes();
                    let color = Color([r, g, b]);
                    if swatch(ui, color, current == Some(Some(color))).clicked() {
                        out.push(what.command(Some(color), false));
                        ui.close();
                    }
                }
            });
        }
        ui.add_space(4.0);
        let open = self.custom_color.is_some();
        if ui.selectable_label(open, "Otro color…").clicked() {
            let start = current.flatten().unwrap_or(last);
            self.custom_color = (!open).then_some(color32(start));
        }
        if let Some(custom) = &mut self.custom_color
            && color_picker_color32(ui, custom, Alpha::Opaque)
        {
            let [r, g, b, _] = custom.to_array();
            out.push(what.command(Some(Color([r, g, b])), true));
        }
    }
}

fn swatch(ui: &mut egui::Ui, color: Color, chosen: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(SWATCH), Sense::click());
    let visuals = ui.visuals();
    let border = if chosen || response.hovered() {
        Stroke::new(2.0, visuals.selection.bg_fill)
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    let outside = egui::StrokeKind::Outside;
    ui.painter()
        .rect(rect.shrink(1.0), 3.0, color32(color), border, outside);
    response.on_hover_text(color.to_string())
}
