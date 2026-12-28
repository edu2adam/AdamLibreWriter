//! Imprimir en Windows, con GDI: cada hoja se dibuja en la impresora, figura por figura.

use super::Outcome;
use crate::model::color::Color;
use crate::model::drawing::{Drawing, Mark, Segment, Spot, draw};
use crate::model::editor::Editor;
use crate::model::page::Page;
use crate::model::picture::Picture;
use crate::model::printing::{Order, Printer, Sides};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{ERROR_CANCELLED, GetLastError, HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::Printing::*;
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

/// Cada impresora tiene su propio diálogo de opciones: bandeja, calidad, color…
pub const HAS_SETUP: bool = true;

/// Las opciones elegidas en ese diálogo. Es un `DEVMODEW` con lo que le agrega cada impresora;
/// se guarda en números de 64 bits para que quede bien alineado.
#[derive(Clone, PartialEq, Debug)]
pub struct Setup {
    printer: String,
    data: Vec<u64>,
}

/// Cuántas partes tiene un punto. Las medidas de Windows son números enteros.
const PARTS: f32 = 500.0;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn last_error() -> String {
    std::io::Error::last_os_error().to_string()
}

pub fn printers() -> Result<Vec<Printer>, String> {
    let default = {
        let mut size = 0;
        // La primera vez solo dice cuánto lugar hace falta.
        unsafe { GetDefaultPrinterW(null_mut(), &mut size) };
        let mut name = vec![0u16; size as usize];
        let found = size > 0 && unsafe { GetDefaultPrinterW(name.as_mut_ptr(), &mut size) } != 0;
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        found.then(|| String::from_utf16_lossy(&name[..end]))
    };
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut size, mut count) = (0, 0);
    unsafe { EnumPrintersW(flags, null(), 4, null_mut(), 0, &mut size, &mut count) };
    if size == 0 {
        return Ok(Vec::new());
    }
    // En números de 64 bits, para que las estructuras queden alineadas.
    let mut data = vec![0u64; (size as usize).div_ceil(8)];
    let out = data.as_mut_ptr().cast::<u8>();
    let done = unsafe { EnumPrintersW(flags, null(), 4, out, size, &mut size, &mut count) };
    if done == 0 {
        return Err(last_error());
    }
    let list = unsafe {
        std::slice::from_raw_parts(data.as_ptr().cast::<PRINTER_INFO_4W>(), count as usize)
    };
    let printers = list.iter().filter(|p| !p.pPrinterName.is_null()).map(|p| {
        // El nombre está en el mismo lugar que la lista, y termina en cero.
        let name = unsafe {
            let mut length = 0;
            while *p.pPrinterName.add(length) != 0 {
                length += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p.pPrinterName, length))
        };
        Printer {
            default: default.as_ref() == Some(&name),
            name,
        }
    });
    Ok(printers.collect())
}

/// Una impresora abierta para consultar sus opciones.
struct Handle(PRINTER_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { ClosePrinter(self.0) };
    }
}

/// El número de un tamaño de papel conocido.
fn paper(page: &Page) -> Option<i16> {
    match page.paper()?.name {
        "A4" => Some(9),
        "Carta" => Some(1),
        "Oficio (Legal)" => Some(5),
        "A3" => Some(8),
        "A5" => Some(11),
        // El B5 de Windows es el japonés, que es más grande: va por sus medidas.
        _ => None,
    }
}

/// Las opciones de una impresora, con la hoja del documento. Con `owner` abre el diálogo de la
/// impresora sobre esa ventana, y `None` es que se lo canceló.
fn setup(
    printer: &str,
    page: &Page,
    sides: Option<Sides>,
    before: Option<&Setup>,
    owner: Option<HWND>,
) -> Result<Option<Setup>, String> {
    let name = wide(printer);
    let mut raw = PRINTER_HANDLE::default();
    if unsafe { OpenPrinterW(name.as_ptr(), &mut raw, null()) } == 0 {
        return Err(format!("No se pudo usar «{printer}»: {}", last_error()));
    }
    let handle = Handle(raw);
    let call = |out: *mut DEVMODEW, input: *const DEVMODEW, mode: u32| unsafe {
        let window = owner.unwrap_or_default();
        DocumentPropertiesW(window, handle.0, name.as_ptr(), out, input, mode)
    };
    let size = call(null_mut(), null(), 0);
    let failed = || {
        format!(
            "No se pudieron leer las opciones de «{printer}»: {}",
            last_error()
        )
    };
    if size <= 0 {
        return Err(failed());
    }
    let length = (size as usize).max(size_of::<DEVMODEW>()).div_ceil(8);
    let mut data = vec![0u64; length];
    if call(data.as_mut_ptr().cast(), null(), DM_OUT_BUFFER) < 0 {
        return Err(failed());
    }
    if let Some(before) = before.filter(|b| b.printer == printer && b.data.len() == length) {
        data.clone_from(&before.data);
    }
    // La estructura ya está completa: solo se cambian algunos campos.
    let mode = unsafe { &mut *data.as_mut_ptr().cast::<DEVMODEW>() };
    let upright = page.turned(false);
    let tenths = |cm: f32| (cm * 100.0).round() as i16;
    let known = paper(page);
    unsafe {
        let look = &mut mode.Anonymous1.Anonymous1;
        look.dmOrientation = if page.is_landscape() {
            DMORIENT_LANDSCAPE as i16
        } else {
            DMORIENT_PORTRAIT as i16
        };
        look.dmPaperSize = known.unwrap_or(DMPAPER_USER as i16);
        look.dmPaperWidth = tenths(upright.width.cm());
        look.dmPaperLength = tenths(upright.height.cm());
        look.dmCopies = 1; // De las copias se encarga este programa.
    }
    mode.dmFields |= DM_ORIENTATION | DM_PAPERSIZE | DM_COPIES;
    let exact = DM_PAPERWIDTH | DM_PAPERLENGTH;
    mode.dmFields &= !exact;
    if known.is_none() {
        mode.dmFields |= exact;
    }
    if let Some(sides) = sides {
        mode.dmDuplex = match sides {
            Sides::One => DMDUP_SIMPLEX,
            Sides::LongEdge => DMDUP_VERTICAL,
            Sides::ShortEdge => DMDUP_HORIZONTAL,
        };
        mode.dmFields |= DM_DUPLEX;
    }
    // La impresora revisa que todo sea posible, y corrige lo que no.
    let mut result = vec![0u64; length];
    let prompt = if owner.is_some() { DM_IN_PROMPT } else { 0 };
    let answer = call(
        result.as_mut_ptr().cast(),
        data.as_ptr().cast(),
        DM_IN_BUFFER | DM_OUT_BUFFER | prompt,
    );
    const OK: i32 = 1;
    match answer {
        a if a < 0 => Err(failed()),
        a if owner.is_some() && a != OK => Ok(None),
        _ => Ok(Some(Setup {
            printer: printer.to_owned(),
            data: result,
        })),
    }
}

/// Abre el diálogo de opciones de una impresora.
pub fn ask_setup(printer: &str, page: &Page, before: Option<&Setup>) -> Option<Setup> {
    let window = unsafe { GetActiveWindow() };
    setup(printer, page, None, before, Some(window))
        .ok()
        .flatten()
}

pub struct Work {
    printer: String,
    title: String,
    setup: Setup,
    sheets: Vec<Drawing>,
    copies: u32,
    two_sided: bool,
}

pub fn prepare(
    editor: &Editor,
    title: &str,
    order: &Order,
    pages: &[usize],
    chosen: Option<&Setup>,
) -> Result<Work, String> {
    let printer = order.printer.clone().ok_or("No hay ninguna impresora")?;
    let setup = setup(&printer, editor.page(), Some(order.sides), chosen, None)?;
    Ok(Work {
        setup: setup.ok_or("No se pudo usar la impresora")?,
        printer,
        title: title.to_owned(),
        sheets: pages.iter().map(|p| draw(editor, *p)).collect(),
        copies: order.copies,
        two_sided: order.sides != Sides::One,
    })
}

/// La impresora como superficie para dibujar.
struct Surface(HDC);

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { DeleteDC(self.0) };
    }
}

pub fn send(work: Work) -> Result<Outcome, String> {
    let name = wide(&work.printer);
    let mode = work.setup.data.as_ptr().cast::<DEVMODEW>();
    let surface = Surface(unsafe { CreateDCW(null(), name.as_ptr(), null(), mode) });
    if surface.0.is_null() {
        return Err(last_error());
    }
    let title = wide(&work.title);
    let info = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: title.as_ptr(),
        ..DOCINFOW::default()
    };
    if unsafe { StartDocW(surface.0, &info) } <= 0 {
        // «Microsoft Print to PDF» pregunta dónde guardar, y se puede cancelar.
        let cancelled = unsafe { GetLastError() } == ERROR_CANCELLED;
        return if cancelled {
            Ok(Outcome::Cancelled)
        } else {
            Err(last_error())
        };
    }
    let blank = work.sheets.len() % 2 == 1 && work.two_sided;
    for copy in 0..work.copies {
        for sheet in &work.sheets {
            print_sheet(&surface, Some(sheet))?;
        }
        // En las dos caras, que cada copia empiece en su propia hoja.
        if blank && copy + 1 < work.copies {
            print_sheet(&surface, None)?;
        }
    }
    if unsafe { EndDoc(surface.0) } <= 0 {
        return Err(last_error());
    }
    Ok(Outcome::Sent)
}

fn print_sheet(surface: &Surface, sheet: Option<&Drawing>) -> Result<(), String> {
    let dc = surface.0;
    let failed = || {
        let error = last_error();
        unsafe { AbortDoc(dc) };
        error
    };
    if unsafe { StartPage(dc) } <= 0 {
        return Err(failed());
    }
    if let Some(sheet) = sheet {
        draw_sheet(dc, sheet);
    }
    if unsafe { EndPage(dc) } <= 0 {
        return Err(failed());
    }
    Ok(())
}

/// Dibuja una hoja en cualquier superficie, al tamaño real.
fn draw_sheet(dc: HDC, sheet: &Drawing) {
    unsafe {
        let measure = |index: u32| GetDeviceCaps(dc, index as i32);
        // Una pulgada son 72 puntos de los nuestros, y tantos de la impresora.
        let inch = (72.0 * PARTS) as i32;
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, inch, inch, null_mut());
        SetViewportExtEx(dc, measure(LOGPIXELSX), measure(LOGPIXELSY), null_mut());
        // El dibujo empieza en la esquina del papel, y no donde la impresora puede escribir.
        let corner = (measure(PHYSICALOFFSETX), measure(PHYSICALOFFSETY));
        SetViewportOrgEx(dc, -corner.0, -corner.1, null_mut());
        SetPolyFillMode(dc, WINDING);
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, null_mut());
    }
    for mark in &sheet.marks {
        match mark {
            Mark::Shape {
                outline,
                color,
                stroke,
            } => draw_shape(dc, outline, *color, *stroke),
            Mark::Picture { picture, corner } => draw_picture(dc, *picture, *corner),
        }
    }
}

fn parts(length: f32) -> i32 {
    (length * PARTS).round() as i32
}

fn point((x, y): Spot) -> POINT {
    POINT {
        x: parts(x),
        y: parts(y),
    }
}

fn draw_shape(dc: HDC, outline: &[Segment], color: Color, stroke: f32) {
    let [r, g, b] = color.0.map(u32::from);
    let color = r | g << 8 | b << 16;
    unsafe {
        BeginPath(dc);
        for segment in outline {
            match *segment {
                Segment::Move(to) => {
                    let to = point(to);
                    MoveToEx(dc, to.x, to.y, null_mut());
                }
                Segment::Line(to) => {
                    let to = point(to);
                    LineTo(dc, to.x, to.y);
                }
                Segment::Curve(a, b, to) => {
                    let points = [point(a), point(b), point(to)];
                    PolyBezierTo(dc, points.as_ptr(), 3);
                }
                Segment::Close => {
                    CloseFigure(dc);
                }
            }
        }
        EndPath(dc);
        let brush = CreateSolidBrush(color);
        let old_brush = SelectObject(dc, brush);
        if stroke > 0.0 {
            let look = LOGBRUSH {
                lbStyle: BS_SOLID as u32,
                lbColor: color,
                lbHatch: 0,
            };
            let kind = (PS_GEOMETRIC | PS_SOLID | PS_JOIN_MITER) as u32;
            let pen = ExtCreatePen(kind, parts(stroke) as u32, &look, 0, null());
            let old_pen = SelectObject(dc, pen);
            StrokeAndFillPath(dc);
            SelectObject(dc, old_pen);
            DeleteObject(pen);
        } else {
            FillPath(dc);
        }
        SelectObject(dc, old_brush);
        DeleteObject(brush);
    }
}

fn draw_picture(dc: HDC, picture: Picture, (left, top): Spot) {
    let Some(image) = picture.source().decode() else {
        return;
    };
    let image = image.into_rgba8();
    let (width, height) = image.dimensions();
    // De a tres colores por punto, al revés, con las filas alineadas de a 4. Lo transparente
    // va sobre blanco.
    let row = (width as usize * 3).next_multiple_of(4);
    let mut data = vec![0u8; row * height as usize];
    for (x, y, pixel) in image.enumerate_pixels() {
        let at = y as usize * row + x as usize * 3;
        let [r, g, b, alpha] = pixel.0.map(u32::from);
        let over = |c: u32| ((c * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
        data[at..at + 3].copy_from_slice(&[over(b), over(g), over(r)]);
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Negativo: la primera fila es la de arriba.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 24,
            biCompression: BI_RGB,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    let start = point((left, top));
    let size = (
        parts(picture.width.points()),
        parts(picture.height.points()),
    );
    unsafe {
        StretchDIBits(
            dc,
            start.x,
            start.y,
            size.0,
            size.1,
            0,
            0,
            width as i32,
            height as i32,
            data.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}
