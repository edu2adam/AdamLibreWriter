# AdamLibreWriter

Procesador de texto escrito en Rust, inspirado en LibreOffice Writer y con la interfaz de AdamPDFreader.

## Qué hace (versión 0.2.1)

- Escribir en hojas A4, con negrita, cursiva y subrayado.
- Tipo de letra: todas las tipografías instaladas, con búsqueda por nombre. Si a una le falta la negrita o la cursiva, se imita.
- Tamaño de letra de 2 a 400 puntos, también con decimales: se elige de la lista, se escribe o se cambia de a un paso.
- Guardar y abrir documentos **.odt** (OpenDocument), el formato de LibreOffice Writer. También los abren Word y Google Docs.
- Guardar como **PDF**, con las mismas páginas y renglones que se ven en la pantalla. El texto se puede buscar y copiar.
- Deshacer y rehacer, copiar y pegar, varias pestañas, documentos recientes, zoom y los 35 temas de AdamPDFreader.
- Avisa antes de cerrar con cambios sin guardar, y no pisa un archivo que otro programa modificó.

Si un documento usa una tipografía que no está instalada, se muestra con la más parecida (Arial por Liberation Sans, por ejemplo) y se conserva el nombre al guardar.

Si se abre un .odt con cosas que el programa todavía no maneja (imágenes, tablas, colores…), muestra el texto, avisa qué falta y al guardar pide otro nombre, para no arruinar el original.

### Atajos

| Tecla | Acción |
|---|---|
| Ctrl+B / Ctrl+I / Ctrl+U | Negrita / cursiva / subrayado |
| Ctrl+Mayús+. / Ctrl+Mayús+, | Agrandar / achicar la letra |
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

### Con GitHub

En cada push, `.github/workflows/compilar.yml` prueba y compila el programa para Windows, Windows ARM, Linux y Mac. Los archivos se descargan desde la pestaña *Actions* → ejecución → *Artifacts*.

Para publicar una versión se sube su etiqueta, con el mismo número que `Cargo.toml`:

```
git tag v0.2.1
git push origin v0.2.1
```

GitHub espera a que termine la compilación de ese commit y crea el *Release* con los programas. Si algo falla, no publica nada. La versión de Mac es la excepción: si falla, se publican las demás.

En Mac la aplicación no lleva firma de Apple: la primera vez hay que autorizarla en *Ajustes del Sistema → Privacidad y seguridad*.

## Cómo está organizado

Modelo-Vista-Controlador, igual que AdamPDFreader:

| Carpeta | Qué tiene |
|---|---|
| `src/model` | El texto y su formato (`text`), la edición (`editor`, `history`), las páginas (`layout`), las tipografías (`fonts`), los formatos de archivo (`odt`, `pdf`), los temas y las preferencias. No sabe cómo se dibuja |
| `src/view` | La barra, las pestañas, las hojas y los diálogos. Lee el modelo, nunca lo cambia, y junta órdenes |
| `src/controller` | Ejecuta esas órdenes (`command`) y las del teclado (`keyboard`) |
| `src/platform` | La ventana y los diálogos de archivos del sistema |

Para agregar una función: se suma una orden en `controller/command.rs`, se ejecuta en `App::execute` (o en `edit`, si solo cambia el texto) y se emite desde la vista o el teclado.

## Tipografía

Los documentos nuevos usan Liberation Serif, que va incluida en el programa, con licencia SIL Open Font 1.1 (`assets/fuentes/LICENCIA.txt`).
