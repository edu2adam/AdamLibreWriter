//! Teclado: traduce las teclas y el texto que se escribe a órdenes.

use super::{App, Command, Commands};
use crate::model::editor::Motion;
use crate::model::format::{Align, Reformat};
use crate::model::list::Marker;
use crate::model::page::Part;
use crate::model::role::Role;
use crate::model::text::Attribute;
use eframe::egui::{self, Event, ImeEvent, Key, Modifiers};

impl App {
    /// Órdenes que corresponden a lo que se tecleó en este cuadro, en el mismo orden.
    pub(super) fn keyboard(&self, ctx: &egui::Context) -> Commands {
        let mut out = Commands::default();
        // Con un diálogo o un menú abierto, las teclas son para él.
        if self.model.is_asking() || egui::Popup::is_any_open(ctx) {
            return out;
        }
        let events = ctx.input(|i| i.events.clone());
        // Mientras se escribe en la barra, el texto va ahí.
        let writing = !self.model.tabs.is_empty() && !self.view.is_typing();
        for event in events {
            let command = match event {
                Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let key = digit(key, physical_key, modifiers);
                    general(key, modifiers, self.model.tabs.active())
                        .or_else(|| editing(key, modifiers).filter(|_| writing))
                }
                _ if !writing => None,
                Event::Text(text) => Some(Command::Insert(text)),
                Event::Paste(text) => Some(Command::Paste(text)),
                Event::Copy => Some(Command::Copy),
                Event::Cut => Some(Command::Cut),
                Event::Ime(ImeEvent::Preedit { text, .. }) => Some(Command::Compose(text)),
                Event::Ime(ImeEvent::Commit(text)) => {
                    out.push(Command::Compose(String::new()));
                    // Entrar llega también como tecla.
                    (!matches!(text.as_str(), "" | "\n" | "\r")).then_some(Command::Insert(text))
                }
                Event::Ime(ImeEvent::DeleteSurrounding {
                    before_chars,
                    after_chars,
                }) => Some(Command::EraseAround(before_chars, after_chars)),
                _ => None,
            };
            // Esc suelta el pincel, vuelve del encabezado o el pie o, si no, cierra lo que esté abierto.
            let command = command.and_then(|c| {
                let part = self.model.tabs.current().map(|d| d.editor.part());
                match c {
                    Command::Enter(..) if self.model.brush.is_some() => Some(Command::DropBrush),
                    Command::Enter(..) if part == Some(Part::Body) => {
                        if self.model.search.open {
                            Some(Command::CloseSearch)
                        } else if self.model.reviewing {
                            Some(Command::CloseReview)
                        } else {
                            self.model.symbols.then_some(Command::ToggleSymbols)
                        }
                    }
                    c => Some(c),
                }
            });
            if let Some(command) = command {
                out.push(command);
            }
        }
        out
    }
}

/// Ctrl, o Cmd en Mac. Con Alt no cuenta: en Windows, Ctrl+Alt es AltGr y sirve para
/// escribir @, # o €.
fn is_command(m: Modifiers) -> bool {
    m.command && !m.alt
}

/// Con Mayús, las teclas de los números llegan con el signo que tienen arriba, que cambia con
/// cada teclado: para los atajos cuenta el número.
fn digit(key: Key, physical: Option<Key>, m: Modifiers) -> Key {
    const DIGITS: [Key; 9] = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
    ];
    let shifted = is_command(m) && m.shift;
    physical
        .filter(|p| shifted && DIGITS.contains(p))
        .unwrap_or(key)
}

/// Atajos que sirven aunque no haya un documento.
fn general(key: Key, m: Modifiers, tab: usize) -> Option<Command> {
    match key {
        Key::F11 => return Some(Command::ToggleFullscreen),
        Key::F3 => return Some(Command::FindNext(!m.shift)),
        Key::F7 => return Some(Command::NextMistake),
        // El de LibreOffice; el de Word es Ctrl+Mayús+8.
        Key::F10 if m.command => return Some(Command::ToggleMarks),
        _ => {}
    }
    // En Mac, cambiar de pestaña es con Ctrl.
    if key == Key::Tab && m.ctrl && !m.alt {
        return Some(Command::NextTab(!m.shift));
    }
    if !is_command(m) {
        return None;
    }
    Some(match key {
        Key::N if !m.shift => Command::New,
        Key::O => Command::PickFile,
        Key::S if m.shift => Command::SaveAs,
        Key::S => Command::Save,
        Key::P if !m.shift => Command::OpenPrint,
        Key::E if m.shift => Command::ExportPdf,
        Key::W => Command::CloseTab(tab),
        Key::F => Command::OpenSearch(false),
        Key::H => Command::OpenSearch(true),
        Key::Plus | Key::Equals => Command::ZoomStep(true),
        Key::Minus => Command::ZoomStep(false),
        Key::R if m.shift => Command::ToggleRuler,
        Key::Num8 if m.shift => Command::ToggleMarks,
        Key::I if m.shift => Command::ToggleSymbols,
        Key::Num0 => Command::SetZoom(1.0),
        Key::Num1 if !m.shift => Command::ZoomToWidth,
        _ => return None,
    })
}

fn editing(key: Key, m: Modifiers) -> Option<Command> {
    let mac = cfg!(target_os = "macos");
    let command = is_command(m);
    // Por palabras: con Ctrl o, en Mac, con Opción.
    let word = if mac { m.alt } else { command };
    if command {
        let align = |align| Some(Command::Reformat(Reformat::Align(align), false));
        let shortcut = match key {
            Key::P if m.shift => Some(Command::Toggle(Attribute::Super)),
            Key::B if m.shift => Some(Command::Toggle(Attribute::Sub)),
            Key::T if m.shift => Some(Command::Toggle(Attribute::Strike)),
            Key::N if m.shift => Some(Command::SetRole(Role::Text)),
            Key::Num1 if m.shift => Some(Command::SetRole(Role::Heading(1))),
            Key::Num2 if m.shift => Some(Command::SetRole(Role::Heading(2))),
            Key::Num3 if m.shift => Some(Command::SetRole(Role::Heading(3))),
            Key::Num4 if m.shift => Some(Command::SetRole(Role::Heading(4))),
            Key::L if m.shift => Some(Command::ToggleList(Marker::BULLETS[0])),
            Key::U if m.shift => Some(Command::ToggleList(Marker::NUMBERS[0])),
            Key::M if m.shift => Some(Command::ClearFormat),
            Key::V if m.shift => Some(Command::AskPaste(false)),
            Key::C if m.shift => Some(Command::PickBrush(false)),
            Key::Enter => Some(Command::PageBreak),
            // El espacio que no corta el renglón.
            Key::Space if m.shift => Some(Command::Insert("\u{a0}".into())),
            Key::L => align(Align::Left),
            Key::E => align(Align::Center),
            Key::R => align(Align::Right),
            Key::J => align(Align::Justify),
            Key::B => Some(Command::Toggle(Attribute::Bold)),
            Key::I => Some(Command::Toggle(Attribute::Italic)),
            Key::U => Some(Command::Toggle(Attribute::Underline)),
            Key::A => Some(Command::SelectAll),
            Key::Z if m.shift => Some(Command::Redo),
            Key::Z => Some(Command::Undo),
            Key::Y => Some(Command::Redo),
            // Con Mayús, en el teclado en castellano el punto es «:» y la coma «;».
            Key::Period | Key::Colon if m.shift => Some(Command::StepSize(true)),
            Key::Comma | Key::Semicolon if m.shift => Some(Command::StepSize(false)),
            Key::CloseBracket => Some(Command::StepSize(true)),
            Key::OpenBracket => Some(Command::StepSize(false)),
            _ => None,
        };
        if shortcut.is_some() {
            return shortcut;
        }
    } else if m.alt && !mac {
        return None;
    }
    let movement = |motion| Some(Command::Move(motion, m.shift));
    match key {
        Key::ArrowLeft if word => movement(Motion::WordLeft),
        Key::ArrowRight if word => movement(Motion::WordRight),
        Key::ArrowUp if word => movement(Motion::ParagraphUp),
        Key::ArrowDown if word => movement(Motion::ParagraphDown),
        Key::ArrowLeft if command => movement(Motion::LineStart),
        Key::ArrowRight if command => movement(Motion::LineEnd),
        Key::ArrowUp if command => movement(Motion::Start),
        Key::ArrowDown if command => movement(Motion::End),
        Key::ArrowLeft => movement(Motion::Left),
        Key::ArrowRight => movement(Motion::Right),
        Key::ArrowUp => movement(Motion::Lines(-1)),
        Key::ArrowDown => movement(Motion::Lines(1)),
        Key::Home if command => movement(Motion::Start),
        Key::End if command => movement(Motion::End),
        Key::Home => movement(Motion::LineStart),
        Key::End => movement(Motion::LineEnd),
        Key::PageUp => Some(Command::MoveScreen(false, m.shift)),
        Key::PageDown => Some(Command::MoveScreen(true, m.shift)),
        Key::Backspace if word => Some(Command::Erase(Motion::WordLeft)),
        Key::Backspace => Some(Command::Erase(Motion::Left)),
        // Con Mayús es «cortar», y egui ya lo avisa como tal.
        Key::Delete if m.shift => None,
        Key::Delete if word => Some(Command::Erase(Motion::WordRight)),
        Key::Delete => Some(Command::Erase(Motion::Right)),
        Key::Enter if m.shift => Some(Command::LineBreak),
        Key::Enter => Some(Command::NewParagraph),
        Key::Tab if !command => Some(Command::Tab(!m.shift)),
        // Del encabezado o del pie, vuelve al texto.
        Key::Escape => Some(Command::Enter(Part::Body, 0)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn altgr_no_es_un_atajo() {
        let altgr = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::ALT;
        for key in [
            Key::Q,
            Key::E,
            Key::Num2,
            Key::N,
            Key::S,
            Key::B,
            Key::Z,
            Key::R,
        ] {
            assert_eq!(general(key, altgr, 0).or(editing(key, altgr)), None);
        }
    }

    #[test]
    fn atajos() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let shift = ctrl | Modifiers::SHIFT;
        assert_eq!(general(Key::S, ctrl, 0), Some(Command::Save));
        assert_eq!(general(Key::S, shift, 0), Some(Command::SaveAs));
        assert_eq!(general(Key::Tab, shift, 0), Some(Command::NextTab(false)));
        assert_eq!(
            editing(Key::B, ctrl),
            Some(Command::Toggle(Attribute::Bold))
        );
        assert_eq!(
            editing(Key::B, shift),
            Some(Command::Toggle(Attribute::Sub))
        );
        assert_eq!(
            general(Key::E, ctrl, 0).or(editing(Key::E, ctrl)),
            Some(Command::Reformat(Reformat::Align(Align::Center), false))
        );
        assert_eq!(general(Key::E, shift, 0), Some(Command::ExportPdf));
        assert_eq!(
            editing(Key::ArrowDown, Modifiers::SHIFT),
            Some(Command::Move(Motion::Lines(1), true))
        );
    }
}
