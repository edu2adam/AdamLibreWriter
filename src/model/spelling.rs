//! Corrector ortográfico: los idiomas, sus diccionarios y qué palabras se revisan.

use super::file::write_file;
use super::text::Char;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, RwLock};

/// Un idioma, por su código: «es-AR».
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Language(&'static str);

struct Bundled {
    code: &'static str,
    name: &'static str,
    data: &'static [u8],
}

macro_rules! bundled {
    ($code:literal, $name:literal) => {
        Bundled {
            code: $code,
            name: $name,
            data: include_bytes!(concat!("../../assets/diccionarios/", $code, ".zip")),
        }
    };
}

/// Los que trae el programa.
static BUNDLED: [Bundled; 8] = [
    bundled!("es-AR", "Español (Argentina)"),
    bundled!("es-ES", "Español (España)"),
    bundled!("es-MX", "Español (México)"),
    bundled!("en-US", "Inglés (Estados Unidos)"),
    bundled!("en-GB", "Inglés (Reino Unido)"),
    bundled!("pt-BR", "Portugués (Brasil)"),
    bundled!("pt-PT", "Portugués (Portugal)"),
    bundled!("fr-FR", "Francés"),
];

/// Nombre de otros idiomas para los que se puede agregar un diccionario.
const OTHERS: [(&str, &str); 24] = [
    ("es", "Español"),
    ("en", "Inglés"),
    ("pt", "Portugués"),
    ("fr", "Francés"),
    ("it", "Italiano"),
    ("de", "Alemán"),
    ("ca", "Catalán"),
    ("gl", "Gallego"),
    ("eu", "Vasco"),
    ("gn", "Guaraní"),
    ("qu", "Quechua"),
    ("nl", "Neerlandés"),
    ("pl", "Polaco"),
    ("ro", "Rumano"),
    ("ru", "Ruso"),
    ("uk", "Ucraniano"),
    ("sv", "Sueco"),
    ("da", "Danés"),
    ("nb", "Noruego"),
    ("cs", "Checo"),
    ("hr", "Croata"),
    ("el", "Griego"),
    ("la", "Latín"),
    ("eo", "Esperanto"),
];

impl Default for Language {
    fn default() -> Self {
        Self(BUNDLED[0].code)
    }
}

impl Language {
    /// Cada código distinto se guarda una sola vez, y para siempre: son pocos. Acepta también
    /// «es_AR». `None` si no parece un idioma.
    pub fn new(code: &str) -> Option<Self> {
        static CODES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
        let mut parts = code.trim().split(['-', '_']);
        let language = parts.next()?.to_lowercase();
        let letters = |t: &str| t.chars().all(|c| c.is_ascii_alphanumeric());
        if !(2..=3).contains(&language.len()) || !letters(&language) {
            return None;
        }
        let country = parts.rfind(|p| (2..=3).contains(&p.len()) && letters(p));
        let code = match country {
            Some(country) => format!("{language}-{}", country.to_uppercase()),
            None => language,
        };
        let mut codes = CODES.lock().unwrap_or_else(PoisonError::into_inner);
        let codes = codes.get_or_insert_default();
        if let Some(known) = codes.get(code.as_str()) {
            return Some(Self(known));
        }
        let code: &'static str = code.leak();
        codes.insert(code);
        Some(Self(code))
    }

    /// El del sistema o, si no hay diccionario para ese, el más parecido.
    pub fn of_system() -> Self {
        let system = sys_locale::get_locale().and_then(|l| Self::new(&l));
        system.map_or_else(Self::default, Self::nearest)
    }

    /// El mismo si tiene diccionario; si no, otro del mismo idioma, o el común.
    pub fn nearest(self) -> Self {
        let all = available();
        let same = |l: &&Self| l.parts().0 == self.parts().0;
        let found = all.iter().find(|l| **l == self);
        found
            .or_else(|| all.iter().find(same))
            .copied()
            .unwrap_or_default()
    }

    pub fn code(self) -> &'static str {
        self.0
    }

    /// Idioma y país, que puede no tener.
    pub fn parts(self) -> (&'static str, Option<&'static str>) {
        match self.0.split_once('-') {
            Some((language, country)) => (language, Some(country)),
            None => (self.0, None),
        }
    }

    /// Para mostrar.
    pub fn name(self) -> String {
        if let Some(known) = BUNDLED.iter().find(|b| b.code == self.0) {
            return known.name.into();
        }
        let (language, country) = self.parts();
        let known = OTHERS.iter().find(|(code, _)| *code == language);
        let name = known.map_or_else(|| language.to_owned(), |(_, name)| (*name).to_owned());
        match country {
            // «it-IT» o «de-DE» no aclaran nada.
            Some(country) if !country.eq_ignore_ascii_case(language) => {
                format!("{name} ({country})")
            }
            _ => name,
        }
    }
}

// --- Diccionarios --------------------------------------------------------------------------

/// Carpeta en la que se guardan los que agregó el usuario.
static FOLDER: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn set_folder(folder: PathBuf) {
    *FOLDER.write().unwrap_or_else(PoisonError::into_inner) = Some(folder);
}

fn folder() -> Option<PathBuf> {
    FOLDER
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Los idiomas que se pueden elegir: los que trae el programa y los agregados.
pub fn available() -> Vec<Language> {
    let mut all: Vec<Language> = BUNDLED.iter().map(|b| Language(b.code)).collect();
    let files = folder().and_then(|f| std::fs::read_dir(f).ok());
    let mut added: Vec<Language> = files
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "dic"))
        .filter_map(|p| Language::new(p.file_stem()?.to_str()?))
        .filter(|l| !all.contains(l))
        .collect();
    added.sort_by_key(|l| l.name());
    all.extend(added);
    all
}

/// Agrega un diccionario Hunspell: un `.dic` que tiene al lado su `.aff`, como los que usa
/// LibreOffice.
pub fn add(dic: &Path) -> Result<Language, String> {
    let stem = dic.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let language = Language::new(stem).ok_or(
        "El nombre del archivo tiene que ser el código del idioma, como «it_IT.dic» o «de_DE.dic».",
    )?;
    let read = |path: &Path| {
        let data = std::fs::read(path);
        data.map_err(|e| format!("No se pudo leer «{}»: {e}", path.display()))
    };
    let (aff, words) = (read(&dic.with_extension("aff"))?, read(dic)?);
    let encoding = encoding(&aff);
    let (aff, words) = (decode(&aff, &encoding)?, decode(&words, &encoding)?);
    // Que sirva, antes de guardarlo.
    spellbook::Dictionary::new(&aff, &words)
        .map_err(|e| format!("El diccionario no se puede usar: {e}"))?;
    let folder = folder().ok_or("No hay dónde guardar el diccionario.")?;
    let save = |extension: &str, text: &str| {
        let path = folder.join(format!("{}.{extension}", language.code()));
        write_file(&path, text.as_bytes())
    };
    std::fs::create_dir_all(&folder)
        .and_then(|()| save("aff", &aff))
        .and_then(|()| save("dic", &words))
        .map_err(|e| format!("No se pudo guardar el diccionario: {e}"))?;
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    loaded.get_or_insert_default().remove(&language);
    Ok(language)
}

/// Cómo están escritas las letras, según lo que dice el `.aff`.
fn encoding(aff: &[u8]) -> String {
    let text = String::from_utf8_lossy(aff);
    let line = text.lines().find_map(|l| l.trim().strip_prefix("SET "));
    line.unwrap_or("ISO8859-1").trim().to_uppercase()
}

fn decode(data: &[u8], encoding: &str) -> Result<String, String> {
    let text = match encoding {
        "UTF-8" => String::from_utf8_lossy(data).into_owned(),
        "ISO8859-1" | "ISO-8859-1" | "ISO8859-15" | "ISO-8859-15" | "MICROSOFT-CP1252" => {
            data.iter().map(|b| char::from(*b)).collect()
        }
        other => {
            return Err(format!(
                "El diccionario usa una codificación antigua ({other}). Buscá una versión en UTF-8."
            ));
        }
    };
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

struct Checker {
    dictionary: spellbook::Dictionary,
    /// Las palabras ya revisadas: un documento repite siempre las mismas.
    known: Mutex<HashMap<String, bool>>,
}

enum State {
    Loading,
    Ready(&'static Checker),
    Failed,
}

static LOADED: Mutex<Option<HashMap<Language, State>>> = Mutex::new(None);

/// El de un idioma, si ya está listo. La primera vez se carga en otro hilo, y al terminar
/// avisa con `ready`.
fn checker(language: Language, ready: impl FnOnce() + Send + 'static) -> Option<&'static Checker> {
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let loaded = loaded.get_or_insert_default();
    match loaded.get(&language) {
        Some(State::Ready(checker)) => return Some(checker),
        Some(State::Loading | State::Failed) => return None,
        None => {}
    }
    loaded.insert(language, State::Loading);
    std::thread::spawn(move || {
        let state = match load(language) {
            Some(dictionary) => State::Ready(Box::leak(Box::new(Checker {
                dictionary,
                known: Mutex::default(),
            }))),
            None => State::Failed,
        };
        let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
        loaded.get_or_insert_default().insert(language, state);
        ready();
    });
    None
}

/// Si el diccionario de un idioma está listo. `None` si todavía se está cargando.
pub fn is_ready(language: Language, ready: impl FnOnce() + Send + 'static) -> Option<bool> {
    if checker(language, ready).is_some() {
        return Some(true);
    }
    let loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let state = loaded.as_ref().and_then(|l| l.get(&language));
    matches!(state, Some(State::Failed)).then_some(false)
}

fn load(language: Language) -> Option<spellbook::Dictionary> {
    // El que agregó el usuario reemplaza al del programa.
    let own = folder().and_then(|folder| {
        let read = |extension: &str| {
            let name = format!("{}.{extension}", language.code());
            std::fs::read_to_string(folder.join(name)).ok()
        };
        Some((read("aff")?, read("dic")?))
    });
    let (aff, dic) = own.or_else(|| {
        let bundled = BUNDLED.iter().find(|b| b.code == language.code())?;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bundled.data)).ok()?;
        let mut read = |extension: &str| {
            let mut text = String::new();
            let mut file = zip.by_name(&format!("{}.{extension}", bundled.code)).ok()?;
            file.read_to_string(&mut text).ok()?;
            Some(text)
        };
        Some((read("aff")?, read("dic")?))
    })?;
    spellbook::Dictionary::new(&aff, &dic).ok()
}

impl Checker {
    fn check(&self, word: &str) -> bool {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(right) = known.get(word) {
            return *right;
        }
        let right = self.dictionary.check(word);
        known.insert(word.to_owned(), right);
        right
    }
}

// --- Revisar -------------------------------------------------------------------------------

/// Lo que elige el usuario sobre el corrector.
#[derive(Clone, PartialEq, Debug)]
pub struct Spelling {
    /// Marcar las palabras mal escritas.
    pub on: bool,
    /// Para los documentos nuevos.
    pub language: Language,
    /// Las que agregó, en minúsculas.
    pub words: BTreeSet<String>,
    /// Las que pidió ignorar, hasta cerrar el programa.
    pub ignored: BTreeSet<String>,
}

/// Cuántas palabras se proponen para una mal escrita.
const SUGGESTIONS: usize = 6;

impl Spelling {
    /// Palabras mal escritas de un párrafo. Vacío si el diccionario todavía no está listo: en
    /// ese caso, avisa con `ready` cuando se pueda preguntar de nuevo.
    pub fn mistakes(
        &self,
        chars: &[Char],
        language: Language,
        ready: impl FnOnce() + Send + 'static,
    ) -> Vec<Range<usize>> {
        if chars.is_empty() {
            return Vec::new();
        }
        let Some(checker) = checker(language, ready) else {
            return Vec::new();
        };
        let text: Vec<char> = chars.iter().map(|c| c.ch).collect();
        let words = words(&text).into_iter();
        words
            .flat_map(|range| self.wrong_parts(checker, &text, range))
            .collect()
    }

    fn accepts(&self, checker: &Checker, word: &str) -> bool {
        let lower = word.to_lowercase();
        self.words.contains(&lower) || self.ignored.contains(&lower) || checker.check(word)
    }

    /// Lo que está mal de una palabra. Las unidas con guion valen si valen sus partes.
    fn wrong_parts(
        &self,
        checker: &Checker,
        text: &[char],
        range: Range<usize>,
    ) -> Vec<Range<usize>> {
        let word = |r: &Range<usize>| -> String {
            let chars = text[r.clone()].iter();
            chars.map(|c| if *c == '’' { '\'' } else { *c }).collect()
        };
        if is_skipped(&text[range.clone()]) || self.accepts(checker, &word(&range)) {
            return Vec::new();
        }
        if !text[range.clone()].contains(&'-') {
            return vec![range];
        }
        let mut parts = Vec::new();
        let mut start = range.start;
        for i in range.clone().chain([range.end]) {
            if i == range.end || text[i] == '-' {
                let part = start..i;
                if !part.is_empty()
                    && !is_skipped(&text[part.clone()])
                    && !self.accepts(checker, &word(&part))
                {
                    parts.push(part);
                }
                start = i + 1;
            }
        }
        parts
    }

    /// Las que puede haber querido escribir, la más probable primero.
    pub fn suggest(&self, word: &str, language: Language) -> Vec<String> {
        let Some(checker) = checker(language, || ()) else {
            return Vec::new();
        };
        let word = word.replace('’', "'");
        let mut found = Vec::new();
        checker.dictionary.suggest(&word, &mut found);
        // «ar-vol» no es algo que alguien haya querido escribir.
        found.retain(|s| !s.contains('-') || word.contains('-'));
        let mut own = Vec::new();
        if language.parts().0 == "es" {
            own = confusions(&word);
            own.retain(|w| checker.check(w));
            found.extend(own.iter().cloned());
        }
        // Primero las que suenan igual, que es el error más común, y después las que cambian
        // menos. Entre esas, partirla en dos va al final.
        found.sort_by_key(|s| {
            let split = s.contains(' ');
            (!own.contains(s), distance(&word, s), split, s.clone())
        });
        found.dedup();
        found.truncate(SUGGESTIONS);
        found
    }
}

/// Lo que sale de cambiar letras que en castellano suenan igual, con y sin acento. Los
/// diccionarios no prueban las dos cosas a la vez: de «arvol» no llegan a «árbol».
fn confusions(word: &str) -> Vec<String> {
    const SAME: [(&str, &str); 14] = [
        ("v", "b"),
        ("b", "v"),
        ("s", "c"),
        ("c", "s"),
        ("s", "z"),
        ("z", "s"),
        ("z", "c"),
        ("c", "z"),
        ("ll", "y"),
        ("y", "ll"),
        ("g", "j"),
        ("j", "g"),
        ("n", "ñ"),
        ("h", ""),
    ];
    const ACCENTS: [(char, char); 5] = [('a', 'á'), ('e', 'é'), ('i', 'í'), ('o', 'ó'), ('u', 'ú')];
    let mut bases = vec![word.to_owned(), format!("h{word}")];
    for (from, to) in SAME {
        for (at, _) in word.match_indices(from) {
            bases.push(format!("{}{to}{}", &word[..at], &word[at + from.len()..]));
        }
    }
    let mut result = Vec::new();
    for base in bases {
        for (at, letter) in base.char_indices() {
            if let Some((_, accented)) = ACCENTS.iter().find(|(plain, _)| *plain == letter) {
                result.push(format!("{}{accented}{}", &base[..at], &base[at + 1..]));
            }
        }
        result.push(base);
    }
    result
}

/// Dónde está cada palabra. Los apóstrofos y guiones de adentro son parte de ella. Las
/// direcciones de internet y de correo no cuentan.
fn words(text: &[char]) -> Vec<Range<usize>> {
    let mut result = Vec::new();
    let mut start = 0;
    for token in text.split(|c| c.is_whitespace()) {
        let from = start;
        start += token.len() + 1;
        let address = token.contains(&'@')
            || token.windows(3).any(|w| w == [':', '/', '/'])
            || token.starts_with(&['w', 'w', 'w', '.']);
        if address {
            continue;
        }
        let is_letter = |i: usize| token.get(i).is_some_and(|c| c.is_alphanumeric());
        let is_mark = |c: char| {
            // Los acentos sueltos, que no tienen una letra ya compuesta.
            unicode_normalization::char::is_combining_mark(c)
        };
        let mut i = 0;
        while i < token.len() {
            if !is_letter(i) {
                i += 1;
                continue;
            }
            let first = i;
            while is_letter(i)
                || i < token.len() && is_mark(token[i])
                || i < token.len() && matches!(token[i], '\'' | '’' | '-') && is_letter(i + 1)
            {
                i += 1;
            }
            result.push(from + first..from + i);
        }
    }
    result
}

/// Las que no se revisan: las que tienen números, las siglas y las letras sueltas.
fn is_skipped(word: &[char]) -> bool {
    word.len() < 2 || word.iter().any(|c| c.is_numeric()) || word.iter().all(|c| !c.is_lowercase())
}

/// Cuánto cambia de una palabra a otra. Cambiar solo un acento o una mayúscula cuesta menos.
fn distance(a: &str, b: &str) -> u32 {
    use unicode_normalization::UnicodeNormalization;
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let base = |c: char| c.to_lowercase().nfd().next().unwrap_or(c);
    let change = |x: char, y: char| match (x == y, base(x) == base(y)) {
        (true, _) => 0,
        (_, true) => 2,
        _ => 5,
    };
    let mut rows = vec![(0..=b.len() as u32).map(|n| n * 4).collect::<Vec<u32>>()];
    for i in 1..=a.len() {
        let mut row = vec![i as u32 * 4];
        for j in 1..=b.len() {
            let mut best = (rows[i - 1][j] + 4)
                .min(row[j - 1] + 4)
                .min(rows[i - 1][j - 1] + change(a[i - 1], b[j - 1]));
            // Dos letras cruzadas.
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 3);
            }
            row.push(best);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::text::{Style, Text};

    pub fn spelling() -> Spelling {
        Spelling {
            on: true,
            language: Language::default(),
            words: BTreeSet::new(),
            ignored: BTreeSet::new(),
        }
    }

    /// Espera a que el diccionario esté listo.
    pub fn wait(language: Language) {
        while checker(language, || ()).is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn mistakes(spelling: &Spelling, text: &str, language: Language) -> Vec<String> {
        wait(language);
        let text = Text::plain(text, Style::default());
        let chars = &text.paragraphs()[0].chars;
        let found = spelling.mistakes(chars, language, || ()).into_iter();
        found
            .map(|r| chars[r].iter().map(|c| c.ch).collect())
            .collect()
    }

    #[test]
    fn revisar_en_cada_idioma() {
        for (code, text, wrong) in [
            (
                "es-AR",
                "¿Vos tenés una cancion? «Vení», dijo.",
                &["cancion"][..],
            ),
            (
                "es-ES",
                "Vosotros tenéis una canción y un ordenadr",
                &["ordenadr"],
            ),
            ("es-MX", "Ustedes tienen una computadora", &[]),
            ("en-US", "The colour of don’t and it's", &["colour"]),
            ("en-GB", "The colour of my hous", &["hous"]),
            ("pt-BR", "Você pode fazê-lo com o coracao", &["coracao"]),
            ("pt-PT", "O telemóvel é teu", &[]),
            ("fr-FR", "Aujourd'hui l'homme est un garcon", &["garcon"]),
        ] {
            let language = Language::new(code).unwrap();
            assert_eq!(mistakes(&spelling(), text, language), wrong, "{code}");
        }
    }

    #[test]
    fn lo_que_no_se_revisa() {
        let text = "ONU 3er xx1 a@bcd.qwe http://qwe.zxc www.qwerty.zx física-quimica h";
        let language = Language::default();
        assert_eq!(mistakes(&spelling(), text, language), ["quimica"]);
        let mut own = spelling();
        own.words.insert("adamlibrewriter".into());
        own.ignored.insert("qwerty".into());
        let text = "AdamLibreWriter Qwerty asdfg";
        assert_eq!(mistakes(&own, text, language), ["asdfg"]);
    }

    #[test]
    fn sugerencias() {
        let language = Language::default();
        wait(language);
        for (wrong, right) in [
            ("cancion", "canción"),
            ("arvol", "árbol"),
            ("holla", "hola"),
            ("qeu", "que"),
            ("murcielago", "murciélago"),
        ] {
            let found = spelling().suggest(wrong, language);
            assert!(found.iter().any(|s| s == right), "{wrong}: {found:?}");
            assert!(found.len() <= SUGGESTIONS);
        }
        for (wrong, right) in [
            ("cancion", "canción"),
            ("arvol", "árbol"),
            ("ablar", "hablar"),
        ] {
            assert_eq!(spelling().suggest(wrong, language)[0], right);
        }
    }

    #[test]
    fn idiomas() {
        let code = |text: &str| Language::new(text).map(Language::code);
        assert_eq!(code("es_ar"), Some("es-AR"));
        assert_eq!(code("zh-Hant-TW"), Some("zh-TW"));
        assert_eq!(code("it"), Some("it"));
        assert_eq!(code("C"), None);
        assert_eq!(code("diccionario"), None);
        let name = |text: &str| Language::new(text).unwrap().name();
        assert_eq!(name("es-AR"), "Español (Argentina)");
        assert_eq!(name("it_IT"), "Italiano");
        assert_eq!(name("es_UY"), "Español (UY)");
        let nearest = |text: &str| Language::new(text).unwrap().nearest().code();
        assert_eq!(nearest("en-GB"), "en-GB");
        assert_eq!(nearest("fr-CA"), "fr-FR");
        assert_eq!(nearest("ja-JP"), "es-AR");
    }

    #[test]
    fn agregar_un_idioma() {
        let folder = std::env::temp_dir().join(format!("alw-dic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("de")).unwrap();
        set_folder(folder.join("propios"));
        // Con la codificación de los diccionarios viejos.
        let dic = folder.join("de").join("la_VA.dic");
        std::fs::write(dic.with_extension("aff"), b"SET ISO8859-1\n").unwrap();
        assert!(add(&dic).is_err(), "falta el .dic");
        std::fs::write(&dic, b"2\nrosa\nni\xf1o\n").unwrap();
        let latin = add(&dic).unwrap();
        assert_eq!(latin.name(), "Latín (VA)");
        assert!(available().contains(&latin));
        assert_eq!(mistakes(&spelling(), "Rosa niño rosae", latin), ["rosae"]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
