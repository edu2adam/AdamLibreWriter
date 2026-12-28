//! Tipografías: las instaladas en el sistema y Liberation Serif, que va incluida en el
//! programa. Es la misma que usa LibreOffice Writer por defecto, y la que se usa cuando un
//! documento pide una que no está.

use super::text::Style;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, OnceLock, PoisonError, RwLock};

/// Nombre de una tipografía. Puede no estar instalada: el documento igual lo conserva.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Family(&'static str);

impl Default for Family {
    fn default() -> Self {
        Self("Liberation Serif")
    }
}

impl Family {
    /// Cada nombre distinto se guarda una sola vez, y para siempre: son pocos.
    pub fn new(name: &str) -> Self {
        static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
        let name = name.trim();
        if name.is_empty() {
            return Self::default();
        }
        let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
        let names = names.get_or_insert_default();
        if let Some(known) = names.get(name) {
            return Self(known);
        }
        let name: &'static str = Box::leak(name.into());
        names.insert(name);
        Self(name)
    }

    pub fn name(self) -> &'static str {
        self.0
    }

    /// La que se muestra en su lugar, si esta no está instalada.
    pub fn substitute(self) -> Option<Self> {
        let used = available(self);
        (key(used) != key(self)).then_some(used)
    }
}

/// Sin distinguir mayúsculas, como hacen los demás programas.
fn key(family: Family) -> String {
    family.0.to_lowercase()
}

// --- Las del sistema -----------------------------------------------------------------------

/// Un archivo de tipografía instalado, o una de las que tiene adentro.
#[derive(Clone, Copy)]
struct Installed {
    id: fontdb::ID,
    weight: u16,
    width: u16,
    italic: bool,
    /// Entre qué grosores se puede variar, y el que trae.
    range: Option<Range>,
}

#[derive(Clone, Copy)]
struct Range {
    min: f32,
    max: f32,
    default: f32,
}

struct System {
    files: fontdb::Database,
    /// Por nombre en minúsculas.
    families: HashMap<String, Vec<Installed>>,
    /// Los nombres para mostrar, en orden alfabético.
    names: Vec<Family>,
}

static SYSTEM: OnceLock<System> = OnceLock::new();

/// Busca las tipografías en otro hilo, para que la primera vez no haya que esperar.
pub fn prepare(ready: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        system();
        ready();
    });
}

/// Todas las que se pueden elegir, o `None` si todavía se están buscando.
pub fn families() -> Option<&'static [Family]> {
    SYSTEM.get().map(|s| &s.names[..])
}

fn system() -> &'static System {
    SYSTEM.get_or_init(|| {
        let mut files = fontdb::Database::new();
        files.load_system_fonts();
        let mut families: HashMap<String, Vec<Installed>> = HashMap::new();
        let mut extended: Vec<(String, Installed)> = Vec::new();
        let mut names: BTreeMap<String, Family> = BTreeMap::new();
        let default = Family::default();
        names.insert(key(default), default);
        let ids: Vec<fontdb::ID> = files.faces().map(|f| f.id).collect();
        for id in ids {
            let found = files.with_face_data(id, |data, index| describe(id, data, index));
            let Some((name, long_name, installed)) = found.flatten() else {
                continue;
            };
            let family = Family::new(&name);
            names.entry(key(family)).or_insert(family);
            families.entry(key(family)).or_default().push(installed);
            if let Some(long) = long_name {
                extended.push((key(Family::new(&long)), installed));
            }
        }
        // Algunos programas guardan el nombre extendido, que junta más variantes. Solo se usa
        // si nadie más se llama así.
        let taken: HashSet<String> = families.keys().cloned().collect();
        for (name, installed) in extended {
            if !taken.contains(&name) {
                families.entry(name).or_default().push(installed);
            }
        }
        System {
            files,
            families,
            names: names.into_values().collect(),
        }
    })
}

/// Nombre, nombre extendido y características de una tipografía. `None` si no sirve para
/// escribir: las de símbolos, las de mapas de bits o las internas del sistema.
fn describe(
    id: fontdb::ID,
    data: &[u8],
    index: u32,
) -> Option<(String, Option<String>, Installed)> {
    let face = ttf_parser::Face::parse(data, index).ok()?;
    let tables = face.tables();
    let has_outlines = tables.glyf.is_some() || tables.cff.is_some() || tables.cff2.is_some();
    if !has_outlines || face.glyph_index('a').is_none() || face.glyph_index('0').is_none() {
        return None;
    }
    let name = |wanted: u16| {
        let names = face.names().into_iter().filter(|n| n.name_id == wanted);
        let text = |n: &ttf_parser::name::Name| {
            let text = n.to_string();
            text.unwrap_or_else(|| String::from_utf8_lossy(n.name).into_owned())
        };
        // Primero en inglés: es como lo guardan los documentos.
        let english = names
            .clone()
            .find(|n| n.is_unicode() && n.language_id == 0x409);
        let unicode = names.clone().find(ttf_parser::name::Name::is_unicode);
        let mut names = names;
        english
            .or(unicode)
            .or_else(|| names.next())
            .map(|n| text(&n))
    };
    let family = name(ttf_parser::name_id::FAMILY)?;
    let long = name(ttf_parser::name_id::TYPOGRAPHIC_FAMILY).filter(|l| *l != family);
    let weight = ttf_parser::Tag::from_bytes(b"wght");
    let axis = face.variation_axes().into_iter().find(|a| a.tag == weight);
    // Las que varían pueden llamarse como la más fina («Bitter Thin»), aunque tengan todas.
    let (family, long) = match (axis, long) {
        (Some(_), Some(long)) => (long, Some(family)),
        (_, long) => (family, long),
    };
    if family.trim().is_empty() || family.starts_with(['.', '@']) {
        return None;
    }
    let installed = Installed {
        id,
        weight: if face.is_bold() {
            face.weight().to_number().max(600)
        } else {
            face.weight().to_number()
        },
        width: face.width().to_number(),
        italic: face.is_italic() || face.is_oblique(),
        range: axis.map(|a| Range {
            min: a.min_value,
            max: a.max_value,
            default: a.def_value,
        }),
    };
    Some((family, long, installed))
}

// --- Elegir --------------------------------------------------------------------------------

/// Tipografías que miden lo mismo: con una en lugar de la otra, el texto se corta igual.
const EQUIVALENT: [&[&str]; 5] = [
    &["Liberation Serif", "Times New Roman", "Tinos", "Times"],
    &["Liberation Sans", "Arial", "Arimo", "Helvetica"],
    &["Liberation Mono", "Courier New", "Cousine", "Courier"],
    &["Calibri", "Carlito"],
    &["Cambria", "Caladea"],
];

/// La misma si está instalada; si no, la que más se le parezca.
fn available(family: Family) -> Family {
    let default = Family::default();
    // La incluida se usa siempre: no hace falta esperar a las del sistema.
    if key(family) == key(default) {
        return default;
    }
    let exists = |f: Family| key(f) == key(default) || system().families.contains_key(&key(f));
    if exists(family) {
        return family;
    }
    let group = EQUIVALENT
        .iter()
        .find(|g| g.iter().any(|n| n.eq_ignore_ascii_case(family.0)));
    let mut options = group.into_iter().flat_map(|g| g.iter()).map(|n| Family(n));
    options.find(|f| exists(*f)).unwrap_or(default)
}

/// Una variante de una tipografía, lista para usar.
pub struct Face {
    /// Nombre único dentro del programa.
    pub key: String,
    /// Nombre interno, el que lleva en el PDF.
    pub name: String,
    /// El archivo, y cuál de las que tiene adentro es.
    pub data: &'static [u8],
    pub index: u32,
    /// Grosor a pedirle, si se puede variar y hace falta.
    pub weight: Option<f32>,
    /// La tipografía no tiene negrita o cursiva: se imitan engrosando o inclinando.
    pub fake_bold: bool,
    pub fake_italic: bool,
    pub metrics: Metrics,
    units: f32,
    font: harfrust::Font,
}

/// Cuánto se inclina una cursiva imitada: lo que avanza por cada unidad que sube.
pub const SLANT: f32 = 0.21;
/// Cuánto se engrosa una negrita imitada, en relación al tamaño.
pub const THICKENING: f32 = 0.03;

/// Medidas en relación al tamaño de la letra.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    /// De la línea de base hacia arriba, con el espacio que la separa del renglón anterior.
    pub ascent: f32,
    /// De la línea de base hacia abajo.
    pub descent: f32,
    /// Distancia del subrayado (su centro) a la línea de base, hacia abajo, y su grosor.
    pub underline: (f32, f32),
    /// Lo mismo del tachado, pero hacia arriba.
    pub strike: (f32, f32),
}

const BUNDLED: [&[u8]; 4] = [
    include_bytes!("../../assets/fuentes/LiberationSerif-Regular.ttf"),
    include_bytes!("../../assets/fuentes/LiberationSerif-Bold.ttf"),
    include_bytes!("../../assets/fuentes/LiberationSerif-Italic.ttf"),
    include_bytes!("../../assets/fuentes/LiberationSerif-BoldItalic.ttf"),
];

/// La variante que corresponde a un estilo. Se carga la primera vez que se usa y queda.
pub fn face(style: Style) -> &'static Face {
    type Loaded = HashMap<(Family, bool, bool), &'static Face>;
    static LOADED: RwLock<Option<Loaded>> = RwLock::new(None);
    let wanted = (style.family, style.bold, style.italic);
    let loaded = LOADED.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(face) = loaded.as_ref().and_then(|l| l.get(&wanted)) {
        return face;
    }
    drop(loaded);
    let family = available(style.family);
    let face = load(family, style.bold, style.italic)
        .or_else(|| load(Family::default(), style.bold, style.italic))
        // Los archivos van dentro del programa: si no sirvieran, fallarían las pruebas.
        .expect("tipografía incluida");
    let mut loaded = LOADED.write().unwrap_or_else(PoisonError::into_inner);
    let loaded = loaded.get_or_insert_default();
    // Otro hilo pudo haberla cargado mientras tanto.
    loaded
        .entry(wanted)
        .or_insert_with(|| Box::leak(Box::new(face)))
}

fn load(family: Family, bold: bool, italic: bool) -> Option<Face> {
    let key = format!("{}|{}{}", key(family), u8::from(bold), u8::from(italic));
    if family == Family::default() {
        let data = BUNDLED[usize::from(bold) + 2 * usize::from(italic)];
        return Face::new(key, data, 0, None, (false, false));
    }
    let system = system();
    let target: u16 = if bold { 700 } else { 400 };
    // El grosor más cercano al que hace falta.
    let nearest = |f: &Installed| match f.range {
        Some(range) => f32::from(target).clamp(range.min, range.max),
        None => f32::from(f.weight),
    };
    let best = system
        .families
        .get(&self::key(family))?
        .iter()
        .min_by_key(|f| {
            let distance = (nearest(f) as u16).abs_diff(target);
            // 5 es el ancho normal; menos es más angosta.
            (f.italic != italic, distance, f.width.abs_diff(5))
        })?;
    let weight = nearest(best);
    let fake_bold = bold && weight < 600.0;
    let varied = best.range.is_some_and(|r| r.default != weight);
    let copy = |data: &[u8], index| (data.to_vec(), index);
    let (data, index) = system.files.with_face_data(best.id, copy)?;
    Face::new(
        key,
        Vec::leak(data),
        index,
        varied.then_some(weight),
        (fake_bold, italic && !best.italic),
    )
}

/// A qué distancia por debajo de la línea de base va el subrayado (su centro) y su grosor,
/// en puntos. Es el mismo en negrita y cursiva, para que no tenga escalones.
pub fn underline(style: Style) -> (f32, f32) {
    let plain = Style {
        bold: false,
        italic: false,
        ..style
    };
    let (offset, thickness) = face(plain).metrics.underline;
    let size = style.size.points();
    (offset * size, thickness * size)
}

/// A qué altura sobre la línea de base va el tachado (su centro) y su grosor, en puntos.
pub fn strike(style: Style) -> (f32, f32) {
    let (height, thickness) = face(style).metrics.strike;
    (height * style.points(), thickness * style.points())
}

impl Face {
    fn new(
        key: String,
        data: &'static [u8],
        index: u32,
        weight: Option<f32>,
        (fake_bold, fake_italic): (bool, bool),
    ) -> Option<Self> {
        let parsed = parse(data, index, weight)?;
        let units = f32::from(parsed.units_per_em());
        let scale = |v: i16| f32::from(v) / units;
        let line = parsed.underline_metrics().filter(|l| l.thickness > 0);
        let strike = parsed.strikeout_metrics().filter(|l| l.thickness > 0);
        let gap = scale(parsed.line_gap()).max(0.0);
        let metrics = Metrics {
            ascent: scale(parsed.ascender()) + gap,
            descent: -scale(parsed.descender()),
            underline: line.map_or((0.1, 0.05), |l| (-scale(l.position), scale(l.thickness))),
            strike: strike.map_or((0.26, 0.05), |l| (scale(l.position), scale(l.thickness))),
        };
        let names = parsed.names().into_iter();
        let mut postscript = names.filter(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME);
        let name = postscript.find_map(|n| n.to_string());
        let name = name.unwrap_or_else(|| key.clone());
        let blob = harfrust::font::Blob::from(data);
        let mut font = harfrust::Font::new(blob, index)?;
        if let Some(weight) = weight {
            let weight = [(harfrust::Tag::new(b"wght"), weight)];
            font = font.instance_builder().variations(weight).build();
        }
        Some(Self {
            key,
            name: name.chars().filter(char::is_ascii_alphanumeric).collect(),
            data,
            index,
            weight,
            fake_bold,
            fake_italic,
            metrics,
            units,
            font,
        })
    }

    /// El archivo ya interpretado, con su grosor.
    pub fn parsed(&self) -> Option<ttf_parser::Face<'static>> {
        parse(self.data, self.index, self.weight)
    }
}

fn parse(data: &[u8], index: u32, weight: Option<f32>) -> Option<ttf_parser::Face<'_>> {
    let mut face = ttf_parser::Face::parse(data, index).ok()?;
    if let Some(weight) = weight {
        face.set_variation(ttf_parser::Tag::from_bytes(b"wght"), weight);
    }
    Some(face)
}

/// Una figura de la tipografía ya ubicada. Las medidas son en relación al tamaño.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Glyph {
    /// 0: la tipografía no tiene esa letra.
    pub id: u16,
    pub advance: f32,
    /// Corrimiento, por ejemplo de un acento sobre su letra.
    pub shift: (f32, f32),
    /// Byte del texto donde empiezan las letras que representa.
    pub cluster: usize,
}

/// Lugar que se deja para una letra que la tipografía no tiene.
const MISSING_ADVANCE: f32 = 1.0;

/// Convierte letras en figuras, con el espaciado entre pares y las ligaduras (como «fi»)
/// de la tipografía. La interfaz hace la misma cuenta, así que lo que se ve coincide.
pub fn shape(text: &str, face: &Face) -> Vec<Glyph> {
    thread_local! {
        static BUFFER: RefCell<harfrust::Buffer> = RefCell::new(harfrust::Buffer::new());
    }
    BUFFER.with_borrow_mut(|buffer| {
        buffer.reset();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        buffer.set_direction(harfrust::Direction::LeftToRight);
        let font = harfrust::ShaperFont::new(&face.font);
        if harfrust::shape(&font, buffer, harfrust::ShapeOptions::new()).is_err() {
            return Vec::new();
        }
        let scale = |v: i32| v as f32 / face.units;
        buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| Glyph {
                id: info.glyph_id as u16,
                advance: if info.glyph_id == 0 {
                    MISSING_ADVANCE
                } else {
                    scale(position.x_advance)
                },
                shift: (scale(position.x_offset), scale(position.y_offset)),
                cluster: info.cluster as usize,
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(name: &str, bold: bool, italic: bool) -> Style {
        Style {
            family: Family::new(name),
            bold,
            italic,
            ..Style::default()
        }
    }

    #[test]
    fn nombres() {
        assert_eq!(Family::new("Liberation Serif"), Family::default());
        assert_eq!(Family::new(" Una Rara "), Family::new("Una Rara"));
        assert_ne!(Family::new("Una Rara"), Family::new("Otra Rara"));
        assert_eq!(Family::new(""), Family::default());
    }

    #[test]
    fn la_incluida_tiene_sus_cuatro_variantes() {
        let names: HashSet<&str> = [(false, false), (true, false), (false, true), (true, true)]
            .into_iter()
            .map(|(b, i)| {
                let face = face(style("Liberation Serif", b, i));
                assert!(!face.fake_bold && !face.fake_italic);
                assert_eq!(face.parsed().unwrap().is_bold(), b);
                assert_eq!(face.parsed().unwrap().is_italic(), i);
                &face.name[..]
            })
            .collect();
        assert_eq!(names.len(), 4);
    }

    #[test]
    fn una_que_no_está_se_reemplaza() {
        let missing = Family::new("No Existe Esta Tipografía");
        assert_eq!(missing.substitute(), Some(Family::default()));
        assert_eq!(Family::default().substitute(), None);
        let face = face(style(missing.name(), true, false));
        assert_eq!(face.name, "LiberationSerifBold");
        // Una equivalente, si la hay, antes que cualquier otra.
        let times = Family::new("Times New Roman");
        if let Some(used) = times.substitute() {
            assert_eq!(used, Family::default());
        }
    }

    #[test]
    fn las_del_sistema_están_ordenadas_y_sin_repetir() {
        system();
        let names: Vec<String> = families().unwrap().iter().map(|f| key(*f)).collect();
        assert!(names.contains(&"liberation serif".to_owned()));
        assert!(names.windows(2).all(|w| w[0] < w[1]));
        for family in families().unwrap() {
            assert_eq!(family.substitute(), None);
        }
    }
}
