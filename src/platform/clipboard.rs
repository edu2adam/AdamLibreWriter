//! El portapapeles con formato. El texto común lo maneja la ventana.

/// Mientras exista, lo copiado sigue disponible para los demás programas.
#[derive(Default)]
pub struct Clipboard {
    system: Option<arboard::Clipboard>,
}

impl Clipboard {
    pub fn connect() -> Self {
        let system = arboard::Clipboard::new();
        if let Err(e) = &system {
            log::warn!("sin portapapeles con formato: {e}");
        }
        Self {
            system: system.ok(),
        }
    }

    /// Lo que copió otro programa, como HTML.
    #[cfg(windows)]
    pub fn html(&mut self) -> Option<String> {
        self.system.as_ref()?;
        // Entero, y no solo el pedazo copiado: Word pone los estilos en la cabecera.
        let data = read_format("HTML Format")?;
        Some(String::from_utf8_lossy(&data).into_owned())
    }

    /// Lo que copió LibreOffice, como un documento .odt: trae todo, también las imágenes.
    #[cfg(windows)]
    pub fn odt(&mut self) -> Option<Vec<u8>> {
        self.system.as_ref()?;
        read_format("Star Embed Source (XML)")
    }

    #[cfg(not(windows))]
    pub fn odt(&mut self) -> Option<Vec<u8>> {
        None
    }

    #[cfg(not(windows))]
    pub fn html(&mut self) -> Option<String> {
        self.system.as_mut()?.get().html().ok()
    }

    /// Copia un texto con y sin formato. `false` si no se pudo: queda para la ventana.
    pub fn set(&mut self, plain: &str, html: impl FnOnce() -> String) -> bool {
        // En Wayland solo puede copiar el dueño de la ventana.
        let wayland = cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some();
        let Some(system) = self.system.as_mut().filter(|_| !wayland) else {
            return false;
        };
        let plain = if cfg!(windows) {
            plain.replace('\n', "\r\n")
        } else {
            plain.to_owned()
        };
        let result = system.set_html(html(), Some(plain));
        if let Err(e) = &result {
            log::warn!("no se pudo copiar con formato: {e}");
        }
        result.is_ok()
    }
}

#[cfg(windows)]
fn read_format(name: &str) -> Option<Vec<u8>> {
    let _open = clipboard_win::Clipboard::new_attempts(10).ok()?;
    let format = clipboard_win::register_format(name)?;
    let mut data = Vec::new();
    clipboard_win::raw::get_vec(format.get(), &mut data).ok()?;
    Some(data)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use clipboard_win::raw;

    /// Lo copiado se lee entero, con la cabecera, y se borra lo de la vez anterior.
    #[test]
    fn copiar_y_leer() {
        let mut clipboard = Clipboard::connect();
        let put = |name: &str, data: &[u8]| {
            let _open = clipboard_win::Clipboard::new_attempts(10).unwrap();
            let format = clipboard_win::register_format(name).unwrap();
            raw::set(format.get(), data).unwrap();
        };
        put(
            "HTML Format",
            "Version:1.0\r\nStartHTML:0\r\n<html><style>p{}</style>ñ".as_bytes(),
        );
        let html = clipboard.html().unwrap();
        assert!(html.contains("<style>p{}</style>ñ"), "{html}");
        assert!(clipboard.odt().is_none());
        put("Star Embed Source (XML)", b"PK1234");
        assert!(clipboard.odt().unwrap().starts_with(b"PK1234"));
        assert!(clipboard.html().is_none());
        assert!(clipboard.set("a\nñ", || "<p>a</p><p>ñ</p>".into()));
        assert!(clipboard.html().unwrap().contains("<p>a</p><p>ñ</p>"));
        assert!(clipboard.odt().is_none());
        let mut text = arboard::Clipboard::new().unwrap();
        assert_eq!(text.get_text().unwrap(), "a\r\nñ");
    }
}
