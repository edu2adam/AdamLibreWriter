//! Caracteres que no están en el teclado: cómo se llaman, y cómo encontrarlos.

use super::text::clean;
use unicode_normalization::UnicodeNormalization;

pub struct Group {
    pub name: &'static str,
    /// Cada uno con su nombre. Sin nombre, sale de la letra y su acento.
    pub symbols: &'static [(char, &'static str)],
}

pub const GROUPS: [Group; 11] = [
    Group {
        name: "Puntuación",
        symbols: &[
            ('«', "comilla angular de apertura"),
            ('»', "comilla angular de cierre"),
            ('“', "comilla doble de apertura"),
            ('”', "comilla doble de cierre"),
            ('‘', "comilla simple de apertura"),
            ('’', "comilla simple de cierre, apóstrofo"),
            ('„', "comilla doble baja"),
            ('‚', "comilla simple baja"),
            ('‹', "comilla angular simple de apertura"),
            ('›', "comilla angular simple de cierre"),
            ('–', "raya corta, guion medio"),
            ('—', "raya, guion largo"),
            ('―', "barra horizontal"),
            ('…', "puntos suspensivos"),
            ('·', "punto medio"),
            ('•', "viñeta, punto grueso"),
            ('‣', "viñeta triangular"),
            ('¿', "signo de pregunta de apertura"),
            ('¡', "signo de exclamación de apertura"),
            ('‽', "exclamación y pregunta juntas"),
            ('§', "sección, artículo"),
            ('¶', "párrafo, calderón"),
            ('†', "cruz, obelisco"),
            ('‡', "cruz doble"),
            ('№', "número"),
            ('ª', "ordinal femenino, primera"),
            ('º', "ordinal masculino, primero"),
            ('¦', "barra vertical partida"),
            ('‾', "raya alta"),
            ('′', "prima, minutos, pies"),
            ('″', "doble prima, segundos, pulgadas"),
        ],
    },
    Group {
        name: "Espacios y guiones",
        symbols: &[
            ('\u{a0}', "espacio duro, que no corta el renglón"),
            ('\u{202f}', "espacio duro fino"),
            ('\u{2009}', "espacio fino"),
            ('\u{2002}', "espacio de media letra"),
            ('\u{2003}', "espacio del ancho de una letra"),
            ('\u{2011}', "guion duro, que no corta el renglón"),
        ],
    },
    Group {
        name: "Monedas",
        symbols: &[
            ('€', "euro"),
            ('$', "peso, dólar"),
            ('¢', "centavo"),
            ('£', "libra esterlina"),
            ('¥', "yen, yuan"),
            ('₿', "bitcoin"),
            ('₲', "guaraní"),
            ('₡', "colón"),
            ('₱', "peso filipino"),
            ('₩', "won"),
            ('₹', "rupia"),
            ('₽', "rublo"),
            ('₺', "lira turca"),
            ('₴', "grivna"),
            ('₪', "séquel"),
            ('₫', "dong"),
            ('₦', "naira"),
            ('ƒ', "florín, función"),
            ('¤', "moneda sin especificar"),
        ],
    },
    Group {
        name: "Matemática",
        symbols: &[
            ('±', "más menos"),
            ('×', "por, multiplicación"),
            ('÷', "dividido, división"),
            ('−', "menos, resta"),
            ('≈', "casi igual, aproximado"),
            ('≠', "distinto"),
            ('≤', "menor o igual"),
            ('≥', "mayor o igual"),
            ('≡', "idéntico, equivalente"),
            ('≅', "congruente"),
            ('∝', "proporcional"),
            ('∞', "infinito"),
            ('√', "raíz cuadrada"),
            ('∛', "raíz cúbica"),
            ('∑', "sumatoria"),
            ('∏', "productoria"),
            ('∫', "integral"),
            ('∮', "integral de contorno"),
            ('∂', "derivada parcial"),
            ('∆', "incremento, delta"),
            ('∇', "nabla, gradiente"),
            ('°', "grado"),
            ('℃', "grado Celsius, centígrado"),
            ('‰', "por mil"),
            ('µ', "micro"),
            ('Ω', "ohm"),
            ('∈', "pertenece"),
            ('∉', "no pertenece"),
            ('⊂', "incluido en, subconjunto"),
            ('⊃', "incluye, superconjunto"),
            ('⊆', "incluido o igual"),
            ('⊇', "incluye o igual"),
            ('∪', "unión"),
            ('∩', "intersección"),
            ('∅', "conjunto vacío"),
            ('∀', "para todo"),
            ('∃', "existe"),
            ('¬', "no, negación"),
            ('∧', "y, conjunción"),
            ('∨', "o, disyunción"),
            ('∴', "por lo tanto"),
            ('∵', "porque"),
            ('∠', "ángulo"),
            ('⊥', "perpendicular"),
            ('∥', "paralelo"),
            ('⊕', "suma directa"),
            ('⊗', "producto tensorial"),
            ('ℕ', "números naturales"),
            ('ℤ', "números enteros"),
            ('ℚ', "números racionales"),
            ('ℝ', "números reales"),
            ('ℂ', "números complejos"),
        ],
    },
    Group {
        name: "Números y fracciones",
        symbols: &[
            ('½', "un medio"),
            ('⅓', "un tercio"),
            ('⅔', "dos tercios"),
            ('¼', "un cuarto"),
            ('¾', "tres cuartos"),
            ('⅕', "un quinto"),
            ('⅖', "dos quintos"),
            ('⅗', "tres quintos"),
            ('⅘', "cuatro quintos"),
            ('⅙', "un sexto"),
            ('⅚', "cinco sextos"),
            ('⅛', "un octavo"),
            ('⅜', "tres octavos"),
            ('⅝', "cinco octavos"),
            ('⅞', "siete octavos"),
            ('⁰', "cero elevado"),
            ('¹', "uno elevado"),
            ('²', "dos elevado, al cuadrado"),
            ('³', "tres elevado, al cubo"),
            ('⁴', "cuatro elevado"),
            ('⁵', "cinco elevado"),
            ('⁶', "seis elevado"),
            ('⁷', "siete elevado"),
            ('⁸', "ocho elevado"),
            ('⁹', "nueve elevado"),
            ('⁺', "más elevado"),
            ('⁻', "menos elevado"),
            ('ⁿ', "ene elevada"),
            ('₀', "cero bajo"),
            ('₁', "uno bajo"),
            ('₂', "dos bajo"),
            ('₃', "tres bajo"),
            ('₄', "cuatro bajo"),
            ('₅', "cinco bajo"),
            ('₆', "seis bajo"),
            ('₇', "siete bajo"),
            ('₈', "ocho bajo"),
            ('₉', "nueve bajo"),
            ('①', "uno en un círculo"),
            ('②', "dos en un círculo"),
            ('③', "tres en un círculo"),
            ('④', "cuatro en un círculo"),
            ('⑤', "cinco en un círculo"),
            ('⑥', "seis en un círculo"),
            ('⑦', "siete en un círculo"),
            ('⑧', "ocho en un círculo"),
            ('⑨', "nueve en un círculo"),
            ('⑩', "diez en un círculo"),
        ],
    },
    Group {
        name: "Flechas",
        symbols: &[
            ('←', "flecha a la izquierda"),
            ('→', "flecha a la derecha"),
            ('↑', "flecha hacia arriba"),
            ('↓', "flecha hacia abajo"),
            ('↔', "flecha a los dos lados"),
            ('↕', "flecha arriba y abajo"),
            ('↖', "flecha arriba a la izquierda"),
            ('↗', "flecha arriba a la derecha"),
            ('↘', "flecha abajo a la derecha"),
            ('↙', "flecha abajo a la izquierda"),
            ('⇐', "flecha doble a la izquierda"),
            ('⇒', "flecha doble a la derecha, implica"),
            ('⇑', "flecha doble hacia arriba"),
            ('⇓', "flecha doble hacia abajo"),
            ('⇔', "flecha doble a los dos lados, si y solo si"),
            ('↵', "flecha de entrar, retorno"),
            ('↩', "flecha que vuelve a la izquierda"),
            ('↪', "flecha que vuelve a la derecha"),
            ('↺', "flecha circular, repetir hacia la izquierda"),
            ('↻', "flecha circular, repetir hacia la derecha"),
            ('➔', "flecha gruesa a la derecha"),
            ('➜', "flecha redondeada a la derecha"),
            ('➤', "punta de flecha a la derecha"),
        ],
    },
    Group {
        name: "Formas y signos",
        symbols: &[
            ('✓', "tilde, visto bueno"),
            ('✔', "tilde grueso, visto bueno"),
            ('✗', "cruz, mal"),
            ('✘', "cruz gruesa, mal"),
            ('☐', "casilla vacía"),
            ('☑', "casilla con tilde"),
            ('☒', "casilla con cruz"),
            ('★', "estrella llena"),
            ('☆', "estrella vacía"),
            ('■', "cuadrado lleno"),
            ('□', "cuadrado vacío"),
            ('▪', "cuadrado chico lleno"),
            ('▫', "cuadrado chico vacío"),
            ('●', "círculo lleno"),
            ('○', "círculo vacío"),
            ('◦', "viñeta vacía"),
            ('◆', "rombo lleno"),
            ('◇', "rombo vacío"),
            ('▲', "triángulo lleno hacia arriba"),
            ('△', "triángulo vacío hacia arriba"),
            ('▼', "triángulo lleno hacia abajo"),
            ('▽', "triángulo vacío hacia abajo"),
            ('▶', "triángulo lleno a la derecha"),
            ('▷', "triángulo vacío a la derecha"),
            ('◀', "triángulo lleno a la izquierda"),
            ('◁', "triángulo vacío a la izquierda"),
            ('☎', "teléfono"),
            ('✉', "sobre, correo"),
            ('✂', "tijera, cortar"),
            ('✏', "lápiz"),
            ('☞', "mano que señala a la derecha"),
            ('⚠', "advertencia, cuidado"),
            ('♻', "reciclar"),
            ('⌂', "casa"),
            ('☀', "sol"),
            ('☁', "nube"),
            ('☂', "paraguas, lluvia"),
            ('❄', "copo de nieve"),
            ('☕', "taza, café"),
            ('☺', "cara sonriente"),
            ('☹', "cara triste"),
            ('♥', "corazón"),
            ('♦', "diamante"),
            ('♣', "trébol"),
            ('♠', "pica"),
            ('♀', "femenino, venus"),
            ('♂', "masculino, marte"),
            ('♪', "nota musical, corchea"),
            ('♫', "notas musicales"),
            ('♯', "sostenido"),
            ('♭', "bemol"),
        ],
    },
    Group {
        name: "Legales",
        symbols: &[
            ('©', "derechos de autor, copyright"),
            ('®', "marca registrada"),
            ('™', "marca comercial"),
            ('℠', "marca de servicio"),
            ('℗', "derechos de grabación"),
            ('℮', "contenido estimado"),
        ],
    },
    Group {
        name: "Letras griegas",
        symbols: &[
            ('α', "alfa"),
            ('β', "beta"),
            ('γ', "gamma"),
            ('δ', "delta"),
            ('ε', "épsilon"),
            ('ζ', "zeta"),
            ('η', "eta"),
            ('θ', "theta"),
            ('ι', "iota"),
            ('κ', "kappa"),
            ('λ', "lambda"),
            ('μ', "mi, mu"),
            ('ν', "ni, nu"),
            ('ξ', "xi"),
            ('ο', "ómicron"),
            ('π', "pi"),
            ('ρ', "ro"),
            ('σ', "sigma"),
            ('ς', "sigma final"),
            ('τ', "tau"),
            ('υ', "ípsilon"),
            ('φ', "fi"),
            ('χ', "ji"),
            ('ψ', "psi"),
            ('ω', "omega"),
            ('Α', "alfa mayúscula"),
            ('Β', "beta mayúscula"),
            ('Γ', "gamma mayúscula"),
            ('Δ', "delta mayúscula"),
            ('Ε', "épsilon mayúscula"),
            ('Ζ', "zeta mayúscula"),
            ('Η', "eta mayúscula"),
            ('Θ', "theta mayúscula"),
            ('Ι', "iota mayúscula"),
            ('Κ', "kappa mayúscula"),
            ('Λ', "lambda mayúscula"),
            ('Μ', "mi, mu mayúscula"),
            ('Ν', "ni, nu mayúscula"),
            ('Ξ', "xi mayúscula"),
            ('Ο', "ómicron mayúscula"),
            ('Π', "pi mayúscula"),
            ('Ρ', "ro mayúscula"),
            ('Σ', "sigma mayúscula"),
            ('Τ', "tau mayúscula"),
            ('Υ', "ípsilon mayúscula"),
            ('Φ', "fi mayúscula"),
            ('Χ', "ji mayúscula"),
            ('Ψ', "psi mayúscula"),
            ('Ω', "omega mayúscula"),
        ],
    },
    Group {
        name: "Letras con acentos",
        symbols: &LOWER,
    },
    Group {
        name: "Mayúsculas con acentos",
        symbols: &UPPER,
    },
];

macro_rules! letters {
    ($name:ident, $count:literal, $($letter:literal $(= $own:literal)?),* $(,)?) => {
        const $name: [(char, &str); $count] = [$(($letter, concat!("" $(, $own)?))),*];
    };
}

letters!(
    LOWER,
    66,
    'á',
    'é',
    'í',
    'ó',
    'ú',
    'ü',
    'ñ',
    'ç',
    'à',
    'è',
    'ì',
    'ò',
    'ù',
    'â',
    'ê',
    'î',
    'ô',
    'û',
    'ã',
    'õ',
    'ä',
    'ë',
    'ï',
    'ö',
    'ÿ',
    'å',
    'ý',
    'æ' = "ae, ligadura",
    'œ' = "oe, ligadura",
    'ø' = "o con barra",
    'ß' = "eszett, doble ese alemana",
    'ð' = "eth",
    'þ' = "thorn",
    'ı' = "i sin punto",
    'ł' = "l con barra",
    'đ' = "d con barra",
    'ą',
    'ę',
    'ć',
    'ś',
    'ź',
    'ż',
    'ń',
    'č',
    'š',
    'ž',
    'ř',
    'ě',
    'ď',
    'ť',
    'ň',
    'ů',
    'ő',
    'ű',
    'ā',
    'ē',
    'ī',
    'ō',
    'ū',
    'ă',
    'ș',
    'ț',
    'ğ',
    'ş',
    'ė',
    'ŵ',
);

letters!(
    UPPER,
    65,
    'Á',
    'É',
    'Í',
    'Ó',
    'Ú',
    'Ü',
    'Ñ',
    'Ç',
    'À',
    'È',
    'Ì',
    'Ò',
    'Ù',
    'Â',
    'Ê',
    'Î',
    'Ô',
    'Û',
    'Ã',
    'Õ',
    'Ä',
    'Ë',
    'Ï',
    'Ö',
    'Ÿ',
    'Å',
    'Ý',
    'Æ' = "ae mayúscula, ligadura",
    'Œ' = "oe mayúscula, ligadura",
    'Ø' = "o mayúscula con barra",
    'Ð' = "eth mayúscula",
    'Þ' = "thorn mayúscula",
    'İ',
    'Ł' = "l mayúscula con barra",
    'Đ' = "d mayúscula con barra",
    'Ą',
    'Ę',
    'Ć',
    'Ś',
    'Ź',
    'Ż',
    'Ń',
    'Č',
    'Š',
    'Ž',
    'Ř',
    'Ě',
    'Ď',
    'Ť',
    'Ň',
    'Ů',
    'Ő',
    'Ű',
    'Ā',
    'Ē',
    'Ī',
    'Ō',
    'Ū',
    'Ă',
    'Ș',
    'Ț',
    'Ğ',
    'Ş',
    'Ė',
    'Ŵ',
);

/// Todos, sin repetir.
pub fn all() -> impl Iterator<Item = char> {
    let symbols = GROUPS.iter().flat_map(|g| g.symbols);
    symbols.map(|(ch, _)| *ch)
}

/// Cómo se llama, si es uno de los conocidos.
pub fn name(ch: char) -> Option<String> {
    let mut symbols = GROUPS.iter().flat_map(|g| g.symbols);
    let (_, name) = symbols.find(|(c, _)| *c == ch)?;
    Some(if name.is_empty() {
        accented(ch)
    } else {
        (*name).to_owned()
    })
}

/// «a con acento agudo».
fn accented(ch: char) -> String {
    let mut parts = std::iter::once(ch).nfd();
    let Some(letter) = parts.next() else {
        return String::new();
    };
    let mut name: String = letter.to_lowercase().collect();
    if letter.is_uppercase() {
        name += " mayúscula";
    }
    for mark in parts {
        name += match mark {
            '\u{300}' => " con acento grave",
            '\u{301}' => " con acento agudo, tilde",
            '\u{302}' => " con circunflejo",
            '\u{303}' => " con virgulilla",
            '\u{304}' => " con macrón, raya",
            '\u{306}' => " con breve",
            '\u{307}' => " con punto",
            '\u{308}' => " con diéresis",
            '\u{30a}' => " con anillo",
            '\u{30b}' => " con doble acento agudo",
            '\u{30c}' => " con carón",
            '\u{326}' => " con coma",
            '\u{327}' => " con cedilla",
            '\u{328}' => " con ogónek",
            _ => " con acento",
        };
    }
    name
}

/// Sin mayúsculas ni acentos, para comparar.
fn plain(text: &str) -> String {
    let letters = text.nfd().filter(|c| !('\u{300}'..'\u{370}').contains(c));
    letters.flat_map(char::to_lowercase).collect()
}

/// Los que tienen todas esas palabras en el nombre o en el grupo. También sirve el carácter mismo
/// o su código: «U+20AC», «20ac».
pub fn search(query: &str) -> Vec<char> {
    let mut found = Vec::new();
    let mut letters = query.trim().chars();
    if let (Some(ch), None) = (letters.next(), letters.next()) {
        found.extend(clean(ch).filter(|c| !c.is_ascii()));
    }
    found.extend(by_code(query.trim()));
    let query = plain(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return found;
    }
    // Primero los que tienen alguna palabra que empieza así, y después los demás.
    let mut others = Vec::new();
    for group in &GROUPS {
        for (ch, own) in group.symbols {
            let name = if own.is_empty() {
                accented(*ch)
            } else {
                (*own).to_owned()
            };
            let name = plain(&name) + " " + &plain(group.name);
            let mut parts = name.split(|c: char| !c.is_alphanumeric());
            if words.iter().all(|w| parts.clone().any(|p| p == *w)) {
                found.push(*ch);
            } else if words
                .iter()
                .all(|w| parts.any(|p| p.starts_with(w)) || name.contains(w))
            {
                others.push(*ch);
            }
        }
    }
    found.extend(others);
    let mut seen = std::collections::HashSet::new();
    found.retain(|c| seen.insert(*c));
    found
}

fn by_code(text: &str) -> Option<char> {
    let hex = text
        .strip_prefix("U+")
        .or_else(|| text.strip_prefix("u+"))
        .or_else(|| (text.len() >= 4).then_some(text))?;
    let code = u32::from_str_radix(hex, 16).ok()?;
    let ch = char::from_u32(code).and_then(clean)?;
    // Los que no se ven, y los que se unen a la letra de antes, sueltos no sirven.
    (!matches!(ch, '\t' | '\n') && !ch.is_control()).then_some(ch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn cada_uno_se_puede_insertar_y_tiene_nombre() {
        for ch in all() {
            assert_eq!(clean(ch), Some(ch), "{ch}");
            let name = name(ch).unwrap();
            assert!(name.chars().count() > 1, "{ch} {name}");
            assert!(!name.ends_with(" con acento"), "{ch} {name}");
        }
        for group in &GROUPS {
            let own: HashSet<char> = group.symbols.iter().map(|(c, _)| *c).collect();
            assert_eq!(own.len(), group.symbols.len(), "{}", group.name);
        }
        assert_eq!(name('ñ').unwrap(), "n con virgulilla");
        assert_eq!(name('É').unwrap(), "e mayúscula con acento agudo, tilde");
        assert_eq!(name('x'), None);
    }

    #[test]
    fn buscar() {
        for (query, expected) in [
            ("euro", '€'),
            ("EURÓ", '€'),
            ("flecha derecha", '→'),
            ("infinito", '∞'),
            ("U+20AC", '€'),
            ("20ac", '€'),
            ("€", '€'),
            ("pi", 'π'),
            ("grado", '°'),
            ("un medio", '½'),
            ("copyright", '©'),
            ("espacio duro", '\u{a0}'),
            ("1f600", '😀'),
        ] {
            assert_eq!(search(query).first(), Some(&expected), "{query}");
        }
        assert!(search("tild").contains(&'✓'));
        assert!(search("moneda").len() > 10);
        for nothing in ["", "  ", "zzzz", "U+", "U+D800", "U+0009", "a"] {
            let found = search(nothing);
            assert!(nothing == "a" || found.is_empty(), "{nothing}: {found:?}");
        }
    }
}
