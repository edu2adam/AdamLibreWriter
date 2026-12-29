//! Copiar y pegar, con el formato que entienden los demás programas.

use super::App;
use crate::model::editor::Motion;
use crate::model::html;
use crate::model::pasting::Pasted;
use crate::model::text::Text;
use crate::view::Follow;
use eframe::egui;

/// El formato de lo que se pega.
pub(super) enum Rich {
    /// Lo copió este programa.
    Own(Text),
    /// LibreOffice.
    Odt(Vec<u8>),
    /// Cualquier otro.
    Html(String),
    /// No tiene, o no se lo quiere.
    None,
}

impl App {
    pub(super) fn copy(&mut self, ctx: &egui::Context, cut: bool) {
        let Some(document) = self.model.tabs.current_mut() else {
            return;
        };
        let editor = &mut document.editor;
        if !editor.has_selection() {
            return;
        }
        let text = editor.selected();
        let plain = text.to_plain();
        if !self.clipboard.set(&plain, || html::write(&text)) {
            ctx.copy_text(plain.clone());
        }
        self.copied = Some((plain, text));
        if cut {
            editor.erase(Motion::Right);
        }
        self.view.follow(Follow::Caret);
    }

    /// Pega un texto. Si está en el portapapeles también con formato, va con él, salvo que se haya
    /// pedido que no.
    pub(super) fn paste(&mut self, ctx: &egui::Context, text: &str) {
        // Si no había nada, el pedido no vale para la próxima vez.
        let now = ctx.input(|i| i.time);
        let asked = self.paste_plain.take();
        let formatted = asked.is_none_or(|asked| now - asked > 1.0);
        // El portapapeles de Windows usa otro fin de renglón.
        let plain = text.replace("\r\n", "\n");
        let own = self.copied.as_ref().filter(|(copied, _)| *copied == plain);
        let rich = if !formatted {
            Rich::None
        } else if let Some((_, text)) = own {
            Rich::Own(text.clone())
        } else if let Some(odt) = self.clipboard.odt() {
            Rich::Odt(odt)
        } else {
            self.clipboard.html().map_or(Rich::None, Rich::Html)
        };
        self.paste_from(ctx, &plain, &rich);
    }

    pub(super) fn paste_from(&mut self, ctx: &egui::Context, plain: &str, rich: &Rich) {
        let Some(document) = self.model.tabs.current_mut() else {
            return;
        };
        let editor = &mut document.editor;
        self.view.follow(Follow::Caret);
        let read = match rich {
            Rich::Own(text) => return editor.paste(text.clone()),
            Rich::Odt(data) => Pasted::from_odt(data),
            Rich::Html(page) => html::read(page, editor.style(), editor.text_width()),
            Rich::None => None,
        };
        // En algunos sistemas puede haber quedado el formato de otra copia.
        let Some(pasted) = read.filter(|p| p.resembles(plain)) else {
            return editor.paste_plain(plain);
        };
        let text = if pasted.inline {
            pasted.text.formatted(editor.start_format())
        } else {
            pasted.text
        };
        editor.paste(text);
        if pasted.missing > 0 {
            self.notify(ctx, "Las imágenes no vinieron: copialas de a una");
        }
    }
}
