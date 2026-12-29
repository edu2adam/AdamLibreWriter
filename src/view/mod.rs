//! Vista: dibuja el modelo y junta las órdenes del usuario. No cambia el modelo.

mod dialogs;
mod family_menu;
mod find_bar;
mod format_bar;
mod icons;
mod letters;
mod list_menu;
mod object_bar;
mod page;
mod palette;
mod paragraph_bar;
mod pictures;
mod print_dialog;
mod review_bar;
mod role_menu;
mod ruler;
mod sheet_menu;
mod status_bar;
mod symbol_panel;
mod tab_bar;
mod theme;
mod toolbar;

use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::document::OpenDocument;
use crate::model::stops::{Kind, Stop};
use crate::model::text::Position;
use crate::model::themes::ThemeChoice;
use eframe::egui::{self, Button, vec2};
use tab_bar::tab_bar;

/// Por debajo de este ancho, los menús pasan al de los ajustes.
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
    /// Lo que se busca en la lista de tipografías, mientras está abierta.
    family_filter: Option<String>,
    /// Paleta de colores abierta, y el color a medida que se está eligiendo.
    palette: Option<palette::Use>,
    custom_color: Option<egui::Color32>,
    paragraph_menu_open: bool,
    sheet_menu_open: bool,
    /// Últimas marcas elegidas para las listas con viñetas y numeradas.
    list_markers: list_menu::Markers,
    letters: letters::Letters,
    pictures: pictures::Pictures,
    /// Se está escribiendo en la barra de buscar, y hay que pasar a hacerlo.
    typing_search: bool,
    focus_search: bool,
    /// Lo mismo en el panel de los símbolos, y lo que se busca en él.
    typing_symbol: bool,
    focus_symbols: bool,
    symbol_filter: String,
    /// Lo que se está arrastrando con el puntero.
    drag: Option<page::Drag>,
    /// Se apretó el botón sobre una imagen: arrastrar no selecciona texto.
    on_picture: bool,
    /// Lo último que se propuso para una palabra mal escrita.
    suggested: Option<page::Suggestions>,
    /// Último cambio del texto: documento, momento y dónde quedó el cursor.
    typed: Option<(egui::Id, u64, Position)>,
    /// Conservar la proporción al escribir el tamaño de una imagen.
    free_picture: bool,
    /// Lo que se está arrastrando en una regla, y en cuál de las hojas a la vista.
    grip: Option<ruler::Grip>,
    grip_sheet: usize,
    /// La clase de tabulación que se agrega.
    stop_kind: Kind,
    /// Sobre cuál se abrió el menú.
    clicked_stop: Option<Stop>,
    #[cfg(test)]
    ruler_top: f32,
}

impl View {
    /// Aspecto general, que se fija una sola vez al arrancar.
    pub fn set_style(ctx: &egui::Context) {
        letters::start(ctx);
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

    /// Se está escribiendo en alguna barra, y no en el documento.
    pub fn is_typing(&self) -> bool {
        self.is_typing_size() || self.typing_search || self.typing_symbol
    }

    /// Pasa a escribir en la barra de buscar.
    pub fn focus_search(&mut self) {
        self.focus_search = true;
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
            self.typing_search = false;
            self.typing_symbol = false;
            return;
        };
        egui::Panel::top("format")
            .frame(bar)
            .show(ui, |ui| self.format_bar(ui, model, document, narrow, out));
        if model.tabs.len() > 1 {
            egui::Panel::top("tabs")
                .frame(bar)
                .show(ui, |ui| tab_bar(ui, model, out));
        }
        egui::Panel::bottom("status")
            .frame(bar)
            .show(ui, |ui| self.status_bar(ui, model, document, out));
        // Lo que depende de lo que se está haciendo va abajo, para que el texto no se corra.
        if model.search.open {
            egui::Panel::bottom("find")
                .frame(bar)
                .show(ui, |ui| self.find_bar(ui, model, out));
        } else {
            self.typing_search = false;
        }
        if model.reviewing {
            egui::Panel::bottom("review")
                .frame(bar)
                .show(ui, |ui| self.review_bar(ui, model, document, out));
        }
        if self.has_object_bar(document) {
            egui::Panel::bottom("object")
                .frame(bar)
                .show(ui, |ui| self.object_bar(ui, document, out));
        }
        if model.symbols {
            // Con poco lugar al costado, va abajo.
            let panel = if narrow {
                egui::Panel::bottom("symbols").exact_size(260.0)
            } else {
                let margins = bar.inner_margin.sum().x;
                egui::Panel::right("symbols").exact_size(symbol_panel::WIDTH + margins)
            };
            panel
                .frame(bar)
                .resizable(false)
                .show(ui, |ui| self.symbol_panel(ui, model, document, out));
        } else {
            self.typing_symbol = false;
        }
    }

    /// El centro de la ventana: las hojas o, sin documentos, la bienvenida.
    pub fn center(&mut self, ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
        let background = theme::color(theme::current(model.preferences.theme, ui).page);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(background))
            .show(ui, |ui| match model.tabs.current() {
                Some(document) => self.document(ui, model, document, out),
                None => welcome(ui, model, out),
            });
    }

    /// Las hojas y, si se muestran, las reglas.
    fn document(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        if !model.preferences.ruler {
            self.pages(ui, model, document, out);
            return;
        }
        let area = ui.available_rect_before_wrap();
        let mut inside = area;
        inside.min += egui::Vec2::splat(ruler::THICKNESS);
        let builder = egui::UiBuilder::new().max_rect(inside);
        let placement = ui
            .scope_builder(builder, |ui| self.pages(ui, model, document, out))
            .inner;
        self.rulers(ui, model, &document.editor, area, &placement, out);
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
