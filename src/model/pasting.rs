//! Lo que se pega con formato, venga como venga.

use super::odt;
use super::text::Text;
use std::collections::HashSet;

/// Lo que se va a pegar.
pub struct Pasted {
    pub text: Text,
    /// Es un pedazo de un párrafo: lo que se pega sigue con el formato del que lo recibe.
    pub inline: bool,
    /// Imágenes que están en otro lado, y no vinieron.
    pub missing: usize,
}

impl Pasted {
    /// De un documento entero, como el que deja LibreOffice con lo que se copió.
    pub fn from_odt(data: &[u8]) -> Option<Self> {
        let body = odt::read(data).ok()?.document.body;
        let mut paragraphs = body.paragraphs().to_vec();
        // Al pegar se agrega el párrafo que haga falta después de una tabla.
        if let [.., table, last] = &paragraphs[..]
            && table.format.cell.is_some()
            && last.chars.is_empty()
        {
            paragraphs.pop();
        }
        paragraphs[0].format.page_break = false;
        let text = Text::new(paragraphs);
        (!text.is_empty()).then(|| Self {
            inline: text.paragraphs().len() == 1 && text.paragraphs()[0].format.cell.is_none(),
            text,
            missing: 0,
        })
    }

    /// Si las palabras son más o menos las de ese texto. En algunos sistemas el texto común y el
    /// que tiene formato pueden ser de dos copias distintas.
    pub fn resembles(&self, plain: &str) -> bool {
        let words = |text: &str| -> HashSet<String> {
            let words = text.split(|c: char| !c.is_alphanumeric());
            let words = words.filter(|w| !w.is_empty());
            words.map(str::to_owned).collect()
        };
        let (own, plain) = (words(&self.text.to_plain()), words(plain));
        let same = own.iter().filter(|w| plain.contains(*w)).count();
        same * 2 >= own.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::editor::Editor;
    use crate::model::text::Style;

    #[test]
    fn comparar_con_el_texto() {
        let pasted = Pasted {
            text: Text::plain("uno dos\ntres", Style::default()),
            inline: false,
            missing: 0,
        };
        assert!(pasted.resembles("•\tuno dos\n1.\ttres"));
        assert!(!pasted.resembles("otra cosa"));
    }

    #[test]
    fn de_un_documento() {
        let odt = |text: Text| {
            let mut data = odt::write(&text.into(), "");
            // El portapapeles de Windows puede agregar ceros al final.
            data.extend([0; 7]);
            Pasted::from_odt(&data)
        };
        let one = odt(Text::plain("un pedazo", Style::default())).unwrap();
        assert!(one.inline);
        let several = odt(Text::plain("uno\ndos", Style::default())).unwrap();
        assert_eq!(
            (several.inline, several.text.to_plain().as_str()),
            (false, "uno\ndos")
        );
        assert!(odt(Text::default()).is_none());
        assert!(Pasted::from_odt(b"PK otra cosa").is_none());
        let mut e = Editor::new(Text::default());
        e.insert_table(1, 2);
        e.insert("a");
        let table = odt(e.text().clone()).unwrap();
        assert!(
            table
                .text
                .paragraphs()
                .iter()
                .all(|p| p.format.cell.is_some())
        );
    }
}
