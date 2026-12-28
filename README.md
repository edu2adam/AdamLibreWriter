# AdamLibreWriter

Procesador de texto escrito en Rust, inspirado en LibreOffice Writer y con la interfaz de AdamPDFreader.

## Qué hace (versión 0.1.0)

- Escribir en hojas A4, con negrita, cursiva y subrayado.
- Guardar y abrir documentos **.odt** (OpenDocument), el formato de LibreOffice Writer. También los abren Word y Google Docs.
- Guardar como **PDF**, con las mismas páginas y renglones que se ven en la pantalla. El texto se puede buscar y copiar.
- Deshacer y rehacer, copiar y pegar, varias pestañas, documentos recientes, zoom y los 35 temas de AdamPDFreader.
- Avisa antes de cerrar con cambios sin guardar, y no pisa un archivo que otro programa modificó.

Si se abre un .odt con cosas que el programa todavía no maneja (imágenes, tablas, tamaños de letra…), muestra el texto, avisa qué falta y al guardar pide otro nombre, para no arruinar el original.

### Atajos

| Tecla | Acción |
|---|---|
| Ctrl+B / Ctrl+I / Ctrl+U | Negrita / cursiva / subrayado |
| Ctrl+N / Ctrl+O | Documento nuevo / abrir |
| Ctrl+S / Ctrl+Mayús+S | Guardar / guardar como |
| Ctrl+Mayús+E | Guardar como PDF |
| Ctrl+Z / Ctrl+Y | Deshacer / rehacer |
| Ctrl+X / Ctrl+C / Ctrl+V / Ctrl+A | Cortar / copiar / pegar / seleccionar todo |
| Mayús+Entrar | Renglón nuevo en el mismo párrafo |
| Ctrl+flechas | Moverse por palabras y párrafos (con Mayús, seleccionar) |
| Ctrl+Retroceso / Ctrl+Supr | Borrar una palabra |
| Ctrl + / Ctrl − / Ctrl+rueda | Zoom |
| Ctrl+0 / Ctrl+1 | 100 % / ajustar al ancho |
| Ctrl+Tab / Ctrl+W | Pestaña siguiente / cerrar |
| F11 | Pantalla completa |

## Compilar

Hace falta [Rust](https://rustup.rs) 1.95 o posterior y, en Windows, "Desarrollo para el escritorio con C++" de Visual Studio: lo mismo que para AdamPDFreader.

En Windows, doble clic en `compilar.bat`: la opción 3 compila y abre el programa. El `.exe` queda en `dist`. En cualquier sistema también sirve `cargo run --release`, y `cargo test` para las pruebas.

## Cómo está organizado

Modelo-Vista-Controlador, igual que AdamPDFreader:

| Carpeta | Qué tiene |
|---|---|
| `src/model` | El texto y su formato (`text`), la edición (`editor`, `history`), las páginas (`layout`), los formatos de archivo (`odt`, `pdf`), los temas y las preferencias. No sabe cómo se dibuja |
| `src/view` | La barra, las pestañas, las hojas y los diálogos. Lee el modelo, nunca lo cambia, y junta órdenes |
| `src/controller` | Ejecuta esas órdenes (`command`) y las del teclado (`keyboard`) |
| `src/platform` | La ventana y los diálogos de archivos del sistema |

Para agregar una función: se suma una orden en `controller/command.rs`, se ejecuta en `App::execute` (o en `edit`, si solo cambia el texto) y se emite desde la vista o el teclado.

## Tipografía

Incluye Liberation Serif, con licencia SIL Open Font 1.1 (`assets/fuentes/LICENCIA.txt`).
