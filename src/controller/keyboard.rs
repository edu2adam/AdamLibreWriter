//! Teclado: traduce las teclas y el texto que se escribe a órdenes.

use super::{App, Command, Commands};
use crate::model::editor::Motion;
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
        // Mientras se escribe un tamaño de letra en la barra, el texto va ahí.
        let writing = !self.model.tabs.is_empty() && !self.view.is_typing_size();
        for event in events {
            let command = match event {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => general(key, modifiers, self.model.tabs.active())
                    .or_else(|| editing(key, modifiers).filter(|_| writing)),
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

/// Atajos que sirven aunque no haya un documento.
fn general(key: Key, m: Modifiers, tab: usize) -> Option<Command> {
    if key == Key::F11 {
        return Some(Command::ToggleFullscreen);
    }
    // En Mac, cambiar de pestaña es con Ctrl.
    if key == Key::Tab && m.ctrl && !m.alt {
        return Some(Command::NextTab(!m.shift));
    }
    if !is_command(m) {
        return None;
    }
    Some(match key {
        Key::N => Command::New,
        Key::O => Command::PickFile,
        Key::S if m.shift => Command::SaveAs,
        Key::S => Command::Save,
        Key::E if m.shift => Command::ExportPdf,
        Key::W => Command::CloseTab(tab),
        Key::Plus | Key::Equals => Command::ZoomStep(true),
        Key::Minus => Command::ZoomStep(false),
        Key::Num0 => Command::SetZoom(1.0),
        Key::Num1 => Command::ZoomToWidth,
        _ => return None,
    })
}

fn editing(key: Key, m: Modifiers) -> Option<Command> {
    let mac = cfg!(target_os = "macos");
    let command = is_command(m);
    // Por palabras: con Ctrl o, en Mac, con Opción.
    let word = if mac { m.alt } else { command };
    if command {
        let shortcut = match key {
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
        Key::Enter if command => None,
        Key::Enter if m.shift => Some(Command::LineBreak),
        Key::Enter => Some(Command::NewParagraph),
        Key::Tab if !m.shift && !command => Some(Command::Insert("\t".into())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn altgr_no_es_un_atajo() {
        let altgr = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::ALT;
        for key in [Key::Q, Key::E, Key::Num2, Key::N, Key::S, Key::B, Key::Z] {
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
            editing(Key::ArrowDown, Modifiers::SHIFT),
            Some(Command::Move(Motion::Lines(1), true))
        );
    }
}
