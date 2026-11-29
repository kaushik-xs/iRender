//! Formatted cell values on the server, as the browser's `Intl` writes them, so a table's
//! numbers, money, percents and dates read right before its script runs (which formats
//! them again in the browser). Only for the locales whose rules are written here and
//! checked against Chrome, WebKit and Firefox: English (en, en-US, en-GB, en-IN), German
//! (de, de-DE) and French (fr, fr-FR), and in them the currencies USD, EUR, GBP, INR and
//! JPY. Anything else, a date with a time (browsers join the two differently: Chrome's
//! "Mar 4, 2026, 9:05 AM", Safari's "Mar 4, 2026 at 9:05 AM"), or a table whose locale is
//! the browser's own, is left as it is for the browser.

use irender_core::expr;
use serde_json::Value as Json;

/// How a column formats: `format` (number, currency, percent, date, datetime), and its
/// currency, decimals and locale.
pub(crate) struct NumFormat<'a> {
    pub format: &'a str,
    pub currency: Option<&'a str>,
    pub decimals: Option<f64>,
    pub locale: Option<&'a str>,
}

/// The value as the browser will show it, or `None` to leave it as it is.
pub(crate) fn format(v: &Json, f: &NumFormat<'_>) -> Option<String> {
    let loc = Loc::of(f.locale?)?;
    match f.format {
        "date" => date(v.as_str()?, loc),
        "number" | "currency" | "percent" => {
            let n = match v {
                Json::Number(n) => n.as_f64()?,
                Json::String(s) if !s.trim().is_empty() => s.trim().parse::<f64>().ok()?,
                _ => return None,
            };
            if n.is_finite() { number(n, f, loc) } else { None }
        }
        _ => None,
    }
}

/// The locales written here.
#[derive(Clone, Copy, PartialEq)]
enum Loc {
    EnUs,
    EnGb,
    EnIn,
    De,
    Fr,
}

impl Loc {
    fn of(locale: &str) -> Option<Loc> {
        Some(match locale.to_ascii_lowercase().replace('_', "-").as_str() {
            "en" | "en-us" => Loc::EnUs,
            "en-gb" => Loc::EnGb,
            "en-in" => Loc::EnIn,
            "de" | "de-de" => Loc::De,
            "fr" | "fr-fr" => Loc::Fr,
            _ => return None,
        })
    }
    /// Grouping and decimal marks.
    fn marks(self) -> (&'static str, &'static str) {
        match self {
            Loc::De => (".", ","),
            // The narrow no-break space.
            Loc::Fr => ("\u{202f}", ","),
            _ => (",", "."),
        }
    }
    /// A currency's symbol here, as `Intl` has it.
    fn symbol(self, code: &str) -> Option<&'static str> {
        Some(match (self, code) {
            (_, "EUR") => "€",
            (_, "INR") => "₹",
            (Loc::Fr, "GBP") => "£GB",
            (_, "GBP") => "£",
            (Loc::EnGb, "USD") => "US$",
            (Loc::Fr, "USD") => "$US",
            (_, "USD") => "$",
            (Loc::EnUs | Loc::De, "JPY") => "¥",
            (Loc::EnGb | Loc::EnIn, "JPY") => "JP¥",
            (Loc::Fr, "JPY") => "JPY",
            _ => return None,
        })
    }
}

fn number(n: f64, f: &NumFormat<'_>, loc: Loc) -> Option<String> {
    let (gmark, dmark) = loc.marks();
    let code = f.currency.unwrap_or("USD").to_ascii_uppercase();
    let sym = if f.format == "currency" { Some(loc.symbol(&code)?) } else { None };
    let fixed = f.decimals.filter(|d| d.is_finite()).map(|d| d.clamp(0.0, 20.0) as usize);
    let minor = if code == "JPY" { 0 } else { 2 };
    // As `Intl.NumberFormat`: money to its minor units, a percent to whole ones, a plain
    // number to at most three decimals, trailing zeros dropped.
    let (value, min, max) = match (f.format, fixed) {
        ("percent", Some(d)) => (n * 100.0, d, d),
        ("percent", None) => (n * 100.0, 0, 0),
        ("currency", Some(d)) => (n, d, d),
        ("currency", None) => (n, minor, minor),
        (_, Some(d)) => (n, d, d),
        _ => (n, 0, 3),
    };
    // Halves away from zero, as `Intl` rounds (Rust's own formatting rounds them to even).
    let p = 10f64.powi(max as i32);
    let mut text = format!("{:.*}", max, (value.abs() * p).round() / p);
    if max > min && text.contains('.') {
        let keep = text.find('.').unwrap() + 1 + min;
        while text.len() > keep && text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    let (whole, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = group(whole, gmark, loc == Loc::EnIn);
    if !frac.is_empty() {
        out.push_str(dmark);
        out.push_str(frac);
    }
    // Below zero keeps its minus even when it rounds to zero (`-₹0.00`, `-0`), as `Intl` does.
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let after = matches!(loc, Loc::De | Loc::Fr);
    Some(match (f.format, sym) {
        ("percent", _) if after => format!("{sign}{out}\u{a0}%"),
        ("percent", _) => format!("{sign}{out}%"),
        (_, Some(sym)) if after => format!("{sign}{out}\u{a0}{sym}"),
        (_, Some(sym)) => format!("{sign}{sym}{out}"),
        _ => format!("{sign}{out}"),
    })
}

fn group(digits: &str, mark: &str, lakh: bool) -> String {
    // The last three digits, then threes (twos in India's way) to their left.
    let split = |d: &str, size: usize| -> Vec<String> {
        let b = d.as_bytes();
        let first = b.len() % size;
        let mut parts: Vec<String> = Vec::new();
        if first > 0 {
            parts.push(d[..first].to_string());
        }
        parts.extend(b[first..].chunks(size).map(|c| String::from_utf8_lossy(c).into_owned()));
        parts
    };
    if digits.len() <= 3 {
        return digits.to_string();
    }
    let (head, tail) = digits.split_at(digits.len() - 3);
    let mut parts = split(head, if lakh { 2 } else { 3 });
    parts.push(tail.to_string());
    parts.join(mark)
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MOIS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

/// `YYYY-MM-DD`, in the locale's medium style.
fn date(s: &str, loc: Loc) -> Option<String> {
    let s = s.trim();
    let num = |a: usize, b: usize| s.get(a..b).filter(|t| t.bytes().all(|c| c.is_ascii_digit())).and_then(|t| t.parse::<u32>().ok());
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    if s.len() != 10 || s.as_bytes()[4] != b'-' || s.as_bytes()[7] != b'-' || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let month = MONTHS[mo as usize - 1];
    Some(match loc {
        Loc::EnUs => format!("{month} {d}, {y}"),
        Loc::EnGb | Loc::EnIn => format!("{d} {month} {y}"),
        Loc::De => format!("{d:02}.{mo:02}.{y}"),
        Loc::Fr => format!("{d} {} {y}", MOIS[mo as usize - 1]),
    })
}

/// The label of a choice, as a select cell shows it.
pub(crate) fn choice_label(v: &Json, options: &[Json]) -> Option<String> {
    options.iter().find_map(|o| {
        let o = o.as_object()?;
        (o.get("value") == Some(v)).then(|| expr::stringify(o.get("label").or(o.get("value")).unwrap_or(&Json::Null)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn f<'a>(format: &'a str, currency: Option<&'a str>, decimals: Option<f64>, locale: Option<&'a str>) -> NumFormat<'a> {
        NumFormat { format, currency, decimals, locale }
    }

    #[test]
    fn numbers_read_as_intl_writes_them() {
        let us = Some("en-US");
        let cases = [
            (json!(1234567.891), f("number", None, None, us), "1,234,567.891"),
            (json!(1234.5), f("number", None, None, Some("en")), "1,234.5"),
            (json!(0.12345), f("number", None, None, us), "0.123"),
            (json!(-1234.5), f("currency", None, None, us), "-$1,234.50"),
            (json!(1234.5), f("currency", Some("EUR"), None, Some("de-DE")), "1.234,50\u{a0}€"),
            (json!(1234.5), f("currency", Some("INR"), Some(0.0), Some("en-IN")), "₹1,235"),
            (json!(12345678), f("number", None, None, Some("en-IN")), "1,23,45,678"),
            (json!(5000), f("currency", Some("JPY"), None, us), "¥5,000"),
            (json!(5000), f("currency", Some("JPY"), None, Some("en-GB")), "JP¥5,000"),
            (json!(5000), f("currency", Some("USD"), None, Some("fr")), "5\u{202f}000,00\u{a0}$US"),
            (json!(0.256), f("percent", None, None, us), "26%"),
            (json!(0.256), f("percent", None, Some(1.0), Some("fr")), "25,6\u{a0}%"),
            (json!("42"), f("number", None, Some(2.0), us), "42.00"),
            (json!(-0.004), f("currency", Some("INR"), None, us), "-₹0.00"),
            (json!(1000), f("number", None, None, Some("fr-FR")), "1\u{202f}000"),
        ];
        for (v, fm, want) in cases {
            assert_eq!(format(&v, &fm).as_deref(), Some(want), "{v} {}", fm.format);
        }
        assert_eq!(format(&json!("n/a"), &f("number", None, None, us)), None);
        // Another currency, another locale, or the browser's own: left for the browser.
        assert_eq!(format(&json!(1), &f("currency", Some("CHF"), None, us)), None);
        assert_eq!(format(&json!(1000), &f("number", None, None, Some("es-ES"))), None);
        assert_eq!(format(&json!(1000), &f("number", None, None, None)), None);
    }

    #[test]
    fn dates_in_english_german_and_french_others_left_alone() {
        let d = |v: &str, fm: &str, l: &str| format(&json!(v), &f(fm, None, None, Some(l)));
        assert_eq!(d("2026-01-05", "date", "en-US").as_deref(), Some("Jan 5, 2026"));
        assert_eq!(d("2026-01-05", "date", "en-GB").as_deref(), Some("5 Jan 2026"));
        assert_eq!(d("2026-01-05", "date", "de").as_deref(), Some("05.01.2026"));
        assert_eq!(d("2026-02-05", "date", "fr").as_deref(), Some("5 févr. 2026"));
        // With a time, browsers differ: left to them.
        assert_eq!(d("2026-01-05T14:30", "datetime", "en"), None);
        assert_eq!(d("2026-01-05T14:30", "date", "en"), None);
        assert_eq!(d("2026-01-05", "date", "ja"), None);
        assert_eq!(d("yesterday", "date", "en"), None);
    }
}
