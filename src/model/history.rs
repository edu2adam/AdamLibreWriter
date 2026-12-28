//! Deshacer y rehacer.

use super::text::{Position, Style, Text};

/// Cursor y otra punta de la selección.
pub type Caret = (Position, Position);

/// De qué clase es un cambio, para juntar los que siguen uno a otro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Typing,
    Erasing,
    /// No se junta con nada.
    Single,
}

#[derive(Debug)]
pub struct Change {
    pub start: Position,
    pub removed: Text,
    pub inserted: Text,
    /// Marca del párrafo en el que termina el cambio, antes y después, si cambió.
    pub mark: Option<(Style, Style)>,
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
    // Un cambio de marca cierra el paso: el párrafo del final ya puede ser otro.
    if last.kind != new.kind || last.mark.is_some() {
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
        Kind::Single => return false,
    }
    last.mark = new.mark;
    last.after = new.after;
    true
}
