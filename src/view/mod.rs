//! Vista: dibuja el modelo y junta las órdenes del usuario. No cambia el modelo.

mod dialogs;
mod format_bar;
mod page;
mod tab_bar;
mod theme;
mod toolbar;

use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::fonts::Face;
use crate::model::themes::ThemeChoice;
use eframe::egui::{self, Align, Button, FontData, FontDefinitions, FontFamily, Layout, vec2};
use std::sync::Arc;
use tab_bar::tab_bar;

/// Por debajo de este ancho la barra se reparte entre arriba y abajo.
const NARROW: f32 = 620.0;

/// Qué tiene que quedar a la vista en el próximo cuadro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Follow {
    Caret,
    Page(usize),
}

/// Lo que hace falta recordar entre un cuadro y otro solo para dibujar.
#[derive(Default)]
pub struct View {
    follow: Option<Follow>,
    /// Lo que se vio en el último cuadro.
    shown: Option<page::Shown>,
    /// Momento en que se movió el cursor: recién ahí empieza a titilar.
    caret_moved: f64,
    /// Tamaño de letra a medio escribir en la barra.
    size_input: Option<String>,
}

/// Tipografía del documento, dentro de la interfaz.
fn family(face: Face) -> FontFamily {
    FontFamily::Name(face.name().into())
}

impl View {
    /// Aspecto general, que se fija una sola vez al arrancar.
    pub fn set_style(ctx: &egui::Context) {
        let mut fonts = FontDefinitions::default();
        let others = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        for face in Face::ALL {
            let name = face.name().to_owned();
            let data = FontData::from_static(face.data());
            fonts.font_data.insert(name.clone(), Arc::new(data));
            // Las demás quedan para lo que esta no tenga, como los emojis.
            let mut names = vec![name];
            names.extend(others.iter().cloned());
            fonts.families.insert(family(face), names);
        }
        ctx.set_fonts(fonts);
        ctx.all_styles_mut(|style| {
            style.spacing.button_padding = vec2(8.0, 5.0);
            style.spacing.interact_size.y = 26.0;
            for font in style.text_styles.values_mut() {
                font.size *= 1.08;
            }
        });
    }

    pub fn set_theme(ctx: &egui::Context, choice: ThemeChoice) {
        theme::apply(ctx, choice);
    }

    /// Se está escribiendo un tamaño en la barra, y no en el documento.
    pub fn is_typing_size(&self) -> bool {
        self.size_input.is_some()
    }

    /// Pide que algo quede a la vista.
    pub fn follow(&mut self, what: Follow) {
        self.follow = Some(what);
    }

    /// Todo lo que rodea al documento.
    pub fn bars(&mut self, ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
        let bar_color = theme::color(theme::current(model.preferences.theme, ui).bar);
        let narrow = ui.available_width() < NARROW;
        let bar = egui::Frame::side_top_panel(ui.style())
            .fill(bar_color)
            .inner_margin(6.0);
        egui::Panel::top("toolbar")
            .frame(bar)
            .show(ui, |ui| self.toolbar(ui, model, narrow, out));
        let Some(document) = model.tabs.current() else {
            self.size_input = None;
            return;
        };
        egui::Panel::top("format")
            .frame(bar)
            .show(ui, |ui| self.format_bar(ui, document, out));
        if model.tabs.len() > 1 {
            egui::Panel::top("tabs")
                .frame(bar)
                .show(ui, |ui| tab_bar(ui, model, out));
        }
        if narrow {
            egui::Panel::bottom("bottom_bar").frame(bar).show(ui, |ui| {
                ui.horizontal(|ui| {
                    self.page_controls(ui, document, out);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add_space((ui.available_width() - 160.0).max(0.0));
                            self.zoom_controls(ui, model, out);
                        });
                    });
                });
            });
        }
    }

    /// El centro de la ventana: las hojas o, sin documentos, la bienvenida.
    pub fn center(&mut self, ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
        let background = theme::color(theme::current(model.preferences.theme, ui).page);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(background))
            .show(ui, |ui| match model.tabs.current() {
                Some(document) => self.pages(ui, model, document, out),
                None => welcome(ui, model, out),
            });
    }
}

fn welcome(ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
    let recent = &model.preferences.recent;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * if recent.is_empty() { 0.32 } else { 0.16 });
        ui.heading(crate::APP_NAME);
        ui.add_space(8.0);
        ui.label("Empezá un documento, abrí uno o arrastralo hasta esta ventana.");
        ui.add_space(16.0);
        for (label, command) in [
            ("🗋  Documento nuevo", Command::New),
            ("🗁  Abrir", Command::PickFile),
        ] {
            let button = Button::new(label).min_size(vec2(180.0, 40.0));
            if ui.add(button).clicked() {
                out.push(command);
            }
            ui.add_space(4.0);
        }
        if !recent.is_empty() {
            ui.add_space(20.0);
            ui.label(egui::RichText::new("Recientes").strong());
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    let width = (ui.available_width() - 24.0).min(520.0);
                    for location in recent {
                        let name = egui::RichText::new(file_name(location));
                        let button = Button::new(name).truncate().min_size(vec2(width, 32.0));
                        if ui
                            .add_sized(vec2(width, 32.0), button)
                            .on_hover_text(location)
                            .clicked()
                        {
                            out.push(Command::OpenRecent(location.clone()));
                        }
                    }
                    ui.add_space(6.0);
                    if ui.small_button("Vaciar la lista").clicked() {
                        out.push(Command::ForgetRecent);
                    }
                });
        }
    });
}

/// Solo el nombre de un archivo reciente.
fn file_name(location: &str) -> String {
    let name = std::path::Path::new(location).file_name();
    name.map_or_else(|| location.into(), |n| n.to_string_lossy().into_owned())
}
