use super::*;
use crate::model::color::Color;
use crate::model::fonts::Family;
use crate::model::format::{Align, Format, Length};
use crate::model::import::tests::documents;
use crate::model::list::{Bullet, Digits, List, Marker, Start};
use crate::model::pasting::Pasted;
use crate::model::role::Role;
use crate::model::stops::{Kind, Leader, Stop, Stops};
use crate::model::text::{Char, Paragraph, Script, Size, Style, Text};

fn paste(html: &str) -> Pasted {
    read(html, Style::default(), Length::from_cm(17.0)).expect("tiene texto")
}

fn plain(html: &str) -> String {
    paste(html).text.to_plain()
}

fn lines(paragraphs: &[Paragraph]) -> Vec<String> {
    let line = |p: &Paragraph| p.chars.iter().map(|c| c.ch).collect();
    paragraphs.iter().map(line).collect()
}

fn near(a: Length, cm: f32) {
    assert!((a.cm() - cm).abs() < 0.02, "{a:?} {cm}");
}

/// Lo que copia este programa, lo pega igual.
#[test]
fn ida_y_vuelta() {
    for (i, document) in documents().into_iter().enumerate() {
        let mut expected = document.body.clone();
        if expected.is_empty() {
            continue;
        }
        expected.edit(|_, p| {
            // Una tabla no lleva consigo el salto de hoja.
            p.format.page_break &= p.format.cell.is_none();
            if let Some(list) = &mut p.format.list {
                // Lo que se corrió a mano en una lista no va, y «1)» queda como «1.».
                (p.format.left, p.format.first) = (Length::ZERO, Length::ZERO);
                p.format.role = Role::Text;
                if list.start == Start::Continue {
                    list.start = Start::Auto;
                }
                list.marker = match list.marker {
                    Marker::Number { digits, .. } => Marker::Number {
                        digits,
                        paren: false,
                    },
                    Marker::Outline => Marker::NUMBERS[0],
                    marker => marker,
                };
            }
        });
        let mut found = paste(&write(&document.body)).text;
        let last = expected.paragraphs().len() - 1;
        let table_ends = |t: &Text| t.paragraphs()[last - 1].format.cell.is_some();
        if last > 0 && table_ends(&expected) {
            let mut all = found.paragraphs().to_vec();
            all.resize(last + 1, expected.paragraphs()[last].clone());
            found = Text::new(all);
        }
        // El espacio del final de un párrafo no se conserva.
        expected.edit(|_, p| {
            p.chars.pop_if(|c| c.ch == ' ');
        });
        // Ni el tamaño de letra de una imagen, que no se ve.
        let plain = |_, p: &mut Paragraph| {
            let pictures = p.chars.iter_mut().filter(|c| c.picture.is_some());
            pictures.for_each(|c| c.style = Style::default());
        };
        expected.edit(plain);
        found.edit(plain);
        assert_eq!(found.paragraphs().len(), expected.paragraphs().len(), "{i}");
        for (a, b) in found.paragraphs().iter().zip(expected.paragraphs()) {
            assert_eq!(a.chars, b.chars, "{i}");
            let same = |a: Format, b: Format| {
                let cell = a.cell.zip(b.cell);
                if let Some((a, b)) = cell {
                    assert_eq!((a.row, a.column, a.borders), (b.row, b.column, b.borders));
                    assert!(a.share.abs_diff(b.share) <= 2, "{a:?} {b:?}");
                }
                assert_eq!(a.cell.is_some(), b.cell.is_some());
                Format { cell: b.cell, ..a }
            };
            let mut own = same(a.format, b.format);
            if let (Some(a), Some(b)) = (&mut own.list, b.format.list) {
                a.start = b.start;
            }
            // El primero no tiene de qué separarse.
            assert_eq!(own, b.format, "{i}");
        }
    }
}

#[test]
fn un_pedazo_y_un_párrafo() {
    let pasted = paste("<meta charset='utf-8'><span style='color:#f00'>uno <b>dos</b></span>");
    assert!(pasted.inline);
    let chars = &pasted.text.paragraphs()[0].chars;
    assert_eq!(chars.len(), 7);
    assert_eq!(chars[0].style.color, Some(Color([255, 0, 0])));
    assert!(!chars[3].style.bold && chars[4].style.bold);
    // Los espacios de las puntas también se copiaron.
    let text = Text::plain(" uno  dos ", Style::default());
    assert_eq!(paste(&write(&text)).text, text);
    assert_eq!(
        plain("<html><body>\n<!--StartFragment--> y<b> x </b><!--EndFragment-->\n</body></html>"),
        " y x "
    );
    // Lo que no dice cómo es queda como lo de alrededor.
    let base = Style {
        size: Size::from_points(20.0),
        family: Family::new("Arial"),
        bold: true,
        ..Style::default()
    };
    let pasted = read("<p>x</p>", base, Length::from_cm(17.0)).unwrap();
    assert!(!pasted.inline);
    let style = pasted.text.paragraphs()[0].chars[0].style;
    assert_eq!(
        (style.size, style.family, style.bold),
        (base.size, base.family, false)
    );
    for empty in [
        "",
        "hola",
        "<p> </p>",
        "<p><br></p>",
        "<style>p{}</style>",
        "<img src='http://x/a.png'>",
    ] {
        assert!(
            read(empty, base, Length::from_cm(17.0)).is_none(),
            "{empty}"
        );
    }
}

#[test]
fn espacios_y_renglones() {
    for (html, text) in [
        (
            "<p>uno\n  dos <b> tres</b> </p>\n<p>\ncuatro</p>",
            "uno dos tres\ncuatro",
        ),
        (
            "<div>a<br>b<br></div><div><br></div><div>c</div>",
            "a\nb\n\nc",
        ),
        ("<p>a</p><p></p><p>&nbsp;</p><p>b</p>", "a\n\nb"),
        (
            "<p>a&nbsp;b &amp; &lt;c&gt; &ntilde;&aacute;</p>",
            "a b & <c> ñá",
        ),
        ("<pre>  a\n    b</pre>", "  a\n    b"),
        ("<span style='white-space:pre'>a\tb  c</span>", "a\tb  c"),
        ("<p>a</p>suelto<p>b</p>", "a\nsuelto\nb"),
        (
            "<p>a<script>x</script><span style='display:none'>y</span></p>",
            "a",
        ),
        ("<ul><li>a<li>b</ul>c", "a\nb\nc"),
        (
            "<b style='font-weight:normal'><p>a</p><br><p>b</p></b><br class=Apple-interchange-newline>",
            "a\n\nb",
        ),
        // Mal cerrado.
        ("<p>a<b>b<p>c</b>d", "ab\ncd"),
    ] {
        assert_eq!(plain(html), text, "{html}");
    }
}

/// Lo que deja Word: los estilos van en la cabecera y las listas, dibujadas a mano.
#[test]
fn de_word() {
    let html = r#"Version:1.0
StartHTML:0000000105
<html xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:w="urn:schemas-microsoft-com:office:word">
<head><meta name=Generator content="Microsoft Word 15">
<!--[if gte mso 9]><xml><w:WordDocument></w:WordDocument></xml><![endif]-->
<style><!-- /* Font Definitions */
@font-face {font-family:Calibri; panose-1:2 15 5 2 2 2 4 3 2 4;}
/* Style Definitions */
p.MsoNormal, li.MsoNormal, div.MsoNormal
	{mso-style-unhide:no; margin-top:0cm; margin-right:0cm; margin-bottom:8.0pt; margin-left:0cm; line-height:107%; font-size:11.0pt; font-family:"Calibri",sans-serif;}
h1 {margin-top:12.0pt; margin-bottom:0cm; font-size:16.0pt; font-family:"Calibri Light",sans-serif; color:#2F5496; font-weight:normal;}
p.MsoListParagraph {margin-top:0cm; margin-bottom:8.0pt; margin-left:36.0pt; font-size:11.0pt; font-family:"Calibri",sans-serif;}
@list l0 {mso-list-id:1; mso-list-type:hybrid;}
@list l0:level1 {mso-level-number-format:roman-lower; mso-level-text:"%1\)";}
@list l1:level1 {mso-level-number-format:bullet; mso-level-text:;}
--></style></head>
<body lang=ES-AR><!--StartFragment-->
<h1>Informe<o:p></o:p></h1>
<p class=MsoNormal style='text-align:justify;tab-stops:center 212.6pt right dotted 425.2pt'>Texto <b
style='mso-bidi-font-weight:normal'>en negrita</b>, <span style='background:yellow;mso-highlight:yellow'>marcado</span>
y <s>tachado</s><span style='mso-tab-count:1'>&nbsp;&nbsp;&nbsp; </span>H<sub>2</sub>O<o:p></o:p></p>
<p class=MsoListParagraph style='text-indent:-18.0pt;mso-list:l0 level1 lfo1'><![if !supportLists]><span
style='mso-list:Ignore'>i)<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp;&nbsp; </span></span><![endif]>Primero<o:p></o:p></p>
<p class=MsoListParagraph style='text-indent:-18.0pt;mso-list:l0 level1 lfo1'><![if !supportLists]><span
style='mso-list:Ignore'>ii)<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp; </span></span><![endif]>Segundo<o:p></o:p></p>
<p class=MsoListParagraph style='margin-left:72.0pt;text-indent:-18.0pt;mso-list:l1 level2 lfo2'><![if !supportLists]><span
style='font-family:"Courier New"'><span style='mso-list:Ignore'>o<span style='font:7.0pt "Times New Roman"'>&nbsp; </span></span></span><![endif]>Viñeta</p>
<p class=MsoNormal><o:p>&nbsp;</o:p></p>
<table class=MsoTableGrid border=1 cellspacing=0 cellpadding=0 style='border-collapse:collapse;border:none'>
 <tr><td width=189 valign=top style='width:5.0cm;border:solid windowtext 1.0pt'><p class=MsoNormal style='margin-bottom:0cm'>A</p></td>
 <td width=189 valign=top style='width:10.0cm;border:solid windowtext 1.0pt'><p class=MsoNormal align=right style='text-align:right'>B</p><p class=MsoNormal>C</p></td></tr>
</table>
<!--EndFragment--></body></html>"#;
    let pasted = paste(html);
    let all = pasted.text.paragraphs();
    assert_eq!(
        lines(all),
        [
            "Informe",
            "Texto en negrita, marcado y tachado\tH2O",
            "Primero",
            "Segundo",
            "Viñeta",
            "",
            "A",
            "B",
            "C",
        ]
    );
    assert_eq!(all[0].format.role, Role::Heading(1));
    let title = all[0].chars[0].style;
    assert!(!title.bold);
    assert_eq!(title.color, Some(Color([0x2f, 0x54, 0x96])));
    assert_eq!(title.size.points(), 16.0);
    let text = &all[1];
    assert_eq!(text.format.align, Align::Justify);
    assert_eq!(text.format.spacing, 107);
    near(text.format.after, 0.282);
    let at = |pt: f32| Length::from_cm(pt * 2.54 / 72.0);
    let stops = [
        Stop::new(at(212.6), Kind::Center),
        Stop {
            leader: Leader::Dots,
            ..Stop::new(at(425.2), Kind::Right)
        },
    ];
    assert_eq!(text.format.stops, Stops::new(stops));
    let style = |i: usize| text.chars[i].style;
    assert_eq!(style(0).family.name(), "Calibri");
    assert_eq!(style(0).size.points(), 11.0);
    assert!(style(6).bold && !style(16).bold);
    assert_eq!(style(18).highlight, Some(Color([255, 255, 0])));
    assert!(style(30).strike);
    assert_eq!(style(37).script, Script::Sub);
    let list = |i: usize| all[i].format.list.expect("está en una lista");
    let roman = Marker::Number {
        digits: Digits::LowerRoman,
        paren: true,
    };
    // La numeración sale sola: no hace falta fijarla.
    assert_eq!(list(2), List::new(roman));
    assert_eq!(list(3), List::new(roman));
    assert_eq!(list(4).marker, Marker::Bullet(Bullet::Circle));
    assert_eq!(list(4).level, 1);
    assert_eq!(
        (all[2].format.left, all[2].format.first),
        (Length::ZERO, Length::ZERO)
    );
    let cell = |i: usize| all[i].format.cell.expect("está en una tabla");
    assert!(cell(6).borders);
    assert_eq!((cell(8).column, cell(8).columns), (1, 2));
    assert_eq!(cell(6).share, 2941);
    assert_eq!(all[7].format.align, Align::Right);
}

#[test]
fn de_una_página_web() {
    let html = r#"<html><body><!--StartFragment--><h2 style="color: rgb(32, 33, 34); font-family: Georgia, serif; font-weight: 400">Título</h2>
<p style="margin: 0.5em 0px; color: rgb(0, 0, 0); font-family: 'No existe', Arial, sans-serif; font-size: 16px; background-color: rgb(255, 255, 255)">Un <a href="/x" style="text-decoration: none; color: rgb(51, 102, 204)">enlace</a><sup style="font-size: 12px">1</sup> y <span style="background-color: rgb(255, 255, 0)">esto</span>.</p>
<ol start="3" style="list-style: lower-alpha"><li>c<ul><li>adentro</li></ul></li><li><p>d</p><p>más</p></li></ol>
<blockquote>cita</blockquote><p style="color:#fff">claro</p><img src="https://ejemplo.com/a.png" alt="foto"><!--EndFragment--></body></html>"#;
    let pasted = paste(html);
    assert_eq!(pasted.missing, 1);
    let all = pasted.text.paragraphs();
    assert_eq!(
        lines(all),
        [
            "Título",
            "Un enlace1 y esto.",
            "c",
            "adentro",
            "d",
            "más",
            "cita",
            "claro"
        ]
    );
    assert_eq!(all[0].format.role, Role::Heading(2));
    let style = |i: usize| all[1].chars[i].style;
    // La primera que esté.
    assert_eq!(style(0).family.name(), "Arial");
    assert_eq!((style(0).size.points(), style(0).color), (12.0, None));
    assert_eq!(style(0).highlight, None);
    assert_eq!(style(3).color, Some(Color([51, 102, 204])));
    assert_eq!(
        (style(9).script, style(9).size.points()),
        (Script::Super, 12.0)
    );
    assert_eq!(style(13).highlight, Some(Color([255, 255, 0])));
    let list = |i: usize| all[i].format.list;
    let letters = Marker::Number {
        digits: Digits::Lower,
        paren: false,
    };
    let first = List {
        start: Start::At(3),
        ..List::new(letters)
    };
    assert_eq!(list(2), Some(first));
    assert_eq!(
        list(3).map(|l| (l.level, l.marker)),
        Some((1, Marker::Bullet(Bullet::Circle)))
    );
    assert_eq!(list(4), Some(List::new(letters)));
    assert_eq!(list(5), None);
    assert_eq!(all[5].format.left, first.left());
    near(all[6].format.left, 1.0);
    // En una hoja blanca no se vería.
    assert_eq!(all[7].chars[0].style.color, None);
}

#[test]
fn de_libreoffice_y_de_google() {
    let html = "<html><head><meta name=\"generator\" content=\"LibreOffice 24.2\"/><style>p { line-height: 115%; margin-bottom: 0.1in }</style></head><body><p style=\"line-height: 100%\">\n\t\tuno\tdos\ntres</p><p class=\"title\">T</p></body></html>";
    let pasted = paste(html);
    let all = pasted.text.paragraphs();
    assert_eq!(lines(all), ["uno\tdos tres", "T"]);
    assert_eq!(all[0].format.spacing, 100);
    near(all[0].format.after, 0.254);
    assert_eq!(all[1].format.role, Role::Title);

    let html = r#"<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><p dir="ltr" style="line-height:1.38;margin-top:0pt;margin-bottom:10pt;"><span style="font-size:11pt;font-family:Arial,sans-serif;color:#000000;background-color:transparent;font-weight:700;text-decoration:none;vertical-align:baseline;white-space:pre-wrap;">Uno  dos</span></p><ul style="margin-top:0;"><li dir="ltr" style="list-style-type:disc;"><p dir="ltr" role="presentation"><span>a</span></p></li></ul></b>"#;
    let pasted = paste(html);
    let all = pasted.text.paragraphs();
    assert_eq!(lines(all), ["Uno  dos", "a"]);
    assert_eq!(all[0].format.spacing, 115);
    let style = all[0].chars[0].style;
    assert!(style.bold && !all[1].chars[0].style.bold);
    assert_eq!((style.family.name(), style.size.points()), ("Arial", 11.0));
    assert_eq!(all[1].format.list, Some(List::new(Marker::BULLETS[0])));
}

#[test]
fn tablas() {
    // Una planilla, con celdas unidas y sin algunas.
    let html = r#"<html xmlns:x="urn:schemas-microsoft-com:office:excel"><style>.xl65 {border:.5pt solid windowtext; font-weight:700;}</style><body><table width=300>
<!--StartFragment--><col width=100 span=2><col width=200>
<tr><td class=xl65 colspan=2>Total</td><td rowspan=2 align=right>9</td></tr><tr><td>a</td></tr><!--EndFragment--></table></body></html>"#;
    let pasted = paste(html);
    let all = pasted.text.paragraphs();
    assert_eq!(lines(all), ["Total", "", "9", "a", "", ""]);
    let cells: Vec<_> = all.iter().filter_map(|p| p.format.cell).collect();
    let places: Vec<_> = cells.iter().map(|c| (c.row, c.column)).collect();
    assert_eq!(places, [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2)]);
    assert!(cells[0].borders);
    assert!(cells[2].share.abs_diff(2 * cells[0].share) <= 1);
    assert!(all[0].chars[0].style.bold);
    assert_eq!(all[2].format.align, Align::Right);
    // Una adentro de otra, y una que solo acomoda.
    assert_eq!(
        plain("<table><tr><td><p>a</p><p>b</p></td></tr></table>"),
        "a\nb"
    );
    let nested =
        "<table><tr><td>a<table><tr><td>b</td><td>c</td></tr></table></td><td>d</td></tr></table>";
    let pasted = paste(nested);
    let columns: Vec<_> = pasted
        .text
        .paragraphs()
        .iter()
        .map(|p| p.format.cell.unwrap().column)
        .collect();
    assert_eq!(columns, [0, 0, 0, 1]);
}

#[test]
fn imágenes() {
    use crate::model::picture::tests::sample;
    let picture = sample(40, 20);
    let sized = picture.sized(Length::from_cm(4.0), Length::from_cm(2.0));
    let text = Text::new(vec![Paragraph::new(
        vec![Char::picture(sized, Style::default())],
        Style::default(),
    )]);
    let pasted = paste(&write(&text));
    let found = pasted.text.paragraphs()[0].chars[0]
        .picture
        .expect("es una imagen");
    assert_eq!(found.id(), picture.id());
    near(found.width, 4.0);
    // Las de Word quedan en la carpeta temporal; de ninguna otra se lee.
    let path = std::env::temp_dir().join("alw prueba ñ.png");
    std::fs::write(&path, &picture.source().data).unwrap();
    let address = path
        .to_string_lossy()
        .replace('\\', "/")
        .replace(' ', "%20");
    let address = format!("file:///{}", address.trim_start_matches('/'));
    let pasted = paste(&format!("<p>x<img src=\"{address}\" width=96></p>"));
    std::fs::remove_file(path).unwrap();
    let found = pasted.text.paragraphs()[0].chars[1]
        .picture
        .expect("es una imagen");
    near(found.width, 2.54);
    near(found.height, 1.27);
    let icon = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icono.png");
    let pasted = paste(&format!("<p>x<img src=\"file://{icon}\"></p>"));
    assert_eq!(pasted.missing, 1);
}

/// Una página rota no tiene que colgar ni cerrar el programa.
#[test]
fn páginas_rotas() {
    let deep = "<div>".repeat(20_000) + "x";
    let _ = read(&deep, Style::default(), Length::from_cm(17.0));
    let spans = "<table><tr>".to_owned() + &"<td colspan=9999 rowspan=9999>a".repeat(50);
    let _ = read(&spans, Style::default(), Length::from_cm(17.0));
    let _ = read(
        "<p style='font-size:1e30px;margin:-1e30em;line-height:-5%'>x",
        Style::default(),
        Length::from_cm(17.0),
    );
    let _ = read(
        "<ol start=70000><li value=-3>x",
        Style::default(),
        Length::from_cm(17.0),
    );
}
