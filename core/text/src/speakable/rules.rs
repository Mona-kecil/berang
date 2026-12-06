use std::sync::LazyLock;

use fancy_regex::{Captures, Regex, RegexBuilder};

use super::UrlStyle;
use super::numbers::{
    MONTHS, digits_words, fraction_words, int_words, num_words, one, ordinal_words, plural, tens,
    year_words,
};

pub struct Match<'t> {
    pub src: &'t str,
    caps: Captures<'t>,
    urls: UrlStyle,
}

impl<'t> Match<'t> {
    pub fn new(src: &'t str, caps: Captures<'t>, urls: UrlStyle) -> Self {
        Self { src, caps, urls }
    }

    fn whole(&self) -> &'t str {
        self.caps.get(0).map_or("", |m| m.as_str())
    }

    fn start(&self) -> usize {
        self.caps.get(0).map_or(0, |m| m.start())
    }

    fn end(&self) -> usize {
        self.caps.get(0).map_or(0, |m| m.end())
    }

    fn group(&self, i: usize) -> &'t str {
        self.caps.get(i).map_or("", |m| m.as_str())
    }

    fn named(&self, name: &str) -> Option<&'t str> {
        self.caps.name(name).map(|m| m.as_str())
    }

    fn required(&self, name: &str) -> &'t str {
        self.named(name).unwrap_or("")
    }
}

type Say = fn(&Match) -> String;

pub struct Rule {
    pub regex: Regex,
    pub say: Say,
}

type Spec = (String, Say);

fn rule(pattern: &str, say: Say) -> Spec {
    (pattern.to_string(), say)
}

fn compile((pattern, say): &Spec) -> Rule {
    let regex = RegexBuilder::new(pattern)
        .backtrack_limit(50_000_000)
        .build()
        .unwrap_or_else(|e| panic!("rule {pattern}: {e}"));
    Rule { regex, say: *say }
}

const TLD: &str = "(?:com|org|net|io|dev|ai|app|co|edu|gov|me|xyz|sh|so|gg)";
const NUM: &str = r"\d{1,3}(?:,\d{3})+(?:\.\d+)?|\d+(?:\.\d+)?";
const UNIT_SYMBOLS: &str = r"km/h|°[CF]|°|kHz|MHz|GHz|mph|lbs|tbsp|tsp|ms|km|cm|mm|kg|mg|ml|mL|lb|GB|MB|KB|TB|Hz|ft|oz|in\.|m(?=\s+[a-z])";
const FRACTION_GLYPHS: &str = "[½⅓⅔¼¾⅕⅛⅜⅝⅞]";

fn currency(sym: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match sym {
        "€" => ("euro", "euros", "cent", "cents"),
        "£" => ("pound", "pounds", "penny", "pence"),
        "¥" => ("yen", "yen", "", ""),
        _ => ("dollar", "dollars", "cent", "cents"),
    }
}

fn scale_word(scale: &str) -> &'static str {
    match scale {
        "k" | "K" | "thousand" => "thousand",
        "M" | "million" => "million",
        "B" | "billion" => "billion",
        _ => "trillion",
    }
}

fn rupiah_scale(scale: &str) -> &'static str {
    match scale {
        "rb" | "ribu" | "k" | "K" => "thousand",
        "jt" | "juta" => "million",
        "M" | "miliar" => "billion",
        _ => "trillion",
    }
}

fn unit(symbol: &str) -> (&'static str, &'static str) {
    match symbol {
        "ms" => ("millisecond", "milliseconds"),
        "km" => ("kilometer", "kilometers"),
        "cm" => ("centimeter", "centimeters"),
        "mm" => ("millimeter", "millimeters"),
        "kg" => ("kilogram", "kilograms"),
        "mg" => ("milligram", "milligrams"),
        "lb" | "lbs" => ("pound", "pounds"),
        "GB" => ("gigabyte", "gigabytes"),
        "MB" => ("megabyte", "megabytes"),
        "KB" => ("kilobyte", "kilobytes"),
        "TB" => ("terabyte", "terabytes"),
        "Hz" => ("hertz", "hertz"),
        "kHz" => ("kilohertz", "kilohertz"),
        "MHz" => ("megahertz", "megahertz"),
        "GHz" => ("gigahertz", "gigahertz"),
        "mph" => ("mile per hour", "miles per hour"),
        "km/h" => ("kilometer per hour", "kilometers per hour"),
        "m" => ("meter", "meters"),
        "°C" => ("degree Celsius", "degrees Celsius"),
        "°F" => ("degree Fahrenheit", "degrees Fahrenheit"),
        "°" => ("degree", "degrees"),
        "ft" => ("foot", "feet"),
        "in." => ("inch", "inches"),
        "oz" => ("ounce", "ounces"),
        "tsp" => ("teaspoon", "teaspoons"),
        "tbsp" => ("tablespoon", "tablespoons"),
        "ml" | "mL" => ("milliliter", "milliliters"),
        _ => ("", ""),
    }
}

const ABBREVIATIONS: &[(&str, &str)] = &[
    ("Mr.", "Mister"),
    ("Mrs.", "Missus"),
    ("Ms.", "Miz"),
    ("Prof.", "Professor"),
    ("Jr.", "Junior"),
    ("Sr.", "Senior"),
    ("vs.", "versus"),
    ("etc.", "et cetera"),
    ("e.g.", "for example"),
    ("i.e.", "that is"),
    ("approx.", "approximately"),
    ("Inc.", "Inc"),
    ("Ltd.", "Limited"),
    ("Co.", "Co"),
    ("Corp.", "Corp"),
    ("Fig.", "figure"),
    ("Ave.", "Avenue"),
    ("Blvd.", "Boulevard"),
    ("Jan.", "January"),
    ("Feb.", "February"),
    ("Aug.", "August"),
    ("Sept.", "September"),
    ("Oct.", "October"),
    ("Nov.", "November"),
    ("Dec.", "December"),
    ("Gov.", "Governor"),
    ("Sen.", "Senator"),
    ("Rep.", "Representative"),
    ("Pres.", "President"),
    ("Gen.", "General"),
    ("Col.", "Colonel"),
    ("Maj.", "Major"),
    ("Capt.", "Captain"),
    ("Lt.", "Lieutenant"),
    ("Sgt.", "Sergeant"),
    ("Adm.", "Admiral"),
    ("Rev.", "Reverend"),
    ("Fr.", "Father"),
    ("Hon.", "Honorable"),
    ("Mt.", "Mount"),
    ("Rd.", "Road"),
    ("Ph.D.", "P H D"),
    ("Dept.", "Department"),
    ("Univ.", "University"),
    ("w/o", "without"),
    ("w/", "with"),
    ("and/or", "and or"),
];

fn abbreviation(key: &str) -> Option<&'static str> {
    ABBREVIATIONS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

fn reference(key: &str) -> &'static str {
    match key {
        "p." => "page",
        "pp." => "pages",
        "ch." | "Ch." => "chapter",
        "vol." | "Vol." => "volume",
        "§" => "section",
        _ => "sections",
    }
}

fn fraction_glyph(glyph: &str) -> (i64, i64) {
    match glyph {
        "½" => (1, 2),
        "⅓" => (1, 3),
        "⅔" => (2, 3),
        "¼" => (1, 4),
        "¾" => (3, 4),
        "⅕" => (1, 5),
        "⅛" => (1, 8),
        "⅜" => (3, 8),
        "⅝" => (5, 8),
        _ => (7, 8),
    }
}

const REGNAL: &str = "Henry Edward George William Louis Charles Elizabeth James Richard John Paul Pius Leo Benedict \
    Gregory Innocent Clement Alexander Frederick Philip Ferdinand Napoleon Peter Catherine Mary Nicholas Constantine \
    Ramesses Ivan Wilhelm Ludwig Gustav Carlos Juan Pedro Victor Umberto Alfonso Rama Mehmed Suleiman Selim Anne \
    Stephen David Robert Urban Boniface Sixtus Felix Martin Julius Adrian Celestine Honorius";
const ROMAN_WORDS: &str = "Chapter Part Book Volume Act Scene Section Article Phase Stage Type Class Level Title \
    Appendix Annex Psalm Grade Category Tier Round Season Episode War Unit Lesson Canto Movement";

fn roman_value(c: char) -> i64 {
    match c {
        'V' => 5,
        'X' => 10,
        _ => 1,
    }
}

fn symbol_words(sym: &str) -> &'static str {
    match sym {
        "±" => "plus or minus ",
        "≈" => "about ",
        "−" | "-" => "minus ",
        "©" => "copyright ",
        "@" => "at ",
        "#" => "hashtag ",
        _ => "",
    }
}

fn emoji_words(emoji: &str) -> &'static str {
    match emoji {
        "❤" | "♥" => "love",
        "👍" => "thumbs up",
        _ => "",
    }
}

fn int(s: &str) -> i64 {
    s.parse().unwrap_or(0)
}

fn domain(url: &str) -> String {
    let bare = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let bare = bare.strip_prefix("www.").unwrap_or(bare);
    let host = bare
        .split('/')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    host.replace('.', " dot ")
}

fn link(m: &Match) -> String {
    match m.urls {
        UrlStyle::Skip => String::new(),
        UrlStyle::Domain => format!("link to {}", domain(m.whole())),
    }
}

fn month(token: &str) -> &'static str {
    let t: String = token
        .trim_matches('.')
        .chars()
        .take(3)
        .collect::<String>()
        .to_lowercase();
    MONTHS
        .iter()
        .find(|m| m[..3].to_lowercase() == t)
        .copied()
        .unwrap_or("")
}

/// How far a rule looks for the word before or after its match.
const NEIGHBOR_CHARS: usize = 64;

fn previous_word(src: &str, i: usize) -> Option<&str> {
    let start = src[..i]
        .char_indices()
        .rev()
        .take(NEIGHBOR_CHARS)
        .last()
        .map_or(i, |(b, _)| b);
    src[start..i].split_whitespace().next_back()
}

fn next_word_first(src: &str, i: usize) -> Option<char> {
    src[i..]
        .chars()
        .take(NEIGHBOR_CHARS)
        .find(|c| !c.is_whitespace())
}

fn int_say(word: &str) -> String {
    let s = word.replace(',', "");
    let grouped = word.contains(',');
    if s.chars().count() >= 7 && !grouped {
        return digits_words(&s);
    }
    let Ok(n) = s.parse::<i64>() else {
        return digits_words(&s);
    };
    if (1100..=2099).contains(&n) && !grouped {
        return year_words(n);
    }
    int_words(n)
}

fn join_digits(s: &str, sep: &str) -> String {
    s.chars().map(String::from).collect::<Vec<_>>().join(sep)
}

fn dotted_words(s: &str) -> String {
    s.split('.')
        .map(num_words)
        .collect::<Vec<_>>()
        .join(" point ")
}

static EUROPEAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{1,3}(?:\.\d{3})+(?:,\d{1,2})?$").expect("european amount"));
static PHONE_GROUPS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\+?\d+").expect("phone groups"));
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| compile_in_parallel(&specs()));

fn compile_in_parallel(specs: &[Spec]) -> Vec<Rule> {
    let per_thread = specs
        .len()
        .div_ceil(std::thread::available_parallelism().map_or(1, |n| n.get()));
    std::thread::scope(|scope| {
        let workers: Vec<_> = specs
            .chunks(per_thread)
            .map(|part| scope.spawn(move || part.iter().map(compile).collect::<Vec<_>>()))
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("a rule compiles"))
            .collect()
    })
}

/// Every rule, in the order that settles a tie.
pub fn rules() -> &'static [Rule] {
    &RULES
}

fn specs() -> Vec<Spec> {
    let mut abbreviations: Vec<&str> = ABBREVIATIONS.iter().map(|(k, _)| *k).collect();
    abbreviations.sort_by_key(|k| std::cmp::Reverse(k.chars().count()));
    let abbreviation_pattern = format!(
        r"(?<!\w)(?:{})(?=[\s,;:)]|$)",
        abbreviations
            .iter()
            .map(|k| fancy_regex::escape(k).to_string())
            .collect::<Vec<_>>()
            .join("|")
    );

    vec![
        rule(r"(?ms:^```.*?^```[ \t]*$)", |_| "Code block.".into()),
        rule(r"!\[([^\]]*)\]\([^)]*\)", |m| {
            if m.group(1).is_empty() { String::new() } else { format!("image, {}", m.group(1)) }
        }),
        rule(r"\[([^\]]+)\]\([^)]*\)", |m| m.group(1).into()),
        rule(r"\[(?:\d+|[a-z]|citation needed|note \d+)\]", |_| String::new()),
        rule(r"`([^`\n]+)`", |m| {
            if m.group(1).split_whitespace().count() <= 3 { m.group(1).into() } else { "code".into() }
        }),
        rule(r"\b[\w.+-]+@[\w-]+(?:\.[\w-]+)+\b", |_| "an email address".into()),
        rule(r#"\b(?:https?://|www\.)[^\s<>()\[\]]*[^\s<>()\[\].,;:!?'"]"#, link),
        rule(
            &[
                r"\b[a-z0-9-]+(?:\.[a-z0-9-]+)*\.",
                TLD,
                r#"(?:/[^\s<>()]*[^\s<>().,;:!?'"])?(?![\w.]*\w)"#,
            ]
            .concat(),
            link,
        ),
        rule(r"\b(?=[A-Fa-f0-9-]*\d)(?=[A-Fa-f0-9-]*[A-Fa-f])[A-Fa-f0-9]{8,}(?:-[A-Fa-f0-9]{4,})*\b", |_| String::new()),
        rule(r"(?m:^#{1,6}[ \t]+)", |_| "\n\n".into()),
        rule(r"(?m:^[ \t]*(?:[-*+•]|\d+[.)])[ \t]+)", |_| "\n\n".into()),
        rule(r"(?m:^>[ \t]?)", |_| String::new()),
        rule(r"\*\*|__|(?<!\w)\*(?=\S)|(?<=\S)\*(?!\w)", |_| String::new()),
        rule(r"(?<=[a-z])-\n(?=[a-z])", |_| String::new()),
        rule(r"\n[ \t]*\n\s*", |_| "\n\n".into()),
        rule(r"[ \t]*\n[ \t]*", |_| " ".into()),
        rule(
            r"(?:\+\d{1,3}[\s.-]?)?(?:\(\d{2,4}\)\s?|\b\d{3,4}[\s.-])\d{3,4}[\s.-]\d{4}\b|\b\d{3}-\d{4}\b",
            |m| {
                let groups: Vec<String> = PHONE_GROUPS
                    .find_iter(m.whole())
                    .filter_map(Result::ok)
                    .map(|g| {
                        let g = g.as_str();
                        let plus = if g.starts_with('+') { "plus " } else { "" };
                        format!("{plus}{}", digits_words(g.trim_start_matches('+')))
                    })
                    .collect();
                groups.join(", ")
            },
        ),
        rule(
            r"\b(?:Rp\.?|IDR)\s?(?<amt>\d{1,3}(?:\.\d{3})+|\d+)(?:,\d{1,2})?(?:\s?(?<scale>rb|ribu|jt|juta|miliar|triliun|[kKMT])\b)?",
            |m| {
                let mut out = int_words(int(&m.required("amt").replace('.', "")));
                if let Some(scale) = m.named("scale") {
                    out.push(' ');
                    out.push_str(rupiah_scale(scale));
                }
                out + " rupiah"
            },
        ),
        rule(
            &[
                r"(?<sym>[$€£¥])\s?(?<amt>\d{1,3}(?:\.\d{3})+,\d{1,2}|\d{1,3}(?:\.\d{3}){2,}|",
                NUM,
                r")(?:\s?(?<scale>[kKMBT]\b|thousand|million|billion|trillion))?",
            ]
            .concat(),
            |m| {
                let sym = m.required("sym");
                let (one_unit, many, sub1, subn) = currency(sym);
                let mut amount = m.required("amt").to_string();
                if EUROPEAN.is_match(&amount).unwrap_or(false)
                    && (amount.contains(',') || amount.matches('.').count() > 1 || sym == "€")
                {
                    amount = amount.replace('.', "").replace(',', ".");
                }
                if let Some(scale) = m.named("scale") {
                    return format!("{} {} {many}", num_words(&amount), scale_word(scale));
                }
                let cleaned = amount.replace(',', "");
                let (whole, cents) = match cleaned.split_once('.') {
                    Some((w, c)) => (w, Some(c)),
                    None => (cleaned.as_str(), None),
                };
                let mut out = format!("{} {}", int_words(int(whole)), if whole == "1" { one_unit } else { many });
                if let Some(cents) = cents
                    && int(cents) != 0
                    && !sub1.is_empty()
                {
                    let c = int(&format!("{cents}00").chars().take(2).collect::<String>());
                    out.push_str(&format!(" and {} {}", int_words(c), if c == 1 { sub1 } else { subn }));
                }
                out
            },
        ),
        rule(
            &[
                r"\b(?<mon>(?:Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept?|Oct|Nov|Dec)\.?|January|February|March|April|May|June|July|August|September|October|November|December)\s(?<d>[12]?\d|3[01])(?!\d|[.,]\d|:)\b(?:,\s(?<y>1[1-9]\d\d|20\d\d)\b(?![-%:]|\.\d|\s?(?:",
                UNIT_SYMBOLS,
                r")(?![\w/])))?",
            ]
            .concat(),
            |m| {
                let date = format!("{} {}", month(m.required("mon")), ordinal_words(int(m.required("d"))));
                match m.named("y") {
                    Some(y) => format!("{date}, {}", year_words(int(y))),
                    None => date,
                }
            },
        ),
        rule(r"\b(\d{4})-(\d{2})-(\d{2})\b", |m| {
            let (y, mo, d) = (int(m.group(1)), int(m.group(2)), int(m.group(3)));
            if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
                return m.whole().into();
            }
            format!("{} {}, {}", MONTHS[(mo - 1) as usize], ordinal_words(d), year_words(y))
        }),
        rule(
            &[
                r"(?<![\w.,:/-])(\d{1,4})-(\d{1,4})(?:\s?(?<u>%|",
                UNIT_SYMBOLS,
                r")(?![\w/])|(?![\w:/-]|[.,]\d))",
            ]
            .concat(),
            |m| {
                let unit_words = match m.named("u") {
                    Some("%") => " percent".to_string(),
                    Some(u) => format!(" {}", unit(u).1),
                    None => String::new(),
                };
                format!("{} to {}{unit_words}", int_say(m.group(1)), int_say(m.group(2)))
            },
        ),
        rule(r"\b(?<h>[01]?\d|2[0-3]):(?<m>[0-5]\d)(?:\s?(?<ap>[AaPp]\.?[Mm]\.?))?(?![\w:])", |m| {
            let minutes = m.required("m");
            let ap = m.named("ap");
            let mut out = int_words(int(m.required("h")));
            if minutes != "00" {
                out.push(' ');
                if minutes.starts_with('0') {
                    out.push_str(&format!("oh {}", one(int(minutes))));
                } else {
                    out.push_str(&int_words(int(minutes)));
                }
            } else if ap.is_none() {
                out.push_str(" o'clock");
            }
            if let Some(ap) = ap {
                out.push_str(if ap.starts_with(['a', 'A']) { " A M" } else { " P M" });
            }
            out
        }),
        rule(&[r"(?<approx>~)?(?<n>", NUM, r")\s?%"].concat(), |m| {
            format!("{}{} percent", if m.named("approx").is_some() { "about " } else { "" }, num_words(m.required("n")))
        }),
        rule(
            &[
                r"(?:\b(?<w>\d+)(?:\s(?=[1-9]/)|(?=",
                FRACTION_GLYPHS,
                r")))?(?:(?<![\w/])(?<n>[1-9])/(?<d>[2-9]|1[0-6])(?![\w/])|(?<v>",
                FRACTION_GLYPHS,
                r"))(?:\s?(?<u>",
                UNIT_SYMBOLS,
                r")(?![\w/]))?",
            ]
            .concat(),
            |m| {
                let whole = m.named("w").map(|w| format!("{} and ", int_words(int(w)))).unwrap_or_default();
                let (n, d) = match m.named("v") {
                    Some(v) => fraction_glyph(v),
                    None => (int(m.required("n")), int(m.required("d"))),
                };
                let unit = m.named("u").map(unit);
                if let Some(unit) = unit
                    && whole.is_empty()
                {
                    return if n == 1 && d == 2 {
                        format!("half a {}", unit.0)
                    } else {
                        format!("{} of a {}", fraction_words(n, d), unit.0)
                    };
                }
                let said = if !whole.is_empty() && n == 1 && (d == 2 || d == 4) {
                    whole + if d == 2 { "a half" } else { "a quarter" }
                } else {
                    whole + &fraction_words(n, d)
                };
                said + &unit.map(|u| format!(" {}", u.1)).unwrap_or_default()
            },
        ),
        rule(r"\b24/7\b", |_| "twenty-four seven".into()),
        rule(r"\b(1[1-9]\d|20[0-9])0s\b|['’]([2-9])0s\b|\b([2-9])0s\b", |m| {
            if m.group(1).is_empty() {
                let d = if m.group(2).is_empty() { m.group(3) } else { m.group(2) };
                plural(tens(int(d)))
            } else {
                plural(&year_words(int(&format!("{}0", m.group(1)))))
            }
        }),
        rule(r"\b(\d+)\s?[x×]\s?(\d+)\b", |m| format!("{} by {}", int_words(int(m.group(1))), int_words(int(m.group(2))))),
        rule(r"\b(\d+(?:\.\d+)?)x\b", |m| format!("{} times", num_words(m.group(1)))),
        rule(&[r"(?<n>", NUM, r")\s?(?<u>", UNIT_SYMBOLS, r")(?![\w/])"].concat(), |m| {
            let (one_unit, many) = unit(m.required("u"));
            let n = m.required("n");
            format!("{} {}", num_words(n), if n == "1" { one_unit } else { many })
        }),
        rule(r"\b(\d+)(?:st|nd|rd|th)\b", |m| ordinal_words(int(m.group(1)))),
        rule(r"(?<![\d.])\d{1,3}(?:\.\d{3}){2,}(?:,\d+)?(?![\d.]*\d)", |m| {
            let parts: Vec<&str> = m.whole().split('.').collect();
            if parts.len() == 4 && parts.iter().all(|p| p.parse::<i64>().is_ok_and(|n| n <= 255)) {
                return parts.iter().map(|p| int_words(int(p))).collect::<Vec<_>>().join(" point ");
            }
            let (whole, frac) = match m.whole().split_once(',') {
                Some((w, f)) => (w, Some(f)),
                None => (m.whole(), None),
            };
            let digits = whole.replace('.', "");
            num_words(&match frac {
                Some(f) => format!("{digits}.{f}"),
                None => digits,
            })
        }),
        rule(r"\b[vV](\d+(?:\.\d+)+)\b", |m| format!("version {}", dotted_words(m.group(1)))),
        rule(r"\b(?<v>[vV])?(?<n>\d+\.\d+\.\d+(?:\.\d+)*)\b", |m| {
            format!("{}{}", if m.named("v").is_some() { "version " } else { "" }, dotted_words(m.required("n")))
        }),
        rule(r"(?<![\d.])\d+\.\d+(?![\d.])", |m| num_words(m.whole())),
        rule(r"\b(\d+)([A-Z])\b", |m| format!("{} {}", int_words(int(m.group(1))), m.group(2))),
        rule(r"#(\d+)\b", |m| {
            let n = int(m.group(1));
            format!("number {}", if (1000..=9999).contains(&n) { year_words(n) } else { int_words(n) })
        }),
        rule(r"\bNo\.(?=\s?\d)", |_| "number".into()),
        rule(r"\b\d{1,3}(?:,\d{3})+\b|\b\d+\b", |m| int_say(m.whole())),
        rule(r"(?<!\w)(?:pp?|[cC]h|[vV]ol)\.(?=\s?\d)|§§?(?=\s?\d)", |m| reference(m.whole()).into()),
        rule(r"\bDr\.", |m| {
            if next_word_first(m.src, m.end()).is_some_and(char::is_uppercase) { "Doctor".into() } else { "Drive".into() }
        }),
        rule(r"\bSt\.", |m| {
            let prev = previous_word(m.src, m.start()).and_then(|w| w.chars().next());
            if prev.is_some_and(|c| c.is_uppercase() || c.is_numeric()) {
                return "Street".into();
            }
            if next_word_first(m.src, m.end()).is_some_and(char::is_uppercase) { "Saint".into() } else { "Street".into() }
        }),
        rule(&abbreviation_pattern, |m| {
            let next = m.src[m.end()..].chars().next();
            let said = abbreviation(m.whole()).unwrap_or("");
            if matches!(m.whole(), "e.g." | "i.e.") && next != Some(',') { format!("{said}, ") } else { said.into() }
        }),
        rule(r"\b(?<w>[A-Z][a-z]+)\s(?<r>(?=[IVX])X{0,3}(?:IX|IV|V?I{0,3}))\b(?!['’-]\w)", |m| {
            let (word, numeral) = (m.required("w"), m.required("r"));
            let values: Vec<i64> = numeral.chars().map(roman_value).collect();
            let n: i64 = (0..values.len())
                .map(|i| if values[i] < values.get(i + 1).copied().unwrap_or(0) { -values[i] } else { values[i] })
                .sum();
            if REGNAL.split_whitespace().any(|w| w == word) {
                return format!("{word} the {}", ordinal_words(n));
            }
            if ROMAN_WORDS.split_whitespace().any(|w| w == word) || numeral.chars().count() > 1 {
                return format!("{word} {}", int_words(n));
            }
            m.whole().into()
        }),
        rule(r"\b([A-Z]{1,3})&([A-Z]{1,3})\b", |m| format!("{} and {}", join_digits(m.group(1), " "), join_digits(m.group(2), " "))),
        rule(r"\b(?:[A-Z]\.){2,}", |m| join_digits(&m.whole().replace('.', ""), " ")),
        rule(r"~(?=\d)", |_| "about ".into()),
        rule(r"(?:(?<=\d)|(?<=\d[a-z]{2}))\s?[–—]\s?(?=\d)", |_| " to ".into()),
        rule(
            r"[±≈™®]|©\s?|[−](?=\s?\d)|(?<![\w)-])-(?=\d+(?:\.\d+)?\s?[°%])|(?<![\w.])@(?=\w)|(?<![\S])#(?=[A-Za-z])(?![0-9a-fA-F]{3}(?:[0-9a-fA-F]{3})?\b)",
            |m| {
                let sym = m.whole().trim();
                if sym == "©" && previous_word(m.src, m.start()).is_some_and(|w| w.to_lowercase() == "copyright") {
                    return String::new();
                }
                symbol_words(sym).into()
            },
        ),
        rule(r"\s*(?:→|->|=>)\s*", |_| " to ".into()),
        rule(r"\s&\s", |_| " and ".into()),
        rule(r"[\x{1F000}-\x{1FAFF}\x{2600}-\x{27BF}\x{FE0F}\x{200D}]+", |m| {
            let bare: String = m.whole().chars().filter(|c| *c != '\u{FE0F}' && *c != '\u{200D}').collect();
            emoji_words(&bare).into()
        }),
    ]
}
