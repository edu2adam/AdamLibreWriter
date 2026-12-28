//! Buscar, reemplazar y corregir la ortografía.

use super::App;
use crate::model::search::Query;
use crate::model::spelling;
use crate::model::text::{Position, Text};
use crate::view::Follow;
use eframe::egui;
use std::ops::Range;

impl App {
    /// Busca de nuevo si cambió el texto o lo que se busca.
    pub(super) fn refresh_search(&mut self) {
        let search = &mut self.model.search;
        let Some(document) = self.model.tabs.current().filter(|_| search.open) else {
            search.found.clear();
            search.place = None;
            return;
        };
        let editor = &document.editor;
        let query = search.query.clone();
        let place = (document.id(), editor.part(), editor.revision(), query);
        if search.place.as_ref() != Some(&place) {
            search.found = search.query.find(editor.text());
            search.place = Some(place);
        }
    }

    /// Abre la barra. Si hay algo corto seleccionado, propone buscarlo.
    pub(super) fn open_search(&mut self, replacing: bool) {
        let Some(document) = self.model.tabs.current() else {
            return;
        };
        let selected = document.editor.selected().to_plain();
        let search = &mut self.model.search;
        if !selected.is_empty() && selected.chars().count() < 80 && !selected.contains('\n') {
            search.query.text = selected;
        }
        search.open = true;
        search.replacing = replacing;
        self.view.focus_search();
    }

    /// Cambia lo que se busca, y va a la primera aparición desde donde está el cursor.
    pub(super) fn set_query(&mut self, query: Query) {
        self.model.search.query = query;
        self.refresh_search();
        let Some(document) = self.model.tabs.current_mut() else {
            return;
        };
        let start = document.editor.selection().start;
        let found = &self.model.search.found;
        let next = found.iter().find(|r| r.start >= start).or(found.first());
        if let Some(range) = next {
            document.editor.select(range.clone());
            self.view.follow(Follow::Caret);
        }
    }

    pub(super) fn find_next(&mut self, ctx: &egui::Context, forward: bool) {
        if !self.model.search.open || self.model.search.query.text.is_empty() {
            self.open_search(self.model.search.replacing);
            return;
        }
        self.refresh_search();
        let Some(document) = self.model.tabs.current_mut() else {
            return;
        };
        let selection = document.editor.selection();
        let found = &self.model.search.found;
        // Al llegar a una punta, sigue desde la otra.
        let next = if forward {
            let after = found.iter().find(|r| r.start >= selection.end);
            let after = after.filter(|r| **r != selection);
            after.or(found.first())
        } else {
            let before = found.iter().rev().find(|r| r.end <= selection.start);
            before.or(found.last())
        };
        match next {
            Some(range) => {
                document.editor.select(range.clone());
                self.view.follow(Follow::Caret);
            }
            None => self.notify(ctx, "No se encontró"),
        }
    }

    pub(super) fn replace(&mut self, ctx: &egui::Context) {
        self.refresh_search();
        if let Some(document) = self.model.tabs.current_mut() {
            let search = &self.model.search;
            if search.found.contains(&document.editor.selection()) {
                document.editor.insert(&search.replacement);
            }
        }
        self.find_next(ctx, true);
    }

    pub(super) fn replace_all(&mut self, ctx: &egui::Context) {
        self.refresh_search();
        let Some(document) = self.model.tabs.current_mut() else {
            return;
        };
        let search = &self.model.search;
        document
            .editor
            .replace_all(&search.found, &search.replacement);
        let text = match search.found.len() {
            0 => "No se encontró".to_owned(),
            1 => "Se reemplazó una vez".to_owned(),
            n => format!("Se reemplazó {n} veces"),
        };
        self.view.follow(Follow::Caret);
        self.notify(ctx, text);
    }

    /// Selecciona la palabra mal escrita que sigue. Al final del texto, sigue desde el
    /// principio.
    pub(super) fn next_mistake(&mut self, ctx: &egui::Context) {
        let Some(document) = self.model.tabs.current_mut() else {
            return;
        };
        let editor = &mut document.editor;
        let language = editor.page().language;
        let own = &self.model.preferences.spelling;
        self.model.reviewing = true;
        let repaint = ctx.clone();
        match spelling::is_ready(language, {
            let repaint = repaint.clone();
            move || repaint.request_repaint()
        }) {
            Some(true) => {}
            Some(false) => {
                let text = format!("No hay diccionario para «{}»", language.name());
                return self.notify(ctx, text);
            }
            None => return self.notify(ctx, "Cargando el diccionario… Probá de nuevo"),
        }
        let in_paragraph = |text: &Text, i: usize| -> Vec<Range<Position>> {
            let repaint = repaint.clone();
            let chars = &text.paragraphs()[i].chars;
            let found = own.mistakes(chars, language, move || repaint.request_repaint());
            let place = |r: Range<usize>| Position::new(i, r.start)..Position::new(i, r.end);
            found.into_iter().map(place).collect()
        };
        let from = editor.selection().end;
        let text = editor.text();
        let count = text.paragraphs().len();
        // El párrafo del cursor va dos veces: lo que está después, y al final lo de antes.
        let next = (0..=count).find_map(|n| {
            let i = (from.paragraph + n) % count;
            let found = in_paragraph(text, i);
            let mut found = found.into_iter();
            found.find(|r| n > 0 || r.start >= from)
        });
        match next {
            Some(range) => {
                editor.select(range);
                self.view.follow(Follow::Caret);
            }
            None => self.notify(ctx, "No hay más palabras para corregir"),
        }
    }

    pub(super) fn accept_word(&mut self, ctx: &egui::Context, word: &str, always: bool) {
        let spelling = &mut self.model.preferences.spelling;
        let words = if always {
            &mut spelling.words
        } else {
            &mut spelling.ignored
        };
        words.insert(word.replace('’', "'").to_lowercase());
        if self.model.reviewing {
            self.next_mistake(ctx);
        }
    }
}
