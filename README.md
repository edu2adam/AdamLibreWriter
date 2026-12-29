# AdamLibreWriter

Procesador de texto escrito en Rust, inspirado en LibreOffice Writer y con la interfaz de AdamPDFreader.

## Qué hace (versión 0.3.1)

- Escribir con negrita, cursiva, subrayado, tachado, superíndice y subíndice.
- Color de letra y resaltado: de una paleta o uno propio. El botón vuelve a aplicar el último elegido.
- Párrafos alineados a la izquierda, al centro, a la derecha o justificados, con interlineado, espacio antes y después, y sangrías (izquierda, derecha y del primer renglón).
- Listas con viñetas y numeradas, de hasta nueve niveles: 1. 1) a) A. I. y 1.1. Se puede seguir la numeración después de otro párrafo o empezar en cualquier número.
- Estilos: texto normal, título principal, subtítulo y cuatro niveles de títulos, los mismos de LibreOffice. Borrar el formato vuelve al aspecto de cada estilo.
- Hoja A4, Carta, Oficio, A3, A5, B5 o de cualquier medida, vertical u horizontal, con los márgenes que se elijan.
- Encabezado y pie, que se escriben en su lugar, con número de página y total. La primera hoja puede ir sin ellos. Salto de página.
- Imágenes PNG, JPG, GIF, BMP y WebP: desde el menú Insertar, arrastrando el archivo a la ventana o con Ctrl+V. El tamaño se cambia arrastrando sus bordes o escribiendo las medidas.
- Tablas: se eligen las filas y columnas en una grilla, y después se agregan o se quitan. El ancho de cada columna se cambia arrastrando su borde. Con o sin bordes.
- Buscar y reemplazar, distinguiendo o no mayúsculas y acentos, o solo palabras completas.
- Corrector ortográfico en español (Argentina, España y México), inglés, portugués y francés. El idioma se elige para cada documento y se guarda con él. Marca las palabras mal escritas y sugiere otras.
- Tipo de letra: todas las tipografías instaladas, con búsqueda por nombre. Si a una le falta la negrita o la cursiva, se imita.
- Tamaño de letra de 2 a 400 puntos, también con decimales: se elige de la lista, se escribe o se cambia de a un paso.
- Guardar y abrir documentos **.odt** (OpenDocument), el formato de LibreOffice Writer. También los abren Word y Google Docs.
- Abrir y guardar documentos **.docx** de Word. *Guardar como…* pasa de un formato al otro.
- Guardar como **PDF**, con las mismas páginas y renglones que se ven en la pantalla. El texto se puede buscar y copiar.
- Imprimir todo o algunas hojas, con copias y de los dos lados. En Windows, con las opciones propias de cada impresora; en Linux y Mac, con CUPS.
- Guardado automático: siempre hay una copia para recuperar lo que no se guardó si el programa o la computadora se cierran de golpe. Desde el menú de *Guardar* también se puede elegir que los documentos se guarden solos en su archivo.
- Pegar con el formato que tenía en Word, LibreOffice, Excel, Google Docs o una página web: letras, colores, títulos, listas, tablas y, si el programa las copia, imágenes. También sin formato. Lo que se copia acá lleva su formato a los demás programas.
- Pincel, para que un texto quede igual que otro: con un clic sirve una vez, y con doble clic hasta apretar Esc.
- Reglas en centímetros, arriba y al costado. Arrastrando se cambian los márgenes, las sangrías y las tabulaciones (a la izquierda, centradas, a la derecha y decimales, con o sin puntos de relleno).
- Más de 400 caracteres que no están en el teclado: comillas, monedas, matemática, flechas, letras griegas y con acentos de otros idiomas. Se buscan por su nombre («flecha derecha») o por su código. Si la tipografía del texto no tiene alguno, va con otra que sí.
- Mostrar los espacios, las tabulaciones, los saltos de renglón, de párrafo y de página. Es solo para la pantalla: no se imprimen ni salen en el PDF.
- Deshacer y rehacer, varias pestañas, documentos recientes, zoom y los 35 temas de AdamPDFreader.
- Avisa antes de cerrar con cambios sin guardar, y no pisa un archivo que otro programa modificó.

Si un documento usa una tipografía que no está instalada, se muestra con la más parecida (Arial por Liberation Sans, por ejemplo) y se conserva el nombre al guardar.

Si se abre un documento con cosas que el programa todavía no maneja (notas, celdas unidas, cuadros de texto…), muestra el texto, avisa qué falta y al guardar pide otro nombre, para no arruinar el original.

### Las reglas

- Un clic agrega una tabulación, y se la corre arrastrando. Para quitarla, se la arrastra fuera de la regla. Con el botón derecho se cambia de clase o se le ponen puntos.
- El cuadradito de la esquina elige qué clase de tabulación se agrega.
- Las marcas con forma de flecha son las sangrías: la de arriba, del primer renglón; la de abajo, de los demás; la base, de todo el párrafo, y la de la derecha.
- Todo se mueve de a cuartos de centímetro; con Alt, sin saltos.

### Atajos

| Tecla | Acción |
|---|---|
| Ctrl+B / Ctrl+I / Ctrl+U | Negrita / cursiva / subrayado |
| Ctrl+Mayús+T | Tachado |
| Ctrl+Mayús+P / Ctrl+Mayús+B | Superíndice / subíndice |
| Ctrl+L / Ctrl+E / Ctrl+R / Ctrl+J | Izquierda / centro / derecha / justificado |
| Ctrl+Mayús+N / Ctrl+Mayús+1 a 4 | Texto normal / título de ese nivel |
| Ctrl+Mayús+L / Ctrl+Mayús+U | Lista con viñetas / numerada |
| Tab / Mayús+Tab | En una lista, al principio del renglón: bajar o subir de nivel. En una tabla: celda siguiente o anterior; en la última, agrega una fila |
| Ctrl+Mayús+M | Borrar el formato |
| Ctrl+Mayús+C | Copiar el formato con el pincel |
| Ctrl+Mayús+V | Pegar sin formato |
| Ctrl+Mayús+I | Caracteres especiales |
| Ctrl+Mayús+Espacio | Espacio que no corta el renglón |
| Ctrl+Mayús+R | Mostrar u ocultar las reglas |
| Ctrl+F10 o Ctrl+Mayús+8 | Mostrar u ocultar los espacios y los saltos |
| Ctrl+Entrar | Salto de página |
| Ctrl+F / Ctrl+H | Buscar / buscar y reemplazar |
| F3 / Mayús+F3 | La que sigue / la anterior |
| F7 | Corregir la ortografía |
| Esc | Soltar el pincel. Cerrar la búsqueda, el corrector o los caracteres especiales. Del encabezado o el pie, volver al texto |
| Ctrl+Mayús+. / Ctrl+Mayús+, | Agrandar / achicar la letra |
| Ctrl+N / Ctrl+O | Documento nuevo / abrir |
| Ctrl+S / Ctrl+Mayús+S | Guardar / guardar como |
| Ctrl+Mayús+E | Guardar como PDF |
| Ctrl+P | Imprimir |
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

En cada push, `.github/workflows/compilar.yml` prueba y compila el programa para Windows, Windows ARM y Linux. Los archivos se descargan desde la pestaña *Actions* → ejecución → *Artifacts*.

Para publicar una versión se sube su etiqueta, con el mismo número que `Cargo.toml`:

```
git tag v0.3.1
git push origin v0.3.1
```

GitHub espera a que termine la compilación de ese commit y crea el *Release* con los programas. Si algo falla, no publica nada.

Para Mac no se publica. En una Mac se puede compilar igual, con `cargo build --release` y después `sh empaquetado/macos.sh`.

## Cómo está organizado

Modelo-Vista-Controlador, igual que AdamPDFreader:

| Carpeta | Qué tiene |
|---|---|
| `src/model` | El texto y su formato (`text`, `format`, `color`, `list`, `role`, `stops`), los caracteres especiales (`symbols`), la hoja (`page`), la edición (`editor`, `history`), las páginas (`layout`), las tipografías (`fonts`), las imágenes (`picture`) y tablas (`table`), la búsqueda (`search`), el corrector (`spelling`), los formatos de archivo (`odt`, `docx`, `pdf`, y lo que comparten los lectores en `import`), lo que se copia y se pega (`html`, `pasting`), las hojas para imprimir (`drawing`, `printing`), las copias de recuperación (`recovery`), los temas y las preferencias. No sabe cómo se dibuja |
| `src/view` | La barra, las pestañas, las hojas y los diálogos. Lee el modelo, nunca lo cambia, y junta órdenes |
| `src/controller` | Ejecuta esas órdenes (`command`) y las del teclado (`keyboard`). Los archivos van en `files`, buscar y corregir en `review`, el portapapeles en `clipboard`, el guardado automático en `autosave` e imprimir en `print` |
| `src/platform` | La ventana, los diálogos de archivos del sistema, el portapapeles con formato (`clipboard`) y las impresoras (`print`) |

Para agregar una función: se suma una orden en `controller/command.rs`, se ejecuta en `App::execute` (o en `edit`, si solo cambia el texto) y se emite desde la vista o el teclado.

## Tipografía

Los documentos nuevos usan Liberation Serif, que va incluida en el programa, con licencia SIL Open Font 1.1 (`assets/fuentes/LICENCIA.txt`).

## Diccionarios

Los del corrector también van incluidos (`assets/diccionarios`), cada uno con su licencia libre. Para sumar otro idioma, *Revisar → Agregar otro idioma…* acepta cualquier diccionario Hunspell: un archivo `.dic` con su `.aff` al lado, como los que usan LibreOffice y Firefox.
