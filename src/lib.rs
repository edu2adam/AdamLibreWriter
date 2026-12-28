//! AdamLibreWriter: procesador de texto.
//!
//! El programa está organizado como Modelo-Vista-Controlador:
//!
//! - [`model`]: el texto con su formato, las páginas, y cómo se guarda (.odt y PDF).
//! - [`view`]: lo que se ve. Lee el modelo, nunca lo cambia, y junta órdenes.
//! - [`controller`]: ejecuta esas órdenes y las del teclado.
//! - [`platform`]: la ventana y los diálogos de archivos del sistema.

pub mod controller;
pub mod model;
pub mod platform;
pub mod view;

pub const APP_NAME: &str = "AdamLibreWriter";
