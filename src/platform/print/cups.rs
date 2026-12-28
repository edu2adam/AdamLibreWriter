//! Imprimir en Linux y Mac, con CUPS: se le manda el PDF.

use super::Outcome;
use crate::model::editor::Editor;
use crate::model::page::Page;
use crate::model::pdf;
use crate::model::printing::{Order, Printer, Sides, ranges};
use std::io::ErrorKind;
use std::process::{Command, Output};

/// Acá las opciones de cada impresora se cambian en la configuración del sistema.
pub const HAS_SETUP: bool = false;

#[derive(Clone, PartialEq, Debug)]
pub struct Setup;

pub fn ask_setup(_: &str, _: &Page, _: Option<&Setup>) -> Option<Setup> {
    None
}

/// Corre uno de los programas de CUPS.
fn run(program: &str, arguments: &[String]) -> Result<Output, String> {
    // En inglés, para poder leer lo que contesta.
    let result = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C")
        .output();
    result.map_err(|e| match e.kind() {
        ErrorKind::NotFound => "Falta el sistema de impresión de Linux (CUPS). En Debian y \
                                Ubuntu se instala con: sudo apt install cups"
            .into(),
        _ => format!("No se pudo usar {program}: {e}"),
    })
}

pub fn printers() -> Result<Vec<Printer>, String> {
    // Las versiones viejas no tienen `-e`.
    let mut names: Vec<String> = Vec::new();
    for option in ["-e", "-a"] {
        let output = run("lpstat", &[option.to_owned()])?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let first = |l: &str| l.split_whitespace().next().map(str::to_owned);
        names = text.lines().filter_map(first).collect();
        if !names.is_empty() {
            break;
        }
    }
    let output = run("lpstat", &["-d".into()])?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    // «system default destination: Oficina»
    let default = text.rsplit_once(": ").map(|(_, name)| name.trim());
    let printer = |name: String| Printer {
        default: default == Some(name.as_str()),
        name,
    };
    Ok(names.into_iter().map(printer).collect())
}

pub struct Work {
    data: Vec<u8>,
    arguments: Vec<String>,
}

/// Con qué nombre conoce CUPS a un tamaño de papel.
fn media(page: &Page) -> String {
    let known = page.paper().map(|p| p.name);
    match known {
        Some("Carta") => "Letter".into(),
        Some("Oficio (Legal)") => "Legal".into(),
        Some("B5") => "iso_b5_176x250mm".into(),
        Some(name) => name.into(),
        None => {
            let upright = page.turned(false);
            let side = |cm: f32| (cm * 10.0).round();
            let (width, height) = (side(upright.width.cm()), side(upright.height.cm()));
            format!("Custom.{width}x{height}mm")
        }
    }
}

pub fn prepare(
    editor: &Editor,
    title: &str,
    order: &Order,
    pages: &[usize],
    _: Option<&Setup>,
) -> Result<Work, String> {
    let data = pdf::export(editor, title)?.data;
    let mut arguments: Vec<String> = Vec::new();
    if let Some(printer) = &order.printer {
        arguments.extend(["-d".into(), printer.clone()]);
    }
    arguments.extend(["-t".into(), title.to_owned()]);
    arguments.extend(["-n".into(), order.copies.to_string()]);
    if pages.len() < editor.page_count() {
        arguments.extend(["-P".into(), ranges(pages)]);
    }
    let sides = match order.sides {
        Sides::One => "one-sided",
        Sides::LongEdge => "two-sided-long-edge",
        Sides::ShortEdge => "two-sided-short-edge",
    };
    for option in [
        format!("media={}", media(editor.page())),
        format!("sides={sides}"),
        "collate=true".into(),
        // Al tamaño real, sin achicarlo para dejar lugar a los márgenes de la impresora.
        "print-scaling=none".into(),
    ] {
        arguments.extend(["-o".into(), option]);
    }
    Ok(Work { data, arguments })
}

pub fn send(work: Work) -> Result<Outcome, String> {
    let name = format!("AdamLibreWriter-{}.pdf", std::process::id());
    let file = std::env::temp_dir().join(name);
    std::fs::write(&file, &work.data).map_err(|e| format!("No se pudo preparar: {e}"))?;
    let mut arguments = work.arguments;
    arguments.extend(["--".into(), file.to_string_lossy().into_owned()]);
    // `lp` hace su propia copia antes de terminar.
    let output = run("lp", &arguments);
    let _ = std::fs::remove_file(&file);
    let output = output?;
    if output.status.success() {
        Ok(Outcome::Sent)
    } else {
        let text = String::from_utf8_lossy(&output.stderr);
        Err(text.trim().trim_start_matches("lp: ").to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::format::Length;
    use crate::model::page::PAPERS;

    #[test]
    fn papeles() {
        let page = Page::default();
        assert_eq!(media(&page), "A4");
        assert_eq!(media(&page.with_paper(&PAPERS[1]).turned(true)), "Letter");
        let odd = Page {
            width: Length::from_cm(20.0),
            ..page
        };
        assert_eq!(media(&odd.turned(true)), "Custom.200x297mm");
    }

    #[test]
    fn preparar() {
        let editor = Editor::new(crate::model::page::Document::default());
        let order = Order {
            printer: Some("Oficina".into()),
            copies: 3,
            sides: Sides::LongEdge,
            ..Order::default()
        };
        let work = prepare(&editor, "Informe", &order, &[0], None).unwrap();
        assert!(work.data.starts_with(b"%PDF"));
        let text = work.arguments.join(" ");
        assert!(text.starts_with("-d Oficina -t Informe -n 3 -o media=A4 -o sides=two-sided-l"));
    }
}
