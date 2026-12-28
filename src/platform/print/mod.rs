//! Imprimir. Cada sistema lo hace a su manera, y ofrece lo mismo:
//!
//! - `printers`: las impresoras que hay. Puede tardar.
//! - `prepare`: junta lo que hay que mandar. Necesita el documento.
//! - `send`: lo manda. Puede tardar, y se puede llamar desde otro hilo.
//! - `Setup`: las opciones propias de una impresora, si el sistema las tiene.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{HAS_SETUP, Setup, Work, ask_setup, prepare, printers, send};

#[cfg(not(windows))]
mod cups;
#[cfg(not(windows))]
pub use cups::{HAS_SETUP, Setup, Work, ask_setup, prepare, printers, send};

/// Cómo terminó.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Sent,
    /// Se arrepintió, por ejemplo al preguntarle dónde guardar.
    Cancelled,
}
