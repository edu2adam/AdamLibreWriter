//! El archivo en el disco: saber si otro lo cambió y guardarlo sin riesgos.

use super::import::Read;
use super::page::Document;
use super::{docx, odt};
use std::path::Path;
use std::time::SystemTime;

/// Los formatos en los que se puede guardar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Odt,
    Docx,
    Pdf,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Odt => "odt",
            Self::Docx => "docx",
            Self::Pdf => "pdf",
        }
    }

    /// El de un documento, por su nombre. `None` si es de una clase que se puede abrir pero no
    /// guardar: con macros, plantillas y los del Word viejo.
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension().unwrap_or_default();
        let extension = extension.to_string_lossy().to_lowercase();
        match extension.as_str() {
            "docx" => Some(Self::Docx),
            "doc" | "docm" | "dotx" | "dotm" | "ott" | "pdf" => None,
            _ => Some(Self::Odt),
        }
    }

    /// El documento como archivo de ese formato.
    pub fn write(self, document: &Document, title: &str) -> Vec<u8> {
        match self {
            Self::Docx => docx::write(document, title),
            _ => odt::write(document, title),
        }
    }
}

/// Lee un documento. El nombre puede no decir la verdad: si no es lo que parece, se prueba con
/// el otro formato.
pub fn read(path: &Path, data: &[u8]) -> Result<Read, String> {
    let name = path.extension().unwrap_or_default().to_string_lossy();
    let word = name.to_lowercase().starts_with("do");
    type Reader = fn(&[u8]) -> Result<Read, String>;
    let mut readers: [Reader; 2] = [odt::read, docx::read];
    if word {
        readers.reverse();
    }
    readers[0](data).or_else(|e| readers[1](data).map_err(|_| e))
}

/// La ruta completa como texto, para recordarla.
pub fn location(path: &Path) -> String {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    full.to_str().unwrap_or_default().to_owned()
}

pub type Stamp = (u64, SystemTime);

pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// Escribe el archivo completo aparte y recién entonces reemplaza al anterior: si algo
/// falla a mitad de camino, el original sigue intacto.
pub fn write_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    // Si es un acceso directo simbólico, se escribe en el archivo al que apunta.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let temp = path.with_file_name(name);
    let result = (|| {
        let mut file = std::fs::File::create(&temp)?;
        std::io::Write::write_all(&mut file, data)?;
        file.sync_all()?;
        drop(file);
        if let Ok(meta) = std::fs::metadata(&path) {
            std::fs::set_permissions(&temp, meta.permissions())?;
        }
        std::fs::rename(&temp, &path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}
