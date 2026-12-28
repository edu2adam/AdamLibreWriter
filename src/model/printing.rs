//! Qué se va a imprimir: en qué impresora, qué hojas y cuántas copias.

#[derive(Clone, PartialEq, Debug)]
pub struct Printer {
    /// Con el que la conoce el sistema.
    pub name: String,
    pub default: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Which {
    #[default]
    All,
    /// La que se está viendo.
    Current,
    /// Las que dice el texto.
    Some,
}

/// De qué lados del papel.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Sides {
    #[default]
    One,
    /// Como un libro.
    LongEdge,
    /// Como un anotador, que se da vuelta hacia arriba.
    ShortEdge,
}

pub const MAX_COPIES: u32 = 999;

/// Lo que se elige en el diálogo.
#[derive(Clone, PartialEq, Debug)]
pub struct Order {
    pub printer: Option<String>,
    pub which: Which,
    /// Por ejemplo «1-3, 5».
    pub pages: String,
    pub copies: u32,
    pub sides: Sides,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            printer: None,
            which: Which::default(),
            pages: String::new(),
            copies: 1,
            sides: Sides::default(),
        }
    }
}

/// El diálogo de imprimir, abierto.
pub struct Printing {
    pub order: Order,
    /// Las que hay, o por qué no se sabe. `None` mientras se las busca.
    pub printers: Option<Result<Vec<Printer>, String>>,
    /// Hoja a la vista, desde 0, y cuántas hay.
    pub current: usize,
    pub count: usize,
    /// Cada impresora tiene un diálogo con opciones propias.
    pub has_setup: bool,
}

impl Printing {
    /// Las hojas elegidas, desde 0 y en orden, o qué está mal escrito.
    pub fn pages(&self) -> Result<Vec<usize>, String> {
        match self.order.which {
            Which::All => Ok((0..self.count).collect()),
            Which::Current => Ok(vec![self.current.min(self.count - 1)]),
            Which::Some => parse(&self.order.pages, self.count),
        }
    }

    /// Con las impresoras ya encontradas, elige una si hace falta.
    pub fn set_printers(&mut self, printers: Result<Vec<Printer>, String>) {
        if let Ok(list) = &printers {
            let known = list
                .iter()
                .any(|p| Some(&p.name) == self.order.printer.as_ref());
            if !known {
                let default = list.iter().find(|p| p.default).or(list.first());
                self.order.printer = default.map(|p| p.name.clone());
            }
        }
        self.printers = Some(printers);
    }
}

/// Entiende «1-3, 5» y «4-», que es de ahí hasta el final.
fn parse(text: &str, count: usize) -> Result<Vec<usize>, String> {
    let mut result = Vec::new();
    for part in text.split([',', ';', ' ']).filter(|p| !p.is_empty()) {
        let wrong = || format!("No se entiende «{part}». Escribí, por ejemplo, 1-3, 5");
        let number = |t: &str| t.trim().parse::<usize>().map_err(|_| wrong());
        let (from, to) = match part.split_once(['-', '–']) {
            Some((from, "")) => (number(from)?, count),
            Some(("", to)) => (1, number(to)?),
            Some((from, to)) => (number(from)?, number(to)?),
            None => (number(part)?, number(part)?),
        };
        if from == 0 || from > to {
            return Err(wrong());
        }
        if to > count {
            return Err(match count {
                1 => "El documento tiene una sola hoja".into(),
                _ => format!("El documento tiene {count} hojas"),
            });
        }
        result.extend(from - 1..to);
    }
    if result.is_empty() {
        return Err("Escribí qué hojas, por ejemplo 1-3, 5".into());
    }
    result.sort_unstable();
    result.dedup();
    Ok(result)
}

/// Junta las hojas seguidas: «1-3,5».
pub fn ranges(pages: &[usize]) -> String {
    let runs = pages.chunk_by(|a, b| a + 1 == *b);
    let texts: Vec<String> = runs
        .map(|run| match run {
            [one] => (one + 1).to_string(),
            [first, .., last] => format!("{}-{}", first + 1, last + 1),
            [] => String::new(),
        })
        .collect();
    texts.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hojas() {
        for (text, expected) in [
            ("1-3, 5", Some("1-3,5")),
            ("5 1", Some("1,5")),
            ("8-", Some("8-10")),
            ("-2;2", Some("1-2")),
            ("3-3,4", Some("3-4")),
            ("", None),
            ("0", None),
            ("4-2", None),
            ("11", None),
            ("a", None),
            ("1-2-3", None),
        ] {
            let pages = parse(text, 10).ok();
            assert_eq!(pages.map(|p| ranges(&p)).as_deref(), expected, "{text:?}");
        }
    }

    #[test]
    fn elegir_impresora() {
        let printer = |name: &str, default| Printer {
            name: name.into(),
            default,
        };
        let mut printing = Printing {
            order: Order::default(),
            printers: None,
            current: 7,
            count: 3,
            has_setup: false,
        };
        let list = vec![printer("a", false), printer("b", true)];
        printing.set_printers(Ok(list.clone()));
        assert_eq!(printing.order.printer.as_deref(), Some("b"));
        printing.order.printer = Some("a".into());
        printing.set_printers(Ok(list));
        assert_eq!(printing.order.printer.as_deref(), Some("a"));
        printing.order.which = Which::Current;
        assert_eq!(printing.pages(), Ok(vec![2]));
    }
}
