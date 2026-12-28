//! Barra de buscar y reemplazar.

use super::View;
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::search::Query;
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, Button, Id, Key, TextEdit, vec2};

impl View {
    pub(super) fn find_bar(&mut self, ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
        let search = &model.search;
        let (find, replace) = (Id::unique("buscar"), Id::unique("reemplazar"));
        ui.spacing_mut().interact_size.y = 28.0;
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.horizontal_wrapped(|ui| {
            let mut query = search.query.clone();
            let response = ui.add(field(&mut query.text).id(find).hint_text("Buscar"));
            if std::mem::take(&mut self.focus_search) {
                response.request_focus();
                // Todo seleccionado: lo que se escriba reemplaza a lo anterior.
                let mut state = TextEdit::load_state(ui.ctx(), find).unwrap_or_default();
                let end = CCursor::new(query.text.chars().count());
                let all = CCursorRange::two(CCursor::new(0), end);
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), find);
            }
            if response.changed() {
                out.push(Command::SetQuery(query.clone()));
            }
            if entered(ui, &response) {
                // Entrar busca la que sigue, y Mayús+Entrar la anterior.
                let back = ui.input(|i| i.modifiers.shift);
                out.push(Command::FindNext(!back));
                response.request_focus();
            }

            for (icon, forward, help) in [
                ("⏶", false, "Anterior (Mayús+F3)"),
                ("⏷", true, "Siguiente (F3)"),
            ] {
                if ui.button(icon).on_hover_text(help).clicked() {
                    out.push(Command::FindNext(forward));
                }
            }
            type Option = (&'static str, &'static str, fn(&mut Query) -> &mut bool);
            let options: [Option; 3] = [
                ("Aa", "Distinguir mayúsculas y minúsculas", |q| {
                    &mut q.case
                }),
                ("á", "Distinguir los acentos", |q| &mut q.accents),
                ("|ab|", "Solo palabras completas", |q| &mut q.whole),
            ];
            for (label, help, value) in options {
                let mut changed = search.query.clone();
                let on = value(&mut changed);
                let button = ui.selectable_label(*on, label).on_hover_text(help);
                if button.clicked() {
                    *on = !*on;
                    out.push(Command::SetQuery(changed));
                }
            }
            ui.add_sized(vec2(70.0, 28.0), egui::Label::new(count(model)));

            let mut replacing = false;
            if search.replacing {
                ui.separator();
                let mut text = search.replacement.clone();
                let hint = "Reemplazar por";
                let response = ui.add(field(&mut text).id(replace).hint_text(hint));
                if response.changed() {
                    out.push(Command::SetReplacement(text));
                }
                if entered(ui, &response) {
                    out.push(Command::Replace);
                    response.request_focus();
                }
                replacing = ui.memory(|m| m.has_focus(replace));
                let any = !search.found.is_empty();
                for (label, command) in [
                    ("Reemplazar", Command::Replace),
                    ("Reemplazar todas", Command::ReplaceAll),
                ] {
                    if ui.add_enabled(any, Button::new(label)).clicked() {
                        out.push(command);
                    }
                }
            } else if ui.button("Reemplazar…").clicked() {
                out.push(Command::OpenSearch(true));
            }
            if ui.button("✖").on_hover_text("Cerrar (Esc)").clicked() {
                out.push(Command::CloseSearch);
            }
            self.typing_search = replacing || ui.memory(|m| m.has_focus(find));
            let escape = ui.input(|i| i.key_pressed(Key::Escape));
            if escape && (self.typing_search || response.lost_focus()) {
                self.typing_search = false;
                out.push(Command::CloseSearch);
            }
        });
    }
}

fn field(text: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(text)
        .desired_width(210.0)
        .min_size(vec2(0.0, 28.0))
        .margin(vec2(8.0, 5.0))
}

/// Si se apretó Entrar en ese campo.
fn entered(ui: &egui::Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// «3 de 12», o cuántas hay si ninguna está seleccionada.
fn count(model: &Model) -> String {
    let search = &model.search;
    let total = search.found.len();
    if search.query.text.is_empty() {
        return String::new();
    }
    let selection = model.tabs.current().map(|d| d.editor.selection());
    let current = search
        .found
        .iter()
        .position(|r| Some(r) == selection.as_ref());
    match (current, total) {
        (_, 0) => "Ninguna".into(),
        (Some(i), _) => format!("{} de {total}", i + 1),
        (None, _) => total.to_string(),
    }
}
