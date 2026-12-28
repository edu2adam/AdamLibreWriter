//! El programa completo sin abrir una ventana: se le mandan teclas y se mira qué quedó.

use super::*;
use crate::model::fonts::Family;
use crate::model::layout::{MARGIN, PAGE_WIDTH};
use crate::model::text::{Position, Size};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};

const CTRL: Modifiers = Modifiers {
    ctrl: true,
    command: true,
    ..Modifiers::NONE
};

struct Window {
    ctx: egui::Context,
    app: App,
    time: f64,
}

impl Window {
    fn new() -> Self {
        let ctx = egui::Context::default();
        let app = App::start(&ctx, Preferences::load(|_| None), Vec::new());
        let mut window = Self {
            ctx,
            app,
            time: 0.0,
        };
        window.frame(Vec::new());
        window.frame(Vec::new());
        window
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 800.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.clone().run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            app.handle_window(&ctx);
            let keyboard = app.keyboard(&ctx);
            app.execute_all(&ctx, keyboard);
            let mut commands = Commands::default();
            app.draw(ui, &mut commands);
            app.execute_all(&ctx, commands);
        });
        output.textures_delta.clear();
    }

    fn write(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.into())]);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
    }

    fn mouse(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }

    fn editor(&self) -> &Editor {
        &self.app.model.tabs.current().unwrap().editor
    }

    fn text(&self) -> String {
        self.editor().text().to_plain()
    }
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("alw-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn escribir_guardar_y_abrir() {
    let mut w = Window::new();
    w.write("Hola ");
    w.key(Key::B, CTRL);
    w.write("mundo");
    w.key(Key::B, CTRL);
    w.key(Key::Enter, Modifiers::NONE);
    w.key(Key::I, CTRL);
    w.key(Key::U, CTRL);
    w.write("chau");
    assert_eq!(w.text(), "Hola mundo\nchau");
    let written = w.editor().text().clone();

    let folder = folder("guardar");
    let file = folder.join("Carta nº 1.odt");
    let ctx = w.ctx.clone();
    assert!(w.app.save_to(&ctx, file.clone()));
    assert!(!w.editor().is_modified());
    w.app.export_pdf_to(&ctx, &folder.join("carta.pdf"));
    assert!(w.app.model.error.is_none());
    assert!(
        std::fs::read(folder.join("carta.pdf"))
            .unwrap()
            .starts_with(b"%PDF-")
    );

    let mut other = Window::new();
    other.app.open_path(&ctx, &file);
    assert_eq!(other.app.model.tabs.len(), 1, "ocupa el lugar del vacío");
    assert_eq!(*other.editor().text(), written);
    other.write("X");
    // Otro programa lo cambió: no hay que pisarlo.
    std::fs::write(&file, b"otra cosa").unwrap();
    assert!(!other.app.save(&ctx, false));
    assert!(other.app.model.error.is_some());
    assert_eq!(std::fs::read(&file).unwrap(), b"otra cosa");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn seleccionar_con_el_puntero() {
    let mut w = Window::new();
    w.write("Una palabra larga");
    let shown = Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 800.0));
    // La hoja está centrada: se busca el primer renglón de arriba hacia abajo.
    let left = (shown.width() - PAGE_WIDTH * 4.0 / 3.0) / 2.0 + MARGIN * 4.0 / 3.0;
    let x = |offset| w.editor().layout().baseline(Position::new(0, offset)).x - MARGIN;
    let (from, to) = (x(4) * 4.0 / 3.0 + left, x(11) * 4.0 / 3.0 + left);
    w.mouse(pos2(from, 187.0), true);
    w.mouse(pos2(from, 187.0), false);
    assert_eq!(w.editor().cursor(), Position::new(0, 4));
    w.time += 1.0;
    w.mouse(pos2(from, 187.0), true);
    w.frame(vec![Event::PointerMoved(pos2(to, 187.0))]);
    w.mouse(pos2(to, 187.0), false);
    assert_eq!(w.editor().selected().to_plain(), "palabra");
    w.key(Key::B, CTRL);
    let bold = w.editor().text().chars().filter(|c| c.style.bold).count();
    assert_eq!(bold, 7);
}

#[test]
fn copiar_y_pegar_con_formato() {
    let mut w = Window::new();
    w.key(Key::B, CTRL);
    w.write("ab");
    w.key(Key::A, CTRL);
    w.frame(vec![Event::Copy]);
    w.key(Key::End, Modifiers::NONE);
    w.key(Key::B, CTRL);
    w.write("-");
    w.frame(vec![Event::Paste("ab".into())]);
    w.frame(vec![Event::Paste("de\r\nafuera".into())]);
    assert_eq!(w.text(), "ab-abde\nafuera");
    let styles: Vec<bool> = w.editor().text().chars().map(|c| c.style.bold).collect();
    assert_eq!(styles[..5], [true, true, false, true, true]);
}

#[test]
fn acentos_del_teclado_del_sistema() {
    use egui::ImeEvent;
    let mut w = Window::new();
    let preedit = |text: &str| {
        Event::Ime(ImeEvent::Preedit {
            text: text.into(),
            active_range_chars: None,
        })
    };
    w.frame(vec![preedit("´")]);
    assert_eq!(
        (w.text().as_str(), w.app.model.composing.as_str()),
        ("", "´")
    );
    w.frame(vec![preedit(""), Event::Ime(ImeEvent::Commit("á".into()))]);
    assert_eq!(
        (w.text().as_str(), w.app.model.composing.as_str()),
        ("á", "")
    );
}

#[test]
fn cerrar_pregunta_si_hay_cambios() {
    let mut w = Window::new();
    w.key(Key::N, CTRL);
    w.write("a");
    assert_eq!(w.app.model.tabs.len(), 2);
    w.key(Key::W, CTRL);
    assert!(w.app.model.leaving.is_some());
    // Mientras se pregunta, las teclas no escriben.
    w.write("b");
    assert_eq!(w.text(), "a");
    let ctx = w.ctx.clone();
    w.app.execute(&ctx, Command::CancelLeaving);
    assert_eq!(w.app.model.tabs.len(), 2);
    w.key(Key::W, CTRL);
    w.app.execute(&ctx, Command::LeaveDiscarding);
    w.key(Key::W, CTRL);
    assert!(w.app.model.tabs.is_empty());
    w.write("sin documento no pasa nada");
    w.key(Key::N, CTRL);
    w.write("c");
    assert_eq!(w.text(), "c");
}

#[test]
fn el_cursor_siempre_queda_a_la_vista() {
    let mut w = Window::new();
    for _ in 0..130 {
        w.key(Key::Enter, Modifiers::NONE);
    }
    w.frame(Vec::new());
    assert_eq!(w.editor().layout().page_count(), 3);
    assert_eq!(w.app.view.page(), 2);
    w.key(Key::Home, CTRL);
    w.frame(Vec::new());
    assert_eq!(w.app.view.page(), 0);
}

#[test]
fn cambiar_el_tamaño_de_letra() {
    let mut w = Window::new();
    let points = |w: &Window| w.editor().size().map(Size::points);
    let shift = CTRL | Modifiers::SHIFT;
    w.write("Hola");
    w.key(Key::A, CTRL);
    w.key(Key::Colon, shift);
    assert_eq!(points(&w), Some(14.0));
    w.key(Key::Semicolon, shift);
    w.key(Key::Semicolon, shift);
    assert_eq!(points(&w), Some(11.0));

    // Escribirlo en el campo de la barra: lo que se teclea no va al documento.
    let field = pos2(212.0, 60.0);
    w.mouse(field, true);
    w.mouse(field, false);
    assert!(w.app.view.is_typing_size());
    w.write("2");
    w.write("0,5");
    assert_eq!((w.text().as_str(), points(&w)), ("Hola", Some(11.0)));
    w.key(Key::Enter, Modifiers::NONE);
    w.frame(Vec::new());
    assert!(!w.app.view.is_typing_size());
    assert_eq!((w.text().as_str(), points(&w)), ("Hola", Some(20.5)));
    // Y después se sigue escribiendo en el documento.
    w.key(Key::End, Modifiers::NONE);
    w.write("!");
    assert_eq!(w.text(), "Hola!");

    // Con Esc no cambia nada; al hacer clic en la hoja, sí.
    for (leave, expected) in [(true, 20.5), (false, 30.0)] {
        w.mouse(field, true);
        w.mouse(field, false);
        w.write("30");
        if leave {
            w.key(Key::Escape, Modifiers::NONE);
        } else {
            w.mouse(pos2(550.0, 500.0), true);
            w.mouse(pos2(550.0, 500.0), false);
        }
        w.frame(Vec::new());
        assert!(!w.app.view.is_typing_size());
        assert_eq!(points(&w), Some(expected));
    }
}

#[test]
fn cambiar_la_tipografía() {
    let mut w = Window::new();
    let name = |w: &Window| w.editor().family().map(Family::name);
    let menu = pos2(60.0, 60.0);
    w.write("Hola");
    w.key(Key::A, CTRL);
    let ctx = w.ctx.clone();
    // Una que no está: el documento la conserva y el programa muestra otra.
    let missing = Family::new("Tipografía Que No Existe");
    w.app.execute(&ctx, Command::SetFamily(missing));
    w.frame(Vec::new());
    assert_eq!(name(&w), Some("Tipografía Que No Existe"));

    // Buscarla en la lista: lo que se teclea no va al documento.
    while crate::model::fonts::families().is_none() {
        crate::model::fonts::prepare(|| ());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    w.mouse(menu, true);
    w.mouse(menu, false);
    w.frame(Vec::new());
    w.write("liberation serif");
    w.key(Key::Enter, Modifiers::NONE);
    w.frame(Vec::new());
    assert_eq!(
        (w.text().as_str(), name(&w)),
        ("Hola", Some("Liberation Serif"))
    );

    // Con dos distintas no hay una en común, y deshacer vuelve atrás.
    w.key(Key::End, Modifiers::NONE);
    w.app.execute(&ctx, Command::SetFamily(missing));
    w.write("!");
    w.key(Key::A, CTRL);
    assert_eq!((w.text().as_str(), name(&w)), ("Hola!", None));
    w.key(Key::Z, CTRL);
    assert_eq!(
        (w.text().as_str(), name(&w)),
        ("Hola", Some("Liberation Serif"))
    );
}
