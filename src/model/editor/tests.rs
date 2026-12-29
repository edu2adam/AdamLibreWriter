//! Pruebas de la edición.

use super::super::format::{Align, Length};
use super::super::list::{Marker, Start};
use super::*;
use crate::model::picture::tests::sample;
use crate::model::search::Query;
use crate::model::table::Table;

fn editor(text: &str) -> Editor {
    Editor::new(Text::plain(text, Style::default()))
}

fn at(paragraph: usize, offset: usize) -> Position {
    Position::new(paragraph, offset)
}

#[test]
fn escribir_y_deshacer_de_a_palabras() {
    let mut e = editor("");
    for c in "hola qué tal".chars() {
        e.insert(&c.to_string());
    }
    assert!(e.is_modified());
    e.undo();
    assert_eq!(e.text().to_plain(), "hola qué ");
    e.undo();
    e.undo();
    assert_eq!(e.text().to_plain(), "");
    assert!(!e.is_modified() && !e.can_undo());
    e.redo();
    e.redo();
    e.redo();
    assert_eq!(e.text().to_plain(), "hola qué tal");
    assert!(!e.can_redo());
}

#[test]
fn borrar_se_junta_y_se_deshace() {
    let mut e = editor("uno\ndos");
    e.place(at(1, 1), false);
    for _ in 0..3 {
        e.erase(Motion::Left);
    }
    assert_eq!(e.text().to_plain(), "unos");
    e.undo();
    assert_eq!(e.text().to_plain(), "uno\ndos");
    assert_eq!(e.cursor(), at(1, 1));
    e.place(at(0, 1), false);
    for _ in 0..3 {
        e.erase(Motion::Right);
    }
    assert_eq!(e.text().to_plain(), "udos");
    e.undo();
    assert_eq!(e.text().to_plain(), "uno\ndos");
    e.place(at(1, 3), false);
    e.erase(Motion::WordLeft);
    assert_eq!(e.text().to_plain(), "uno\n");
}

#[test]
fn formato_a_lo_seleccionado() {
    let mut e = editor("uno dos tres");
    e.select_word(at(0, 5));
    e.toggle(Attribute::Bold);
    assert!(e.is_on(Attribute::Bold));
    let bold: String = e
        .text()
        .chars()
        .filter(|c| c.style.bold)
        .map(|c| c.ch)
        .collect();
    assert_eq!(bold, "dos");
    // Con una parte sin negrita, primero la pone en todo.
    e.select_all();
    assert!(!e.is_on(Attribute::Bold));
    e.toggle(Attribute::Bold);
    assert!(e.is_on(Attribute::Bold));
    e.toggle(Attribute::Bold);
    assert!(e.text().chars().all(|c| !c.style.bold));
    e.undo();
    e.undo();
    e.undo();
    assert!(!e.is_modified());
    assert_eq!(e.selection(), at(0, 4)..at(0, 7));
}

#[test]
fn formato_a_lo_que_se_escribe() {
    let mut e = editor("");
    e.insert("a");
    e.toggle(Attribute::Italic);
    e.toggle(Attribute::Underline);
    e.insert("b");
    e.new_paragraph();
    assert!(e.is_on(Attribute::Italic), "sigue en el párrafo nuevo");
    e.insert("c");
    e.toggle(Attribute::Italic);
    e.insert("d");
    let styles: Vec<_> = e
        .text()
        .chars()
        .map(|c| (c.ch, c.style.italic, c.style.underline))
        .collect();
    assert_eq!(
        styles,
        [
            ('a', false, false),
            ('b', true, true),
            ('c', true, true),
            ('d', false, true)
        ]
    );
}

#[test]
fn mover_el_cursor() {
    let mut e = editor("uno, dos\ntres");
    e.move_cursor(Motion::WordRight, false);
    assert_eq!(e.cursor(), at(0, 3));
    e.move_cursor(Motion::WordRight, false);
    assert_eq!(e.cursor(), at(0, 5));
    e.move_cursor(Motion::LineEnd, true);
    assert_eq!(e.selected().to_plain(), "dos");
    e.move_cursor(Motion::Left, false);
    assert_eq!(e.cursor(), at(0, 5));
    e.move_cursor(Motion::Lines(1), false);
    assert_eq!(e.cursor().paragraph, 1);
    e.move_cursor(Motion::Lines(1), false);
    assert_eq!(e.cursor(), at(1, 4));
    e.move_cursor(Motion::Lines(-5), false);
    assert_eq!(e.cursor().paragraph, 0);
    let mut e = editor("a👨‍👩‍👧b");
    e.move_cursor(Motion::Right, false);
    e.move_cursor(Motion::Right, false);
    assert_eq!(e.cursor(), at(0, 6), "una familia es un solo paso");
}

#[test]
fn guardar_marca_el_punto() {
    let mut e = editor("");
    e.insert("a");
    e.mark_saved();
    assert!(!e.is_modified());
    e.insert("b");
    assert!(e.is_modified());
    e.undo();
    assert!(!e.is_modified());
    assert_eq!(e.text().to_plain(), "a");
}

/// Muchas ediciones al azar: el paginado siempre coincide y todo se puede deshacer.
/// Cada tabla tiene todas sus celdas, en orden, y después de la última hay un párrafo.
fn tables_are_complete(text: &Text) -> bool {
    let paragraphs = text.paragraphs();
    let mut i = 0;
    while i < paragraphs.len() {
        if let Some(range) = crate::model::table::around(paragraphs, i) {
            let own = &paragraphs[range.clone()];
            let id = own[0].format.cell.unwrap().table;
            let again = Table::read(own).map(|t| t.write(id));
            if again.as_deref() != Some(own) || range.end == paragraphs.len() {
                return false;
            }
            i = range.end;
        } else {
            i += 1;
        }
    }
    true
}

#[test]
fn rehacer_de_a_uno_los_cambios_de_la_hoja() {
    let mut e = editor("a");
    let mut page = *e.page();
    page.header.on = true;
    e.set_page(page, false);
    page.header.on = false;
    page.footer.on = true;
    e.set_page(page, false);
    e.undo();
    assert!(e.page().header.on && !e.page().footer.on);
    e.undo();
    e.redo();
    assert!(e.page().header.on && !e.page().footer.on);
}

#[test]
fn ediciones_al_azar() {
    for seed in 0..4 {
        random_edits(seed);
    }
}

fn random_edits(mut seed: u64) {
    let start = "Primero uno.\nDespués dos con más texto.\n\nY tres.";
    let mut e = editor(start);
    let mut random = |n: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    for _ in 0..3000 {
        let p = at(random(6), random(60));
        let action = random(32);
        let (before, selection) = (e.text().clone(), e.selection());
        match action {
            0 | 1 => e.place(p, random(2) == 0),
            2 => e.insert(["x", " ", "palabra larga ", "ñ"][random(4)]),
            3 => e.new_paragraph(),
            4 => e.erase([Motion::Left, Motion::WordRight][random(2)]),
            5 => e.toggle([Attribute::Bold, Attribute::Italic][random(2)]),
            24 => e.insert_table(1 + random(3), 1 + random(3)),
            25 | 26 => e.change_table(
                [
                    TableChange::Row(random(2) == 0),
                    TableChange::Column(random(2) == 0),
                    TableChange::RemoveRows,
                    TableChange::RemoveColumns,
                    TableChange::Remove,
                    TableChange::Borders(random(2) == 0),
                ][random(6)],
            ),
            27 => {
                let column = random(3);
                e.move_edge(e.cursor().paragraph, column, random(10) as f32 / 10.0);
            }
            28 => e.insert_picture(sample(1 + random(90) as u32, 9)),
            29 => {
                let copied = e.selected();
                e.move_cursor(Motion::ParagraphDown, false);
                e.paste(copied);
            }
            30 => {
                let query = Query {
                    text: "a".into(),
                    ..Query::default()
                };
                let found = query.find(e.text());
                e.replace_all(&found, ["", "eé", "a"][random(3)]);
            }
            31 => e.select_all(),
            15 => e.toggle_list(Marker::BULLETS[random(4)]),
            16 => e.toggle_list(Marker::NUMBERS[random(6)]),
            17 => e.tab(random(2) == 0),
            18 => e.set_role(Role::ALL[random(7)]),
            19 => e.clear_format(),
            20 => e.page_break(),
            21 => {
                e.insert_page_number(random(2) == 0);
            }
            22 => {
                let mut page = *e.page();
                page.header.on = random(2) == 0;
                page.left = Length::from_cm(random(5) as f32);
                page.skip_first = random(2) == 0;
                e.set_page(page.turned(random(2) == 0), random(2) == 0);
            }
            23 => e.enter(Part::ALL[random(3)], random(3)),
            11 => e.reformat(Reformat::Indent(random(2) == 0), random(2) == 0),
            12 => e.reformat(Reformat::Spacing([80, 100, 150][random(3)]), false),
            13 => e.set_highlight(
                [None, Some(Color([255, 255, 0]))][random(2)],
                random(2) == 0,
            ),
            14 => {
                let align = [Align::Justify, Align::Center, Align::Right][random(3)];
                e.reformat(Reformat::Align(align), true);
            }
            9 => e.set_size(Size::from_points([8.0, 12.0, 60.0][random(3)])),
            10 => e.step_size(random(2) == 0),
            6 => e.undo(),
            7 => e.redo(),
            _ => e.move_cursor(Motion::Lines(random(5) as isize - 2), false),
        }
        assert_eq!(e.text().clamp(e.cursor()), e.cursor());
        assert!(
            tables_are_complete(e.text()),
            "{action} {selection:?} {:?}",
            before
                .paragraphs()
                .iter()
                .map(|p| (
                    p.chars.len(),
                    p.format.cell.map(|c| (c.table, c.row, c.column))
                ))
                .collect::<Vec<_>>()
        );
        assert!(
            *e.layout() == Layout::new(e.text(), *e.layout().frame()),
            "el paginado no coincide"
        );
    }
    let last = e.document();
    let mut steps = 0;
    while e.can_undo() {
        e.undo();
        steps += 1;
    }
    assert!(e.document() == Text::plain(start, Style::default()).into());
    for _ in 0..steps {
        e.redo();
    }
    assert!(e.document() == last, "rehacer no da lo mismo");
    while e.can_undo() {
        e.undo();
    }
    assert!(!e.is_modified());
}

#[test]
fn tamaño_de_letra() {
    let points = |e: &Editor| e.size().map(Size::points);
    let mut e = editor("uno dos\n\ntres");
    e.select_word(at(0, 1));
    e.set_size(Size::from_points(20.0));
    assert_eq!(points(&e), Some(20.0));
    e.select_all();
    assert_eq!(points(&e), None, "hay varios");
    e.step_size(true);
    let sizes: Vec<f32> = e.text().chars().map(|c| c.style.size.points()).collect();
    assert_eq!(sizes[..5], [22.0, 22.0, 22.0, 14.0, 14.0]);
    e.set_size(Size::from_points(30.0));
    assert_eq!(points(&e), Some(30.0), "también el párrafo vacío");
    e.place(at(1, 0), false);
    assert_eq!(points(&e), Some(30.0));
    for _ in 0..3 {
        e.undo();
    }
    assert!(!e.is_modified());
    assert_eq!(*e.text(), Text::plain("uno dos\n\ntres", Style::default()));
}

#[test]
fn el_tamaño_sigue_en_los_párrafos_vacíos() {
    let points = |e: &Editor| e.size().map(Size::points);
    let mut e = editor("");
    e.set_size(Size::from_points(24.0));
    let tall = e.caret().1;
    assert!(tall > 27.0 && tall < 28.0);
    e.insert("a");
    e.new_paragraph();
    e.new_paragraph();
    assert_eq!(e.caret().1, tall);
    e.place(at(0, 0), false);
    e.place(at(1, 0), false);
    assert_eq!(points(&e), Some(24.0), "aunque se vaya y se vuelva");
    // Al vaciar un párrafo tampoco se pierde.
    let mut e = editor("abc");
    e.select_all();
    e.set_size(Size::from_points(40.0));
    e.erase(Motion::Left);
    assert_eq!(points(&e), Some(40.0));
    e.undo();
    e.undo();
    assert_eq!(
        (e.text().to_plain().as_str(), points(&e)),
        ("abc", Some(12.0))
    );
    // Elegir el mismo tamaño no es un cambio.
    e.select_all();
    e.set_size(Size::default());
    assert!(!e.is_modified());
}

#[test]
fn escribir_lo_mismo_que_estaba_seleccionado() {
    let mut e = editor("abc");
    e.select_all();
    e.insert("abc");
    assert!(!e.has_selection() && e.cursor() == at(0, 3));
}

#[test]
fn formato_de_párrafos() {
    let align = |e: &Editor| e.common_format(|f| f.align);
    let mut e = editor("uno\ndos\ntres");
    e.place(at(1, 1), false);
    e.reformat(Reformat::Align(Align::Center), false);
    assert_eq!((align(&e), e.cursor()), (Some(Align::Center), at(1, 1)));
    // El párrafo nuevo sigue igual.
    e.place(at(1, 3), false);
    e.new_paragraph();
    assert_eq!(align(&e), Some(Align::Center));
    e.erase(Motion::Left);
    e.select_all();
    assert_eq!(align(&e), None, "hay varias");
    e.reformat(Reformat::Align(Align::Justify), false);
    assert_eq!(align(&e), Some(Align::Justify));
    assert_eq!(e.selected().to_plain(), "uno\ndos\ntres");
    while e.can_undo() {
        e.undo();
    }
    assert_eq!(*e.text(), Text::plain("uno\ndos\ntres", Style::default()));
    assert!(!e.is_modified());
}

#[test]
fn al_unir_queda_el_formato_del_primero() {
    let align = |e: &Editor, p: usize| e.text().paragraphs()[p].format.align;
    let mut e = editor("uno\ndos\n\ntres");
    for (p, a) in [(1, Align::Center), (3, Align::Right)] {
        e.place(at(p, 0), false);
        e.reformat(Reformat::Align(a), false);
    }
    e.place(at(1, 0), false);
    e.erase(Motion::Left);
    assert_eq!(
        (e.text().to_plain().as_str(), align(&e, 0)),
        ("unodos\n\ntres", Align::Left)
    );
    // Un párrafo vacío no le pasa su formato al que sigue.
    e.place(at(1, 0), false);
    e.erase(Motion::Right);
    assert_eq!(
        (e.text().to_plain().as_str(), align(&e, 1)),
        ("unodos\ntres", Align::Right)
    );
    e.undo();
    e.undo();
    assert_eq!(align(&e, 1), Align::Center);
    assert_eq!(align(&e, 3), Align::Right);
}

#[test]
fn los_ajustes_seguidos_son_un_solo_paso() {
    let mut e = editor("uno\ndos");
    e.select_all();
    for cm in [0.1, 0.2, 0.3] {
        e.reformat(Reformat::Before(Length::from_cm(cm)), true);
    }
    assert_eq!(e.common_format(|f| f.before.cm()), Some(0.3));
    e.seal();
    e.reformat(Reformat::After(Length::from_cm(1.0)), true);
    e.undo();
    assert_eq!(e.common_format(|f| f.before.cm()), Some(0.3));
    e.undo();
    assert_eq!(e.common_format(|f| f.before.cm()), Some(0.0));
    assert!(!e.can_undo());
    e.redo();
    assert_eq!(e.common_format(|f| f.before.cm()), Some(0.3));
    for n in [1, 2, 3] {
        e.set_color(Some(Color([n, 0, 0])), true);
    }
    e.undo();
    assert_eq!(e.color(), Some(None));
}

#[test]
fn superíndice_y_subíndice_se_reemplazan() {
    let mut e = editor("m2");
    e.select_all();
    e.toggle(Attribute::Super);
    e.toggle(Attribute::Sub);
    assert!(e.is_on(Attribute::Sub) && !e.is_on(Attribute::Super));
    e.toggle(Attribute::Sub);
    assert_eq!(*e.text(), Text::plain("m2", Style::default()));
}

#[test]
fn pegar_respeta_el_formato_del_párrafo() {
    let mut e = editor("inicio\n");
    e.reformat(Reformat::Align(Align::Center), false);
    e.place(at(0, 6), false);
    e.paste_plain(" medio\nfin");
    let aligns: Vec<Align> = e
        .text()
        .paragraphs()
        .iter()
        .map(|p| p.format.align)
        .collect();
    assert_eq!(aligns, [Align::Center, Align::Center, Align::Left]);
}

fn marks(e: &Editor) -> Vec<String> {
    let mut numbering = crate::model::list::Numbering::default();
    let label = |p: &Paragraph| {
        let both = p.format.list.zip(numbering.next(&p.format));
        both.map_or(String::new(), |(l, c)| l.label(&c))
    };
    e.text().paragraphs().iter().map(label).collect()
}

const ONE: Marker = Marker::NUMBERS[0];

#[test]
fn escribir_una_lista() {
    let mut e = editor("");
    e.toggle_list(ONE);
    e.insert("uno");
    e.new_paragraph();
    e.tab(true);
    e.insert("a");
    e.new_paragraph();
    e.insert("b");
    e.new_paragraph();
    assert_eq!(marks(&e), ["1.", "a)", "b)", "c)"]);
    // En un renglón vacío, Entrar vuelve un nivel y después termina la lista.
    e.new_paragraph();
    assert_eq!(marks(&e), ["1.", "a)", "b)", "2."]);
    e.new_paragraph();
    assert_eq!(marks(&e), ["1.", "a)", "b)", ""]);
    assert_eq!(e.text().paragraphs().len(), 4);
    // Retroceso al principio saca la marca y recién después une.
    e.place(at(1, 0), false);
    e.erase(Motion::Left);
    assert_eq!(marks(&e), ["1.", "", "a)", ""]);
    assert_eq!(e.text().paragraphs().len(), 4);
    e.erase(Motion::Left);
    assert_eq!(e.text().to_plain(), "unoa\nb\n");
    // Tab en medio del texto es una tabulación.
    e.place(at(1, 1), false);
    e.tab(true);
    assert_eq!(e.text().to_plain(), "unoa\nb\t\n");
}

#[test]
fn poner_y_sacar_listas() {
    let mut e = editor("a\nb\nc\nd");
    e.select_all();
    e.toggle_list(ONE);
    assert_eq!(marks(&e), ["1.", "2.", "3.", "4."]);
    e.place(at(1, 0), false);
    e.toggle_list(ONE);
    assert_eq!(marks(&e), ["1.", "", "1.", "2."]);
    // Seguir la numeración, aunque haya otra cosa en el medio.
    e.place(at(2, 0), false);
    e.reformat(Reformat::Start(Start::Continue), false);
    assert_eq!(marks(&e), ["1.", "", "2.", "3."]);
    e.reformat(Reformat::Start(Start::At(7)), false);
    assert_eq!(marks(&e), ["1.", "", "7.", "8."]);
    // Un párrafo nuevo sigue contando desde ahí.
    e.move_cursor(Motion::LineEnd, false);
    e.new_paragraph();
    assert_eq!(marks(&e), ["1.", "", "7.", "8.", "9."]);
    // Al bajar de nivel se usa la marca de los que ya están ahí.
    let mut e = editor("a\nb\nc");
    e.select_all();
    e.toggle_list(ONE);
    e.place(at(1, 0), false);
    e.tab(true);
    e.reformat(Reformat::List(Some(Marker::BULLETS[3])), false);
    e.place(at(2, 0), false);
    e.tab(true);
    assert_eq!(marks(&e), ["1.", "–", "–"]);
    e.tab(false);
    assert_eq!(marks(&e), ["1.", "–", "2."]);
}

#[test]
fn estilos_de_párrafo() {
    let mut e = editor("Informe\ntexto con algo\nfin");
    e.select_all();
    e.set_size(Size::from_points(11.0));
    e.place(at(1, 10), false);
    e.place(at(1, 14), true);
    e.toggle(Attribute::Italic);
    e.place(at(1, 3), false);
    e.set_role(Role::Heading(1));
    let look = |e: &Editor, i: usize| e.text().paragraphs()[1].chars[i].style;
    assert_eq!(look(&e, 0), Role::Heading(1).style());
    assert!(look(&e, 11).italic, "lo marcado a mano se conserva");
    assert_eq!(e.cursor(), at(1, 3));
    // Vuelve a ser como el resto del texto, no como un documento nuevo.
    e.set_role(Role::Text);
    assert_eq!(look(&e, 0).size.points(), 11.0);
    assert!(!look(&e, 0).bold && look(&e, 11).italic);
    // Después de un título viene texto normal.
    e.place(at(0, 7), false);
    e.set_role(Role::Title);
    e.new_paragraph();
    e.insert("x");
    let new = &e.text().paragraphs()[1];
    assert_eq!(new.format, Format::default());
    assert_eq!(new.chars[0].style.size.points(), 11.0);
    assert_eq!(e.text().paragraphs()[0].format, Role::Title.format());
    // En el medio, las dos partes siguen siendo título.
    e.place(at(0, 3), false);
    e.new_paragraph();
    assert_eq!(e.text().paragraphs()[1].format.role, Role::Title);
}

#[test]
fn borrar_el_formato() {
    let mut e = editor("uno dos\ntres");
    e.select_all();
    e.toggle(Attribute::Bold);
    e.reformat(Reformat::Align(Align::Right), false);
    e.toggle_list(ONE);
    // Solo una palabra: el párrafo no cambia.
    e.select_word(at(0, 1));
    e.clear_format();
    let bold = |e: &Editor| -> Vec<bool> { e.text().chars().map(|c| c.style.bold).collect() };
    assert_eq!(bold(&e)[..5], [false, false, false, true, true]);
    assert_eq!(e.common_format(|f| f.align), Some(Align::Right));
    assert_eq!(e.selected().to_plain(), "uno");
    // Sin nada seleccionado, todo el párrafo. La lista queda.
    e.place(at(1, 2), false);
    e.clear_format();
    assert_eq!(e.common_format(|f| f.align), Some(Align::Left));
    assert_eq!(marks(&e), ["1.", "2."]);
    assert_eq!(bold(&e)[7..], [false; 4]);
    e.select_all();
    e.set_role(Role::Heading(2));
    e.toggle(Attribute::Underline);
    e.clear_format();
    let style = Role::Heading(2).style();
    assert!(e.text().chars().all(|c| c.style == style));
}

#[test]
fn salto_de_página() {
    let mut e = editor("uno dos");
    e.place(at(0, 4), false);
    e.page_break();
    assert_eq!(e.text().to_plain(), "uno \ndos");
    assert_eq!((e.page_count(), e.caret().0.page), (2, 1));
    // El que sigue no salta de nuevo.
    e.place(at(1, 3), false);
    e.new_paragraph();
    assert_eq!(e.page_count(), 2);
    e.place(at(1, 0), false);
    e.erase(Motion::Left);
    assert_eq!(
        (e.page_count(), e.text().to_plain().as_str()),
        (1, "uno \ndos\n")
    );
    e.undo();
    assert_eq!(e.page_count(), 2);
    // Al unir desde el anterior, el salto se va con el párrafo.
    e.place(at(0, 4), false);
    e.erase(Motion::Right);
    assert_eq!(
        (e.page_count(), e.text().to_plain().as_str()),
        (1, "uno dos\n")
    );
}

#[test]
fn encabezado_y_pie() {
    let mut e = editor(&"x\n".repeat(120));
    let pages = e.page_count();
    assert!(pages > 2);
    let mut page = *e.page();
    page.header.on = true;
    e.set_page(page, false);
    e.enter(Part::Header, 1);
    e.insert("Informe ");
    e.insert_page_number(true);
    assert_eq!(
        e.caret().0.page,
        1,
        "se escribe en la hoja en la que se entró"
    );
    let shown = |e: &Editor, part, page| {
        let band = e.band(part, page)?;
        let lines = band.page_lines(0);
        let pieces = lines.flat_map(|(_, l, ..)| l.pieces.iter().map(|p| p.text.clone()));
        Some(pieces.collect::<String>())
    };
    let count = e.page_count();
    assert_eq!(
        shown(&e, Part::Header, 0),
        Some(format!("Informe 1 de {count}"))
    );
    assert_eq!(
        shown(&e, Part::Header, 2),
        Some(format!("Informe 3 de {count}"))
    );
    assert_eq!(shown(&e, Part::Footer, 0), None);
    // Le saca lugar al texto.
    let top = e.body_layout().frame().top;
    e.new_paragraph();
    e.insert("segundo");
    assert!(e.body_layout().frame().top > top + 10.0);
    // Un punto de cada parte.
    let point = |y| Point {
        page: 1,
        x: 100.0,
        y,
    };
    assert_eq!(e.part_at(point(65.0)), Part::Header);
    assert_eq!(e.part_at(point(300.0)), Part::Body);
    assert_eq!(e.part_at(point(800.0)), Part::Body, "no hay pie");
    // La primera hoja puede ir sin nada.
    e.enter(Part::Body, 0);
    let page = Page {
        skip_first: true,
        ..*e.page()
    };
    e.set_page(page, false);
    assert_eq!(shown(&e, Part::Header, 0), None);
    assert!(shown(&e, Part::Header, 1).is_some());
    // Todo se deshace, en orden y con un solo historial.
    while e.can_undo() {
        e.undo();
    }
    assert_eq!((e.part(), e.page_count()), (Part::Body, pages));
    assert_eq!(*e.page(), Page::default());
    assert_eq!(e.document().header, Text::default());
    while e.can_redo() {
        e.redo();
    }
    assert_eq!(e.document().header.to_plain(), "Informe  de \nsegundo");
}

#[test]
fn número_de_página_en_el_pie() {
    let mut e = editor("hola");
    assert!(e.insert_page_number(false));
    assert_eq!(e.part(), Part::Body);
    let footer = |e: &Editor| e.document().footer;
    assert!(e.page().footer.on && footer(&e).has_fields());
    assert_eq!(footer(&e).paragraphs()[0].format.align, Align::Center);
    // Pedirlo de otra forma lo cambia, no agrega otro.
    e.insert_page_number(true);
    assert_eq!(footer(&e).paragraphs().len(), 1);
    assert_eq!(footer(&e).to_plain(), " de ");
    e.undo();
    e.undo();
    assert!(!e.page().footer.on && !e.can_undo());
    assert_eq!((e.part(), footer(&e)), (Part::Body, Text::default()));
    // En el texto principal un campo no sirve: no se pega.
    e.redo();
    e.enter(Part::Footer, 0);
    e.select_all();
    let copied = e.selected();
    e.enter(Part::Body, 0);
    e.paste(copied);
    assert!(!e.text().has_fields());
}

#[test]
fn ajustar_la_hoja_es_un_solo_paso() {
    let mut e = editor("uno");
    for cm in [2.5, 3.0, 3.5] {
        let page = Page {
            left: Length::from_cm(cm),
            ..*e.page()
        };
        e.set_page(page, true);
    }
    assert!((e.caret().0.x - Length::from_cm(3.5).points()).abs() < 0.1);
    e.undo();
    assert_eq!(*e.page(), Page::default());
    assert!(!e.can_undo());
}

/// Lo que dice cada celda, fila por fila, de la primera tabla.
fn cells(e: &Editor) -> Vec<Vec<String>> {
    let paragraphs = e.text().paragraphs();
    let first = paragraphs.iter().position(|p| p.format.cell.is_some());
    let range = first.and_then(|p| crate::model::table::around(paragraphs, p));
    let Some(table) = range.and_then(|r| Table::read(&paragraphs[r])) else {
        return Vec::new();
    };
    let text = |cell: &Vec<Paragraph>| Text::new(cell.clone()).to_plain();
    let rows = table.rows.iter();
    rows.map(|row| row.iter().map(text).collect()).collect()
}

/// Una tabla de dos por dos, con letras, entre dos párrafos.
fn with_table() -> Editor {
    let mut e = editor("antes\ndespués");
    e.place(at(1, 0), false);
    e.insert_table(2, 2);
    for letter in ["a", "b", "c", "d"] {
        e.insert(letter);
        if letter != "d" {
            e.tab(true);
        }
    }
    e
}

#[test]
fn crear_una_tabla() {
    let mut e = with_table();
    assert_eq!(e.text().to_plain(), "antes\na\nb\nc\nd\ndespués");
    assert_eq!(cells(&e), [["a", "b"], ["c", "d"]]);
    // Tab en la última celda agrega una fila; Mayús+Tab vuelve.
    e.tab(true);
    assert_eq!(cells(&e).len(), 3);
    e.insert("e");
    assert_eq!(cells(&e)[2], ["e", ""]);
    e.tab(false);
    assert_eq!(e.selected().to_plain(), "d");
    // En medio de un párrafo, lo divide.
    let mut e = editor("unodos");
    e.place(at(0, 3), false);
    e.insert_table(1, 1);
    assert_eq!(e.text().to_plain(), "uno\n\ndos");
    assert_eq!(e.cursor(), at(1, 0));
    // No hay tablas adentro de tablas.
    e.insert_table(2, 2);
    assert_eq!(e.text().paragraphs().len(), 3);
    e.undo();
    assert_eq!(e.text().to_plain(), "unodos");
}

#[test]
fn filas_y_columnas() {
    let mut e = with_table();
    e.place(at(1, 0), false);
    e.change_table(TableChange::Row(false));
    assert_eq!(cells(&e), [["", ""], ["a", "b"], ["c", "d"]]);
    e.undo();
    e.place(at(1, 0), false);
    e.change_table(TableChange::Column(true));
    assert_eq!(cells(&e), [["a", "", "b"], ["c", "", "d"]]);
    assert_eq!(e.cursor(), at(2, 0), "el cursor pasa a la nueva");
    e.change_table(TableChange::RemoveColumns);
    e.change_table(TableChange::RemoveRows);
    assert_eq!(cells(&e), [["c", "d"]]);
    e.change_table(TableChange::RemoveRows);
    assert_eq!(e.text().to_plain(), "antes\ndespués");
    assert_eq!(e.cursor(), at(1, 0));
    // Las que toca la selección, todas juntas.
    let mut e = with_table();
    e.place(at(1, 0), false);
    e.place(at(3, 1), true);
    e.change_table(TableChange::RemoveRows);
    assert_eq!(cells(&e), Vec::<Vec<String>>::new());
}

#[test]
fn borrar_no_rompe_las_celdas() {
    let mut e = with_table();
    // Retroceso y Suprimir en las puntas de una celda no unen nada.
    e.place(at(2, 0), false);
    e.erase(Motion::Left);
    e.erase(Motion::WordLeft);
    e.place(at(1, 1), false);
    e.erase(Motion::Right);
    e.place(at(0, 5), false);
    e.erase(Motion::Right);
    e.place(at(5, 0), false);
    e.erase(Motion::Left);
    assert!(cells(&e) == [["a", "b"], ["c", "d"]] && e.text().paragraphs().len() == 6);
    // Una selección de varias celdas las vacía, y lo que se escribe va en la primera.
    e.place(at(1, 0), false);
    e.place(at(3, 1), true);
    e.insert("x");
    assert_eq!(cells(&e), [["x", ""], ["", "d"]]);
    assert_eq!(e.cursor(), at(1, 1));
    e.undo();
    // Desde afuera hasta una celda: el párrafo queda aparte.
    e.place(at(0, 2), false);
    e.place(at(2, 1), true);
    e.erase(Motion::Right);
    assert_eq!(e.text().paragraphs()[0].chars.len(), 2);
    assert_eq!(cells(&e), [["", ""], ["c", "d"]]);
    e.undo();
    // Si está toda adentro de lo seleccionado, se va.
    e.place(at(0, 2), false);
    e.place(at(5, 3), true);
    e.erase(Motion::Right);
    assert_eq!(e.text().to_plain(), "anpués");
    e.undo();
    // También si es lo primero del documento.
    e.place(at(0, 0), false);
    e.erase(Motion::ParagraphDown);
    let mut e = editor("");
    e.insert_table(1, 2);
    e.insert("a");
    e.select_all();
    assert_eq!(e.selected().to_plain(), "a", "primero la celda");
    e.select_all();
    e.insert("nuevo");
    assert_eq!(*e.text(), Text::plain("nuevo", Style::default()));
}

#[test]
fn escribir_antes_de_una_tabla() {
    let mut e = editor("");
    e.insert_table(1, 1);
    e.new_paragraph();
    assert_eq!((e.text().paragraphs().len(), e.cursor()), (3, at(0, 0)));
    assert!(e.text().paragraphs()[0].format.cell.is_none());
    e.insert("arriba");
    e.move_cursor(Motion::Right, false);
    // Ya hay dónde escribir: Entrar hace otro párrafo en la celda.
    e.new_paragraph();
    assert_eq!(cells(&e), [["\n"]]);
    // El párrafo vacío de adelante se puede borrar.
    let mut e = editor("");
    e.insert_table(1, 1);
    e.new_paragraph();
    e.erase(Motion::Right);
    assert_eq!(e.text().paragraphs().len(), 2);
    assert!(e.table_cell().is_some());
}

#[test]
fn moverse_por_una_tabla() {
    let mut e = with_table();
    let mut path = Vec::new();
    e.place(at(0, 0), false);
    for _ in 0..4 {
        e.move_cursor(Motion::Lines(1), false);
        path.push(e.cursor().paragraph);
    }
    assert_eq!(path, [1, 3, 5, 5], "por la primera columna");
    // Desde la segunda columna, hacia arriba.
    e.place(at(4, 1), false);
    e.move_cursor(Motion::Lines(-1), false);
    assert_eq!(e.cursor(), at(2, 1));
    e.move_cursor(Motion::Lines(-1), false);
    assert_eq!(e.cursor().paragraph, 0);
    // Un punto de cada celda.
    let frame = *e.body_layout().frame();
    let line = 13.8;
    for (x, y, paragraph) in [
        (0.1, 0.5, 0),
        (0.1, 1.7, 1),
        (0.9, 1.7, 2),
        (0.1, 3.2, 3),
        (0.9, 3.2, 4),
        (0.9, 5.0, 5),
    ] {
        let point = Point {
            page: 0,
            x: frame.left + frame.width * x,
            y: frame.top + line * y,
        };
        assert_eq!(e.hit(Part::Body, point).paragraph, paragraph, "{x} {y}");
    }
}

#[test]
fn copiar_y_pegar_tablas() {
    let mut e = with_table();
    // Lo de una celda es texto común.
    e.place(at(1, 0), false);
    e.place(at(1, 1), true);
    assert!(e.selected().paragraphs()[0].format.cell.is_none());
    // Una fila es una tabla.
    e.place(at(3, 0), false);
    e.place(at(4, 1), true);
    let row = e.selected();
    e.place(at(5, 3), false);
    e.paste(row.clone());
    assert_eq!(e.text().to_plain(), "antes\na\nb\nc\nd\ndes\nc\nd\npués");
    let tables: Vec<Option<u32>> = e
        .text()
        .paragraphs()
        .iter()
        .map(|p| p.format.cell.map(|c| c.table))
        .collect();
    assert_ne!(tables[4], tables[6]);
    // En una celda, quedan sus párrafos.
    e.place(at(1, 1), false);
    e.paste(row);
    assert_eq!(cells(&e)[0], ["ac\nd", "b"]);
}

#[test]
fn una_fila_no_se_parte_entre_dos_hojas() {
    let mut e = editor(&"x\n".repeat(50));
    e.place(at(50, 0), false);
    e.insert_table(2, 2);
    e.paste_plain("1\n2\n3");
    let pages = |e: &Editor| -> Vec<usize> {
        let layout = e.body_layout();
        let rows = (0..layout.page_count()).flat_map(|p| layout.page_rows(p));
        rows.map(|r| r.page).collect()
    };
    assert_eq!(pages(&e), [1, 1]);
    // Una más alta que la hoja, sí: sigue en las demás.
    e.paste_plain(&"y\n".repeat(120));
    assert_eq!(pages(&e), [1, 2, 3, 3]);
    let layout = e.body_layout();
    for page in 1..4 {
        for (_, line, _, y) in layout.page_lines(page) {
            assert!(y + line.height <= layout.frame().top + layout.frame().height);
        }
    }
}

#[test]
fn imágenes() {
    let mut e = editor("unodos");
    e.place(at(0, 3), false);
    e.insert_picture(sample(4000, 1000));
    let picture = e.picture().expect("queda seleccionada");
    assert_eq!(
        (picture.width.cm(), picture.height.cm()),
        (17.0, 4.25),
        "entra en el ancho"
    );
    assert_eq!(e.text().to_plain(), "unodos", "no es una letra");
    e.resize_picture(Length::from_cm(2.0), Length::from_cm(3.0), true);
    e.resize_picture(Length::from_cm(4.0), Length::from_cm(3.0), true);
    assert_eq!(e.picture().unwrap().width.cm(), 4.0);
    let line = e.body_layout().line_extent(e.cursor());
    assert!((line.ascent - Length::from_cm(3.0).points()).abs() < 0.01);
    e.undo();
    assert_eq!(e.picture(), Some(picture), "los ajustes se deshacen juntos");
    e.undo();
    assert!(e.picture().is_none() && e.text().chars().count() == 6);
    // En una celda, se achica a su ancho.
    let mut e = editor("");
    e.insert_table(1, 4);
    e.insert_picture(sample(4000, 1000));
    assert!(e.picture().unwrap().width.cm() < 4.25);
    // Con un clic encima se la encuentra.
    let base = e.body_layout().baseline(e.selection().start);
    let point = Point {
        x: base.x + 5.0,
        y: base.y - 5.0,
        ..base
    };
    assert_eq!(e.body_layout().picture_at(point), Some(e.selection().start));
    // Reemplazarla o borrarla es como con cualquier letra.
    e.erase(Motion::Left);
    assert_eq!(cells(&e), [["", "", "", ""]]);
}

#[test]
fn reemplazar_todo() {
    let mut e = editor("casa Casa\notra casa casa\ncasacasa");
    e.place(at(0, 5), false);
    e.place(at(0, 9), true);
    e.toggle(Attribute::Bold);
    let query = Query {
        text: "casa".into(),
        ..Query::default()
    };
    let replace = |e: &mut Editor, text: &str| {
        let found = query.find(e.text());
        e.replace_all(&found, text);
        found.len()
    };
    assert_eq!(replace(&mut e, "hogar"), 6);
    assert_eq!(
        e.text().to_plain(),
        "hogar hogar\notra hogar hogar\nhogarhogar"
    );
    let bold: Vec<bool> = e.text().paragraphs()[0]
        .chars
        .iter()
        .map(|c| c.style.bold)
        .collect();
    assert_eq!(bold, [[false; 6].to_vec(), [true; 5].to_vec()].concat());
    e.undo();
    assert_eq!(e.text().to_plain(), "casa Casa\notra casa casa\ncasacasa");
    replace(&mut e, "");
    assert_eq!(e.text().to_plain(), " \notra  \n");
    assert_eq!(replace(&mut e, "x"), 0);
}

#[test]
fn re_pág_siempre_avanza() {
    let mut e = editor(&"a\n".repeat(120));
    e.place(at(60, 0), false);
    e.set_size(Size::MAX);
    for (distance, end) in [(20.0, 120), (-20.0, 0), (900.0, 120), (-900.0, 0)] {
        let mut steps = 0;
        while e.cursor().paragraph != end {
            let before = e.cursor();
            e.move_cursor(Motion::Distance(distance), false);
            assert!((e.cursor() > before) == (distance > 0.0));
            steps += 1;
        }
        assert!(steps <= 121);
    }
}

#[test]
fn pincel() {
    use crate::model::list::Marker;
    let mut e = Editor::new(Text::plain(
        "uno dos\n\ntres cuatro\ncinco",
        Style::default(),
    ));
    e.select(Position::new(0, 0)..Position::new(0, 3));
    e.toggle(Attribute::Bold);
    e.reformat(Reformat::Align(Align::Center), false);
    let align = |e: &Editor| -> Vec<Align> {
        e.text()
            .paragraphs()
            .iter()
            .map(|p| p.format.align)
            .collect()
    };
    let bold = |e: &Editor| -> String {
        let chars = e.text().chars();
        chars.filter(|c| c.style.bold).map(|c| c.ch).collect()
    };
    let (left, center) = (Align::Left, Align::Center);
    // De una palabra, solo las letras. El cursor se queda donde estaba.
    let brush = e.pick_brush();
    e.place(Position::new(2, 7), false);
    e.apply_brush(brush);
    assert_eq!(
        (bold(&e).as_str(), align(&e)),
        ("unocuatro", vec![center, left, left, left])
    );
    assert_eq!(
        (e.cursor(), e.has_selection()),
        (Position::new(2, 7), false)
    );
    e.undo();
    assert_eq!(bold(&e), "uno");
    // De un párrafo entero, también lo del párrafo, menos lo que depende del lugar.
    e.select(Position::new(0, 0)..Position::new(0, 7));
    e.toggle(Attribute::Italic);
    e.toggle_list(Marker::BULLETS[0]);
    let brush = e.pick_brush();
    e.place(Position::new(3, 2), false);
    e.reformat(Reformat::PageBreak(true), false);
    e.apply_brush(brush);
    let last = &e.text().paragraphs()[3];
    assert!(last.format.page_break && last.format.list.is_some());
    assert_eq!(align(&e), [center, left, left, center]);
    assert_eq!(bold(&e), "unocinco");
    // A una parte de un párrafo, solo las letras; a varios, todo.
    e.select(Position::new(2, 0)..Position::new(2, 4));
    e.apply_brush(brush);
    assert_eq!((bold(&e).as_str(), align(&e)[2]), ("unotrescinco", left));
    e.select(Position::new(1, 0)..Position::new(2, 4));
    e.apply_brush(brush);
    assert_eq!(align(&e), [center; 4]);
    assert!(e.text().paragraphs()[1].mark.bold);
    // Sin nada seleccionado, un párrafo con una sola clase de letras cuenta entero.
    let mut e = Editor::new(Text::plain("a b\nc d", Style::default()));
    e.reformat(Reformat::Align(center), false);
    let brush = e.pick_brush();
    e.place(Position::new(1, 0), false);
    e.apply_brush(brush);
    assert_eq!(align(&e), [center, center]);
    // En un lugar vacío, es para lo que se escriba.
    e.select(Position::new(0, 0)..Position::new(0, 1));
    e.toggle(Attribute::Bold);
    let brush = e.pick_brush();
    e.place(e.text().end(), false);
    e.insert("  ");
    e.apply_brush(brush);
    e.insert("x");
    assert_eq!(bold(&e), "ax");
}
