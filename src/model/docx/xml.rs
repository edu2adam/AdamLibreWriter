//! Un archivo XML completo en memoria. En un .docx lo que dice un elemento depende mucho de
//! los que tiene adentro, y así es más simple consultarlo.

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

/// Cuántos elementos puede haber uno adentro de otro: más que eso es un archivo dañado.
const DEPTH: usize = 400;

#[derive(Default, Debug)]
pub(super) struct Node {
    /// Con su prefijo: `w:p`.
    pub name: String,
    attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}

impl Node {
    fn new(e: &BytesStart) -> Self {
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let attributes = e.attributes().flatten().filter_map(|a| {
            let value = a.normalized_value(XmlVersion::Explicit1_0).ok()?;
            Some((text(a.key.as_ref()), value.into_owned()))
        });
        Self {
            name: text(e.name().as_ref()),
            attributes: attributes.collect(),
            ..Self::default()
        }
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        let found = self.attributes.iter().find(|(n, _)| n == name);
        found.map(|(_, value)| value.as_str())
    }

    pub fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// El `w:val` de un elemento de adentro.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.child(name)?.attribute("w:val")
    }

    /// Un elemento que se prende con solo estar, o que dice si está prendido.
    pub fn is_on(&self, name: &str) -> Option<bool> {
        let value = self.child(name)?.attribute("w:val");
        Some(!matches!(value, Some("0" | "false" | "off" | "none")))
    }

    /// El primero con ese nombre, a cualquier profundidad.
    pub fn find(&self, name: &str) -> Option<&Self> {
        let mut pending: Vec<&Self> = vec![self];
        while let Some(node) = pending.pop() {
            if node.name == name {
                return Some(node);
            }
            pending.extend(node.children.iter().rev());
        }
        None
    }
}

pub(super) fn parse(xml: &str) -> Result<Node, String> {
    let damaged = |e: quick_xml::Error| format!("El documento está dañado: {e}");
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}'));
    let mut open = vec![Node::default()];
    let close = |open: &mut Vec<Node>| {
        if let Some(node) = open.pop()
            && let Some(parent) = open.last_mut()
        {
            parent.children.push(node);
        }
    };
    loop {
        let event = reader.read_event().map_err(damaged)?;
        match event {
            Event::Start(e) => {
                if open.len() > DEPTH {
                    return Err("El documento está dañado.".into());
                }
                open.push(Node::new(&e));
            }
            Event::Empty(e) => {
                open.push(Node::new(&e));
                close(&mut open);
            }
            Event::End(_) => close(&mut open),
            Event::Text(t) => {
                let text = t.decode().map_err(|e| damaged(e.into()))?;
                if let Some(node) = open.last_mut() {
                    node.text += &text;
                }
            }
            Event::CData(t) => {
                let text = t.decode().map_err(|e| damaged(e.into()))?;
                if let Some(node) = open.last_mut() {
                    node.text += &text;
                }
            }
            Event::GeneralRef(r) => {
                let name = r.decode().map_err(|e| damaged(e.into()))?;
                let Some(node) = open.last_mut() else {
                    continue;
                };
                if let Some(c) = r.resolve_char_ref().map_err(damaged)? {
                    node.text.push(c);
                } else if let Some(text) = quick_xml::escape::resolve_predefined_entity(&name) {
                    node.text += text;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut root = open.swap_remove(0);
    let first = root.children.drain(..).next();
    first.ok_or_else(|| "El documento está dañado.".into())
}
