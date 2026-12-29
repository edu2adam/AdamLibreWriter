//! Escribir lo que se copia, para que otros programas lo peguen con su formato.

use crate::model::format::{Align, Format, Length};
use crate::model::list::{Bullet, Digits, List, Marker, Start};
use crate::model::role::Role;
use crate::model::stops::{Kind, Leader, Stops};
use crate::model::table::WHOLE;
use crate::model::text::{Char, LINE_BREAK, Paragraph, Script, Style, Text, is_field};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use std::fmt::Write as _;

/// Sin `&apos;`, que los programas viejos no entienden.
fn escape(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('"', "&quot;");
    text.replace('<', "&lt;").replace('>', "&gt;")
}

/// Un solo párrafo va como un pedazo, para que se pueda pegar en el medio de otro.
pub fn write(text: &Text) -> String {
    let mut out = format!(
        r#"<meta charset="utf-8"><meta name="generator" content="{}">"#,
        crate::APP_NAME
    );
    match text.paragraphs() {
        [one] => letters(&mut out, &one.chars),
        paragraphs => write_paragraphs(&mut out, paragraphs),
    }
    out
}

fn write_paragraphs(out: &mut String, paragraphs: &[Paragraph]) {
    let table = |p: &Paragraph| p.format.cell.map(|c| c.table);
    for run in paragraphs.chunk_by(|a, b| table(a) == table(b)) {
        if table(&run[0]).is_some() {
            write_table(out, run);
        } else {
            write_blocks(out, run);
        }
    }
}

fn write_table(out: &mut String, paragraphs: &[Paragraph]) {
    let borders = paragraphs[0].format.cell.is_some_and(|c| c.borders);
    let (attribute, line) = if borders {
        ("1", "border:1px solid #000000;")
    } else {
        ("0", "")
    };
    let _ = write!(
        out,
        r#"<table border="{attribute}" cellspacing="0" cellpadding="4" width="100%" style="border-collapse:collapse">"#
    );
    let row = |p: &Paragraph| p.format.cell.map(|c| c.row);
    let column = |p: &Paragraph| p.format.cell.map(|c| c.column);
    for row in paragraphs.chunk_by(|a, b| row(a) == row(b)) {
        *out += "<tr>";
        for cell in row.chunk_by(|a, b| column(a) == column(b)) {
            let share = cell[0].format.cell.map_or(0, |c| c.share);
            let percent = f32::from(share) * 100.0 / f32::from(WHOLE);
            let _ = write!(
                out,
                r#"<td width="{percent:.2}%" valign="top" style="{line}">"#
            );
            write_blocks(out, cell);
            *out += "</td>";
        }
        *out += "</tr>";
    }
    *out += "</table>";
}

/// Párrafos seguidos, con sus listas.
fn write_blocks(out: &mut String, paragraphs: &[Paragraph]) {
    // Las listas abiertas, de afuera hacia adentro.
    let mut open: Vec<Marker> = Vec::new();
    for paragraph in paragraphs {
        let depth = paragraph
            .format
            .list
            .map_or(0, |l| usize::from(l.level) + 1);
        let restarts = |l: List| !matches!(l.start, Start::Auto);
        while open.len() > depth
            || open.len() == depth
                && paragraph
                    .format
                    .list
                    .is_some_and(|l| open.last() != Some(&l.marker) || restarts(l))
        {
            *out += close(open.pop());
        }
        if let Some(list) = paragraph.format.list {
            while open.len() < depth {
                let start = if open.len() + 1 == depth {
                    list.start
                } else {
                    Start::Auto
                };
                open_list(out, list.marker, start);
                open.push(list.marker);
            }
        }
        write_paragraph(out, paragraph);
    }
    while let Some(marker) = open.pop() {
        *out += close(Some(marker));
    }
}

fn open_list(out: &mut String, marker: Marker, start: Start) {
    let kind = match marker {
        Marker::Bullet(Bullet::Disc) => "disc",
        Marker::Bullet(Bullet::Circle) => "circle",
        Marker::Bullet(Bullet::Square) => "square",
        Marker::Bullet(Bullet::Dash) => "'– '",
        Marker::Outline => "decimal",
        Marker::Number { digits, .. } => match digits {
            Digits::Arabic => "decimal",
            Digits::Lower => "lower-alpha",
            Digits::Upper => "upper-alpha",
            Digits::LowerRoman => "lower-roman",
            Digits::UpperRoman => "upper-roman",
        },
    };
    let name = if marker.is_bullet() { "ul" } else { "ol" };
    let start = match start {
        Start::At(n) => format!(r#" start="{n}""#),
        _ => String::new(),
    };
    let _ = write!(out, r#"<{name}{start} style="list-style-type:{kind}">"#);
}

fn close(marker: Option<Marker>) -> &'static str {
    match marker {
        Some(marker) if marker.is_bullet() => "</ul>",
        Some(_) => "</ol>",
        None => "",
    }
}

fn write_paragraph(out: &mut String, paragraph: &Paragraph) {
    let format = paragraph.format;
    let (tag, class) = match format.role {
        _ if format.list.is_some() => ("li", ""),
        Role::Text => ("p", ""),
        Role::Title => ("p", r#" class="MsoTitle""#),
        Role::Subtitle => ("p", r#" class="MsoSubtitle""#),
        Role::Heading(1) => ("h1", ""),
        Role::Heading(2) => ("h2", ""),
        Role::Heading(3) => ("h3", ""),
        Role::Heading(_) => ("h4", ""),
    };
    let _ = write!(
        out,
        r#"<{tag}{class} style="{}{}">"#,
        block_style(format),
        font_style(paragraph.chars.first().map_or(paragraph.mark, |c| c.style))
    );
    if paragraph.chars.is_empty() {
        *out += "&nbsp;";
    }
    letters(out, &paragraph.chars);
    let _ = write!(out, "</{tag}>");
}

fn block_style(format: Format) -> String {
    let align = match format.align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
        Align::Justify => "justify",
    };
    let cm = |l: Length| format!("{:.3}cm", l.cm());
    let mut out = format!(
        "margin-top:{};margin-bottom:{};text-align:{align};line-height:{}%;",
        cm(format.before),
        cm(format.after),
        format.spacing
    );
    if format.list.is_none() {
        let _ = write!(
            out,
            "margin-left:{};margin-right:{};text-indent:{};",
            cm(format.left),
            cm(format.right),
            cm(format.first)
        );
    }
    if format.page_break {
        out += "page-break-before:always;";
    }
    out + &stops_style(format.stops)
}

/// Como las escribe Word.
fn stops_style(stops: Stops) -> String {
    if stops.is_empty() {
        return String::new();
    }
    let mut out = "tab-stops:".to_owned();
    for stop in stops.all() {
        out += match stop.kind {
            Kind::Left => "",
            Kind::Center => "center ",
            Kind::Right => "right ",
            Kind::Decimal => "decimal ",
        };
        out += match stop.leader {
            Leader::None => "",
            Leader::Dots => "dotted ",
            Leader::Dashes => "dashed ",
            Leader::Line => "lined ",
        };
        let _ = write!(out, "{:.3}cm ", stop.at.cm());
    }
    out.trim_end().to_owned() + ";"
}

fn font_style(style: Style) -> String {
    let family = style.family.name().replace(['\'', '"'], "");
    let text = format!(
        "font-family:'{family}';font-size:{}pt;",
        style.size.points()
    );
    escape(&text)
}

fn letter_style(style: Style) -> String {
    let on = |on: bool, yes: &'static str, no: &'static str| if on { yes } else { no };
    let mut out = format!(
        "{}font-weight:{};font-style:{};",
        font_style(style),
        on(style.bold, "bold", "normal"),
        on(style.italic, "italic", "normal"),
    );
    if let Some(color) = style.color {
        let _ = write!(out, "color:{color};");
    }
    if let Some(color) = style.highlight {
        let _ = write!(out, "background:{color};");
    }
    if style.underline || style.strike {
        let _ = write!(
            out,
            "text-decoration:{}{};",
            on(style.underline, "underline", ""),
            on(style.strike, " line-through", "")
        );
    }
    out
}

fn letters(out: &mut String, chars: &[Char]) {
    let mut previous = None;
    for run in
        chars.chunk_by(|a, b| a.style == b.style && a.picture.is_none() && b.picture.is_none())
    {
        if let Some(picture) = run[0].picture {
            let source = picture.source();
            let pixels = |l: Length| (l.cm() * 96.0 / 2.54).round();
            let _ = write!(
                out,
                r#"<img width="{}" height="{}" style="width:{:.3}cm;height:{:.3}cm" src="data:{};base64,{}">"#,
                pixels(picture.width),
                pixels(picture.height),
                picture.width.cm(),
                picture.height.cm(),
                source.mime(),
                BASE64.encode(&source.data)
            );
            previous = Some('x');
            continue;
        }
        let _ = write!(out, r#"<span style="{}">"#, letter_style(run[0].style));
        let (open, close) = match run[0].style.script {
            Script::Normal => ("", ""),
            Script::Super => ("<sup>", "</sup>"),
            Script::Sub => ("<sub>", "</sub>"),
        };
        *out += open;
        for c in run.iter().filter(|c| !is_field(c.ch)) {
            match c.ch {
                '\t' => *out += r#"<span style="mso-tab-count:1">&#9;</span>"#,
                LINE_BREAK => *out += "<br>",
                // Varios seguidos, o uno en una punta, se perderían.
                ' ' if !matches!(previous, None | Some(' ' | '\t' | LINE_BREAK)) => *out += " ",
                ' ' => *out += r#"<span style="mso-spacerun:yes">&nbsp;</span>"#,
                ch => *out += &escape(ch.encode_utf8(&mut [0; 4])),
            }
            previous = Some(c.ch);
        }
        *out += close;
        *out += "</span>";
    }
}
