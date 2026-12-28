//! Colores del texto y del resaltado.

/// Rojo, verde y azul.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Color(pub [u8; 3]);

impl Color {
    pub const BLACK: Self = Self([0; 3]);

    /// Como se escribe en los archivos: «#c00000».
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.trim().strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(hex, 16).ok()?;
        Some(Self([(n >> 16) as u8, (n >> 8) as u8, n as u8]))
    }
}

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let color = Color([192, 0, 10]);
        assert_eq!(color.to_string(), "#c0000a");
        assert_eq!(Color::parse("#C0000A"), Some(color));
        for wrong in ["", "#", "#fff", "red", "#gggggg", "c0000a", "#+1+2+3"] {
            assert_eq!(Color::parse(wrong), None, "{wrong}");
        }
    }
}
