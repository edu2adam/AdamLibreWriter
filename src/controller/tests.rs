//! El programa completo sin abrir una ventana: se le mandan teclas y se mira qué quedó.

use super::clipboard::Rich;
use super::*;
use crate::model::fonts::Family;
use crate::model::format::Align;
use crate::model::text::{Position, Size};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};

/// Dos centímetros, en puntos.
const MARGIN: f32 = 56.69;

const CTRL: Modifiers = Modifiers {
    ctrl: true,
    command: true,
    ..Modifiers::NONE
};

/// Dónde empieza la hoja, que está centrada en lo que deja la regla del costado.
fn sheet_left() -> f32 {
    24.0 + (1100.0 - 24.0 - 595.28 * 4.0 / 3.0) / 2.0
}

struct Window {
    ctx: egui::Context,
    app: App,
    time: f64,
}

impl Window {
    fn new() -> Self {
        let ctx = egui::Context::default();
        let app = App::start(
            &ctx,
            Preferences::load(|key| (key == "idioma").then(|| "es-AR".into())),
            Vec::new(),
        );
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
            app.autosave(&ctx);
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
    assert!(!other.app.save(&ctx, None));
    assert!(other.app.model.error.is_some());
    assert_eq!(std::fs::read(&file).unwrap(), b"otra cosa");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn seleccionar_con_el_puntero() {
    let mut w = Window::new();
    w.write("Una palabra larga");
    // La hoja está centrada: se busca el primer renglón de arriba hacia abajo.
    let left = sheet_left() + MARGIN * 4.0 / 3.0;
    let x = |offset| w.editor().layout().baseline(Position::new(0, offset)).x - MARGIN;
    let (from, to) = (x(4) * 4.0 / 3.0 + left, x(11) * 4.0 / 3.0 + left);
    w.mouse(pos2(from, 211.0), true);
    w.mouse(pos2(from, 211.0), false);
    assert_eq!(w.editor().cursor(), Position::new(0, 4));
    w.time += 1.0;
    w.mouse(pos2(from, 211.0), true);
    w.frame(vec![Event::PointerMoved(pos2(to, 211.0))]);
    w.mouse(pos2(to, 211.0), false);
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
    let field = pos2(294.0, 60.0);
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
    let menu = pos2(190.0, 60.0);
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

#[test]
fn formato_de_la_letra_y_del_párrafo() {
    use crate::model::color::Color;
    use crate::model::format::Align;
    use crate::model::text::Script;
    let mut w = Window::new();
    let shift = CTRL | Modifiers::SHIFT;
    let align = |w: &Window| w.editor().common_format(|f| f.align);
    w.write("uno");
    w.key(Key::E, CTRL);
    w.key(Key::Enter, Modifiers::NONE);
    assert_eq!(align(&w), Some(Align::Center), "sigue en el párrafo nuevo");
    w.key(Key::J, CTRL);
    w.key(Key::P, shift);
    w.key(Key::T, shift);
    w.write("dos");
    let style = w.editor().style();
    assert_eq!((style.script, style.strike), (Script::Super, true));
    w.key(Key::B, shift);
    assert_eq!(w.editor().style().script, Script::Sub);
    assert!(!w.editor().style().bold);
    w.key(Key::A, CTRL);
    assert_eq!(align(&w), None);

    let click = |w: &mut Window, x: f32, y: f32| {
        w.mouse(pos2(x, y), true);
        w.mouse(pos2(x, y), false);
        // Los menús tardan un cuadro en acomodarse.
        w.frame(Vec::new());
        w.frame(Vec::new());
    };
    // Los botones de la barra: a la derecha, y el resaltado, que se pone y se saca.
    click(&mut w, 918.0, 60.0);
    assert_eq!(align(&w), Some(Align::Right));
    click(&mut w, 700.0, 60.0);
    let yellow = Color([255, 255, 0]);
    assert_eq!(w.editor().highlight(), Some(Some(yellow)));
    click(&mut w, 700.0, 60.0);
    assert_eq!(w.editor().highlight(), Some(None));

    // Un color de la paleta queda para la próxima vez.
    click(&mut w, 677.0, 60.0);
    click(&mut w, 713.0, 159.0);
    let red = Color([255, 0, 0]);
    assert_eq!(w.editor().color(), Some(Some(red)));
    assert_eq!(w.app.model.preferences.ink, red);

    // Una medida escrita en el menú del párrafo no va al documento.
    click(&mut w, 1050.0, 60.0);
    click(&mut w, 1002.0, 309.0);
    w.write("1,5");
    w.key(Key::Enter, Modifiers::NONE);
    w.frame(Vec::new());
    let left = |w: &Window| w.editor().common_format(|f| f.left.cm());
    assert_eq!((w.text().as_str(), left(&w)), ("uno\ndos", Some(1.5)));
    w.key(Key::Escape, Modifiers::NONE);
    w.frame(Vec::new());
    w.key(Key::Z, CTRL);
    assert_eq!(left(&w), Some(0.0));
    assert_eq!(w.editor().color(), Some(Some(red)), "se deshace aparte");
}

#[test]
fn una_hoja_nueva_queda_a_la_vista() {
    let mut w = Window::new();
    w.write("hola");
    w.key(Key::Enter, CTRL);
    w.write("x");
    w.frame(Vec::new());
    let (caret, height) = w.editor().caret();
    assert_eq!(caret.page, 1);
    // En la pantalla, al 100 %, con el espacio que hay arriba y entre las hojas.
    let bottom = (12.0 + 841.89 + 12.0 + caret.y + height) * 4.0 / 3.0;
    let (top, size) = w.app.view.visible().unwrap();
    assert!(bottom <= top + size, "{bottom} {top} {size}");
}

#[test]
fn encabezado_con_el_puntero() {
    use crate::model::page::Part;
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    w.write("cuerpo");
    w.app.execute(&ctx, Command::SetBand(Part::Header, true));
    w.write("arriba");
    assert_eq!(w.editor().part(), Part::Header);
    // Esc vuelve al texto, y ahí no hace nada más.
    w.key(Key::Escape, Modifiers::NONE);
    w.write("!");
    w.key(Key::Escape, Modifiers::NONE);
    assert_eq!(
        (w.text().as_str(), w.editor().part()),
        ("cuerpo!", Part::Body)
    );
    // Un clic en cada parte pasa a escribir ahí.
    w.frame(Vec::new());
    let click = |w: &mut Window, y: f32| {
        w.mouse(pos2(300.0, y), true);
        w.mouse(pos2(300.0, y), false);
    };
    click(&mut w, 185.0);
    w.key(Key::End, Modifiers::NONE);
    w.write(" de todo");
    assert_eq!(
        (w.text().as_str(), w.editor().part()),
        ("arriba de todo", Part::Header)
    );
    click(&mut w, 400.0);
    assert_eq!(w.editor().part(), Part::Body);
    w.key(Key::Num1, CTRL | Modifiers::SHIFT);
    let role = w.editor().common_format(|f| f.role);
    assert_eq!(role, Some(crate::model::role::Role::Heading(1)));

    // Guardar y abrir conserva el encabezado.
    let folder = folder("encabezado");
    let file = folder.join("a.odt");
    assert!(w.app.save_to(&ctx, file.clone()));
    let mut other = Window::new();
    other.app.open_path(&ctx, &file);
    assert!(other.app.model.error.is_none());
    let document = other.editor().document();
    assert_eq!(document.header.to_plain(), "arriba de todo");
    assert_eq!(document, w.editor().document());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn buscar_y_reemplazar_con_el_teclado() {
    let mut w = Window::new();
    w.write("la casa y otra casa, no la cosa");
    w.key(Key::Home, CTRL);
    let ctrl = |w: &mut Window, key| w.key(key, CTRL);
    ctrl(&mut w, Key::H);
    w.frame(Vec::new());
    // Lo que se escribe va a la barra, no al documento.
    w.write("casa");
    w.frame(Vec::new());
    assert_eq!(w.app.model.search.found.len(), 2);
    assert_eq!(w.editor().selected().to_plain(), "casa");
    let first = w.editor().selection();
    w.key(Key::Enter, Modifiers::NONE);
    let second = w.editor().selection();
    assert!(second.start > first.start);
    // Después de la última sigue la primera.
    w.key(Key::F3, Modifiers::NONE);
    assert_eq!(w.editor().selection(), first);
    w.key(Key::F3, Modifiers::SHIFT);
    assert_eq!(w.editor().selection(), second);

    let ctx = w.ctx.clone();
    w.app
        .execute(&ctx, Command::SetReplacement("quinta".into()));
    w.app.execute(&ctx, Command::ReplaceAll);
    assert_eq!(w.text(), "la quinta y otra quinta, no la cosa");
    w.frame(Vec::new());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(!w.app.model.search.open);
    // Vuelve a escribir en el documento, y todo se deshace junto.
    ctrl(&mut w, Key::Z);
    assert_eq!(w.text(), "la casa y otra casa, no la cosa");
    w.key(Key::End, CTRL);
    w.write("!");
    assert_eq!(w.text(), "la casa y otra casa, no la cosa!");
}

#[test]
fn corregir_la_ortografía_y_cambiar_el_idioma() {
    use crate::model::spelling::{available, tests::wait};
    let language = |code: &str| {
        let mut all = available().into_iter();
        let found = all.find(|l| l.code() == code).unwrap();
        wait(found);
        found
    };
    let (spanish, english) = (language("es-AR"), language("en-US"));
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    assert_eq!(w.editor().page().language, spanish);
    w.write("un arvol y una cancion");
    w.key(Key::Home, CTRL);
    w.key(Key::F7, Modifiers::NONE);
    assert!(w.app.model.reviewing);
    assert_eq!(w.editor().selected().to_plain(), "arvol");
    let place = w.editor().selection();
    w.app.execute(&ctx, Command::Correct(place, "árbol".into()));
    assert_eq!(w.text(), "un árbol y una cancion");
    w.app.execute(&ctx, Command::NextMistake);
    assert_eq!(w.editor().selected().to_plain(), "cancion");
    w.app
        .execute(&ctx, Command::AcceptWord("cancion".into(), true));
    assert_ne!(w.editor().selected().to_plain(), "árbol");
    w.key(Key::Escape, Modifiers::NONE);
    assert!(!w.app.model.reviewing);

    // En inglés, lo que está mal es lo otro. El idioma va con el documento.
    w.app.execute(&ctx, Command::SetLanguage(english));
    w.key(Key::Home, CTRL);
    w.key(Key::F7, Modifiers::NONE);
    assert_eq!(w.editor().selected().to_plain(), "un");
    let folder = folder("idioma");
    let file = folder.join("a.odt");
    assert!(w.app.save_to(&ctx, file.clone()));
    let mut other = Window::new();
    other.app.open_path(&ctx, &file);
    assert_eq!(other.editor().page().language, english);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn tabla_e_imagen() {
    use crate::model::picture::tests::sample;
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    w.app.execute(&ctx, Command::InsertTable(1, 2));
    w.write("uno");
    w.key(Key::Tab, Modifiers::NONE);
    w.write("dos");
    // Después de la última celda, Tab agrega una fila.
    w.key(Key::Tab, Modifiers::NONE);
    w.write("tres");
    assert_eq!(w.text(), "uno\ndos\ntres\n\n");
    w.app.execute(&ctx, Command::InsertPicture(sample(40, 20)));
    assert!(w.editor().picture().is_some(), "queda seleccionada");
    w.frame(Vec::new());
    w.key(Key::Delete, Modifiers::NONE);
    assert_eq!(w.text(), "uno\ndos\ntres\n\n");
}

#[test]
fn documento_de_word() {
    let folder = folder("word");
    let file = folder.join("Año nuevo.docx");
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    w.key(Key::B, CTRL);
    w.write("hola");
    assert!(w.app.save_to(&ctx, file.clone()));
    // Sigue siendo de Word al volver a guardarlo.
    w.write(" y chau");
    assert!(w.app.save(&ctx, None), "{:?}", w.app.model.error);
    assert!(std::fs::read(&file).unwrap().starts_with(b"PK"));
    let mut other = Window::new();
    other.app.open_path(&ctx, &file);
    assert!(other.app.model.error.is_none());
    assert_eq!(other.text(), "hola y chau");
    assert!(other.editor().body().chars().all(|c| c.style.bold));
    // Con el nombre cambiado se abre igual.
    let disguised = folder.join("a.odt");
    std::fs::copy(&file, &disguised).unwrap();
    other.app.open_path(&ctx, &disguised);
    assert_eq!(other.text(), "hola y chau");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn guardado_automático() {
    let folder = folder("solo");
    let file = folder.join("a.odt");
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    w.app.recovery = Recovery::start(folder.join("copias")).0;
    let later = |w: &mut Window| {
        w.time += 15.0;
        w.frame(Vec::new());
        w.frame(Vec::new());
    };
    // Mientras se escribe no hace nada; al parar, guarda una copia.
    w.write("uno");
    assert!(!w.app.model.copied);
    later(&mut w);
    assert!(w.app.model.copied);
    assert!(w.app.model.tabs.current().unwrap().is_modified());

    // El archivo cambia solo si se lo eligió.
    assert!(w.app.save_to(&ctx, file.clone()));
    w.write(" dos");
    later(&mut w);
    let saved = |file: &std::path::Path| {
        let read = crate::model::file::read(file, &std::fs::read(file).unwrap());
        read.unwrap().document.body.to_plain()
    };
    assert_eq!(saved(&file), "uno");
    w.app.execute(&ctx, Command::SetAutosave(true));
    w.write(" tres");
    later(&mut w);
    assert_eq!(saved(&file), "uno dos tres");
    assert!(!w.app.model.tabs.current().unwrap().is_modified());

    // Si otro programa lo cambió, no lo pisa: queda la copia.
    std::fs::write(&file, "otra cosa").unwrap();
    w.write(" cuatro");
    later(&mut w);
    assert_eq!(std::fs::read(&file).unwrap(), b"otra cosa");
    assert!(w.app.model.copied);

    // Se cierra de golpe, y la vez siguiente se lo recupera.
    w.app.recovery.wait();
    drop(w);
    let mut other = Window::new();
    let (recovery, found) = Recovery::start(folder.join("copias"));
    other.app.recovery = recovery;
    other.app.model.found = found;
    assert!(other.app.model.is_asking());
    other.app.execute(&ctx, Command::Recover);
    assert_eq!(other.app.model.tabs.len(), 1);
    assert_eq!(other.text(), "uno dos tres cuatro");
    assert!(other.app.model.tabs.current().unwrap().is_outdated());
    other.app.recovery.finish();
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn elegir_qué_imprimir() {
    use crate::model::printing::{Order, Which};
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    w.write("uno");
    w.key(Key::Enter, CTRL);
    w.write("dos");
    w.key(Key::P, CTRL);
    let printing = w.app.model.printing.as_ref().unwrap();
    assert_eq!((printing.count, printing.pages()), (2, Ok(vec![0, 1])));
    // Con el diálogo abierto no se escribe en el documento.
    w.write("x");
    assert_eq!(w.text(), "uno\ndos");
    let order = Order {
        which: Which::Some,
        pages: "2".into(),
        ..Order::default()
    };
    w.app.execute(&ctx, Command::SetOrder(order));
    let printing = w.app.model.printing.as_ref().unwrap();
    assert_eq!(printing.pages(), Ok(vec![1]));
    w.key(Key::Escape, Modifiers::NONE);
    w.frame(Vec::new());
    assert!(w.app.model.printing.is_none());
}

/// Los colores y las tipografías de otro programa llegan por el portapapeles como HTML.
#[test]
fn pegar_de_otro_programa() {
    let page = "<meta charset='utf-8'><p style='text-align:center'><b>uno</b></p><p>dos</p>";
    let inline = "<span style='color:#ff0000'>uno dos</span>";
    let ctx = egui::Context::default();
    let mut w = Window::new();
    w.app.paste_from(&ctx, "uno\ndos", &Rich::Html(page.into()));
    assert_eq!(w.text(), "uno\ndos");
    let paragraphs = w.editor().text().paragraphs().to_vec();
    assert_eq!(paragraphs[0].format.align, Align::Center);
    assert!(paragraphs[0].chars[0].style.bold);
    // Se deshace de una vez.
    w.key(Key::Z, CTRL);
    assert_eq!(w.text(), "");
    w.app.paste_from(&ctx, "uno\ndos", &Rich::None);
    assert!(w.editor().text().chars().all(|c| !c.style.bold));
    w.key(Key::Z, CTRL);
    // Un pedazo sigue con el formato del párrafo que lo recibe.
    w.key(Key::E, CTRL);
    w.app
        .paste_from(&ctx, "uno dos", &Rich::Html(inline.into()));
    let paragraph = w.editor().text().paragraphs()[0].clone();
    assert_eq!(paragraph.format.align, Align::Center);
    assert!(paragraph.chars.iter().all(|c| c.style.color.is_some()));
    // Si el formato es de otra copia, vale el texto.
    w.key(Key::A, CTRL);
    w.app
        .paste_from(&ctx, "otra cosa", &Rich::Html(inline.into()));
    assert_eq!(w.text(), "otra cosa");
}

#[test]
fn pegar_sin_formato() {
    let shift = CTRL | Modifiers::SHIFT;
    let mut w = Window::new();
    w.key(Key::B, CTRL);
    w.write("ab");
    w.key(Key::A, CTRL);
    w.frame(vec![Event::Copy]);
    w.key(Key::End, Modifiers::NONE);
    w.key(Key::B, CTRL);
    w.key(Key::V, shift);
    w.frame(vec![Event::Paste("ab".into())]);
    let bold =
        |w: &Window| -> Vec<bool> { w.editor().text().chars().map(|c| c.style.bold).collect() };
    assert_eq!(bold(&w), [true, true, false, false]);
    // El pedido vale una sola vez, y no queda pendiente si no había nada para pegar.
    w.frame(vec![Event::Paste("ab".into())]);
    assert_eq!(bold(&w)[4..], [true, true]);
    w.key(Key::V, shift);
    w.time += 5.0;
    w.frame(vec![Event::Paste("ab".into())]);
    assert_eq!(bold(&w)[6..], [true, true]);
}

#[test]
fn pincel() {
    let mut w = Window::new();
    w.key(Key::B, CTRL);
    w.write("uno");
    w.key(Key::B, CTRL);
    w.write(" dos tres");
    w.app
        .execute(&w.ctx.clone(), Command::SelectWord(Position::new(0, 1)));
    w.key(Key::C, CTRL | Modifiers::SHIFT);
    assert!(w.app.model.brush.is_some());
    // Un clic en otra palabra le da el mismo aspecto, y el pincel se suelta.
    let at = |w: &Window, offset| {
        let x = w.editor().layout().baseline(Position::new(0, offset)).x;
        pos2(sheet_left() + x * 4.0 / 3.0, 211.0)
    };
    let click = |w: &mut Window, pos| {
        w.time += 1.0;
        w.mouse(pos, true);
        w.mouse(pos, false);
    };
    let bold = |w: &Window| -> String {
        let chars = w.editor().text().chars();
        chars.filter(|c| c.style.bold).map(|c| c.ch).collect()
    };
    let to = at(&w, 6);
    click(&mut w, to);
    assert_eq!(bold(&w), "unodos");
    assert!(w.app.model.brush.is_none());
    let to = at(&w, 10);
    click(&mut w, to);
    assert_eq!(bold(&w), "unodos");
    // Con doble clic en el botón queda hasta soltarlo con Esc.
    let ctx = w.ctx.clone();
    w.app.execute(&ctx, Command::PickBrush(false));
    w.app.execute(&ctx, Command::PickBrush(true));
    for offset in [1, 6] {
        let to = at(&w, offset);
        click(&mut w, to);
    }
    assert_eq!(bold(&w), "");
    assert!(w.app.model.brush.is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.app.model.brush.is_none());
}

#[test]
fn regla() {
    use crate::model::stops::Kind;
    let mut w = Window::new();
    w.write("Hola\tmundo");
    let cm = 72.0 / 2.54 * 4.0 / 3.0;
    let origin = sheet_left() + 2.0 * cm;
    let drag = |w: &mut Window, from: Pos2, to: Pos2| {
        w.time += 1.0;
        w.frame(vec![Event::PointerMoved(from)]);
        w.mouse(from, true);
        w.frame(vec![Event::PointerMoved(to)]);
        w.mouse(to, false);
        w.frame(Vec::new());
    };
    let format = |w: &Window| w.editor().text().paragraphs()[0].format;
    let bar = w.app.view.ruler_top();
    let at = |cm_from_text: f32, y: f32| pos2(origin + cm_from_text * cm, bar + y);
    // Un clic agrega una tabulación; se la corre arrastrando, y sale de la regla si se la suelta
    // más abajo.
    drag(&mut w, at(5.02, 14.0), at(5.02, 14.0));
    let stops = |w: &Window| -> Vec<(f32, Kind)> {
        let stops = format(w).stops;
        stops.all().iter().map(|s| (s.at.cm(), s.kind)).collect()
    };
    assert_eq!(stops(&w), [(5.0, Kind::Left)]);
    drag(&mut w, at(5.0, 14.0), at(7.3, 14.0));
    assert_eq!(stops(&w), [(7.25, Kind::Left)]);
    drag(&mut w, at(7.25, 14.0), at(7.0, 90.0));
    assert_eq!(stops(&w), []);
    w.key(Key::Z, CTRL);
    assert_eq!(stops(&w), [(7.25, Kind::Left)]);
    // Las sangrías: el primer renglón, los demás, todo, y la derecha.
    drag(&mut w, at(0.0, 4.0), at(1.0, 4.0));
    assert_eq!(format(&w).first.cm(), 1.0);
    drag(&mut w, at(0.0, 21.0), at(2.0, 21.0));
    assert_eq!((format(&w).left.cm(), format(&w).first.cm()), (2.0, 1.0));
    drag(&mut w, at(2.0, 14.0), at(4.0, 14.0));
    assert_eq!((format(&w).left.cm(), format(&w).first.cm()), (4.0, -1.0));
    drag(&mut w, at(17.0, 20.0), at(15.5, 20.0));
    assert!((format(&w).right.cm() - 1.5).abs() < 0.01);
    // Los márgenes de la hoja. Todo un arrastre se deshace junto.
    drag(&mut w, at(-0.2, 4.0), at(1.0, 4.0));
    assert_eq!(w.editor().page().left.cm(), 3.0);
    w.key(Key::Z, CTRL);
    assert_eq!(w.editor().page().left.cm(), 2.0);
    let top = bar + 24.0 + 16.0 + 2.0 * cm;
    drag(&mut w, pos2(12.0, top), pos2(12.0, top + cm));
    assert_eq!(w.editor().page().top.cm(), 3.0);
    // Y no se pueden cruzar.
    drag(&mut w, at(-0.2, 4.0), at(40.0, 4.0));
    let page = w.editor().page();
    assert_eq!((page.left.cm(), page.right.cm()), (16.0, 2.0));
    // Oculta, la hoja ocupa su lugar.
    w.key(Key::R, CTRL | Modifiers::SHIFT);
    assert!(!w.app.model.preferences.ruler);
    w.frame(Vec::new());
}

#[test]
fn símbolos() {
    use crate::model::fonts;
    let mut w = Window::new();
    let shift = CTRL | Modifiers::SHIFT;
    w.write("a");
    w.key(Key::I, shift);
    assert!(w.app.model.symbols);
    w.frame(Vec::new());
    // Se busca por el nombre, y Entrar pone el primero y sigue en el documento.
    assert!(w.app.view.is_typing());
    w.write("euro");
    assert_eq!(w.text(), "a");
    w.key(Key::Enter, Modifiers::NONE);
    w.frame(Vec::new());
    assert!(!w.app.view.is_typing());
    assert_eq!(w.text(), "a€");
    // Uno que la tipografía del texto no tiene va con otra, y lo que sigue queda como estaba.
    let ctx = w.ctx.clone();
    let common = Family::default();
    let rare = crate::model::symbols::all()
        .find(|c| !fonts::has(Style::default(), *c) && fonts::family_with(*c).is_some());
    if let Some(ch) = rare {
        w.app.execute(&ctx, Command::InsertSymbol(ch));
        w.write("b");
        let families: Vec<Family> = w.editor().text().chars().map(|c| c.style.family).collect();
        assert!(families[2] != common && families[3] == common);
        let own = w.editor().text().paragraphs()[0].chars[2];
        assert!(fonts::has(own.style, ch));
        // Y en el PDF tampoco falta.
        let exported = crate::model::pdf::export(w.editor(), "").unwrap();
        assert!(exported.missing.is_empty());
        assert_eq!(w.app.model.preferences.symbols, [ch, '€']);
        w.key(Key::Z, CTRL);
        w.key(Key::Z, CTRL);
    }
    assert_eq!(w.text(), "a€");
    w.key(Key::Space, shift);
    assert_eq!(w.text(), "a€\u{a0}");
    w.key(Key::Escape, Modifiers::NONE);
    assert!(!w.app.model.symbols);
}

#[test]
fn mostrar_los_espacios() {
    let mut w = Window::new();
    w.write("uno  dos\ttres\u{a0}");
    w.key(Key::Enter, Modifiers::SHIFT);
    w.key(Key::Enter, CTRL);
    let pdf = |w: &Window| crate::model::pdf::export(w.editor(), "").unwrap().data;
    let before = pdf(&w);
    for (key, modifiers) in [
        (Key::F10, CTRL),
        (Key::Num8, CTRL | Modifiers::SHIFT),
        (Key::F10, CTRL),
    ] {
        let on = w.app.model.preferences.marks;
        w.key(key, modifiers);
        assert_eq!(w.app.model.preferences.marks, !on);
        w.frame(Vec::new());
    }
    // Es solo para la pantalla: ni el texto ni el PDF cambian.
    assert_eq!(w.text(), "uno  dos\ttres\u{a0}\n\n");
    assert_eq!(pdf(&w), before);
}
