//! Deshacer y rehacer.

use super::format::Format;
use super::page::{Page, Part};
use super::text::{Position, Style, Text};

/// Cursor y otra punta de la selección.
pub type Caret = (Position, Position);

/// De qué clase es un cambio, para juntar los que siguen uno a otro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Typing,
    Erasing,
    /// Un valor que se va ajustando, por ejemplo al arrastrar un control.
    Adjusting,
    /// No se junta con nada.
    Single,
}

/// Lo que un párrafo tiene además de sus letras.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tail {
    pub mark: Style,
    pub format: Format,
}

#[derive(Debug)]
pub struct Change {
    /// Qué texto cambió, y en cuál estaba el cursor.
    pub part: Part,
    pub home: Part,
    pub start: Position,
    pub removed: Text,
    pub inserted: Text,
    /// Marca y formato del párrafo en el que termina el cambio, antes y después, si
    /// cambiaron.
    pub tail: Option<(Tail, Tail)>,
    /// La hoja antes y después, si cambió.
    pub page: Option<(Page, Page)>,
    pub before: Caret,
    pub after: Caret,
    pub kind: Kind,
}

#[derive(Default, Debug)]
pub struct History {
    done: Vec<(u64, Change)>,
    undone: Vec<(u64, Change)>,
    next_id: u64,
    /// Identificador del último cambio cuando se guardó; 0 es el documento recién abierto.
    saved: u64,
    /// El próximo cambio empieza un paso nuevo.
    sealed: bool,
}

impl History {
    fn current(&self) -> u64 {
        self.done.last().map_or(0, |(id, _)| *id)
    }

    pub fn is_modified(&self) -> bool {
        self.current() != self.saved
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.current();
        self.sealed = true;
    }

    /// Lo que hay no está guardado en ningún lado, aunque se deshaga todo.
    pub fn mark_changed(&mut self) {
        self.saved = u64::MAX;
    }

    /// Lo que se escriba a partir de ahora se deshace aparte.
    pub fn seal(&mut self) {
        self.sealed = true;
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn push(&mut self, change: Change) {
        self.undone.clear();
        let sealed = std::mem::take(&mut self.sealed);
        if !sealed
            && let Some((_, last)) = self.done.last_mut()
            && merge(last, &change)
        {
            return;
        }
        self.next_id += 1;
        self.done.push((self.next_id, change));
    }

    pub fn undo(&mut self) -> Option<&Change> {
        self.undone.push(self.done.pop()?);
        self.sealed = true;
        self.undone.last().map(|(_, change)| change)
    }

    pub fn redo(&mut self) -> Option<&Change> {
        self.done.push(self.undone.pop()?);
        self.sealed = true;
        self.done.last().map(|(_, change)| change)
    }
}

/// Une a `last` un cambio que lo continúa. Se deshace de a una palabra.
fn merge(last: &mut Change, new: &Change) -> bool {
    if last.kind != new.kind || last.part != new.part || last.home != new.home {
        return false;
    }
    if let (Some(old), Some(page)) = (&mut last.page, new.page) {
        // Mientras se ajusta una medida de la hoja, queda la última.
        let same = new.kind == Kind::Adjusting;
        if same {
            old.1 = page.1;
        }
        return same;
    }
    if last.page.is_some() || new.page.is_some() {
        return false;
    }
    if new.kind == Kind::Adjusting {
        // Lo mismo, con otro valor: queda el último.
        let same = new.start == last.start && new.removed == last.inserted;
        if same {
            last.inserted = new.inserted.clone();
            let before = last.tail.or(new.tail).map(|t| t.0);
            let after = new.tail.or(last.tail).map(|t| t.1);
            last.tail = before.zip(after);
            last.after = new.after;
        }
        return same;
    }
    // Un cambio de marca o de formato cierra el paso: el párrafo del final ya puede ser otro.
    if last.tail.is_some() {
        return false;
    }
    match new.kind {
        Kind::Typing => {
            let end = last.inserted.end_from(last.start);
            let space = |c: Option<&super::text::Char>| c.is_some_and(|c| c.ch.is_whitespace());
            let starts_word =
                space(last.inserted.chars().last()) && !space(new.inserted.chars().next());
            if new.start != end || !new.removed.is_empty() || starts_word {
                return false;
            }
            let inserted_end = last.inserted.end();
            last.inserted
                .replace(inserted_end..inserted_end, &new.inserted);
        }
        Kind::Erasing => {
            if new.removed.end_from(new.start) == last.start {
                // Retroceso: lo nuevo va antes.
                let first = Position::default();
                last.removed.replace(first..first, &new.removed);
                last.start = new.start;
            } else if new.start == last.start {
                // Suprimir: lo nuevo va después.
                let end = last.removed.end();
                last.removed.replace(end..end, &new.removed);
            } else {
                return false;
            }
        }
        Kind::Single | Kind::Adjusting => return false,
    }
    last.tail = new.tail;
    last.after = new.after;
    true
}
