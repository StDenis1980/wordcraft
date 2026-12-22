//! Numbers in words in Spanish and Catalan, for the list formats `cardinalText` and `ordinalText`
//! of a level whose text is in one of those languages (Word spells them in the language of the
//! label; the English words stay the default for every other language). Spanish follows the RAE's
//! forms (`veintiuno`, `treinta y uno`, `ciento uno`, `vigésimo primero`); Catalan follows the IEC
//! (`vint-i-un`, `trenta-dos`, `cent un`, `vint-i-unè`). Up to 999,999, like the English words.

/// The two languages spelled here, from a BCP 47 tag (`es-ES`, `ca-ES-valencia`, `ca`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelled {
    Spanish,
    Catalan,
}

impl Spelled {
    /// The language of `tag`, if its primary subtag is Spanish or Catalan (Valencian included).
    pub fn of(tag: &str) -> Option<Spelled> {
        let primary = tag.split(['-', '_']).next().unwrap_or("");
        match primary.to_ascii_lowercase().as_str() {
            "es" => Some(Spelled::Spanish),
            "ca" => Some(Spelled::Catalan),
            _ => None,
        }
    }

    /// `n` in cardinal words, first letter capital (`Veintiuno`, `Trenta-un`). Past 999,999 the
    /// digits, like the English words.
    pub fn cardinal(self, n: u32) -> String {
        if n > 999_999 {
            return n.to_string();
        }
        capitalize(&match self {
            Spelled::Spanish => es_cardinal(n),
            Spelled::Catalan => ca_cardinal(n),
        })
    }

    /// `n` in ordinal words, first letter capital (`Primero`, `Primer`). Past 999 (Spanish) or
    /// 999,999 (Catalan) the digits.
    pub fn ordinal(self, n: u32) -> String {
        match self {
            Spelled::Spanish if (1..=999).contains(&n) => capitalize(&es_ordinal(n)),
            Spelled::Catalan if (1..=999_999).contains(&n) => capitalize(&ca_ordinal(n)),
            _ => n.to_string(),
        }
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

const ES_UNITS: [&str; 30] = [
    "cero",
    "uno",
    "dos",
    "tres",
    "cuatro",
    "cinco",
    "seis",
    "siete",
    "ocho",
    "nueve",
    "diez",
    "once",
    "doce",
    "trece",
    "catorce",
    "quince",
    "dieciséis",
    "diecisiete",
    "dieciocho",
    "diecinueve",
    "veinte",
    "veintiuno",
    "veintidós",
    "veintitrés",
    "veinticuatro",
    "veinticinco",
    "veintiséis",
    "veintisiete",
    "veintiocho",
    "veintinueve",
];
const ES_TENS: [&str; 10] = ["", "", "", "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"];
const ES_HUNDREDS: [&str; 10] =
    ["", "ciento", "doscientos", "trescientos", "cuatrocientos", "quinientos", "seiscientos", "setecientos", "ochocientos", "novecientos"];

fn es_cardinal(n: u32) -> String {
    match n {
        0..=29 => ES_UNITS.get(n as usize).copied().unwrap_or("").to_string(),
        30..=99 => {
            let t = ES_TENS.get((n / 10) as usize).copied().unwrap_or("");
            if n.is_multiple_of(10) { t.to_string() } else { format!("{t} y {}", es_cardinal(n % 10)) }
        }
        100 => "cien".to_string(),
        101..=999 => {
            let h = ES_HUNDREDS.get((n / 100) as usize).copied().unwrap_or("");
            if n.is_multiple_of(100) { h.to_string() } else { format!("{h} {}", es_cardinal(n % 100)) }
        }
        _ => {
            let thousands = n / 1000;
            // "mil", "dos mil", "veintiún mil", "treinta y un mil": uno loses its o before mil.
            let head = if thousands == 1 {
                "mil".to_string()
            } else {
                let w = es_cardinal(thousands);
                let w = match w.strip_suffix("veintiuno") {
                    Some(p) => format!("{p}veintiún"),
                    None => match w.strip_suffix("uno") {
                        Some(p) => format!("{p}un"),
                        None => w,
                    },
                };
                format!("{w} mil")
            };
            if n.is_multiple_of(1000) { head } else { format!("{head} {}", es_cardinal(n % 1000)) }
        }
    }
}

const ES_ORD_UNITS: [&str; 10] = ["", "primero", "segundo", "tercero", "cuarto", "quinto", "sexto", "séptimo", "octavo", "noveno"];
const ES_ORD_TENS: [&str; 10] =
    ["", "décimo", "vigésimo", "trigésimo", "cuadragésimo", "quincuagésimo", "sexagésimo", "septuagésimo", "octogésimo", "nonagésimo"];
const ES_ORD_HUNDREDS: [&str; 10] = [
    "",
    "centésimo",
    "ducentésimo",
    "tricentésimo",
    "cuadringentésimo",
    "quingentésimo",
    "sexcentésimo",
    "septingentésimo",
    "octingentésimo",
    "noningentésimo",
];

fn es_ordinal(n: u32) -> String {
    let (h, rest) = (n / 100, n % 100);
    let mut parts: Vec<&str> = Vec::new();
    if h > 0 {
        parts.push(ES_ORD_HUNDREDS.get(h as usize).copied().unwrap_or(""));
    }
    match rest {
        0 => {}
        11 => parts.push("undécimo"),
        12 => parts.push("duodécimo"),
        13..=19 => {
            // decimotercero … decimonoveno: one word.
            let u = ES_ORD_UNITS.get((rest % 10) as usize).copied().unwrap_or("");
            let word = format!("decimo{u}");
            return format!("{}{}", parts.first().map(|p| format!("{p} ")).unwrap_or_default(), word);
        }
        _ => {
            if rest >= 10 {
                parts.push(ES_ORD_TENS.get((rest / 10) as usize).copied().unwrap_or(""));
            }
            if rest % 10 > 0 {
                parts.push(ES_ORD_UNITS.get((rest % 10) as usize).copied().unwrap_or(""));
            }
        }
    }
    parts.join(" ")
}

const CA_UNITS: [&str; 20] = [
    "zero", "un", "dos", "tres", "quatre", "cinc", "sis", "set", "vuit", "nou", "deu", "onze", "dotze", "tretze", "catorze", "quinze", "setze",
    "disset", "divuit", "dinou",
];
const CA_TENS: [&str; 10] = ["", "", "vint", "trenta", "quaranta", "cinquanta", "seixanta", "setanta", "vuitanta", "noranta"];

fn ca_cardinal(n: u32) -> String {
    match n {
        0..=19 => CA_UNITS.get(n as usize).copied().unwrap_or("").to_string(),
        20..=99 => {
            let t = CA_TENS.get((n / 10) as usize).copied().unwrap_or("");
            match (n / 10, n % 10) {
                (_, 0) => t.to_string(),
                (2, u) => format!("{t}-i-{}", ca_cardinal(u)),
                (_, u) => format!("{t}-{}", ca_cardinal(u)),
            }
        }
        100..=999 => {
            let h = n / 100;
            let head = if h == 1 { "cent".to_string() } else { format!("{}-cents", ca_cardinal(h)) };
            if n.is_multiple_of(100) { head } else { format!("{head} {}", ca_cardinal(n % 100)) }
        }
        _ => {
            let thousands = n / 1000;
            let head = if thousands == 1 { "mil".to_string() } else { format!("{} mil", ca_cardinal(thousands)) };
            if n.is_multiple_of(1000) { head } else { format!("{head} {}", ca_cardinal(n % 1000)) }
        }
    }
}

fn ca_ordinal(n: u32) -> String {
    match n {
        1 => return "primer".into(),
        2 => return "segon".into(),
        3 => return "tercer".into(),
        4 => return "quart".into(),
        _ => {}
    }
    // Cardinal + è, with the stem changes of the IEC: cinc → cinquè, nou → novè, deu → desè,
    // and a final e drops (onze → onzè); a plural -cents becomes -centè.
    let c = ca_cardinal(n);
    let stem = if let Some(p) = c.strip_suffix("cinc") {
        format!("{p}cinqu")
    } else if let Some(p) = c.strip_suffix("nou") {
        format!("{p}nov")
    } else if let Some(p) = c.strip_suffix("deu") {
        format!("{p}des")
    } else if let Some(p) = c.strip_suffix("cents") {
        format!("{p}cent")
    } else if let Some(p) = c.strip_suffix('e') {
        p.to_string()
    } else {
        c
    };
    format!("{stem}è")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_cardinals_follow_the_rae() {
        let es = Spelled::Spanish;
        for (n, w) in [
            (1, "Uno"),
            (16, "Dieciséis"),
            (21, "Veintiuno"),
            (31, "Treinta y uno"),
            (100, "Cien"),
            (101, "Ciento uno"),
            (555, "Quinientos cincuenta y cinco"),
            (1000, "Mil"),
            (2024, "Dos mil veinticuatro"),
            (21_000, "Veintiún mil"),
            (31_001, "Treinta y un mil uno"),
            (999_999, "Novecientos noventa y nueve mil novecientos noventa y nueve"),
            (1_000_000, "1000000"),
        ] {
            assert_eq!(es.cardinal(n), w, "{n}");
        }
    }

    #[test]
    fn spanish_ordinals_follow_the_rae() {
        let es = Spelled::Spanish;
        for (n, w) in [
            (1, "Primero"),
            (9, "Noveno"),
            (10, "Décimo"),
            (11, "Undécimo"),
            (12, "Duodécimo"),
            (13, "Decimotercero"),
            (19, "Decimonoveno"),
            (20, "Vigésimo"),
            (21, "Vigésimo primero"),
            (45, "Cuadragésimo quinto"),
            (100, "Centésimo"),
            (113, "Centésimo decimotercero"),
            (1000, "1000"),
        ] {
            assert_eq!(es.ordinal(n), w, "{n}");
        }
    }

    #[test]
    fn catalan_numbers_follow_the_iec() {
        let ca = Spelled::Catalan;
        for (n, w) in
            [(1, "Un"), (21, "Vint-i-un"), (32, "Trenta-dos"), (100, "Cent"), (101, "Cent un"), (200, "Dos-cents"), (2024, "Dos mil vint-i-quatre")]
        {
            assert_eq!(ca.cardinal(n), w, "{n}");
        }
        for (n, w) in [(1, "Primer"), (2, "Segon"), (4, "Quart"), (5, "Cinquè"), (9, "Novè"), (10, "Desè"), (11, "Onzè"), (21, "Vint-i-unè")] {
            assert_eq!(ca.ordinal(n), w, "{n}");
        }
    }

    #[test]
    fn only_spanish_and_catalan_tags_are_spelled() {
        assert_eq!(Spelled::of("es-ES"), Some(Spelled::Spanish));
        assert_eq!(Spelled::of("ca-ES-valencia"), Some(Spelled::Catalan));
        assert_eq!(Spelled::of("en-US"), None);
        assert_eq!(Spelled::of(""), None);
    }
}
