//! Guardado automático: las copias de recuperación y, si se eligió, el archivo mismo.

use super::App;
use super::files::write_document;
use crate::model::document::OpenDocument;
use crate::model::file::location;
use crate::model::recovery;
use eframe::egui::{self, Event, Id};
use std::collections::HashMap;

/// Se guarda cuando se deja de escribir por este rato, en segundos…
const PAUSE: f64 = 2.0;
/// …pero no más seguido que esto…
const LEAST: f64 = 10.0;
/// …ni más tarde que esto desde el primer cambio, aunque se siga escribiendo.
const MOST: f64 = 60.0;

/// Cuándo se guardó cada documento, y desde cuándo tiene cambios sin guardar.
#[derive(Default)]
pub(super) struct Timing {
    touched: f64,
    saved: HashMap<Id, f64>,
    waiting: HashMap<Id, f64>,
}

impl App {
    /// Guarda lo que haga falta. Se llama en cada cuadro.
    pub(super) fn autosave(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let quiet = |e: &Event| matches!(e, Event::PointerMoved(_) | Event::PointerGone);
        if ctx.input(|i| !i.events.iter().all(quiet)) {
            self.timing.touched = now;
        }
        let in_file = self.model.preferences.autosave;
        let mut keep = Vec::new();
        let mut next = f64::INFINITY;
        let mut failure = None;
        for document in self.model.tabs.iter_mut() {
            let id = document.id();
            if !document.is_modified() || document.abandoned {
                self.timing.waiting.remove(&id);
                continue;
            }
            keep.push(id);
            let in_file = in_file && !document.stuck && document.format().is_some();
            if !in_file && self.recovery.is_current(document) {
                self.timing.waiting.remove(&id);
                continue;
            }
            let since = *self.timing.waiting.entry(id).or_insert(now);
            let last = self.timing.saved.get(&id).map_or(0.0, |s| s + LEAST);
            let due = (self.timing.touched + PAUSE).max(last).min(since + MOST);
            if now < due {
                next = next.min(due - now);
                continue;
            }
            self.timing.waiting.remove(&id);
            self.timing.saved.insert(id, now);
            let done = in_file && {
                let result = save_in_place(document);
                document.stuck = result.is_err();
                failure = failure.or(result.err());
                !document.stuck
            };
            if !done {
                self.recovery.save(document);
            }
        }
        self.recovery.keep_only(&keep);
        let current = self.model.tabs.current();
        self.model.copied = current.is_some_and(|d| self.recovery.is_current(d));
        if let Some(text) = failure {
            self.notify(ctx, text);
        }
        if next.is_finite() {
            ctx.request_repaint_after_secs(next as f32 + 0.05);
        }
    }

    /// Abre lo que había quedado sin guardar.
    pub(super) fn recover(&mut self, ctx: &egui::Context) {
        let mut errors = Vec::new();
        // De la más vieja a la más nueva: esa queda a la vista.
        for found in std::mem::take(&mut self.model.found).iter().rev() {
            match self.recovery.open(found) {
                Ok(document) => self.place(document),
                Err(e) => errors.push(format!("{}: {e}", found.name)),
            }
        }
        if !errors.is_empty() {
            self.model.error = Some(("No se pudo recuperar todo", errors.join("\n\n")));
        }
        self.update_title(ctx);
    }

    /// Pone un documento recuperado en lugar del que se abrió del mismo archivo o, si no, del
    /// vacío con el que arranca el programa.
    fn place(&mut self, document: OpenDocument) {
        let own = document.path.as_deref().map(location);
        let same = |d: &OpenDocument| {
            let path = d.path.as_deref().map(location);
            !d.is_modified() && path.is_some() && path == own
        };
        let active = self.model.tabs.active();
        let untouched = self
            .model
            .tabs
            .current()
            .is_some_and(OpenDocument::is_untouched);
        let index = self.model.tabs.iter().position(same);
        match index.or(untouched.then_some(active)) {
            Some(index) => self.model.tabs.replace(index, document),
            None => self.model.tabs.push(document),
        }
    }

    pub(super) fn discard_found(&mut self) {
        for found in self.model.found.drain(..) {
            recovery::discard(&found);
        }
    }
}

/// Guarda un documento en su archivo.
fn save_in_place(document: &mut OpenDocument) -> Result<(), String> {
    let name = &document.name;
    if document.is_outdated() {
        return Err(format!(
            "«{name}» no se guarda solo: otro programa cambió el archivo"
        ));
    }
    let target = document.path.clone().unwrap_or_default();
    let error = format!("«{name}» no se pudo guardar solo");
    write_document(document, target).map_err(|_| error)
}
