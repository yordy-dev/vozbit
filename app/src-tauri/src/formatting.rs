use regex::{Captures, Regex, RegexBuilder};
use std::sync::OnceLock;

// All patterns are internal constants or composed exclusively of fixed grammar.
// Compile each at its call site once, outside the hot path of subsequent dictations.
macro_rules! grammar {
    ($pattern:expr) => {{
        static RE: OnceLock<Regex> = OnceLock::new();
        RE.get_or_init(|| Regex::new($pattern).expect("patrón interno válido"))
    }};
}

fn replace_ci(text: &str, pattern: &str, replacement: &str) -> String {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static RULES: OnceLock<Mutex<HashMap<String, Regex>>> = OnceLock::new();
    let rule = {
        let mut rules = RULES
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        rules
            .entry(pattern.to_owned())
            .or_insert_with(|| {
                RegexBuilder::new(pattern)
                    .case_insensitive(true)
                    .build()
                    .expect("patrón interno válido")
            })
            .clone()
    };
    rule.replace_all(text, replacement).into_owned()
}

fn number_value(word: &str) -> Option<i64> {
    match word {
        "cero" => Some(0),
        "un" | "uno" | "una" => Some(1),
        "dos" => Some(2),
        "tres" => Some(3),
        "cuatro" => Some(4),
        "cinco" => Some(5),
        "seis" => Some(6),
        "siete" => Some(7),
        "ocho" => Some(8),
        "nueve" => Some(9),
        "diez" => Some(10),
        "once" => Some(11),
        "doce" => Some(12),
        "trece" => Some(13),
        "catorce" => Some(14),
        "quince" => Some(15),
        "dieciséis" | "dieciseis" => Some(16),
        "diecisiete" => Some(17),
        "dieciocho" => Some(18),
        "diecinueve" => Some(19),
        "veinte" => Some(20),
        "veintiuno" | "veintiún" | "veintiun" | "veintiuna" => Some(21),
        "veintidós" | "veintidos" => Some(22),
        "veintitrés" | "veintitres" => Some(23),
        "veinticuatro" => Some(24),
        "veinticinco" => Some(25),
        "veintiséis" | "veintiseis" => Some(26),
        "veintisiete" => Some(27),
        "veintiocho" => Some(28),
        "veintinueve" => Some(29),
        "treinta" => Some(30),
        "cuarenta" => Some(40),
        "cincuenta" => Some(50),
        "sesenta" => Some(60),
        "setenta" => Some(70),
        "ochenta" => Some(80),
        "noventa" => Some(90),
        "cien" | "ciento" => Some(100),
        "doscientos" | "doscientas" => Some(200),
        "trescientos" | "trescientas" => Some(300),
        "cuatrocientos" | "cuatrocientas" => Some(400),
        "quinientos" | "quinientas" => Some(500),
        "seiscientos" | "seiscientas" => Some(600),
        "setecientos" | "setecientas" => Some(700),
        "ochocientos" | "ochocientas" => Some(800),
        "novecientos" | "novecientas" => Some(900),
        _ => None,
    }
}

fn parse_spanish_number(phrase: &str) -> Option<i64> {
    let words = phrase
        .split(|character: char| character.is_whitespace() || character == '-')
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect::<Vec<_>>();
    if words.is_empty() || (words.len() == 1 && matches!(words[0].as_str(), "un" | "una")) {
        return None;
    }
    if words.last().is_some_and(|w| w == "y") {
        return None;
    }
    let mut previous = None;
    for (i, word) in words.iter().enumerate() {
        if word == "y" {
            if i == 0 || i + 1 >= words.len() {
                return None;
            }
            let tens = number_value(&words[i - 1]).unwrap_or(0);
            let unit = number_value(&words[i + 1]).unwrap_or(0);
            if tens < 30 || tens > 90 || tens % 10 != 0 || !(1..=9).contains(&unit) {
                return None;
            }
            continue;
        }
        if let Some(n) = number_value(word) {
            if let Some(p) = previous {
                if !(p >= 100 && n < 100 || p >= 30 && p <= 90 && i > 0 && words[i - 1] == "y") {
                    return None;
                }
            }
            previous = Some(n);
        } else {
            previous = None;
        }
    }
    let mut total = 0_i64;
    let mut group = 0_i64;
    let mut saw_number = false;
    for word in words {
        match word.as_str() {
            "y" => continue,
            "mil" => {
                group = group.max(1);
                total = total.checked_add(group.checked_mul(1_000)?)?;
                group = 0;
                saw_number = true;
            }
            "millón" | "millon" | "millones" => {
                total = total.checked_add(group)?.max(1).checked_mul(1_000_000)?;
                group = 0;
                saw_number = true;
            }
            other => {
                group = group.checked_add(number_value(other)?)?;
                saw_number = true;
            }
        }
    }
    saw_number.then_some(total + group)
}

pub(crate) fn is_number_word(word: &str) -> bool {
    number_value(word).is_some() || matches!(word, "mil" | "millón" | "millon" | "millones")
}

fn normalize_spanish_numbers(text: &str) -> String {
    let words = "cero|un|uno|una|dos|tres|cuatro|cinco|seis|siete|ocho|nueve|diez|once|doce|trece|catorce|quince|dieciséis|dieciseis|diecisiete|dieciocho|diecinueve|veinte|veintiuno|veintiún|veintiun|veintiuna|veintidós|veintidos|veintitrés|veintitres|veinticuatro|veinticinco|veintiséis|veintiseis|veintisiete|veintiocho|veintinueve|treinta|cuarenta|cincuenta|sesenta|setenta|ochenta|noventa|cien|ciento|doscientos|doscientas|trescientos|trescientas|cuatrocientos|cuatrocientas|quinientos|quinientas|seiscientos|seiscientas|setecientos|setecientas|ochocientos|ochocientas|novecientos|novecientas|mil|millón|millon|millones";
    let pattern = format!(r"(?iu)\b(?:{words})(?:[\s-]+(?:y|{words}))*\b");
    grammar!(&pattern)
        .replace_all(text, |captures: &Captures<'_>| {
            parse_spanish_number(&captures[0])
                .map(|number| number.to_string())
                .unwrap_or_else(|| {
                    captures[0]
                        .split_whitespace()
                        .map(|word| {
                            if matches!(word.to_lowercase().as_str(), "un" | "una" | "y") {
                                word.to_string()
                            } else {
                                number_value(&word.to_lowercase())
                                    .map(|n| n.to_string())
                                    .unwrap_or_else(|| word.to_string())
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
        })
        .into_owned()
}

fn capitalize_sentences(text: &str) -> String {
    let mut capitalize = true;
    let mut result = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let math_variable = matches!(character, 'x' | 'y' | 'z')
            && characters
                .clone()
                .find(|next| !next.is_whitespace())
                .is_some_and(|next| {
                    matches!(
                        next,
                        '⁰' | '¹'
                            | '²'
                            | '³'
                            | '⁴'
                            | '⁵'
                            | '⁶'
                            | '⁷'
                            | '⁸'
                            | '⁹'
                            | '+'
                            | '-'
                            | '−'
                            | '='
                            | '×'
                            | '÷'
                    )
                });
        if capitalize && character.is_alphabetic() && !math_variable {
            for upper in character.to_uppercase() {
                result.push(upper);
            }
            capitalize = false;
        } else {
            result.push(character);
            if math_variable {
                capitalize = false;
            }
        }
        if character.is_numeric() {
            capitalize = false;
        }
        if character == '\n'
            || (matches!(character, '.' | '!' | '?')
                && characters.peek().is_none_or(|c| c.is_whitespace()))
        {
            capitalize = true;
        }
    }
    result
}

fn normalize_spacing(text: &str) -> String {
    let mut value = replace_ci(text, r"[ \t]+([,.;:!?%])", "$1");
    // Keep decimal separators, versions, URLs and identifiers intact.
    value = replace_ci(&value, r"([¿¡\(\[\{])\s+", "$1");
    value = replace_ci(&value, r"\s+([\)\]\}])", "$1");
    value = replace_ci(&value, r"[ \t]{2,}", " ");
    value = replace_ci(&value, r" *\n *", "\n");
    value.trim().to_string()
}

fn normalize_ruc(text: &str) -> String {
    // An incomplete identifier must not turn a proper name into a RUC.
    grammar!(r"(?i)(?P<label>\b(?:RUC|Rook)\b)(?P<link>\s+(?:viene a ser|es(?: el)?|n[uú]mero(?: de)?))?\s+(?P<groups>\d{1,3}(?:(?:\s*,\s*|\s+y\s+|\s+)\d{1,3})+)")
        .replace_all(text, |captures: &Captures<'_>| {
            let digits: String = captures["groups"].chars().filter(char::is_ascii_digit).collect();
            if digits.len() == 11 { format!("RUC{} {}", captures.name("link").map_or("", |part| part.as_str()), digits) }
            else { captures[0].to_string() }
        }).into_owned()
}

fn normalize_equations(text: &str) -> String {
    let term = r"(?:\d+(?:\s*[xyz])?(?:[⁰¹²³⁴⁵⁶⁷⁸⁹]+)?|[xyz](?:[⁰¹²³⁴⁵⁶⁷⁸⁹]+)?)";
    // A sentence break between two signed terms is likely automatic ASR punctuation
    // only when an equality follows. Explicitly spoken "signo punto" is still words
    // at this stage, so it is never removed here.
    let interrupted = grammar!(&format!(
        r"(?iu)\b(?P<head>{term}\s*(?:m[aá]s|menos|\+|−|-)\s*{term})\s*\.\s*(?P<tail>(?:m[aá]s|menos|\+|−|-)\s*{term}\s*,?\s*(?:(?:es\s+)?igual(?:\s+a)?|=)\s*{term})\b"
    ));
    let text = interrupted.replace_all(text, "${head} ${tail}");
    let pattern = format!(
        r"(?iu)\b(?P<left>{term}(?:\s*,?\s*(?:m[aá]s|menos|\+|−|-)\s*{term})+)(?:\s*,?\s*(?:(?:es\s+)?igual(?:\s+a)?|=)\s*(?P<right>{term}))?"
    );
    let equation = grammar!(&pattern);
    let operator = grammar!(r"(?iu)\s*,?\s*(m[aá]s|menos|\+|−|-)\s*");
    let variable = grammar!(r"(?iu)(\d)\s+([xyz])\b");
    equation
        .replace_all(&text, |captures: &Captures<'_>| {
            let left = operator.replace_all(&captures["left"], |part: &Captures<'_>| {
                if part[1].eq_ignore_ascii_case("menos") || &part[1] == "−" || &part[1] == "-" {
                    " - ".to_string()
                } else {
                    " + ".to_string()
                }
            });
            let left = variable.replace_all(&left, "$1$2");
            match captures.name("right") {
                Some(right) => format!(
                    "{} = {}",
                    left,
                    variable.replace_all(right.as_str(), "$1$2")
                ),
                None => left.into_owned(),
            }
        })
        .into_owned()
}

fn subscript_digits(value: &str) -> String {
    value
        .chars()
        .map(|digit| match digit {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            other => other,
        })
        .collect()
}

fn superscript_digits(value: &str) -> String {
    value
        .chars()
        .map(|digit| match digit {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            other => other,
        })
        .collect()
}

fn render_logarithm(base: &str, argument: &str) -> String {
    if base.chars().all(|digit| digit.is_ascii_digit()) {
        return format!("log{}({argument})", subscript_digits(base));
    }
    let root = grammar!(r"(?iu)^(?:ra[ií]z(?:\s+cuadrada)?\s+de\s*|√\s*)(\d+)$");
    if let Some(captures) = root.captures(base) {
        return format!("log_(√{})({argument})", &captures[1]);
    }
    format!("log_({base})({argument})")
}

fn normalize_logarithms(text: &str) -> String {
    let raised_number = r"\d+[⁰¹²³⁴⁵⁶⁷⁸⁹]*";
    let base = format!(r"(?:{raised_number}|(?:ra[ií]z(?:\s+cuadrada)?\s+de\s*|√\s*)\d+)");
    let already_written = grammar!(&format!(
        r"(?iu)\blog_(?P<base>\d+)\s*\(\s*(?P<argument>{raised_number})\s*\)"
    ));
    let value = already_written.replace_all(text, |captures: &Captures<'_>| {
        render_logarithm(&captures["base"], &captures["argument"])
    });
    // "logaritmo de 4 en base 32" has the opposite order from
    // "logaritmo en base 4 de 32". Do not infer a base without that word.
    let reverse = grammar!(&format!(
        r"(?iu)\b(?:logaritmo|aridmo)\s+de\s+(?P<argument>{raised_number})\s+(?:en|de)\s+base\s+(?:(?:de|a)\s+)?(?P<base>{base})"
    ));
    let value = reverse.replace_all(&value, |captures: &Captures<'_>| {
        render_logarithm(&captures["base"], &captures["argument"])
    });
    let standard = grammar!(&format!(
        r"(?iu)\b(?:logaritmo|aridmo)\s+(?:(?:en|de)\s+)?base\s+(?:de\s+)?(?P<base>{base})\s*,?\s*(?:(?:de|a|en)\s+(?:(?:la|el|las)\s+)?|\^\s*(?:(?:la|las)\s+)?)(?P<argument>{raised_number})"
    ));
    let value = standard
        .replace_all(&value, |captures: &Captures<'_>| {
            render_logarithm(&captures["base"], &captures["argument"])
        })
        .into_owned();
    // An unspecified base stays unspecified. Do not consume a phrase whose
    // following "en base" was not recognized by the explicit-base patterns.
    let bare = grammar!(&format!(
        r"(?iu)\b(?:logaritmo|aridmo)\s+de\s+(?P<argument>{raised_number})"
    ));
    bare.replace_all(&value, |captures: &Captures<'_>| {
        let following = value[captures.get(0).expect("captura completa").end()..]
            .trim_start()
            .to_lowercase();
        if following.starts_with("en base") || following.starts_with("de base") {
            captures[0].to_string()
        } else {
            format!("log({})", &captures["argument"])
        }
    })
    .into_owned()
}

fn normalize_powers(text: &str) -> String {
    let power = grammar!(
        r"(?iu)\b(?P<base>\d+|[xyz])\s*(?:elevad[oa]\s+a\s+(?:(?:la|el)\s+)?|\^\s*(?:(?:la|el)\s+)?)(?P<exponent>\d+)\b"
    );
    let value = power.replace_all(text, |captures: &Captures<'_>| {
        format!(
            "{}{}",
            &captures["base"],
            superscript_digits(&captures["exponent"])
        )
    });
    let square_or_cube = grammar!(r"(?iu)\b(?P<base>\d+|[xyz])\s+al\s+(?P<power>cuadrado|cubo)\b");
    square_or_cube
        .replace_all(&value, |captures: &Captures<'_>| {
            format!(
                "{}{}",
                &captures["base"],
                if captures["power"].eq_ignore_ascii_case("cubo") {
                    "³"
                } else {
                    "²"
                }
            )
        })
        .into_owned()
}

fn normalize_numeric_comparisons(text: &str) -> String {
    let pattern = grammar!(
        r"(?iu)\b(?P<left>\d+)\s+(?:es\s+)?(?P<relation>mayor\s+o\s+igual\s+que|menor\s+o\s+igual\s+que|mayor\s+que|menor\s+que|igual(?:\s+a)?)\s+(?P<right>\d+)\b"
    );
    pattern
        .replace_all(text, |captures: &Captures<'_>| {
            let relation = captures["relation"].to_lowercase();
            let symbol = if relation.starts_with("mayor o igual") {
                "≥"
            } else if relation.starts_with("menor o igual") {
                "≤"
            } else if relation.starts_with("mayor") {
                ">"
            } else if relation.starts_with("menor") {
                "<"
            } else {
                "="
            };
            format!("{} {symbol} {}", &captures["left"], &captures["right"])
        })
        .into_owned()
}

fn normalize_fractions_and_roots(text: &str) -> String {
    let root_fraction = grammar!(
        r"(?iu)\b(?P<numerator>\d+)\s+sobre\s+(?:(?:la|el)\s+)?(?:ra[ií]z(?:\s+cuadrada)?\s+de\s*|√\s*)(?P<radicand>\d+)\b"
    );
    let value = root_fraction.replace_all(text, "${numerator}/√${radicand}");
    let simple_fraction = grammar!(r"(?iu)\b(?P<numerator>\d+)\s+sobre\s+(?P<denominator>\d+)\b");
    let value = simple_fraction.replace_all(&value, "${numerator}/${denominator}");
    let root = grammar!(r"(?iu)\bra[ií]z(?:\s+cuadrada)?\s+de\s+(?P<radicand>\d+)\b");
    let value = root.replace_all(&value, "√${radicand}");
    replace_ci(&value, r"√\s+(\d+)\b", "√$1")
}

fn normalize_math_equality(text: &str) -> String {
    let atom = r"(?:log(?:[₀₁₂₃₄₅₆₇₈₉]+|_\((?:√\d+|\d+[⁰¹²³⁴⁵⁶⁷⁸⁹]+)\))?\(\d+[⁰¹²³⁴⁵⁶⁷⁸⁹]*\)|\d+/√?\d+|√\d+|(?:\d+\s*)?[xyz][⁰¹²³⁴⁵⁶⁷⁸⁹]*|\d+[⁰¹²³⁴⁵⁶⁷⁸⁹]+)";
    let pattern = grammar!(&format!(
        r"(?iu)(?P<expression>{atom})\s*,?\s*(?:(?:es\s+)?igual(?:\s+a)?|=)\s*(?:(?:la|el)\s+)?(?P<result>{atom}|\d+)"
    ));
    let first = pattern.replace_all(text, "${expression} = ${result}");
    pattern
        .replace_all(&first, "${expression} = ${result}")
        .into_owned()
}

fn is_standalone_math_expression(text: &str) -> bool {
    let logarithm =
        grammar!(r"log(?:[₀₁₂₃₄₅₆₇₈₉]+|_\((?:√\d+|\d+[⁰¹²³⁴⁵⁶⁷⁸⁹]+)\))?\(\d+[⁰¹²³⁴⁵⁶⁷⁸⁹]*\)");
    let has_math_notation = logarithm.is_match(text)
        || text.chars().any(|character| {
            matches!(
                character,
                '⁰' | '¹'
                    | '²'
                    | '³'
                    | '⁴'
                    | '⁵'
                    | '⁶'
                    | '⁷'
                    | '⁸'
                    | '⁹'
                    | '√'
                    | '+'
                    | '-'
                    | '−'
                    | '='
                    | '×'
                    | '÷'
                    | '/'
                    | '%'
                    | '<'
                    | '>'
                    | '≥'
                    | '≤'
            )
        });
    let without_logarithms = logarithm.replace_all(text, "");
    has_math_notation
        && without_logarithms.chars().all(|character| {
            character.is_ascii_digit()
                || character.is_whitespace()
                || matches!(
                    character,
                    'x' | 'y'
                        | 'z'
                        | 'X'
                        | 'Y'
                        | 'Z'
                        | '⁰'
                        | '¹'
                        | '²'
                        | '³'
                        | '⁴'
                        | '⁵'
                        | '⁶'
                        | '⁷'
                        | '⁸'
                        | '⁹'
                        | '√'
                        | '+'
                        | '-'
                        | '−'
                        | '='
                        | '×'
                        | '÷'
                        | '/'
                        | '%'
                        | '<'
                        | '>'
                        | '≥'
                        | '≤'
                        | '('
                        | ')'
                )
        })
}

fn normalize_numeric_phrases(text: &str) -> String {
    // Match the word "coma" only between numbers. "signo coma" is punctuation.
    let decimal = grammar!(r"(?i)\b(\d+) coma (0(?: \d){1,5}|\d+)\b");
    decimal.replace_all(text, |c: &Captures<'_>| {
        format!("{},{}", &c[1], c[2].replace(' ', ""))
    }).into_owned()
}

fn spoken_symbols(text: &str) -> String {
    let mut value = text.to_owned();
    if text.eq_ignore_ascii_case("slash") || text.eq_ignore_ascii_case("slash.") {
        return "/".into();
    }
    // Preserve the proper name Slash inside sentences. Explicit commands win.
    for (connector, sign) in [
        (r" +(?:signo )?gui[oó]n bajo +", "_"),
        (
            r" +(?:signo )?(?:barra (?:invertida|inversa)|backslash) +",
            "\\",
        ),
        (
            r" +(?:signo slash|(?-i:slash)|(?:signo )?barra diagonal) +| +signo barra +",
            "/",
        ),
        (r" +signo gui[oó]n(?: medio)? +", "-"),
    ] {
        value = replace_ci(&value, connector, sign);
    }
    for (pattern, sign) in [
        (r"\b(?:signo )?gui[oó]n bajo\b", "_"),
        (
            r"\b(?:signo )?(?:barra (?:invertida|inversa)|backslash)\b",
            "\\",
        ),
        (
            r"\b(?:signo slash|(?-i:slash)|(?:signo )?barra diagonal)\b|\bsigno barra\b",
            "/",
        ),
        (r"\bsigno gui[oó]n(?: medio)?\b", "-"),
        (r"\bsigno asterisco\b", "*"),
        (r"\bsigno (?:multiplicaci[oó]n|por)\b", "×"),
        (r"\bsigno (?:divisi[oó]n|entre)\b", "÷"),
        (r"\bsigno suma\b", "+"),
        (r"\bsigno resta\b", "−"),
        (r"\bsigno porcentaje\b", "%"),
    ] {
        value = replace_ci(&value, pattern, sign);
    }
    value
}

fn punctuation_commands(text: &str) -> String {
    // Recover the greeting only when an explicit dictation command follows.
    // In ordinary prose "o la" and "un signo como este" must remain literal.
    let mut value = replace_ci(text, r"^o la signo (coma|como)\b", "hola signo coma");
    value = replace_ci(
        &value,
        r"^(hola|buenos días|buenas tardes|buenas noches|gracias) signo como\b",
        "$1 signo coma",
    );
    value = replace_ci(&value, r"\bcomilla doble +(.+?) +comilla doble\b", "\"$1\"");
    value = replace_ci(&value, r"\bcomilla simple +(.+?) +comilla simple\b", "'$1'");
    for (pattern, sign) in [
        (r"\b(?:abrir|abre) comillas(?: dobles)?\b\s*", "«"),
        (r"\s*\b(?:cerrar|cierra) comillas(?: dobles)?\b", "»"),
        (r"\bcomilla doble\b", "\""),
        (r"\bcomilla simple\b", "'"),
        (r"\b(?:signo )?puntos suspensivos\b", "…"),
        (r"\b(?:signo )?punto y aparte\b", ".\n"),
        (r"\b(?:signo )?punto y seguido\b", "."),
        (r"\b(?:abre|abrir) (?:signo de )?interrogaci[oó]n\b", "¿"),
        (
            r"\b(?:abre|abrir) (?:signo de )?(?:admiraci[oó]n|exclamaci[oó]n)\b",
            "¡",
        ),
        (r"\b(?:cierra|cerrar) (?:signo de )?interrogaci[oó]n\b", "?"),
        (
            r"\b(?:cierra|cerrar) (?:signo de )?(?:admiraci[oó]n|exclamaci[oó]n)\b",
            "!",
        ),
    ] {
        value = replace_ci(&value, pattern, sign);
    }
    value
}

fn review_prose(text: &str) -> String {
    let mut value = replace_ci(text, r",,+", ",");
    value = replace_ci(
        &value,
        r"¿como (est[aá]s?|est[aá]n|te llamas|funciona|se hace)\b",
        "¿cómo $1",
    );
    value = replace_ci(&value, r"\?{2,}", "?");
    value = replace_ci(&value, r"!{2,}", "!");
    value = replace_ci(&value, r"([?!…])\.", "$1");
    value = replace_ci(&value, r"([,;:])\.", "$1");
    value = replace_ci(&value, r"\.([,;:])", "$1");
    // A broken connector is a useful signal. A pause alone isn't.
    value = grammar!(r"(?i)\b(pero|porque|aunque|mientras|para que)\. (?-i:([a-záéíóúñ]))")
        .replace_all(&value, "$1 $2")
        .into_owned();
    let question = grammar!(
        r"(?i)(^|[.!?,:]\s+|\n)(qué|cómo|cuándo|dónde|quién|cuál|cuánto|por qué)\b([^?¿!.:\n]*\?)"
    );
    value = question.replace_all(&value, "$1¿$2$3").into_owned();
    let exclamation = grammar!(
        r"(?i)(^|[.!?]\s+|\n)(gracias|excelente|genial|qué|bravo|cuidado)\b([^!¡?.:\n]*!)"
    );
    exclamation.replace_all(&value, "$1¡$2$3").into_owned()
}

fn format_explicit_code(text: &str) -> Option<String> {
    let marker = grammar!(
        r"(?iu)\b(?:abrir llaves|cerrar llaves|abrir corchetes|cerrar corchetes|acento grave|sangr[ií]a|palabra clave if|doble igual|(?:unif|un if)\s+abrir par[eé]ntesis)\b"
    );
    if !marker.is_match(text) {
        return None;
    }
    let mut value = text.to_string();
    for (spoken, symbol) in [
        ("palabra clave if", "if"),
        ("nueva línea", "\n"),
        ("nueva linea", "\n"),
        ("abrir llaves", "{"),
        ("cerrar llaves", "}"),
        ("abrir corchetes", "["),
        ("cerrar corchetes", "]"),
        ("abrir paréntesis", "("),
        ("cerrar paréntesis", ")"),
        ("abrir parentesis", "("),
        ("cerrar parentesis", ")"),
        ("comilla doble", "\""),
        ("comilla simple", "'"),
        ("acento grave", "`"),
        ("signo punto y coma", ";"),
        ("signo dos puntos", ":"),
        ("signo punto", "."),
        ("signo coma", ","),
        ("signo asterisco", "*"),
        ("signo porcentaje", "%"),
        ("signo igual", "="),
        ("signo más", "+"),
        ("signo menos", "-"),
        ("doble igual", "=="),
        ("barra invertida", "\\"),
        ("signo barra", "/"),
        ("guion bajo", "_"),
        ("menor que", "<"),
        ("mayor que", ">"),
    ] {
        value = replace_ci(&value, &format!(r"\b{}\b", regex::escape(spoken)), symbol);
    }
    value = replace_ci(&value, r"\b(?:unif|un if)\b", "if");
    value = replace_ci(&value, r"\bsangr[ií]a\b\s*", "    ");
    value = Regex::new(r"(?iu)\bn[uú]mero\s+([\p{L}]+(?:\s+y\s+[\p{L}]+)?)")
        .expect("patrón interno válido")
        .replace_all(&value, |captures: &Captures<'_>| {
            parse_spanish_number(&captures[1])
                .map(|number| number.to_string())
                .unwrap_or_else(|| captures[0].to_string())
        })
        .into_owned();
    value = replace_ci(&value, r"\(\s+", "(");
    value = replace_ci(&value, r"\s+\)", ")");
    value = replace_ci(&value, r"\[\s+", "[");
    value = replace_ci(&value, r"\s+\]", "]");
    Some(value)
}

pub(crate) fn technical_literals() -> &'static Regex {
    grammar!(
        r"(?i)https?://\S+|[a-z]:\\\S+|\x60[^\x60\n]+\x60|\b[\w-]+\.(?:exe|txt|png|jpe?g|webp|pdf|docx?|xlsx?|zip|wav|mp3|mp4|html|css|json|js|ts|tsx|rs|py|md|csv)\b|\b\d{4}-\d{2}-\d{2}\b|[\w.+-]+@[\w.-]+\.\w+"
    )
}

// Compile the shared, immutable rules before the first dictation ends.
pub(crate) fn prepare() {
    let _ = std::thread::Builder::new()
        .name("vozbit-format".into())
        .spawn(|| { let _ = format_transcript("Hola signo coma dos más dos", "es", true, true, true); });
}

pub(crate) fn format_transcript(
    text: &str,
    language: &str,
    text_correction: bool,
    format_numbers: bool,
    math_symbols: bool,
) -> String {
    // Shield typed spans before matching spoken numbers or commands. Delimiters
    // cannot collide with dictated text, and replacements are restored once.
    let literals = technical_literals();
    if !literals.is_match(text) || text.contains('\u{e000}') {
        return format_plain(
            text,
            language,
            text_correction,
            format_numbers,
            math_symbols,
        );
    }
    let mut spans = Vec::new();
    let masked = literals.replace_all(text, |c: &Captures<'_>| {
        let index = spans.len();
        spans.push(c[0].to_string());
        format!("\u{e000}{index}\u{e001}")
    });
    if spans.len() == 1 && text.trim() == spans[0] {
        return spans.remove(0);
    }
    let result = format_plain(
        &masked,
        language,
        text_correction,
        format_numbers,
        math_symbols,
    );
    grammar!(r"\x{e000}([0-9]+)\x{e001}")
        .replace_all(&result, |c: &Captures<'_>| {
            spans[c[1].parse::<usize>().unwrap()].clone()
        })
        .into_owned()
}

fn format_plain(
    text: &str,
    language: &str,
    text_correction: bool,
    format_numbers: bool,
    math_symbols: bool,
) -> String {
    let mut value = text.trim().to_string();
    if value.is_empty() {
        return value;
    }
    if language == "en" {
        if text_correction && !value.ends_with(['.', '!', '?']) {
            value.push('.');
        }
        return if text_correction {
            capitalize_sentences(&normalize_spacing(&value))
        } else {
            value
        };
    }

    if math_symbols {
        let single = value.trim_end_matches('.').to_lowercase();
        match single.as_str() {
            "signo más" | "signo mas" => return "+".into(),
            "signo menos" => return "−".into(),
            "signo igual" => return "=".into(),
            "guion" | "guión" | "guion medio" | "guión medio" => return "-".into(),
            "asterisco" => return "*".into(),
            "barra" => return "/".into(),
            _ => {}
        }
        let joined = spoken_symbols(&value);
        if joined.trim_end_matches('.').chars().count() == 1
            && joined.starts_with(['*', '_', '/', '\\', '-', '×', '÷', '+', '−', '%'])
        {
            return joined.trim_end_matches('.').to_owned();
        }
        if joined != value
            && !joined.contains(char::is_whitespace)
            && joined.contains(['_', '/', '\\', '-'])
        {
            return joined.strip_suffix('.').unwrap_or(&joined).to_owned();
        }
        value = joined;
    }
    if let Some(code) = format_explicit_code(&value) {
        if text_correction {
            let clauses = grammar!(r"(?i)\s+signo punto\s+")
                .split(&value)
                .collect::<Vec<_>>();
            if clauses.len() > 1 {
                let mut parts = Vec::new();
                for clause in clauses {
                    let part = format_plain(clause, language, true, format_numbers, math_symbols);
                    parts.push(part.trim_end_matches('.').to_owned());
                }
                return parts.join(". ");
            }
        }
        return code;
    }
    if text_correction {
        let filename = grammar!(r"(?i)\b([\w-]+) punto (exe|txt|png|jpe?g|webp|pdf|docx?|xlsx?|zip|wav|mp3|mp4|html|css|json|js|ts|tsx|rs|py|md|csv)\b");
        let files = filename.replace_all(&value, "$1.$2");
        if files != value && !files.contains(char::is_whitespace) {
            return files.trim_end_matches('.').to_owned();
        }
        value = files.into_owned();
        value = punctuation_commands(&value);
        let punctuation = [
            (
                r"\b(?:nueva línea|nueva linea|salto de línea|salto de linea)\b",
                "\n",
            ),
            (r"\b(?:signo )?punto y coma\b", ";"),
            (r"\bsigno dos puntos\b|^dos puntos\.?$", ":"),
            (
                r"\b(lista|ejemplo|nota|siguiente|resultado|atención|pasos) dos puntos\b",
                "$1:",
            ),
            (r"\babrir interrogaci[oó]n\b", "¿"),
            (
                r"\b(?:cerrar interrogaci[oó]n|signo de interrogaci[oó]n)\b",
                "?",
            ),
            (r"\babrir exclamaci[oó]n\b", "¡"),
            (
                r"\b(?:cerrar exclamaci[oó]n|signo de exclamaci[oó]n)\b",
                "!",
            ),
            (r"\b(?:abre|abrir) par[eé]ntesis\b", "("),
            (r"\b(?:cierra|cerrar) par[eé]ntesis\b", ")"),
        ];
        for (pattern, replacement) in punctuation {
            value = replace_ci(&value, pattern, replacement);
        }
    }

    if math_symbols {
        value = replace_ci(&value, r"\bpor ciento\b", "%");
    }
    if format_numbers {
        value = normalize_spanish_numbers(&value);
        value = normalize_numeric_phrases(&value);
        value = normalize_ruc(&value);
    }

    if math_symbols {
        let explicit = [
            (r"\bra[ií]z cuadrada de\b", "√"),
            (r"\bmultiplicado por\b", "×"),
            (r"\bdividido (?:entre|por)\b", "÷"),
            (r"\bsigno m[aá]s\b", "+"),
            (r"\bsigno menos\b", "−"),
            (r"\bsigno igual\b", "="),
            (r"\bpor ciento\b", "%"),
        ];
        for (pattern, replacement) in explicit {
            value = replace_ci(&value, pattern, replacement);
        }
        // Restrict shorthand powers to isolated expressions or explicit math cues.
        value = replace_ci(&value, r"^(\d+|[xyz]) a la (\d+)\.?$", "$1 ^ $2");
        value = replace_ci(&value, r"\b(potencia de|ecuaci[oó]n|exponente de) (\d+|[xyz]) a la (\d+)\b", "$1 $2 ^ $3");
        value = normalize_powers(&value);
        value = replace_ci(&value, r"\) por (\d+|\()", ") × $1");
        value = replace_ci(&value, r"(\d+) por \(", "$1 × (");
        value = replace_ci(&value, r"^(\d+) por (\d+)\.?$", "$1 × $2");
        value = replace_ci(
            &value,
            r"\b(\d+) por (\d+)\s*,?\s+(igual(?: a)?|=)\s+(\d+)\b",
            "$1 × $2 = $4",
        );
        value = normalize_logarithms(&value);
        value = normalize_equations(&value);
        value = normalize_fractions_and_roots(&value);
        value = normalize_math_equality(&value);
        value = normalize_numeric_comparisons(&value);
    }

    // Spoken punctuation is applied after math parsing, so an explicitly
    // dictated full stop cannot be mistaken for an ASR-inserted interruption.
    if text_correction {
        value = replace_ci(&value, r"[,\.]?\s*\bsigno coma\b[,.]?", ",");
        value = replace_ci(&value, r"[,\.]?\s*\bsigno punto\b[,.]?", ".");
    }

    value = normalize_spacing(&value);
    if text_correction {
        if !value.contains(char::is_whitespace)
            && (value.contains('_') && !value.starts_with("log_")
                || value.contains("://")
                || value.contains('\\')
                || value.contains('@'))
        {
            return value;
        }
        if format_numbers && grammar!(r"^\d+[,.]\d+$").is_match(&value) {
            return value;
        }
        if math_symbols && !text.to_lowercase().contains("signo punto") {
            if let Some(expression) = value.strip_suffix('.') {
                if is_standalone_math_expression(expression) {
                    value.pop();
                }
            }
        }
        value = review_prose(&value);
        value = capitalize_sentences(&value);
        value = replace_ci(&value, r"\bLog([₀₁₂₃₄₅₆₇₈₉])", "log$1");
        value = replace_ci(&value, r"\bLog_\(", "log_(");
        value = replace_ci(&value, r"\bLog\(", "log(");
        if !is_standalone_math_expression(&value)
            && !matches!(
                value.as_str(),
                "=" | "+" | "−" | "×" | "÷" | "%" | "<" | ">" | "≥" | "≤"
            )
            && !value.ends_with(['.', '!', '?', ':', ';', ',', '…', '*'])
            && !matches!(value.as_str(), "\"" | "'")
        {
            value.push('.');
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contextual_symbols_and_names() {
        for (input, expected) in [
            ("El guitarrista Slash toca muy bien.", "El guitarrista Slash toca muy bien."),
            ("El precio es veinte coma cinco", "El precio es 20,5."),
            ("tres coma cero cinco", "3,05"),
            ("abre paréntesis tres más dos cierra paréntesis por cuatro", "(3 + 2) × 4"),
            ("dos a la ocho", "2⁸"),
            ("llego a la una", "Llego a la una."),
            ("el archivo se llama vozbit punto exe", "El archivo se llama vozbit.exe."),
            ("archivo punto txt", "archivo.txt"),
            ("el punto de vista", "El punto de vista."),
            ("foo_bar.py", "foo_bar.py"),
            ("hola signo coma cómo estás?", "Hola, ¿cómo estás?"),
            ("a slash b", "a/b"),
            ("quiero que coma hoy", "Quiero que coma hoy."),
        ] {
            assert_eq!(format_transcript(input, "es", true, true, true), expected, "{input}");
        }
    }

    #[test]
    fn protects_technical_content_and_literal_phrases() {
        for (input, expected) in [
            (
                "https://ejemplo.pe/dos/slash",
                "https://ejemplo.pe/dos/slash",
            ),
            (
                "usa C:\\dos\\archivo.txt y prueba",
                "Usa C:\\dos\\archivo.txt y prueba.",
            ),
            ("miVariable guion bajo dos", "miVariable_dos"),
            ("a slash b slash c", "a/b/c"),
            ("precio signo igual 3.14", "Precio = 3.14."),
            ("tres por cuatro igual a doce", "3 × 4 = 12"),
            ("tres por cuatro.", "3 × 4"),
            ("signo más.", "+"),
            ("signo igual.", "="),
            ("signo barra.", "/"),
            (
                "escribe comilla doble hola comilla doble",
                "Escribe \"hola\".",
            ),
            (
                "hola signo punto un if abrir paréntesis x cerrar paréntesis",
                "Hola. if (x)",
            ),
            ("tengo dos puntos a favor", "Tengo 2 puntos a favor."),
            ("lista dos puntos pan y café", "Lista: pan y café."),
            (
                "mi correo es ana.dos@ejemplo.pe",
                "Mi correo es ana.dos@ejemplo.pe.",
            ),
            ("hola signo coma amigo", "Hola, amigo."),
            ("Nombre guión bajo usuario.", "Nombre_usuario"),
            ("3 por 4 igual a 12.", "3 × 4 = 12"),
            ("3 por 4 igual a 12 signo punto", "3 × 4 = 12."),
            (
                "Abrir interrogación como está cerrar interrogación.",
                "¿Cómo está?",
            ),
            ("O la signo como amigo.", "Hola, amigo."),
            ("hola signo como equipo", "Hola, equipo."),
            ("un signo como este", "Un signo como este."),
            ("tú o la otra persona", "Tú o la otra persona."),
            ("gracias!", "¡Gracias!"),
            ("dos por ciento", "2%"),
            ("pasé por dos calles", "Pasé por 2 calles."),
            ("ver 2026-12-23 y 0.6.7", "Ver 2026-12-23 y 0.6.7."),
            (
                "prueba punto y aparte segunda línea",
                "Prueba.\nSegunda línea.",
            ),
            ("hola. signo punto siguiente", "Hola. Siguiente."),
            (
                "abrir interrogación qué tal cerrar interrogación?",
                "¿Qué tal?",
            ),
            (
                "la pregunta es cómo funciona",
                "La pregunta es cómo funciona.",
            ),
            (
                "escribe \u{60}dos más dos\u{60} y dos más dos",
                "Escribe \u{60}dos más dos\u{60} y 2 + 2.",
            ),
        ] {
            assert_eq!(
                format_transcript(input, "es", true, true, true),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn signs_in_prose_and_technical_spans() {
        for (input, expected) in [
            ("signo asterisco", "*"),
            ("signo guión", "-"),
            ("guión bajo", "_"),
            ("slash", "/"),
            ("barra invertida", "\\"),
            ("signo multiplicación", "×"),
            ("signo suma", "+"),
            ("signo resta", "−"),
            ("nombre guion bajo usuario", "nombre_usuario"),
            ("abre comillas hola mundo cierra comillas", "«Hola mundo»."),
            (
                "hola, signo coma equipo. abrir exclamación gracias cerrar exclamación.",
                "Hola, equipo. ¡Gracias!",
            ),
            ("cómo estás?", "¿Cómo estás?"),
            ("bien, pero. quiero seguir", "Bien, pero quiero seguir."),
            (
                "el guion de la película es bueno",
                "El guion de la película es bueno.",
            ),
            (
                "el archivo es prueba_2.txt y 3 más 4 igual a 7",
                "El archivo es prueba_2.txt y 3 + 4 = 7.",
            ),
            (
                "usa mi guion bajo dato y 3 más 4 igual 7",
                "Usa mi_dato y 3 + 4 = 7.",
            ),
            (
                "visita https://ejemplo.pe/a_b y usa 3.14",
                "Visita https://ejemplo.pe/a_b y usa 3.14.",
            ),
        ] {
            assert_eq!(
                format_transcript(input, "es", true, true, true),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn spoken_punctuation_is_rendered() {
        assert_eq!(
            format_transcript(
                "hola signo coma cómo estás signo de interrogación",
                "es",
                true,
                true,
                true
            ),
            "Hola, ¿cómo estás?"
        );
    }

    #[test]
    fn spanish_numbers_are_grouped() {
        assert_eq!(
            format_transcript(
                "tengo dos mil trescientos cuarenta y cinco archivos",
                "es",
                true,
                true,
                true
            ),
            "Tengo 2345 archivos."
        );
    }

    #[test]
    fn common_math_is_converted_only_between_numbers() {
        assert_eq!(
            format_transcript("dos más dos es igual a cuatro", "es", true, true, true),
            "2 + 2 = 4"
        );
        assert_eq!(
            format_transcript("quiero más tiempo", "es", true, true, true),
            "Quiero más tiempo."
        );
    }

    #[test]
    fn articles_are_not_forced_to_digits() {
        assert_eq!(
            format_transcript("un documento", "es", true, true, true),
            "Un documento."
        );
    }

    #[test]
    fn grouped_ruc_is_joined_without_joining_unrelated_lists() {
        assert_eq!(
            format_transcript(
                "El Rook viene a ser 10, 40, 90, 27, 27 y 6",
                "es",
                true,
                true,
                true
            ),
            "El RUC viene a ser 10409027276."
        );
        assert_eq!(
            format_transcript("Compré 10, 40 y 90 unidades", "es", true, true, true),
            "Compré 10, 40 y 90 unidades."
        );
        assert_eq!(
            format_transcript("El Rook viene a ser 10, 40 y 90", "es", true, true, true),
            "El Rook viene a ser 10, 40 y 90."
        );
    }

    #[test]
    fn dictated_equation_uses_operators_and_variables() {
        assert_eq!(
            format_transcript(
                "La ecuación es 13x más 4, menos 12x, igual a 0",
                "es",
                true,
                true,
                true
            ),
            "La ecuación es 13x + 4 - 12x = 0."
        );
    }

    #[test]
    fn logarithm_with_spoken_base_has_readable_notation() {
        assert_eq!(
            format_transcript("logaritmo en base 4 de 16", "es", true, true, true),
            "log₄(16)"
        );
        assert_eq!(
            format_transcript("aridmo en base 4, ^ las 16", "es", true, true, true),
            "log₄(16)"
        );
        assert_eq!(
            format_transcript(
                "logaritmo de base cuatro a la dieciséis igual a dieciséis",
                "es",
                true,
                true,
                true
            ),
            "log₄(16) = 16"
        );
        assert_eq!(
            format_transcript(
                "logaritmo de base 4 a la 16, igual a la 16",
                "es",
                true,
                true,
                true
            ),
            "log₄(16) = 16"
        );
        assert_eq!(
            format_transcript(
                "logaritmo en base dos de treinta y dos",
                "es",
                true,
                true,
                true
            ),
            "log₂(32)"
        );
        assert_eq!(
            format_transcript(
                "logaritmo de cuatro en base treinta y dos",
                "es",
                true,
                true,
                true
            ),
            "log₃₂(4)"
        );
        assert_eq!(
            format_transcript(
                "logaritmo de uno en base de raíz de cuatro",
                "es",
                true,
                true,
                true
            ),
            "log_(√4)(1)"
        );
        assert_eq!(
            format_transcript("logaritmo de dos", "es", true, true, true),
            "log(2)"
        );
        assert_eq!(
            format_transcript(
                "logaritmo de dos en base a dos elevado a treinta y dos",
                "es",
                true,
                true,
                true
            ),
            "log_(2³²)(2)"
        );
        assert_eq!(
            format_transcript("log_2(32)", "es", true, true, true),
            "log₂(32)"
        );
    }

    #[test]
    fn mixed_formulas_keep_dictated_order_without_claiming_they_are_true() {
        let spoken = "Bien, ahora vamos a practicar las ecuaciones. Vendría a ser 2 ^ la 8 igual log_2(32) = 0, 3x + 2, 3x + 4 = 0. Potencia de 2 ^ 8.";
        let expected = "Bien, ahora vamos a practicar las ecuaciones. Vendría a ser 2⁸ = log₂(32) = 0, 3x + 2, 3x + 4 = 0. Potencia de 2⁸.";
        assert_eq!(format_transcript(spoken, "es", true, true, true), expected);
        assert_eq!(
            format_transcript(
                "Escribo logaritmo de dos y después 3x más cuatro igual a cero",
                "es",
                true,
                true,
                true
            ),
            "Escribo log(2) y después 3x + 4 = 0."
        );
        assert_eq!(
            format_transcript("esta cosa es igual a esta", "es", true, true, true),
            "Esta cosa es igual a esta."
        );
    }

    #[test]
    fn powers_and_equation_interruption_preserve_meaning() {
        assert_eq!(
            format_transcript("dos elevado a ocho", "es", true, true, true),
            "2⁸"
        );
        assert_eq!(
            format_transcript("cuatro ^ la treinta y dos", "es", true, true, true),
            "4³²"
        );
        assert_eq!(
            format_transcript("x al cuadrado más uno igual cero", "es", true, true, true),
            "x² + 1 = 0"
        );
        assert_eq!(
            format_transcript("12x menos 0. Más 4x igual 0", "es", true, true, true),
            "12x - 0 + 4x = 0"
        );
        assert_eq!(
            format_transcript(
                "12x menos 0 signo punto más 4x igual 0",
                "es",
                true,
                true,
                true
            ),
            "12x - 0. Más 4x = 0."
        );
        assert_eq!(
            format_transcript("logaritmo de 4 ^ la 32", "es", true, true, true),
            "log(4³²)"
        );
    }

    #[test]
    fn everyday_equality_is_not_changed_to_an_operator() {
        assert_eq!(
            format_transcript("esta cosa es igual a esta", "es", true, true, true),
            "Esta cosa es igual a esta."
        );
        assert_eq!(
            format_transcript("A es igual a B", "es", true, true, true),
            "A es igual a B."
        );
        assert_eq!(
            format_transcript(
                "este resultado es igual al anterior",
                "es",
                true,
                true,
                true
            ),
            "Este resultado es igual al anterior."
        );
        assert_eq!(
            format_transcript("cinco es mayor o igual que cuatro", "es", true, true, true),
            "5 ≥ 4"
        );
        assert_eq!(
            format_transcript("dos es igual a dos", "es", true, true, true),
            "2 = 2"
        );
        assert_eq!(
            format_transcript("signo igual", "es", true, true, true),
            "="
        );
        assert_eq!(
            format_transcript("doble igual", "es", true, true, true),
            "=="
        );
        assert_eq!(
            format_transcript("esta cosa es igual a esta", "es", true, true, false),
            "Esta cosa es igual a esta."
        );
        assert_eq!(
            format_transcript("dos más dos es igual a cuatro", "es", true, true, false),
            "2 más 2 es igual a 4."
        );
    }

    #[test]
    fn fractions_and_roots_are_not_applied_to_ordinary_prose() {
        assert_eq!(
            format_transcript("uno sobre raíz de cuatro", "es", true, true, true),
            "1/√4"
        );
        assert_eq!(
            format_transcript("tres sobre cuatro", "es", true, true, true),
            "3/4"
        );
        assert_eq!(
            format_transcript("hablamos sobre cuatro temas", "es", true, true, true),
            "Hablamos sobre 4 temas."
        );
    }

    #[test]
    fn never_guess_a_different_coefficient_or_incomplete_ruc() {
        assert_eq!(
            format_transcript(
                "la ecuación es 3x más 4 menos 13x igual a 0",
                "es",
                true,
                true,
                true
            ),
            "La ecuación es 3x + 4 - 13x = 0."
        );
        assert_eq!(
            format_transcript("RUC es 40, 90, 27, 27, 0", "es", true, true, true),
            "RUC es 40, 90, 27, 27, 0."
        );
    }

    #[test]
    fn explicit_code_commands_do_not_require_a_profile() {
        assert_eq!(
            format_transcript(
                "miVariable signo igual 4 abrir llaves cerrar llaves",
                "es",
                true,
                true,
                true
            ),
            "miVariable = 4 { }"
        );
        assert_eq!(
            format_transcript(
                "sangría miVariable signo igual número dos",
                "es",
                true,
                true,
                true
            ),
            "    miVariable = 2"
        );
        assert_eq!(
            format_transcript(
                "palabra clave if abrir paréntesis x mayor que 0 cerrar paréntesis abrir llaves",
                "es",
                true,
                true,
                true
            ),
            "if (x > 0) {"
        );
        assert_eq!(
            format_transcript(
                "unif abrir paréntesis x cerrar paréntesis",
                "es",
                true,
                true,
                true
            ),
            "if (x)"
        );
    }

    #[test]
    fn reported_transcript_is_corrected_without_changing_its_opening() {
        let input = "Hola hola, hola campeón hola. ¿Qué hagas una especie de anotación? El Rook viene a ser 10, 40, 90, 27, 27 y 6. Y la parte de la ecuación es 13x más 4, menos 12x, igual a 0. La otra vendría a ser lo de aridmo en base 4, ^ las 16.";
        let expected = "Hola hola, hola campeón hola. ¿Qué hagas una especie de anotación? El RUC viene a ser 10409027276. Y la parte de la ecuación es 13x + 4 - 12x = 0. La otra vendría a ser lo de log₄(16).";
        assert_eq!(format_transcript(input, "es", true, true, true), expected);
    }
}
