const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "_", "_", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const SCALES: [&str; 5] = ["", "thousand", "million", "billion", "trillion"];
pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub fn one(n: i64) -> &'static str {
    ONES[n as usize]
}

pub fn tens(n: i64) -> &'static str {
    TENS[n as usize]
}

fn under_1000(mut n: i64) -> String {
    let mut out: Vec<String> = Vec::new();
    if n >= 100 {
        out.push(ONES[(n / 100) as usize].to_string());
        out.push("hundred".to_string());
        n %= 100;
    }
    if n >= 20 {
        let ten = TENS[(n / 10) as usize];
        out.push(if n % 10 == 0 {
            ten.to_string()
        } else {
            format!("{ten}-{}", ONES[(n % 10) as usize])
        });
    } else if n > 0 || out.is_empty() {
        out.push(ONES[n as usize].to_string());
    }
    out.join(" ")
}

pub fn int_words(n: i64) -> String {
    if n < 0 {
        return format!("minus {}", int_words(-n));
    }
    if n < 1000 {
        return under_1000(n);
    }
    if n >= 1_000_000_000_000_000 {
        return digits_words(&n.to_string());
    }
    let (mut n, mut i, mut parts) = (n, 0, Vec::new());
    while n > 0 {
        let r = n % 1000;
        n /= 1000;
        if r > 0 {
            let scale = SCALES[i];
            parts.push(if scale.is_empty() {
                under_1000(r)
            } else {
                format!("{} {scale}", under_1000(r))
            });
        }
        i += 1;
    }
    parts.reverse();
    parts.join(" ")
}

pub fn digits_words(s: &str) -> String {
    let words: Vec<&str> = s
        .chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| if d == 0 { "oh" } else { ONES[d as usize] })
        .collect();
    words.join(" ")
}

pub fn num_words(s: &str) -> String {
    let cleaned = s.replace(',', "");
    let (whole, frac) = match cleaned.split_once('.') {
        Some((w, f)) => (w, f),
        None => (cleaned.as_str(), ""),
    };
    let Ok(whole_n) = (if whole.is_empty() { "0" } else { whole }).parse::<i64>() else {
        return digits_words(whole);
    };
    let mut out = int_words(whole_n);
    if !frac.is_empty() {
        let digits: Vec<&str> = frac
            .chars()
            .filter_map(|c| c.to_digit(10))
            .map(|d| ONES[d as usize])
            .collect();
        out.push_str(" point ");
        out.push_str(&digits.join(" "));
    }
    out
}

pub fn ordinal_words(n: i64) -> String {
    let w = int_words(n);
    let sep = if w
        .split(' ')
        .next_back()
        .is_some_and(|last| last.contains('-'))
    {
        '-'
    } else {
        ' '
    };
    let (head, joint, mut last) = match w.rfind(sep) {
        Some(i) => (&w[..i], sep.to_string(), w[i + 1..].to_string()),
        None => ("", String::new(), w.clone()),
    };
    let irregular = match last.as_str() {
        "one" => Some("first"),
        "two" => Some("second"),
        "three" => Some("third"),
        "five" => Some("fifth"),
        "eight" => Some("eighth"),
        "nine" => Some("ninth"),
        "twelve" => Some("twelfth"),
        _ => None,
    };
    if let Some(word) = irregular {
        last = word.to_string();
    } else if last.ends_with('y') {
        last.pop();
        last.push_str("ieth");
    } else {
        last.push_str("th");
    }
    format!("{head}{joint}{last}")
}

pub fn year_words(n: i64) -> String {
    if (2000..=2009).contains(&n) {
        return if n % 10 == 0 {
            "two thousand".to_string()
        } else {
            format!("two thousand {}", ONES[(n % 10) as usize])
        };
    }
    let (hi, lo) = (n / 100, n % 100);
    if lo == 0 {
        return format!("{} hundred", int_words(hi));
    }
    if lo < 10 {
        format!("{} oh {}", int_words(hi), ONES[lo as usize])
    } else {
        format!("{} {}", int_words(hi), int_words(lo))
    }
}

pub fn plural(w: &str) -> String {
    match w.strip_suffix('y') {
        Some(stem) => format!("{stem}ies"),
        None => format!("{w}s"),
    }
}

pub fn fraction_words(n: i64, d: i64) -> String {
    match d {
        2 => format!(
            "{} {}",
            int_words(n),
            if n == 1 { "half" } else { "halves" }
        ),
        4 => format!(
            "{} {}",
            int_words(n),
            if n == 1 { "quarter" } else { "quarters" }
        ),
        _ => format!(
            "{} {}{}",
            int_words(n),
            ordinal_words(d),
            if n == 1 { "" } else { "s" }
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_words() {
        assert_eq!(int_words(1_000_001), "one million one");
        assert_eq!(int_words(-42), "minus forty-two");
        assert_eq!(
            int_words(999_999_999_999_999_999),
            "nine ".repeat(18).trim_end()
        );
    }
}
