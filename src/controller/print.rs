//! Imprimir: abrir el diálogo, buscar las impresoras y mandar las hojas.

use super::App;
use crate::model::printing::{Order, Printer, Printing};
use crate::platform::print::{self, Outcome, Setup};
use eframe::egui;
use std::sync::mpsc::{Receiver, channel};

/// Lo que quedó haciéndose en otro hilo, y lo que se eligió la última vez.
#[derive(Default)]
pub(super) struct Jobs {
    last: Order,
    setup: Option<Setup>,
    printers: Option<Receiver<Result<Vec<Printer>, String>>>,
    sending: Vec<Receiver<Result<Outcome, String>>>,
}

/// Hace algo en otro hilo y avisa al terminar.
fn work<T: Send + 'static>(
    ctx: &egui::Context,
    job: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (send, receive) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = send.send(job());
        ctx.request_repaint();
    });
    receive
}

impl App {
    pub(super) fn open_print(&mut self, ctx: &egui::Context) {
        let Some(document) = self.model.tabs.current() else {
            return;
        };
        let count = document.editor.page_count();
        self.model.printing = Some(Printing {
            order: self.jobs.last.clone(),
            printers: None,
            current: self.view.page().min(count - 1),
            count,
            has_setup: print::HAS_SETUP,
        });
        // Puede tardar si alguna está en la red.
        self.jobs.printers = Some(work(ctx, print::printers));
    }

    /// Recibe lo que haya terminado. Se llama en cada cuadro.
    pub(super) fn follow_jobs(&mut self, ctx: &egui::Context) {
        if let Some(Ok(printers)) = self.jobs.printers.as_ref().map(Receiver::try_recv) {
            self.jobs.printers = None;
            if let Some(printing) = &mut self.model.printing {
                printing.set_printers(printers);
            }
        }
        let mut results = Vec::new();
        self.jobs.sending.retain(|job| match job.try_recv() {
            Ok(result) => {
                results.push(result);
                false
            }
            Err(e) => e == std::sync::mpsc::TryRecvError::Empty,
        });
        for result in results {
            match result {
                Ok(Outcome::Sent) => self.notify(ctx, "Se mandó a la impresora"),
                Ok(Outcome::Cancelled) => {}
                Err(e) => self.model.error = Some(("No se pudo imprimir", e)),
            }
        }
    }

    pub(super) fn printer_setup(&mut self) {
        let document = self.model.tabs.current();
        let order = self.model.printing.as_ref().map(|p| &p.order);
        let printer = order.and_then(|o| o.printer.as_deref());
        if let Some((document, printer)) = document.zip(printer) {
            let before = self.jobs.setup.as_ref();
            let chosen = print::ask_setup(printer, document.editor.page(), before);
            self.jobs.setup = chosen.or(self.jobs.setup.take());
        }
    }

    pub(super) fn print(&mut self, ctx: &egui::Context) {
        let Some(printing) = &self.model.printing else {
            return;
        };
        let Some(document) = self.model.tabs.current() else {
            return;
        };
        // Con las hojas mal escritas, el botón no se puede apretar.
        let Ok(pages) = printing.pages() else {
            return;
        };
        let order = printing.order.clone();
        let (editor, title) = (&document.editor, document.title());
        let prepared = print::prepare(editor, title, &order, &pages, self.jobs.setup.as_ref());
        self.jobs.last = order;
        self.model.printing = None;
        match prepared {
            Ok(ready) => {
                self.notify(ctx, "Imprimiendo…");
                self.jobs
                    .sending
                    .push(work(ctx, move || print::send(ready)));
            }
            Err(e) => self.model.error = Some(("No se pudo imprimir", e)),
        }
    }
}
