//! Controlador: recibe lo que hizo el usuario y cambia el modelo.
//!
//! En cada cuadro ([`App::ui`]) pasa siempre lo mismo:
//!
//! 1. se atienden los avisos de la ventana: archivos soltados y pedidos de cerrarla;
//! 2. el teclado ([`keyboard`]) genera órdenes y se ejecutan;
//! 3. la vista dibuja el modelo, sin cambiarlo, y junta las órdenes de los botones;
//! 4. esas órdenes se ejecutan ([`App::execute`]) y se ven en el cuadro siguiente.

mod autosave;
mod clipboard;
mod command;
mod files;
mod keyboard;
mod print;
mod review;

use crate::model::document::{MAX_ZOOM, MIN_ZOOM, OpenDocument};
use crate::model::editor::{Editor, Motion};
use crate::model::file::Format;
use crate::model::fonts;
use crate::model::layout::Extent;
use crate::model::page::{Page, Part};
use crate::model::picture::Picture;
use crate::model::preferences::Preferences;
use crate::model::recovery::Recovery;
use crate::model::spelling;
use crate::model::text::{Style, Text};
use crate::model::{Leave, Model};
use crate::platform::{self, Clipboard};
use crate::view::{Follow, View};
pub use command::{Command, Commands};
use eframe::egui;
use std::path::PathBuf;

/// Escalones de los botones de zoom.
const ZOOMS: [f32; 12] = [
    0.25, 0.5, 0.75, 0.9, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0, MAX_ZOOM,
];

pub struct App {
    model: Model,
    view: View,
    /// Lo último que se copió, para pegarlo con su formato.
    copied: Option<(String, Text)>,
    clipboard: Clipboard,
    /// Lo próximo que llegue del portapapeles se pega sin formato: cuándo se lo pidió.
    paste_plain: Option<f64>,
    /// Cuántos documentos nuevos se crearon.
    untitled: usize,
    /// El usuario ya decidió qué hacer con los cambios: se puede cerrar.
    allow_close: bool,
    recovery: Recovery,
    timing: autosave::Timing,
    jobs: print::Jobs,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Vec<PathBuf>) -> Self {
        let ctx = cc.egui_ctx.clone();
        fonts::prepare(move || ctx.request_repaint());
        if let Some(folder) = platform::data_folder() {
            spelling::set_folder(folder.join("diccionarios"));
        }
        let preferences = Preferences::load(|key| cc.storage.and_then(|s| s.get_string(key)));
        let folder = platform::data_folder().map(|f| f.join("recuperacion"));
        let (recovery, found) = folder.map(Recovery::start).unwrap_or_default();
        let mut app = Self::start(&cc.egui_ctx, preferences, initial);
        app.recovery = recovery;
        app.clipboard = Clipboard::connect();
        app.model.found = found;
        app
    }

    fn start(ctx: &egui::Context, preferences: Preferences, initial: Vec<PathBuf>) -> Self {
        // Ctrl +/- se usa para el zoom del documento, no de la interfaz.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        View::set_style(ctx);
        View::set_theme(ctx, preferences.theme);
        let mut app = Self {
            model: Model::new(preferences),
            view: View::default(),
            copied: None,
            clipboard: Clipboard::default(),
            paste_plain: None,
            untitled: 0,
            allow_close: false,
            recovery: Recovery::default(),
            timing: autosave::Timing::default(),
            jobs: print::Jobs::default(),
        };
        app.new_document(ctx);
        for path in initial {
            app.open_path(ctx, &path);
        }
        app
    }

    fn handle_window(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            let files = i.raw.dropped_files.iter();
            files.map(|f| f.path().to_owned()).collect()
        });
        self.drop_files(ctx, dropped);
        // Una imagen copiada en otro programa, o una captura de pantalla.
        let pasted = ctx.input(|i| {
            let mut events = i.events.iter();
            events.find_map(|e| match e {
                egui::Event::PasteImage(image) => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = pasted
            && self.model.tabs.current().is_some()
            && !self.model.is_asking()
            && !self.view.is_typing()
        {
            let [width, height] = image.resolution().map(|s| s as u32);
            let rgba = image
                .pixels()
                .iter()
                .flat_map(egui::Color32::to_srgba_unmultiplied);
            match Picture::from_pixels(width, height, rgba.collect()) {
                Ok(picture) => self.execute(ctx, Command::InsertPicture(picture)),
                Err(e) => self.model.error = Some(("No se pudo pegar la imagen", e)),
            }
        }
        if ctx.input(|i| i.viewport().close_requested())
            && self.model.tabs.iter().any(OpenDocument::is_modified)
            && !self.allow_close
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_app(ctx);
        }
        self.follow_jobs(ctx);
        let now = ctx.input(|i| i.time);
        if self.model.notice.as_ref().is_some_and(|(_, t)| now >= *t) {
            self.model.notice = None;
        }
    }

    fn notify(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        self.model.notice = Some((text.into(), ctx.input(|i| i.time) + 3.5));
    }

    // --- Órdenes ---------------------------------------------------------------------------

    fn execute_all(&mut self, ctx: &egui::Context, commands: Commands) {
        for command in commands {
            self.execute(ctx, command);
        }
    }

    fn execute(&mut self, ctx: &egui::Context, command: Command) {
        match command {
            Command::New => self.new_document(ctx),
            Command::PickFile => {
                for path in platform::pick_files() {
                    self.open_path(ctx, &path);
                }
            }
            Command::OpenRecent(location) => self.open_path(ctx, &PathBuf::from(location)),
            Command::ForgetRecent => self.model.preferences.recent.clear(),
            Command::ActivateTab(index) => {
                self.model.tabs.activate(index);
                self.update_title(ctx);
            }
            Command::NextTab(forward) => {
                self.model.tabs.step(forward);
                self.update_title(ctx);
            }
            Command::CloseTab(index) => self.close_tab(ctx, index),
            Command::Save => {
                self.save(ctx, None);
            }
            Command::SaveAs => {
                self.save(ctx, Some(&[Format::Odt, Format::Docx]));
            }
            Command::SaveAsWord => {
                self.save(ctx, Some(&[Format::Docx]));
            }
            Command::SetAutosave(on) => self.model.preferences.autosave = on,
            Command::Recover => self.recover(ctx),
            Command::DiscardFound => self.discard_found(),
            Command::LeaveFound => self.model.found.clear(),
            Command::ExportPdf => self.export_pdf(ctx),
            Command::OpenPrint => self.open_print(ctx),
            Command::SetOrder(order) => {
                if let Some(printing) = &mut self.model.printing {
                    printing.order = order;
                }
            }
            Command::PrinterSetup => self.printer_setup(),
            Command::Print => self.print(ctx),
            Command::ClosePrint => self.model.printing = None,
            Command::LeaveSaving => {
                if self.save(ctx, None) {
                    self.leave(ctx);
                }
            }
            Command::LeaveDiscarding => {
                if let Some(document) = self.model.tabs.current_mut() {
                    document.abandoned = true;
                }
                self.leave(ctx);
            }
            Command::CancelLeaving => self.cancel_leaving(),
            Command::AskPaste(formatted) => {
                self.paste_plain = (!formatted).then(|| ctx.input(|i| i.time));
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            Command::Paste(text) => self.paste(ctx, &text),
            Command::Copy | Command::Cut => self.copy(ctx, command == Command::Cut),
            Command::PickBrush(keep) => {
                let editor = self.model.tabs.current().map(|d| &d.editor);
                self.model.brush = match (self.model.brush, editor) {
                    // El segundo clic de un doble clic.
                    (Some((brush, false)), _) if keep => Some((brush, true)),
                    (None, Some(editor)) => Some((editor.pick_brush(), keep)),
                    _ => None,
                };
            }
            Command::DropBrush => self.model.brush = None,
            Command::ApplyBrush => {
                let document = self.model.tabs.current_mut();
                if let (Some((brush, keep)), Some(document)) = (self.model.brush, document) {
                    document.editor.apply_brush(brush);
                    self.model.brush = keep.then_some((brush, true));
                }
            }
            Command::SetRuler(on) => self.model.preferences.ruler = on,
            Command::ToggleMarks => {
                self.model.preferences.marks = !self.model.preferences.marks;
            }
            Command::ToggleSymbols => {
                self.model.symbols = !self.model.symbols;
                if self.model.symbols {
                    self.view.focus_symbols();
                }
            }
            Command::ToggleRuler => {
                self.model.preferences.ruler = !self.model.preferences.ruler;
            }
            Command::Compose(text) => self.model.composing = text,
            Command::ShowPage(page) => self.view.follow(Follow::Page(page)),
            Command::SetZoom(zoom) => {
                self.model.preferences.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            }
            Command::ZoomStep(closer) => {
                let zoom = self.model.preferences.zoom;
                let next = if closer {
                    ZOOMS.into_iter().find(|z| *z > zoom + 0.001)
                } else {
                    ZOOMS.into_iter().rev().find(|z| *z < zoom - 0.001)
                };
                self.model.preferences.zoom = next.unwrap_or(zoom);
            }
            Command::ZoomToWidth => {
                let zoom = self.view.zoom_to_width();
                self.model.preferences.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            }
            Command::SetTheme(theme) => {
                self.model.preferences.theme = theme;
                View::set_theme(ctx, theme);
            }
            Command::ToggleFullscreen => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
            }
            Command::ShowAbout(show) => self.model.show_about = show,
            Command::DismissError => self.model.error = None,
            Command::PageNumber(total) => {
                let Some(document) = self.model.tabs.current_mut() else {
                    return;
                };
                let in_body = document.editor.part() == Part::Body;
                let added = document.editor.insert_page_number(total);
                if in_body {
                    let text = if added {
                        "El número de página quedó en el pie"
                    } else {
                        "El pie ya tiene número de página"
                    };
                    self.notify(ctx, text);
                } else {
                    self.view.follow(Follow::Caret);
                }
            }
            Command::PickPicture => {
                if let Some(path) = platform::pick_picture() {
                    self.insert_picture_file(ctx, &path);
                }
            }
            Command::AddLanguage => self.add_language(ctx),
            Command::OpenSearch(replacing) => self.open_search(replacing),
            Command::CloseSearch => self.model.search.open = false,
            Command::SetQuery(query) => self.set_query(query),
            Command::SetReplacement(text) => self.model.search.replacement = text,
            Command::FindNext(forward) => self.find_next(ctx, forward),
            Command::Replace => self.replace(ctx),
            Command::ReplaceAll => self.replace_all(ctx),
            Command::SetSpelling(on) => self.model.preferences.spelling.on = on,
            Command::NextMistake => self.next_mistake(ctx),
            Command::CloseReview => self.model.reviewing = false,
            Command::AcceptWord(word, always) => self.accept_word(ctx, &word, always),
            Command::SetLanguage(language) => {
                // El próximo documento nuevo va a tener el mismo.
                self.model.preferences.spelling.language = language;
                if let Some(document) = self.model.tabs.current_mut() {
                    let page = Page {
                        language,
                        ..*document.editor.page()
                    };
                    document.editor.set_page(page, false);
                }
            }
            command => {
                // Los botones de color vuelven a aplicar el último que se eligió.
                match command {
                    Command::SetColor(Some(color), _) => self.model.preferences.ink = color,
                    Command::SetHighlight(Some(color), _) => {
                        self.model.preferences.highlight = color;
                    }
                    // Quien se pone a escribir ya no está pintando.
                    Command::Insert(_) | Command::Erase(_) => self.model.brush = None,
                    Command::InsertSymbol(ch) => self.model.preferences.remember_symbol(ch),
                    _ => {}
                }
                if let Some(document) = self.model.tabs.current_mut() {
                    let screen = self.view.height() / self.model.preferences.zoom;
                    // Al mover un margen, lo que se está mirando no se corre.
                    let still = matches!(command, Command::SetPage(_, true));
                    edit(&mut document.editor, screen, command);
                    if !still {
                        self.view.follow(Follow::Caret);
                    }
                }
            }
        }
    }

    // --- Cerrar ----------------------------------------------------------------------------

    /// Cierra una pestaña, preguntando antes si tiene cambios sin guardar.
    fn close_tab(&mut self, ctx: &egui::Context, index: usize) {
        let Some(document) = self.model.tabs.iter().nth(index) else {
            return;
        };
        if document.is_modified() && !document.abandoned {
            self.model.leaving = Some(Leave::Tab(document.id()));
            self.model.tabs.activate(index);
        } else {
            self.model.tabs.close(index);
        }
        self.update_title(ctx);
    }

    /// Cierra el programa, preguntando por cada documento con cambios sin guardar.
    fn close_app(&mut self, ctx: &egui::Context) {
        let pending = |d: &OpenDocument| d.is_modified() && !d.abandoned;
        let next = self.model.tabs.iter().position(pending);
        if let Some(i) = next {
            self.model.tabs.activate(i);
            self.model.leaving = Some(Leave::App);
            self.update_title(ctx);
        } else {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Sigue con lo que había quedado en suspenso, ya decidido qué hacer con los cambios.
    fn leave(&mut self, ctx: &egui::Context) {
        match self.model.leaving.take() {
            Some(Leave::App) => self.close_app(ctx),
            Some(Leave::Tab(id)) => {
                if let Some(i) = self.model.tabs.position(id) {
                    self.model.tabs.close(i);
                    self.update_title(ctx);
                }
            }
            None => {}
        }
    }

    fn cancel_leaving(&mut self) {
        self.model.leaving = None;
        // Los que se había elegido no guardar vuelven a contar.
        for document in self.model.tabs.iter_mut() {
            document.abandoned = false;
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui, out: &mut Commands) {
        self.refresh_search();
        self.view.bars(ui, &self.model, out);
        self.view.center(ui, &self.model, out);
        self.view.dialogs(ui.ctx(), &self.model, out);
        self.view.notice(ui.ctx(), &self.model);
    }
}

/// Las órdenes que solo tocan el texto o el cursor.
fn edit(editor: &mut Editor, screen: f32, command: Command) {
    match command {
        Command::Insert(text) => editor.insert(&text),
        Command::NewParagraph => editor.new_paragraph(),
        Command::LineBreak => editor.line_break(),
        Command::Erase(motion) => editor.erase(motion),
        Command::EraseAround(before, after) => {
            for _ in 0..before {
                editor.erase(Motion::Left);
            }
            for _ in 0..after {
                editor.erase(Motion::Right);
            }
        }
        Command::Toggle(attribute) => editor.toggle(attribute),
        Command::SetSize(size) => editor.set_size(size),
        Command::SetFamily(family) => editor.set_family(family),
        Command::StepSize(bigger) => editor.step_size(bigger),
        Command::SetColor(color, adjusting) => editor.set_color(color, adjusting),
        Command::SetHighlight(color, adjusting) => editor.set_highlight(color, adjusting),
        Command::Reformat(change, adjusting) => editor.reformat(change, adjusting),
        Command::ToggleList(marker) => editor.toggle_list(marker),
        Command::SetRole(role) => editor.set_role(role),
        Command::ClearFormat => editor.clear_format(),
        Command::Tab(forward) => editor.tab(forward),
        Command::PageBreak => editor.page_break(),
        Command::InsertSymbol(ch) => editor.insert_symbol(ch),
        Command::InsertPicture(picture) => editor.insert_picture(picture),
        Command::ResizePicture(width, height, adjusting) => {
            editor.resize_picture(width, height, adjusting);
        }
        Command::InsertTable(rows, columns) => editor.insert_table(rows, columns),
        Command::Table(change) => editor.change_table(change),
        Command::MoveEdge(paragraph, column, to) => editor.move_edge(paragraph, column, to),
        Command::Correct(range, word) => {
            editor.select(range);
            editor.insert(&word);
        }
        Command::SetPage(page, adjusting) => editor.set_page(page, adjusting),
        Command::Enter(part, page) => editor.enter(part, page),
        Command::SetBand(part, on) => {
            let place = editor.caret().0.page;
            let mut page = *editor.page();
            if let Some(band) = page.band_mut(part) {
                band.on = on;
            }
            editor.set_page(page, false);
            if on {
                editor.enter(part, place);
            }
        }
        Command::Seal => editor.seal(),
        Command::Undo => editor.undo(),
        Command::Redo => editor.redo(),
        Command::Move(motion, select) => editor.move_cursor(motion, select),
        Command::MoveScreen(down, select) => {
            // Un renglón de cada pantalla queda a la vista, para no perderse.
            let line = Extent::of(Style::default()).height();
            let distance = (screen - line).max(1.0);
            let distance = if down { distance } else { -distance };
            editor.move_cursor(Motion::Distance(distance), select);
        }
        Command::Place(position, select) => editor.place(position, select),
        Command::SelectWord(position) => editor.select_word(position),
        Command::SelectParagraph(position) => editor.select_paragraph(position),
        Command::SelectAll => editor.select_all(),
        _ => {}
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_window(&ctx);

        let keyboard = self.keyboard(&ctx);
        self.execute_all(&ctx, keyboard);

        let mut commands = Commands::default();
        self.draw(ui, &mut commands);
        if !commands.is_empty() {
            self.execute_all(&ctx, commands);
            ctx.request_repaint();
        }
        self.autosave(&ctx);
    }

    /// El programa se cierra bien. Si quedó algo sin guardar y sin decidir, su copia sigue.
    fn on_exit(&mut self) {
        let pending = |d: &OpenDocument| d.is_modified() && !d.abandoned;
        if !self.model.tabs.iter().any(pending) {
            self.recovery.finish();
        }
    }

    /// Preferencias que se recuerdan entre sesiones.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.model
            .preferences
            .store(|key, value| storage.set_string(key, value));
    }
}

#[cfg(test)]
mod tests;
