// En Windows, la versión release no abre una consola detrás de la ventana.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    adam_libre_writer::platform::run_desktop()
}
