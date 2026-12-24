//! A deliberately small expression language used inside `{{ … }}` templates.
//!
//! Supported: paths (`product.price`, `items[0]`, `row['first-name']`, `list.length`),
//! string / number / bool / null literals, `+ - * / %`, `== != < <= > >=`,
//! `&& || !`, `?:`, parentheses and the built-in functions in [`Func`]. Nothing else —
//! configs may be untrusted, so the language has no user-defined calls, assignment
//! or loops, and every built-in is bounded.
//!
//! The same AST is evaluated here (server-side) and by the browser runtime in
//! `irender-html/src/runtime.js`. Any change to the semantics must be mirrored there.

use serde_json::{Value as Json, json};
use std::{
    fmt,
    hash::{Hash, Hasher},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Lit(Json),
    Path(Vec<String>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
    /// `value[key]` with a computed key, e.g. `names[dim]`: the field the key names, or
    /// the item at that index. A literal key stays part of a [`Path`](Expr::Path).
    Index(Box<Expr>, Box<Expr>),
    /// An object built from parts: what a literal object with `{{ }}` inside it, such as
    /// a `set_state` value, becomes. Not written in expressions themselves.
    Object(Vec<(String, Expr)>),
    /// A list built from parts, as [`Object`](Expr::Object).
    List(Vec<Expr>),
}

/// What folding an expression can work out before the browser does (see [`Expr::fold`]).
enum Settled<'e> {
    /// It reads nothing kept: this is its value.
    Value(Json),
    /// Its first operand reads nothing kept and picks this part.
    Pick(&'e Expr),
    Open,
}

/// The built-in functions: a closed set, each with a bounded result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Func {
    /// `range(n)` → `[0, 1, …, n - 1]`; `range(start, end)` → `[start, …, end - 1]`.
    /// Arguments are truncated to integers; anything not a number counts as 0. At most
    /// [`MAX_RANGE`] items.
    Range,
    /// `includes(list, value)`: whether the list has an item equal to `value` (as `==`).
    /// False when `list` isn't a list.
    Includes,
    /// `toggle(list, value)`: the list without `value` if it has it, otherwise with
    /// `value` added at the end. Anything not a list counts as empty. For a set of
    /// choices kept in state: `set_state` with `"{{ toggle(tags, 'rust') }}"`.
    Toggle,
    /// `round(x)` to a whole number, `round(x, digits)` to that many decimals (0 to 10),
    /// halves away from zero: `round(2.5)` is 3, `round(-2.5)` is -3. Anything not a
    /// number counts as 0.
    Round,
    /// `pad(x, width)` puts zeros before `x` until it's `width` characters long (at most
    /// [`MAX_PAD`]); `pad(x, width, fill)` uses `fill`, repeated as needed: `pad(42, 5)`
    /// is `00042`. Longer text is left as it is.
    Pad,
    /// `upper(s)`: the text in capitals.
    Upper,
    /// `lower(s)`: the text in small letters.
    Lower,
    Slug,
    /// `trim(s)`: the text without spaces at either end.
    Trim,
    /// `slice(s, start)` / `slice(s, start, end)`: the characters from `start` up to
    /// `end`; a negative one counts from the end: `slice(name, 0, 3)`, `slice(year, -2)`.
    Slice,
    /// `replace(s, find, with)`: every `find` in the text replaced by `with`, as written
    /// (not a pattern).
    Replace,
    /// `date(d, format)`: a date written in `format` (default `YYYY-MM-DD`), from
    /// `YYYY-MM-DD` text, with an optional time (`THH:mm` or `THH:mm:ss`), or milliseconds
    /// since 1970 (UTC). Text is taken as written, not moved to another time zone. The
    /// tokens are `YYYY`, `YY`, `MM`, `M`, `DD`, `D`, `HH`, `H`, `mm` and `ss`; `[text]`
    /// is kept as it is. Anything that isn't a date gives `null`.
    Date,
    /// `now()`: the date and time as `YYYY-MM-DDTHH:mm:ss` and its offset (`+05:30`; `Z` for
    /// UTC), in the viewer's time zone in the browser. `date` writes the time as shown;
    /// `diff`, `relative` and a `date` in a zone read the moment. Never folded: the
    /// server's answer (in UTC; `null` without a clock) is replaced as the page starts,
    /// and it's read again whenever what uses it is.
    Now,
    /// `today()`: the date as `YYYY-MM-DD`, as [`Now`](Func::Now).
    Today,
    /// `map(list, 'field')`: each item's field (`'a.b'` for one inside it; `''`, the item).
    Map,
    /// `filter(list, 'field')`: the items whose field is truthy; `filter(list, 'field',
    /// value)` those whose field equals `value`; `filter(list, 'field', value, op)` with
    /// another test: `==`, `!=`, `<`, `<=`, `>`, `>=`, `in` (the field is one of the list
    /// `value`) or `contains` (a list field has `value`, or a text field has it, ignoring
    /// case). `''` as the field tests the item itself.
    Filter,
    /// `find(list, …)`: the first item [`filter`](Func::Filter) would keep, or `null`.
    Find,
    /// `count(list)`: how many items; `count(list, …)`: how many [`filter`](Func::Filter) keeps.
    Count,
    /// `sum(list)` / `sum(list, 'field')`: the total of the numbers; other values are skipped.
    Sum,
    /// `min(list)` / `min(list, 'field')`: the smallest number, or `null` when there's none.
    Min,
    /// `max(list)` / `max(list, 'field')`: the largest number, or `null`.
    Max,
    /// `sort(list)`, `sort(list, 'field')`, `sort(list, 'field', 'desc')`: in order of the
    /// value (or the field): numbers, then text (by character), then lists and objects,
    /// and `null` (a missing field) last, also with `desc`. Items that tie keep their order.
    Sort,
    /// `unique(list)`: the items without repeats (the first of each kept);
    /// `unique(list, 'field')`: the field's distinct values.
    Unique,
    /// `flat(list)`: lists in the list replaced by their items (one level).
    Flat,
    /// `keys(object)`: its field names, in order; `[]` for anything else.
    Keys,
    /// `values(object)`: its fields' values, in order; `[]` for anything else.
    Values,
    /// `join(list)` / `join(list, separator)`: the items as text, with `, ` (or the separator)
    /// between them.
    Join,
    /// `json(value)`: the value written as JSON text.
    Json,
    /// `parse(text)`: JSON text read into a value; `null` when it isn't JSON (or longer than
    /// [`MAX_PARSE`] characters).
    Parse,
    /// `relative(d)`: how long ago or ahead `d` is, from now: `just now`, `5 minutes ago`,
    /// `in 2 days`. `relative(d, from)` counts from `from` instead of now. Dates are read
    /// as `diff` reads them.
    Relative,
    /// `diff(a, b)` / `diff(a, b, unit)`: the time from `a` to `b` in `unit` (`seconds`,
    /// `minutes`, `hours`, `days` (default) or `weeks`), whole units towards zero.
    /// Text with an offset (`…+05:30`, `…Z`) is that moment; without one it's UTC.
    Diff,
}

/// The functions, in the order the error for an unknown one lists them.
const FUNCS: [Func; 31] = [
    Func::Range,
    Func::Includes,
    Func::Toggle,
    Func::Round,
    Func::Pad,
    Func::Upper,
    Func::Lower,
    Func::Slug,
    Func::Trim,
    Func::Slice,
    Func::Replace,
    Func::Date,
    Func::Now,
    Func::Today,
    Func::Map,
    Func::Filter,
    Func::Find,
    Func::Count,
    Func::Sum,
    Func::Min,
    Func::Max,
    Func::Sort,
    Func::Unique,
    Func::Flat,
    Func::Keys,
    Func::Values,
    Func::Join,
    Func::Json,
    Func::Parse,
    Func::Relative,
    Func::Diff,
];

/// The longest text `parse` reads.
pub const MAX_PARSE: usize = 1_000_000;

/// The most characters `pad` pads to.
pub const MAX_PAD: usize = 100;

/// The most items `range` returns.
pub const MAX_RANGE: usize = 1000;

impl Func {
    pub fn name(self) -> &'static str {
        match self {
            Func::Range => "range",
            Func::Includes => "includes",
            Func::Toggle => "toggle",
            Func::Round => "round",
            Func::Pad => "pad",
            Func::Upper => "upper",
            Func::Lower => "lower",
            Func::Slug => "slug",
            Func::Trim => "trim",
            Func::Slice => "slice",
            Func::Replace => "replace",
            Func::Date => "date",
            Func::Now => "now",
            Func::Today => "today",
            Func::Map => "map",
            Func::Filter => "filter",
            Func::Find => "find",
            Func::Count => "count",
            Func::Sum => "sum",
            Func::Min => "min",
            Func::Max => "max",
            Func::Sort => "sort",
            Func::Unique => "unique",
            Func::Flat => "flat",
            Func::Keys => "keys",
            Func::Values => "values",
            Func::Join => "join",
            Func::Json => "json",
            Func::Parse => "parse",
            Func::Relative => "relative",
            Func::Diff => "diff",
        }
    }

    fn from_name(name: &str) -> Option<Func> {
        FUNCS.into_iter().find(|f| f.name() == name)
    }

    /// How many arguments it takes, at least and at most.
    fn arity(self) -> (usize, usize) {
        match self {
            Func::Range => (1, 2),
            Func::Includes | Func::Toggle => (2, 2),
            Func::Round => (1, 2),
            Func::Pad => (2, 3),
            Func::Upper | Func::Lower | Func::Trim => (1, 1),
            Func::Slug => (1, 2),
            Func::Slice => (2, 3),
            Func::Replace => (3, 3),
            Func::Date => (1, 3),
            Func::Now | Func::Today => (0, 0),
            Func::Map => (2, 2),
            Func::Filter | Func::Find => (2, 4),
            Func::Count => (1, 4),
            Func::Sum | Func::Min | Func::Max | Func::Unique => (1, 2),
            Func::Sort => (1, 3),
            Func::Flat | Func::Keys | Func::Values | Func::Json | Func::Parse => (1, 1),
            Func::Join => (1, 2),
            Func::Relative => (1, 2),
            Func::Diff => (2, 3),
        }
    }

    fn call(self, args: &[Json]) -> Json {
        match self {
            Func::Range => {
                let int = |v: &Json| {
                    let n = to_num(v);
                    if n.is_finite() { n.trunc() } else { 0.0 }
                };
                let (start, end) = match args {
                    [n] => (0.0, int(n)),
                    [a, b, ..] => (int(a), int(b)),
                    [] => (0.0, 0.0),
                };
                let len = (end - start).clamp(0.0, MAX_RANGE as f64) as usize;
                Json::Array((0..len).map(|i| num(start + i as f64)).collect())
            }
            Func::Includes => {
                let (Some(Json::Array(list)), Some(v)) = (args.first(), args.get(1)) else { return Json::Bool(false) };
                Json::Bool(list.iter().any(|x| loose_eq(x, v)))
            }
            Func::Toggle => {
                let mut list = match args.first() {
                    Some(Json::Array(list)) => list.clone(),
                    _ => Vec::new(),
                };
                let v = args.get(1).cloned().unwrap_or(Json::Null);
                let len = list.len();
                list.retain(|x| !loose_eq(x, &v));
                if list.len() == len {
                    list.push(v);
                }
                Json::Array(list)
            }
            Func::Round => {
                let x = args.first().map(to_num).filter(|n| n.is_finite()).unwrap_or(0.0);
                let d = args.get(1).map(to_num).filter(|n| n.is_finite()).unwrap_or(0.0).trunc().clamp(0.0, 10.0);
                let p = 10f64.powi(d as i32);
                num((x.abs() * p).round() / p * x.signum())
            }
            Func::Pad => {
                let text = stringify(args.first().unwrap_or(&Json::Null));
                let width = int_arg(args.get(1)).clamp(0.0, MAX_PAD as f64) as usize;
                let fill: Vec<char> = args.get(2).map_or_else(|| vec!['0'], |f| stringify(f).chars().collect());
                let short = width.saturating_sub(text.chars().count());
                if fill.is_empty() || short == 0 {
                    return Json::String(text);
                }
                Json::String(fill.iter().cycle().take(short).chain(text.chars().collect::<Vec<_>>().iter()).collect())
            }
            Func::Upper => Json::String(stringify(args.first().unwrap_or(&Json::Null)).to_uppercase()),
            Func::Lower => Json::String(stringify(args.first().unwrap_or(&Json::Null)).to_lowercase()),
            Func::Slug => {
                let max = args.get(1).filter(|m| !m.is_null()).map(|m| int_arg(Some(m)).max(0.0) as usize);
                Json::String(slug(&stringify(args.first().unwrap_or(&Json::Null)), max))
            }
            // JavaScript's `trim`: Unicode's spaces but U+0085, and U+FEFF.
            Func::Trim => Json::String(
                stringify(args.first().unwrap_or(&Json::Null))
                    .trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
                    .to_string(),
            ),
            Func::Slice => {
                let chars: Vec<char> = stringify(args.first().unwrap_or(&Json::Null)).chars().collect();
                let len = chars.len() as f64;
                let at = |v: Option<&Json>, or: f64| {
                    let n = v.map_or(or, |v| int_arg(Some(v)));
                    (if n < 0.0 { len + n } else { n }).clamp(0.0, len) as usize
                };
                let (start, end) = (at(args.get(1), 0.0), at(args.get(2), len));
                Json::String(if start < end { chars[start..end].iter().collect() } else { String::new() })
            }
            Func::Replace => {
                let text = stringify(args.first().unwrap_or(&Json::Null));
                let find = stringify(args.get(1).unwrap_or(&Json::Null));
                if find.is_empty() {
                    return Json::String(text);
                }
                Json::String(text.replace(&find, &stringify(args.get(2).unwrap_or(&Json::Null))))
            }
            Func::Date => {
                let format = args.get(1).filter(|f| !f.is_null()).map_or_else(|| "YYYY-MM-DD".to_string(), stringify);
                let d = match args.get(2) {
                    // In a zone: the moment, moved there. UTC and fixed offsets; named zones
                    // with the `time-zones` feature (the browser always knows them).
                    Some(zone) => {
                        let Some(ms) = args.first().and_then(instant_ms) else { return Json::Null };
                        let zone = stringify(zone);
                        let Some(off) = fixed_offset_min(&zone).map(|m| f64::from(m) * 60_000.0).or_else(|| named_zone_offset_ms(ms, &zone)) else { return Json::Null };
                        DateTime::from_millis(ms + off)
                    }
                    None => args.first().and_then(DateTime::from_json),
                };
                d.map_or(Json::Null, |d| Json::String(d.format(&format)))
            }
            // With its offset, so `diff`, `relative` and a date in a zone read the right moment.
            Func::Now => clock().map_or(Json::Null, |d| Json::String(d.format("YYYY-MM-DD[T]HH:mm:ss[Z]"))),
            Func::Today => clock().map_or(Json::Null, |d| Json::String(d.format("YYYY-MM-DD"))),
            Func::Map => match args.get(1) {
                // A template: each item as text, its `{field}`s filled in.
                Some(Json::String(t)) if t.contains('{') => Json::Array(items(args.first()).iter().map(|x| Json::String(fill_item(t, x))).collect()),
                field => {
                    let field = field_path(field);
                    Json::Array(items(args.first()).iter().map(|x| lookup(x, &field)).collect())
                }
            },
            Func::Filter => Json::Array(items(args.first()).iter().filter(|x| keeps(x, &args[1..])).cloned().collect()),
            Func::Find => items(args.first()).iter().find(|x| keeps(x, &args[1..])).cloned().unwrap_or(Json::Null),
            Func::Count => Json::from(match args.len() {
                1 => items(args.first()).len(),
                _ => items(args.first()).iter().filter(|x| keeps(x, &args[1..])).count(),
            }),
            Func::Sum => num(numbers(args).sum()),
            Func::Min => numbers(args).reduce(f64::min).map_or(Json::Null, num),
            Func::Max => numbers(args).reduce(f64::max).map_or(Json::Null, num),
            Func::Sort => {
                let field = field_path(args.get(1));
                let desc = args.get(2).is_some_and(|d| stringify(d).eq_ignore_ascii_case("desc"));
                let mut list = items(args.first()).to_vec();
                list.sort_by(|a, b| {
                    let (a, b) = (lookup(a, &field), lookup(b, &field));
                    // `null` (a missing field) last either way.
                    match (a.is_null(), b.is_null()) {
                        (true, false) => return std::cmp::Ordering::Greater,
                        (false, true) => return std::cmp::Ordering::Less,
                        _ => {}
                    }
                    let o = sort_order(&a, &b);
                    if desc { o.reverse() } else { o }
                });
                Json::Array(list)
            }
            Func::Unique => {
                let field = args.get(1).map(|f| field_path(Some(f)));
                let mut seen = std::collections::HashSet::new();
                let mut complex: Vec<Json> = Vec::new();
                let mut out = Vec::new();
                for x in items(args.first()) {
                    let v = match &field {
                        Some(f) => lookup(x, f),
                        None => x.clone(),
                    };
                    let fresh = match unique_key(&v) {
                        Some(k) => seen.insert(k),
                        None if complex.iter().any(|c| loose_eq(c, &v)) => false,
                        None => {
                            complex.push(v.clone());
                            true
                        }
                    };
                    if fresh {
                        out.push(v);
                    }
                }
                Json::Array(out)
            }
            Func::Flat => Json::Array(
                items(args.first())
                    .iter()
                    .flat_map(|x| match x {
                        Json::Array(a) => a.clone(),
                        other => vec![other.clone()],
                    })
                    .collect(),
            ),
            Func::Keys => match args.first() {
                Some(Json::Object(m)) => Json::Array(m.keys().map(|k| Json::String(k.clone())).collect()),
                _ => Json::Array(Vec::new()),
            },
            Func::Values => match args.first() {
                Some(Json::Object(m)) => Json::Array(m.values().cloned().collect()),
                _ => Json::Array(Vec::new()),
            },
            Func::Join => {
                let sep = args.get(1).map_or_else(|| ", ".to_string(), stringify);
                Json::String(items(args.first()).iter().map(stringify).collect::<Vec<_>>().join(&sep))
            }
            Func::Json => Json::String(args.first().unwrap_or(&Json::Null).to_string()),
            Func::Relative => {
                let from = match args.get(1) {
                    Some(f) => instant_ms(f),
                    None => clock_ms(),
                };
                match (args.first().and_then(instant_ms), from) {
                    (Some(d), Some(from)) => Json::String(relative_text((d - from) / 1000.0)),
                    _ => Json::Null,
                }
            }
            Func::Diff => {
                let unit = match args.get(2).map(stringify).as_deref() {
                    None | Some("days") | Some("day") => 86_400_000.0,
                    Some("seconds") | Some("second") => 1000.0,
                    Some("minutes") | Some("minute") => 60_000.0,
                    Some("hours") | Some("hour") => 3_600_000.0,
                    Some("weeks") | Some("week") => 604_800_000.0,
                    Some(_) => return Json::Null,
                };
                match (args.first().and_then(instant_ms), args.get(1).and_then(instant_ms)) {
                    (Some(a), Some(b)) => num(((b - a) / unit).trunc()),
                    _ => Json::Null,
                }
            }
            Func::Parse => match args.first() {
                Some(Json::String(t)) if t.chars().count() <= MAX_PARSE => serde_json::from_str(t).unwrap_or(Json::Null),
                _ => Json::Null,
            },
        }
    }

    /// Whether, called with `argc` arguments, it reads the clock or the viewer's time
    /// zone, so its value isn't known until it runs in the browser.
    fn reads_clock(self, argc: usize) -> bool {
        match self {
            Func::Now | Func::Today => true,
            Func::Relative => argc == 1,
            Func::Date => argc == 3,
            _ => false,
        }
    }
}

/// The time now in UTC, where there is a clock: `SystemTime::now` panics on
/// `wasm32-unknown-unknown`.
fn clock() -> Option<DateTime> {
    if cfg!(all(target_arch = "wasm32", target_os = "unknown")) {
        return None;
    }
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    DateTime::from_millis(ms as f64)
}

/// `range`, `includes`, …, `replace` and `date`.
fn func_list() -> String {
    let names: Vec<String> = FUNCS.iter().map(|f| format!("`{}`", f.name())).collect();
    format!("{} and {}", names[..names.len() - 1].join(", "), names[names.len() - 1])
}

/// `map`'s template for one item: `{field}` (a path, `{a.b}`) is that field as text, a
/// list's items joined with `, `; `{}` is the item itself. A `{` with no `}` is text.
fn fill_item(template: &str, item: &Json) -> String {
    let text = |v: &Json| match v {
        Json::Array(xs) => xs.iter().map(stringify).collect::<Vec<_>>().join(", "),
        v => stringify(v),
    };
    let mut out = String::new();
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let Some(j) = after.find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let path = after[..j].trim();
        out.push_str(&text(&if path.is_empty() { item.clone() } else { lookup(item, &field_path(Some(&Json::String(path.to_string())))) }));
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    out
}

/// Accented Latin letters and the letter they lose their accent to, for `slug`
/// (`SLUG_FOLD` in runtime.js).
const SLUG_FOLD: &[(&str, char)] = &[
    ("àáâãäåāăą", 'a'),
    ("çćĉċč", 'c'),
    ("ďđ", 'd'),
    ("èéêëēĕėęě", 'e'),
    ("ĝğġģ", 'g'),
    ("ĥ", 'h'),
    ("ìíîïĩīĭįı", 'i'),
    ("ĵ", 'j'),
    ("ķ", 'k'),
    ("ĺļľŀł", 'l'),
    ("ñńņňŉ", 'n'),
    ("òóôõöøōŏő", 'o'),
    ("ŕŗř", 'r'),
    ("śŝşšș", 's'),
    ("ţťŧț", 't'),
    ("ùúûüũūŭůűų", 'u'),
    ("ŵ", 'w'),
    ("ýÿŷ", 'y'),
    ("źżž", 'z'),
];

/// Text as a slug: lower-case ASCII letters and digits, accents dropped from Latin
/// letters, every run of anything else one `-`, none at the ends; at most `max` characters.
fn slug(text: &str, max: Option<usize>) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in text.to_lowercase().chars() {
        let c = SLUG_FOLD.iter().find(|(from, _)| from.contains(c)).map_or(c, |(_, to)| *to);
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else {
            dash = true;
        }
    }
    if let Some(max) = max {
        out.truncate(max);
        out.truncate(out.trim_end_matches('-').len());
    }
    out
}

/// Milliseconds since 1970 now, where there is a clock.
fn clock_ms() -> Option<f64> {
    if cfg!(all(target_arch = "wasm32", target_os = "unknown")) {
        return None;
    }
    Some(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as f64)
}

/// A moment as milliseconds since 1970: a number is one; text is `YYYY-MM-DD`, with an
/// optional time, fraction of a second and offset (`Z`, `+05:30`, `-0800`), UTC without one.
fn instant_ms(v: &Json) -> Option<f64> {
    match v {
        Json::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        Json::String(s) => {
            let d = DateTime::parse(s)?;
            let days = days_from_civil(d.year, d.month, d.day);
            let local = (days as f64) * 86_400_000.0 + f64::from(d.hour * 3600 + d.minute * 60 + d.second) * 1000.0;
            // What follows the date and time: a fraction of a second, then an offset.
            let b = s.as_bytes();
            let timed = matches!(b.get(10), Some(b'T' | b' ')) && b.get(13) == Some(&b':') && b.get(11..13).is_some_and(|h| h.iter().all(u8::is_ascii_digit));
            let end = match (timed, b.get(16)) {
                (true, Some(b':')) => 19,
                (true, _) => 16,
                (false, _) => 10,
            };
            let rest = s.get(end..).unwrap_or("");
            let (frac, zone) = match rest.strip_prefix('.') {
                Some(r) => {
                    let n = r.bytes().take_while(u8::is_ascii_digit).count();
                    (format!("0.{}", &r[..n]).parse::<f64>().unwrap_or(0.0), &r[n..])
                }
                None => (0.0, rest),
            };
            let off = if zone.is_empty() { 0 } else { fixed_offset_min(zone)? };
            Some(local + (frac * 1000.0).floor() - f64::from(off) * 60_000.0)
        }
        _ => None,
    }
}

/// `Z` / `UTC` (0), or `+05:30`, `-0800`, `+04` as minutes east of UTC.
/// A named zone's offset from UTC at `ms`, in ms: with the `time-zones` feature, from the
/// bundled time zone database. `local` is the viewer's, which only the browser knows.
#[cfg(feature = "time-zones")]
fn named_zone_offset_ms(ms: f64, zone: &str) -> Option<f64> {
    // An offset is only ever read as one (the database has `Etc/GMT+5`, not `+05`).
    if zone.starts_with(['+', '-']) || zone == "local" {
        return None;
    }
    let tz = jiff::tz::TimeZone::get(zone).ok()?;
    let at = jiff::Timestamp::from_millisecond(ms.floor() as i64).ok()?;
    Some(f64::from(tz.to_offset(at).seconds()) * 1000.0)
}

#[cfg(not(feature = "time-zones"))]
fn named_zone_offset_ms(_: f64, _: &str) -> Option<f64> {
    None
}

fn fixed_offset_min(z: &str) -> Option<i32> {
    if z == "Z" || z.eq_ignore_ascii_case("utc") {
        return Some(0);
    }
    let sign = match z.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    // `HH`, `HHMM` or `HH:MM`.
    let r = &z[1..];
    let two = |t: &str| (t.len() == 2 && t.bytes().all(|c| c.is_ascii_digit())).then(|| t.parse::<i32>().ok()).flatten();
    let (h, m) = match r.len() {
        2 => (two(r)?, 0),
        4 => (two(r.get(..2)?)?, two(r.get(2..)?)?),
        5 if r.as_bytes()[2] == b':' => (two(r.get(..2)?)?, two(r.get(3..)?)?),
        _ => return None,
    };
    (h <= 14 && m < 60).then_some(sign * (h * 60 + m))
}

/// Days since 1970-01-01 (Howard Hinnant's days-from-civil).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `relative`'s text for `secs` from now (negative: in the past).
fn relative_text(secs: f64) -> String {
    let a = secs.abs();
    if a < 45.0 {
        return "just now".into();
    }
    let (n, unit) = if a < 45.0 * 60.0 {
        ((a / 60.0).round(), "minute")
    } else if a < 22.0 * 3600.0 {
        ((a / 3600.0).round(), "hour")
    } else if a < 26.0 * 86_400.0 {
        ((a / 86_400.0).round(), "day")
    } else if a < 320.0 * 86_400.0 {
        ((a / 86_400.0 / 30.0).round().max(1.0), "month")
    } else {
        ((a / 86_400.0 / 365.0).round().max(1.0), "year")
    };
    let n = n as i64;
    let what = format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    if secs < 0.0 { format!("{what} ago") } else { format!("in {what}") }
}

/// A list argument's items; anything else has none.
fn items(v: Option<&Json>) -> &[Json] {
    match v {
        Some(Json::Array(a)) => a,
        _ => &[],
    }
}

/// A field argument (`'a.b'`) as a path; `''` (or none) is the item itself.
fn field_path(v: Option<&Json>) -> Vec<String> {
    let f = v.map_or_else(String::new, stringify);
    if f.is_empty() { Vec::new() } else { f.split('.').map(str::to_string).collect() }
}

/// Whether `filter` keeps `item`: `test` is `[field]`, `[field, value]` or `[field, value, op]`.
fn keeps(item: &Json, test: &[Json]) -> bool {
    let v = lookup(item, &field_path(test.first()));
    let Some(want) = test.get(1) else { return truthy(&v) };
    let op = test.get(2).map_or_else(|| "==".to_string(), stringify);
    use std::cmp::Ordering::*;
    match op.as_str() {
        "==" => loose_eq(&v, want),
        "!=" => !loose_eq(&v, want),
        "<" => compare(&v, want) == Some(Less),
        "<=" => matches!(compare(&v, want), Some(Less | Equal)),
        ">" => compare(&v, want) == Some(Greater),
        ">=" => matches!(compare(&v, want), Some(Greater | Equal)),
        "in" => matches!(want, Json::Array(a) if a.iter().any(|x| loose_eq(x, &v))),
        "contains" => match &v {
            Json::Array(a) => a.iter().any(|x| loose_eq(x, want)),
            Json::Null => false,
            other => stringify(other).to_lowercase().contains(&stringify(want).to_lowercase()),
        },
        _ => false,
    }
}

/// The numbers `sum`, `min` and `max` read: the list's (or a field's), skipping what
/// isn't one (text that reads as a number counts; `null` doesn't).
fn numbers(args: &[Json]) -> impl Iterator<Item = f64> + '_ {
    let field = field_path(args.get(1));
    items(args.first()).iter().filter_map(move |x| {
        let v = lookup(x, &field);
        let n = to_num(&v);
        (!v.is_null() && n.is_finite()).then_some(n)
    })
}

/// `sort`'s order: numbers (and booleans) by value, then text by character, then
/// `null`, then lists and objects. Total, so a stable sort gives one answer anywhere.
fn sort_order(a: &Json, b: &Json) -> std::cmp::Ordering {
    let rank = |v: &Json| match v {
        Json::Number(_) | Json::Bool(_) => 0,
        Json::String(_) => 1,
        Json::Null => 2,
        _ => 3,
    };
    match (a, b) {
        (Json::String(x), Json::String(y)) => x.cmp(y),
        _ if rank(a) == 0 && rank(b) == 0 => to_num(a).partial_cmp(&to_num(b)).unwrap_or(std::cmp::Ordering::Equal),
        _ => rank(a).cmp(&rank(b)),
    }
}

/// A key equal for values `==` calls equal, for those that have one (not lists or objects).
fn unique_key(v: &Json) -> Option<String> {
    Some(match v {
        Json::Null => "z".into(),
        Json::Bool(b) => format!("b{b}"),
        Json::Number(n) => {
            let f = n.as_f64()?;
            format!("n{}", if f == 0.0 { 0.0f64 } else { f }.to_bits())
        }
        Json::String(s) => format!("s{s}"),
        _ => return None,
    })
}

/// A function's argument as a whole number; anything not a number counts as 0.
fn int_arg(v: Option<&Json>) -> f64 {
    let n = v.map_or(0.0, to_num);
    if n.is_finite() { n.trunc() } else { 0.0 }
}

/// A date and time for `date`, as written or in UTC.
struct DateTime {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
}

impl DateTime {
    fn from_json(v: &Json) -> Option<DateTime> {
        match v {
            Json::Number(n) => DateTime::from_millis(n.as_f64()?),
            Json::String(s) => DateTime::parse(s),
            _ => None,
        }
    }

    /// `YYYY-MM-DD`, then optionally `T` or a space and `HH:mm` or `HH:mm:ss`; anything
    /// after (fractions of a second, a zone) is ignored.
    fn parse(s: &str) -> Option<DateTime> {
        let b = s.as_bytes();
        let digits = |from: usize, n: usize| -> Option<u32> {
            let part = b.get(from..from + n)?;
            part.iter().all(u8::is_ascii_digit).then(|| part.iter().fold(0, |acc, d| acc * 10 + u32::from(d - b'0')))
        };
        let sep = |at: usize, c: u8| b.get(at) == Some(&c);
        if !(sep(4, b'-') && sep(7, b'-')) {
            return None;
        }
        let (year, month, day) = (digits(0, 4)?, digits(5, 2)?, digits(8, 2)?);
        let (mut hour, mut minute, mut second) = (0, 0, 0);
        if (sep(10, b'T') || sep(10, b' '))
            && sep(13, b':')
            && let (Some(h), Some(m)) = (digits(11, 2), digits(14, 2))
        {
            (hour, minute) = (h, m);
            if sep(16, b':') {
                second = digits(17, 2)?;
            }
        }
        let d = DateTime { year: i64::from(year), month, day, hour, minute, second };
        let valid = (1..=12).contains(&month)
            && (1..=days_in_month(d.year, month)).contains(&day)
            && hour < 24
            && minute < 60
            && second < 60;
        valid.then_some(d)
    }

    /// Milliseconds since 1970 in UTC, for years 0 to 9999.
    fn from_millis(ms: f64) -> Option<DateTime> {
        if !ms.is_finite() {
            return None;
        }
        let secs = (ms / 1000.0).floor() as i64;
        let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
        // Howard Hinnant's days-to-civil.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = yoe + era * 400 + i64::from(month <= 2);
        (0..=9999).contains(&year).then_some(DateTime {
            year,
            month,
            day,
            hour: (rem / 3600) as u32,
            minute: (rem % 3600 / 60) as u32,
            second: (rem % 60) as u32,
        })
    }

    /// 0 for Sunday to 6 for Saturday.
    fn weekday(&self) -> usize {
        // Howard Hinnant's days-from-civil; 1970-01-01 was a Thursday.
        let y = self.year - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let m = i64::from(self.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        (days + 4).rem_euclid(7) as usize
    }

    fn format(&self, format: &str) -> String {
        const TOKENS: [&str; 18] = ["YYYY", "YY", "MMMM", "MMM", "MM", "M", "DD", "D", "dddd", "ddd", "HH", "H", "hh", "h", "mm", "ss", "A", "a"];
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        let month = MONTHS[(self.month as usize).saturating_sub(1) % 12];
        let day = DAYS[self.weekday()];
        let h12 = if self.hour.is_multiple_of(12) { 12 } else { self.hour % 12 };
        let mut out = String::new();
        let mut rest = format;
        while let Some(c) = rest.chars().next() {
            if c == '['
                && let Some(end) = rest.find(']')
            {
                out.push_str(&rest[1..end]);
                rest = &rest[end + 1..];
                continue;
            }
            let Some(token) = TOKENS.into_iter().find(|t| rest.starts_with(t)) else {
                out.push(c);
                rest = &rest[c.len_utf8()..];
                continue;
            };
            out.push_str(&match token {
                "YYYY" => format!("{:04}", self.year),
                "YY" => format!("{:02}", self.year % 100),
                "MMMM" => month.to_string(),
                "MMM" => month[..3].to_string(),
                "dddd" => day.to_string(),
                "ddd" => day[..3].to_string(),
                "hh" => format!("{h12:02}"),
                "h" => h12.to_string(),
                "A" => (if self.hour < 12 { "AM" } else { "PM" }).to_string(),
                "a" => (if self.hour < 12 { "am" } else { "pm" }).to_string(),
                "MM" => format!("{:02}", self.month),
                "M" => self.month.to_string(),
                "DD" => format!("{:02}", self.day),
                "D" => self.day.to_string(),
                "HH" => format!("{:02}", self.hour),
                "H" => self.hour.to_string(),
                "mm" => format!("{:02}", self.minute),
                _ => format!("{:02}", self.second),
            });
            rest = &rest[token.len()..];
        }
        out
    }
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A segment of a state path after its key: see [`parse_state_path`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathSegment {
    /// `.name` or `['name']`.
    Key(String),
    /// `[2]`.
    Index(u64),
    /// `[{{ expr }}]`: the template, worked out when the action runs.
    Tpl(String),
}

/// The most segments a state path may have after its key.
pub const MAX_STATE_PATH: usize = 16;

/// A state key with an optional path into its value: `draft`, `draft.customer.name`,
/// `rows[0].done`, `fields['first-name']`, `fields[{{ f.key }}]`. The key, then the
/// segments after it.
pub fn parse_state_path(src: &str) -> Result<(String, Vec<PathSegment>), String> {
    let ident = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '$');
    let end = src.find(['.', '[']).unwrap_or(src.len());
    let root = &src[..end];
    if !ident(root) {
        return Err("it must start with a state key".into());
    }
    let mut rest = &src[end..];
    let mut segments = Vec::new();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('.') {
            let end = r.find(['.', '[']).unwrap_or(r.len());
            if !ident(&r[..end]) {
                return Err("a `.` must be followed by a field name".into());
            }
            segments.push(PathSegment::Key(r[..end].to_string()));
            rest = &r[end..];
        } else if let Some(r) = rest.strip_prefix('[') {
            // The closing `]`, past any `{{ … }}` (which may hold brackets of its own).
            let mut i = 0;
            let close = loop {
                if r[i..].starts_with("{{") {
                    i += r[i..].find("}}").ok_or("a `{{` without its `}}`")? + 2;
                    continue;
                }
                match r[i..].chars().next() {
                    Some(']') => break i,
                    Some(c) => i += c.len_utf8(),
                    None => return Err("a `[` without its `]`".into()),
                }
            };
            let inner = r[..close].trim();
            let quoted = |q: char| inner.len() >= 2 && inner.starts_with(q) && inner.ends_with(q);
            segments.push(if quoted('\'') || quoted('"') {
                PathSegment::Key(inner[1..inner.len() - 1].to_string())
            } else if let Ok(n) = inner.parse::<u64>() {
                PathSegment::Index(n)
            } else if inner.starts_with("{{") && inner.ends_with("}}") {
                PathSegment::Tpl(inner.to_string())
            } else {
                return Err("`[ ]` holds a number, a quoted name or a `{{ }}` expression".into());
            });
            rest = &r[close + 1..];
        } else {
            return Err("expected `.` or `[`".into());
        }
    }
    if segments.len() > MAX_STATE_PATH {
        return Err(format!("at most {MAX_STATE_PATH} steps"));
    }
    Ok((root.to_string(), segments))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnOp {
    Not,
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl UnOp {
    pub fn symbol(self) -> &'static str {
        match self {
            UnOp::Not => "!",
            UnOp::Neg => "-",
        }
    }
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message} (at offset {offset})")]
pub struct ParseError {
    pub message: String,
    pub offset: usize,
}

impl ParseError {
    fn new(message: impl Into<String>, offset: usize) -> Self {
        Self { message: message.into(), offset }
    }
}

impl Expr {
    pub fn parse(src: &str) -> Result<Expr, ParseError> {
        let mut p = Parser { toks: lex(src)?, pos: 0 };
        let e = p.ternary()?;
        match p.peek() {
            Tok::End => Ok(e),
            _ => Err(p.err("unexpected token")),
        }
    }

    pub fn eval(&self, lookup: &dyn Fn(&[String]) -> Json) -> Json {
        match self {
            Expr::Lit(v) => v.clone(),
            Expr::Path(p) => lookup(p),
            Expr::Unary(UnOp::Not, a) => Json::Bool(!truthy(&a.eval(lookup))),
            Expr::Unary(UnOp::Neg, a) => num(-to_num(&a.eval(lookup))),
            Expr::Cond(c, a, b) => {
                if truthy(&c.eval(lookup)) {
                    a.eval(lookup)
                } else {
                    b.eval(lookup)
                }
            }
            Expr::Call(f, args) => f.call(&args.iter().map(|a| a.eval(lookup)).collect::<Vec<_>>()),
            Expr::Index(v, k) => match key_segment(&k.eval(lookup)) {
                Some(seg) => self::lookup(&v.eval(lookup), &[seg]),
                None => Json::Null,
            },
            Expr::Object(fields) => Json::Object(fields.iter().map(|(k, e)| (k.clone(), e.eval(lookup))).collect()),
            Expr::List(items) => Json::Array(items.iter().map(|e| e.eval(lookup)).collect()),
            Expr::Binary(op, l, r) => {
                let lv = l.eval(lookup);
                match op {
                    BinOp::And => return if truthy(&lv) { r.eval(lookup) } else { lv },
                    BinOp::Or => return if truthy(&lv) { lv } else { r.eval(lookup) },
                    _ => {}
                }
                let rv = r.eval(lookup);
                use std::cmp::Ordering::*;
                match op {
                    BinOp::Add if lv.is_string() || rv.is_string() => {
                        Json::String(stringify(&lv) + &stringify(&rv))
                    }
                    BinOp::Add => num(to_num(&lv) + to_num(&rv)),
                    BinOp::Sub => num(to_num(&lv) - to_num(&rv)),
                    BinOp::Mul => num(to_num(&lv) * to_num(&rv)),
                    BinOp::Div => num(to_num(&lv) / to_num(&rv)),
                    BinOp::Rem => num(to_num(&lv) % to_num(&rv)),
                    BinOp::Eq => Json::Bool(loose_eq(&lv, &rv)),
                    BinOp::Ne => Json::Bool(!loose_eq(&lv, &rv)),
                    BinOp::Lt => Json::Bool(compare(&lv, &rv) == Some(Less)),
                    BinOp::Le => Json::Bool(matches!(compare(&lv, &rv), Some(Less | Equal))),
                    BinOp::Gt => Json::Bool(compare(&lv, &rv) == Some(Greater)),
                    BinOp::Ge => Json::Bool(matches!(compare(&lv, &rv), Some(Greater | Equal))),
                    BinOp::And | BinOp::Or => unreachable!(),
                }
            }
        }
    }

    /// Calls `f` for every path in the expression.
    /// Whether it calls `now()` or `today()`, so its value changes without `state`.
    pub fn reads_clock(&self) -> bool {
        match self {
            Expr::Lit(_) | Expr::Path(_) => false,
            Expr::Unary(_, a) => a.reads_clock(),
            Expr::Binary(_, l, r) => l.reads_clock() || r.reads_clock(),
            Expr::Cond(c, a, b) => c.reads_clock() || a.reads_clock() || b.reads_clock(),
            Expr::Call(f, args) => f.reads_clock(args.len()) || args.iter().any(Expr::reads_clock),
            Expr::Index(v, k) => v.reads_clock() || k.reads_clock(),
            Expr::Object(fields) => fields.iter().any(|(_, e)| e.reads_clock()),
            Expr::List(items) => items.iter().any(Expr::reads_clock),
        }
    }

    pub fn visit_paths(&self, f: &mut dyn FnMut(&[String])) {
        match self {
            Expr::Lit(_) => {}
            Expr::Path(p) => f(p),
            Expr::Unary(_, a) => a.visit_paths(f),
            Expr::Binary(_, l, r) => {
                l.visit_paths(f);
                r.visit_paths(f);
            }
            Expr::Cond(c, a, b) => {
                c.visit_paths(f);
                a.visit_paths(f);
                b.visit_paths(f);
            }
            Expr::Call(_, args) => args.iter().for_each(|a| a.visit_paths(f)),
            Expr::Index(v, k) => {
                v.visit_paths(f);
                k.visit_paths(f);
            }
            Expr::Object(fields) => fields.iter().for_each(|(_, e)| e.visit_paths(f)),
            Expr::List(items) => items.iter().for_each(|e| e.visit_paths(f)),
        }
    }

    /// Replaces every path whose root is not `keep`-ed with its current value, and
    /// works out what no longer depends on a kept root: a part that reads none
    /// becomes its value, and a `?:`, `&&` or `||` whose first operand reads none
    /// becomes the operand it picks.
    ///
    /// Renderers use this to bake server-side data into client-side expressions so the
    /// browser only ever needs the reactive `state`. [`write_js`](Self::write_js)
    /// writes the same result without building it.
    pub fn fold(&self, keep: &dyn Fn(&str) -> bool, lookup: &dyn Fn(&[String]) -> Json) -> Expr {
        match self.settle(keep, lookup) {
            Settled::Value(v) => return Expr::Lit(v),
            Settled::Pick(e) => return e.fold(keep, lookup),
            Settled::Open => {}
        }
        match self {
            Expr::Path(p) if !keep(&p[0]) => Expr::Lit(lookup(p)),
            Expr::Path(_) | Expr::Lit(_) => self.clone(),
            Expr::Unary(op, a) => Expr::Unary(*op, Box::new(a.fold(keep, lookup))),
            Expr::Binary(op, l, r) => {
                Expr::Binary(*op, Box::new(l.fold(keep, lookup)), Box::new(r.fold(keep, lookup)))
            }
            Expr::Cond(c, a, b) => Expr::Cond(
                Box::new(c.fold(keep, lookup)),
                Box::new(a.fold(keep, lookup)),
                Box::new(b.fold(keep, lookup)),
            ),
            Expr::Call(f, args) => Expr::Call(*f, args.iter().map(|a| a.fold(keep, lookup)).collect()),
            Expr::Index(v, k) => Expr::Index(Box::new(v.fold(keep, lookup)), Box::new(k.fold(keep, lookup))),
            Expr::Object(fields) => Expr::Object(fields.iter().map(|(k, e)| (k.clone(), e.fold(keep, lookup))).collect()),
            Expr::List(items) => Expr::List(items.iter().map(|e| e.fold(keep, lookup)).collect()),
        }
    }

    /// Whether any path in it has a `keep`-ed root.
    fn reads(&self, keep: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Expr::Lit(_) => false,
            Expr::Path(p) => keep(&p[0]),
            Expr::Unary(_, a) => a.reads(keep),
            Expr::Binary(_, l, r) => l.reads(keep) || r.reads(keep),
            Expr::Cond(c, a, b) => c.reads(keep) || a.reads(keep) || b.reads(keep),
            Expr::Call(f, args) => f.reads_clock(args.len()) || args.iter().any(|a| a.reads(keep)),
            Expr::Index(v, k) => v.reads(keep) || k.reads(keep),
            Expr::Object(fields) => fields.iter().any(|(_, e)| e.reads(keep)),
            Expr::List(items) => items.iter().any(|e| e.reads(keep)),
        }
    }

    /// What [`fold`](Self::fold) can work out at the top of this expression. Literals
    /// and paths are left to the caller, which handles them directly.
    fn settle<'e>(&'e self, keep: &dyn Fn(&str) -> bool, lookup: &dyn Fn(&[String]) -> Json) -> Settled<'e> {
        if matches!(self, Expr::Lit(_) | Expr::Path(_)) {
            return Settled::Open;
        }
        if !self.reads(keep) {
            return Settled::Value(self.eval(lookup));
        }
        match self {
            Expr::Cond(c, a, b) if !c.reads(keep) => Settled::Pick(if truthy(&c.eval(lookup)) { a } else { b }),
            Expr::Binary(op @ (BinOp::And | BinOp::Or), l, r) if !l.reads(keep) => {
                let lv = l.eval(lookup);
                // `&&` goes on to the right only when the left holds, `||` only when it doesn't.
                if truthy(&lv) == (*op == BinOp::And) { Settled::Pick(r) } else { Settled::Value(lv) }
            }
            _ => Settled::Open,
        }
    }

    /// Compact JSON form consumed by the browser runtime. Each node kind has a distinct
    /// discriminating key: `l` literal, `p` path, `u` unary, `b` binary, `c` conditional,
    /// `f` call (with its arguments in `a`), `i` index (`[value, key]`), `o` object
    /// (`[[key, value], …]`), `s` list.
    pub fn to_js(&self) -> Json {
        match self {
            Expr::Lit(v) => json!({ "l": v }),
            Expr::Path(p) => json!({ "p": p }),
            Expr::Unary(op, a) => json!({ "u": op.symbol(), "a": a.to_js() }),
            Expr::Binary(op, l, r) => json!({ "b": op.symbol(), "x": l.to_js(), "y": r.to_js() }),
            Expr::Cond(c, a, b) => json!({ "c": [c.to_js(), a.to_js(), b.to_js()] }),
            Expr::Call(f, args) => json!({ "f": f.name(), "a": args.iter().map(Expr::to_js).collect::<Vec<_>>() }),
            Expr::Index(v, k) => json!({ "i": [v.to_js(), k.to_js()] }),
            Expr::Object(fields) => json!({ "o": fields.iter().map(|(k, e)| json!([k, e.to_js()])).collect::<Vec<_>>() }),
            Expr::List(items) => json!({ "s": items.iter().map(Expr::to_js).collect::<Vec<_>>() }),
        }
    }

    /// `self.fold(keep, lookup).to_js()` written straight to `out` as JSON text,
    /// without building intermediate values. Renderers use this on the hot path.
    pub fn write_js<W: fmt::Write + ?Sized>(
        &self,
        out: &mut W,
        keep: &dyn Fn(&str) -> bool,
        lookup: &dyn Fn(&[String]) -> Json,
    ) -> fmt::Result {
        match self.settle(keep, lookup) {
            Settled::Value(v) => return write!(out, "{{\"l\":{v}}}"),
            Settled::Pick(e) => return e.write_js(out, keep, lookup),
            Settled::Open => {}
        }
        match self {
            Expr::Lit(v) => write!(out, "{{\"l\":{v}}}"),
            Expr::Path(p) if !keep(&p[0]) => write!(out, "{{\"l\":{}}}", lookup(p)),
            Expr::Path(p) => {
                out.write_str("{\"p\":[")?;
                for (i, seg) in p.iter().enumerate() {
                    if i > 0 {
                        out.write_char(',')?;
                    }
                    write_json_str(out, seg)?;
                }
                out.write_str("]}")
            }
            Expr::Unary(op, a) => {
                write!(out, "{{\"u\":\"{}\",\"a\":", op.symbol())?;
                a.write_js(out, keep, lookup)?;
                out.write_char('}')
            }
            Expr::Binary(op, l, r) => {
                write!(out, "{{\"b\":\"{}\",\"x\":", op.symbol())?;
                l.write_js(out, keep, lookup)?;
                out.write_str(",\"y\":")?;
                r.write_js(out, keep, lookup)?;
                out.write_char('}')
            }
            Expr::Cond(c, a, b) => {
                out.write_str("{\"c\":[")?;
                c.write_js(out, keep, lookup)?;
                out.write_char(',')?;
                a.write_js(out, keep, lookup)?;
                out.write_char(',')?;
                b.write_js(out, keep, lookup)?;
                out.write_str("]}")
            }
            Expr::Call(f, args) => {
                write!(out, "{{\"f\":\"{}\",\"a\":[", f.name())?;
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        out.write_char(',')?;
                    }
                    a.write_js(out, keep, lookup)?;
                }
                out.write_str("]}")
            }
            Expr::Index(v, k) => {
                out.write_str("{\"i\":[")?;
                v.write_js(out, keep, lookup)?;
                out.write_char(',')?;
                k.write_js(out, keep, lookup)?;
                out.write_str("]}")
            }
            Expr::Object(fields) => {
                out.write_str("{\"o\":[")?;
                for (i, (k, e)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.write_char(',')?;
                    }
                    out.write_char('[')?;
                    write_json_str(out, k)?;
                    out.write_char(',')?;
                    e.write_js(out, keep, lookup)?;
                    out.write_char(']')?;
                }
                out.write_str("]}")
            }
            Expr::List(items) => {
                out.write_str("{\"s\":[")?;
                for (i, e) in items.iter().enumerate() {
                    if i > 0 {
                        out.write_char(',')?;
                    }
                    e.write_js(out, keep, lookup)?;
                }
                out.write_str("]}")
            }
        }
    }
}

/// A computed key as a path segment: a string, or a whole number from 0 (an index).
/// Anything else picks nothing.
/// A computed key as a path segment: a string names a field, a whole number an index.
pub fn key_segment(k: &Json) -> Option<String> {
    match k {
        Json::String(s) => Some(s.clone()),
        Json::Number(n) => n.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| (f as u64).to_string()),
        _ => None,
    }
}

/// Writes `s` as a JSON string literal.
pub fn write_json_str<W: fmt::Write + ?Sized>(out: &mut W, s: &str) -> fmt::Result {
    out.write_char('"')?;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        let escaped = match c {
            '"' => "\\\"",
            '\\' => "\\\\",
            '\n' => "\\n",
            '\r' => "\\r",
            '\t' => "\\t",
            c if (c as u32) < 0x20 => {
                out.write_str(&s[start..i])?;
                write!(out, "\\u{:04x}", c as u32)?;
                start = i + 1;
                continue;
            }
            _ => continue,
        };
        out.write_str(&s[start..i])?;
        out.write_str(escaped)?;
        start = i + 1;
    }
    out.write_str(&s[start..])?;
    out.write_char('"')
}

/// Hashes a JSON value consistently with its `PartialEq`.
pub fn hash_json<H: Hasher>(v: &Json, state: &mut H) {
    std::mem::discriminant(v).hash(state);
    match v {
        Json::Null => {}
        Json::Bool(b) => b.hash(state),
        Json::Number(n) => n.hash(state),
        Json::String(s) => s.hash(state),
        Json::Array(a) => {
            a.len().hash(state);
            a.iter().for_each(|v| hash_json(v, state));
        }
        Json::Object(o) => {
            o.len().hash(state);
            for (k, v) in o {
                k.hash(state);
                hash_json(v, state);
            }
        }
    }
}

impl Hash for Expr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Expr::Lit(v) => hash_json(v, state),
            Expr::Path(p) => p.hash(state),
            Expr::Unary(op, a) => {
                op.hash(state);
                a.hash(state);
            }
            Expr::Binary(op, l, r) => {
                op.hash(state);
                l.hash(state);
                r.hash(state);
            }
            Expr::Cond(c, a, b) => {
                c.hash(state);
                a.hash(state);
                b.hash(state);
            }
            Expr::Call(f, args) => {
                f.hash(state);
                args.hash(state);
            }
            Expr::Index(v, k) => {
                v.hash(state);
                k.hash(state);
            }
            Expr::Object(fields) => fields.hash(state),
            Expr::List(items) => items.hash(state),
        }
    }
}

/// A string with `{{ expr }}` holes.
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum Part {
    Lit(String),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Template {
    pub parts: Vec<Part>,
}

impl Template {
    pub fn is_template(s: &str) -> bool {
        s.contains("{{")
    }

    pub fn parse(src: &str) -> Result<Template, ParseError> {
        // Where the `}}` closing an expression starts: past quoted strings and the braces of
        // object literals, so `{{ { a: { b: 1 }} }}` and `{{ '}}' }}` close at their end.
        fn close_of(inner: &str) -> Option<usize> {
            let bytes = inner.as_bytes();
            let (mut depth, mut quote, mut i) = (0usize, None::<u8>, 0);
            while i < bytes.len() {
                let b = bytes[i];
                match quote {
                    Some(q) => {
                        if b == b'\\' {
                            i += 1;
                        } else if b == q {
                            quote = None;
                        }
                    }
                    None => match b {
                        b'\'' | b'"' => quote = Some(b),
                        b'{' => depth += 1,
                        b'}' if depth == 0 && bytes.get(i + 1) == Some(&b'}') => return Some(i),
                        b'}' => depth = depth.saturating_sub(1),
                        _ => {}
                    },
                }
                i += 1;
            }
            None
        }
        let mut parts = Vec::new();
        let mut rest = src;
        let mut base = 0;
        while let Some(start) = rest.find("{{") {
            if start > 0 {
                parts.push(Part::Lit(rest[..start].to_string()));
            }
            let inner = &rest[start + 2..];
            let end = close_of(inner).ok_or_else(|| ParseError::new("unclosed `{{`", base + start))?;
            let expr = Expr::parse(&inner[..end])
                .map_err(|e| ParseError::new(e.message, base + start + 2 + e.offset))?;
            parts.push(Part::Expr(expr));
            let consumed = start + 2 + end + 2;
            base += consumed;
            rest = &rest[consumed..];
        }
        if !rest.is_empty() {
            parts.push(Part::Lit(rest.to_string()));
        }
        Ok(Template { parts })
    }

    /// `"{{ x }}"` evaluates to the raw value of `x` (number, bool, …), not a string.
    pub fn as_single_expr(&self) -> Option<&Expr> {
        match self.parts.as_slice() {
            [Part::Expr(e)] => Some(e),
            _ => None,
        }
    }

    pub fn eval(&self, lookup: &dyn Fn(&[String]) -> Json) -> Json {
        if let Some(e) = self.as_single_expr() {
            return e.eval(lookup);
        }
        let mut s = String::new();
        for part in &self.parts {
            match part {
                Part::Lit(l) => s.push_str(l),
                Part::Expr(e) => s.push_str(&stringify(&e.eval(lookup))),
            }
        }
        Json::String(s)
    }

    pub fn exprs(&self) -> impl Iterator<Item = &Expr> {
        self.parts.iter().filter_map(|p| match p {
            Part::Expr(e) => Some(e),
            Part::Lit(_) => None,
        })
    }

    /// Whether any path in the template has a root matching `pred`.
    pub fn references(&self, pred: &dyn Fn(&str) -> bool) -> bool {
        let mut found = false;
        for e in self.exprs() {
            e.visit_paths(&mut |p| found |= pred(&p[0]));
        }
        found
    }

    /// Whether it calls `now()` or `today()`: it's then worked out again in the browser.
    pub fn reads_clock(&self) -> bool {
        self.exprs().any(Expr::reads_clock)
    }

    pub fn fold(&self, keep: &dyn Fn(&str) -> bool, lookup: &dyn Fn(&[String]) -> Json) -> Template {
        let parts = self
            .parts
            .iter()
            .map(|p| match p {
                Part::Lit(l) => Part::Lit(l.clone()),
                Part::Expr(e) => Part::Expr(e.fold(keep, lookup)),
            })
            .collect();
        Template { parts }
    }

    pub fn to_js(&self) -> Json {
        if let Some(e) = self.as_single_expr() {
            return json!({ "r": e.to_js() });
        }
        let parts: Vec<Json> = self
            .parts
            .iter()
            .map(|p| match p {
                Part::Lit(l) => Json::String(l.clone()),
                Part::Expr(e) => e.to_js(),
            })
            .collect();
        json!({ "t": parts })
    }

    /// `self.fold(keep, lookup).to_js()` written straight to `out` as JSON text.
    pub fn write_js<W: fmt::Write + ?Sized>(
        &self,
        out: &mut W,
        keep: &dyn Fn(&str) -> bool,
        lookup: &dyn Fn(&[String]) -> Json,
    ) -> fmt::Result {
        if let Some(e) = self.as_single_expr() {
            out.write_str("{\"r\":")?;
            e.write_js(out, keep, lookup)?;
            return out.write_char('}');
        }
        out.write_str("{\"t\":[")?;
        for (i, part) in self.parts.iter().enumerate() {
            if i > 0 {
                out.write_char(',')?;
            }
            match part {
                Part::Lit(l) => write_json_str(out, l)?,
                Part::Expr(e) => e.write_js(out, keep, lookup)?,
            }
        }
        out.write_str("]}")
    }
}

// ---- value semantics (mirrored in runtime.js) ----

pub fn truthy(v: &Json) -> bool {
    match v {
        Json::Null => false,
        Json::Bool(b) => *b,
        Json::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Json::String(s) => !s.is_empty(),
        Json::Array(_) | Json::Object(_) => true,
    }
}

pub fn to_num(v: &Json) -> f64 {
    match v {
        Json::Null => 0.0,
        Json::Bool(b) => f64::from(u8::from(*b)),
        Json::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Json::String(s) if s.trim().is_empty() => f64::NAN,
        Json::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        Json::Array(_) | Json::Object(_) => f64::NAN,
    }
}

/// Number → JSON. Whole numbers become integers; NaN and infinities become `null`.
pub fn num(f: f64) -> Json {
    if !f.is_finite() {
        Json::Null
    } else if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
        Json::from(f as i64)
    } else {
        serde_json::Number::from_f64(f).map_or(Json::Null, Json::Number)
    }
}

/// The text form of a value, as it appears when interpolated into a string.
pub fn stringify(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::String(s) => s.clone(),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) => match n.as_i64() {
            Some(i) => i.to_string(),
            None => match num(n.as_f64().unwrap_or(f64::NAN)) {
                Json::Number(n) if n.is_i64() => n.to_string(),
                _ => format!("{}", n.as_f64().unwrap_or(0.0)),
            },
        },
        Json::Array(_) | Json::Object(_) => v.to_string(),
    }
}

fn loose_eq(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Number(x), Json::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

fn compare(a: &Json, b: &Json) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Json::String(x), Json::String(y)) => Some(x.cmp(y)),
        _ => to_num(a).partial_cmp(&to_num(b)),
    }
}

/// Walks `path` into `root`. Missing keys yield `null`; `.length` works on arrays and strings.
pub fn lookup(root: &Json, path: &[String]) -> Json {
    let mut cur = root;
    for (i, seg) in path.iter().enumerate() {
        let last = i + 1 == path.len();
        match cur {
            Json::Object(m) => match m.get(seg) {
                Some(v) => cur = v,
                None => return Json::Null,
            },
            Json::Array(a) if seg == "length" => {
                return if last { Json::from(a.len()) } else { Json::Null };
            }
            Json::Array(a) => match seg.parse::<usize>().ok().and_then(|n| a.get(n)) {
                Some(v) => cur = v,
                None => return Json::Null,
            },
            Json::String(s) if seg == "length" => {
                return if last { Json::from(s.encode_utf16().count()) } else { Json::Null };
            }
            _ => return Json::Null,
        }
    }
    cur.clone()
}

// ---- lexer ----

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Op(&'static str),
    End,
}

const OPS2: [&str; 6] = ["==", "!=", "<=", ">=", "&&", "||"];
const OPS1: [&str; 18] = ["+", "-", "*", "/", "%", "<", ">", "!", "?", ":", "(", ")", ".", "[", "]", ",", "{", "}"];

fn lex(src: &str) -> Result<Vec<(Tok, usize)>, ParseError> {
    let mut out: Vec<(Tok, usize)> = Vec::new();
    let mut chars = src.char_indices().peekable();
    while let Some(&(i, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c.is_ascii_digit() {
            // After `.` only an integer is allowed, so `rows.1.2` is a path, not `rows . 1.2`.
            let int_only = matches!(out.last(), Some((Tok::Op("."), _)));
            let mut end = i;
            let mut seen_dot = false;
            while let Some(&(j, d)) = chars.peek() {
                if d.is_ascii_digit() {
                    end = j + 1;
                    chars.next();
                } else if d == '.'
                    && !int_only
                    && !seen_dot
                    && src[j + 1..].starts_with(|x: char| x.is_ascii_digit())
                {
                    seen_dot = true;
                    end = j + 1;
                    chars.next();
                } else {
                    break;
                }
            }
            let n = src[i..end].parse().map_err(|_| ParseError::new("invalid number", i))?;
            out.push((Tok::Num(n), i));
            continue;
        }
        if c == '\'' || c == '"' {
            chars.next();
            let mut s = String::new();
            loop {
                match chars.next() {
                    None => return Err(ParseError::new("unterminated string", i)),
                    Some((_, q)) if q == c => break,
                    Some((_, '\\')) => match chars.next() {
                        Some((_, 'n')) => s.push('\n'),
                        Some((_, 't')) => s.push('\t'),
                        Some((_, e)) => s.push(e),
                        None => return Err(ParseError::new("unterminated string", i)),
                    },
                    Some((_, ch)) => s.push(ch),
                }
            }
            out.push((Tok::Str(s), i));
            continue;
        }
        if c.is_alphabetic() || c == '_' || c == '$' {
            let mut end = i;
            while let Some(&(j, d)) = chars.peek() {
                if d.is_alphanumeric() || d == '_' || d == '$' {
                    end = j + d.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
            out.push((Tok::Ident(src[i..end].to_string()), i));
            continue;
        }
        let rest = &src[i..];
        if let Some(op) = OPS2.iter().find(|op| rest.starts_with(**op)) {
            out.push((Tok::Op(op), i));
            chars.next();
            chars.next();
            continue;
        }
        if let Some(op) = OPS1.iter().find(|op| rest.starts_with(**op)) {
            out.push((Tok::Op(op), i));
            chars.next();
            continue;
        }
        return Err(ParseError::new(format!("unexpected character `{c}`"), i));
    }
    out.push((Tok::End, src.len()));
    Ok(out)
}

// ---- parser ----

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
}

fn bin_op(o: &str) -> Option<(BinOp, u8)> {
    Some(match o {
        "||" => (BinOp::Or, 1),
        "&&" => (BinOp::And, 2),
        "==" => (BinOp::Eq, 3),
        "!=" => (BinOp::Ne, 3),
        "<" => (BinOp::Lt, 4),
        "<=" => (BinOp::Le, 4),
        ">" => (BinOp::Gt, 4),
        ">=" => (BinOp::Ge, 4),
        "+" => (BinOp::Add, 5),
        "-" => (BinOp::Sub, 5),
        "*" => (BinOp::Mul, 6),
        "/" => (BinOp::Div, 6),
        "%" => (BinOp::Rem, 6),
        _ => return None,
    })
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].0
    }

    /// The token `n` after the next one, or the end.
    fn peek_at(&self, n: usize) -> &Tok {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)].0
    }

    fn offset(&self) -> usize {
        self.toks[self.pos].1
    }

    fn next(&mut self) -> Tok {
        let t = self.toks[self.pos].0.clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, op: &str) -> bool {
        if matches!(self.peek(), Tok::Op(o) if *o == op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, op: &str) -> Result<(), ParseError> {
        if self.eat(op) { Ok(()) } else { Err(self.err(format!("expected `{op}`"))) }
    }

    fn err(&self, message: impl Into<String>) -> ParseError {
        ParseError::new(message, self.offset())
    }

    fn ternary(&mut self) -> Result<Expr, ParseError> {
        let cond = self.binary(1)?;
        if !self.eat("?") {
            return Ok(cond);
        }
        let a = self.ternary()?;
        self.expect(":")?;
        let b = self.ternary()?;
        Ok(Expr::Cond(Box::new(cond), Box::new(a), Box::new(b)))
    }

    fn binary(&mut self, min: u8) -> Result<Expr, ParseError> {
        let mut left = self.unary()?;
        while let Tok::Op(o) = self.peek() {
            let Some((op, prec)) = bin_op(o) else { break };
            if prec < min {
                break;
            }
            self.pos += 1;
            let right = self.binary(prec + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        if self.eat("!") {
            return Ok(Expr::Unary(UnOp::Not, Box::new(self.unary()?)));
        }
        if self.eat("-") {
            return Ok(Expr::Unary(UnOp::Neg, Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, ParseError> {
        let at = self.offset();
        match self.next() {
            Tok::Num(n) => Ok(Expr::Lit(num(n))),
            Tok::Str(s) => Ok(Expr::Lit(Json::String(s))),
            Tok::Ident(id) => match id.as_str() {
                "true" => Ok(Expr::Lit(Json::Bool(true))),
                "false" => Ok(Expr::Lit(Json::Bool(false))),
                "null" => Ok(Expr::Lit(Json::Null)),
                _ if matches!(self.peek(), Tok::Op("(")) => {
                    let e = self.call(&id, at)?;
                    self.lookups(e)
                }
                _ => self.path(id),
            },
            Tok::Op("(") => {
                let e = self.ternary()?;
                self.expect(")")?;
                self.lookups(e)
            }
            // A list: `['done', 'failed']`.
            Tok::Op("[") => {
                let mut items = Vec::new();
                if !self.eat("]") {
                    loop {
                        items.push(self.ternary()?);
                        if self.eat("]") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
                self.lookups(Expr::List(items))
            }
            // An object: `{ rows: [], kind: 'unmerge', 'two words': 1 }`.
            Tok::Op("{") => {
                let mut fields: Vec<(String, Expr)> = Vec::new();
                if !self.eat("}") {
                    loop {
                        let at = self.offset();
                        let key = match self.next() {
                            Tok::Ident(k) | Tok::Str(k) => k,
                            _ => return Err(ParseError::new("expected a key (a name or a quoted string) in `{}`", at)),
                        };
                        self.expect(":")?;
                        let value = self.ternary()?;
                        match fields.iter_mut().find(|(k, _)| *k == key) {
                            Some(field) => field.1 = value,
                            None => fields.push((key, value)),
                        }
                        if self.eat("}") {
                            break;
                        }
                        self.expect(",")?;
                    }
                }
                self.lookups(Expr::Object(fields))
            }
            Tok::End => Err(ParseError::new("unexpected end of expression", at)),
            _ => Err(ParseError::new("unexpected token", at)),
        }
    }

    /// `.name`, `.0` and `[key]` after a value that isn't a path, such as a call's:
    /// `find(rows, 'id', 3).name`.
    fn lookups(&mut self, mut e: Expr) -> Result<Expr, ParseError> {
        loop {
            if self.eat(".") {
                let at = self.offset();
                let key = match self.next() {
                    Tok::Ident(s) => Json::String(s),
                    Tok::Num(n) if n.fract() == 0.0 && n >= 0.0 => Json::from(n as u64),
                    _ => return Err(ParseError::new("expected a property name after `.`", at)),
                };
                e = Expr::Index(Box::new(e), Box::new(Expr::Lit(key)));
            } else if self.eat("[") {
                let at = self.offset();
                let key = self.ternary().map_err(|_| ParseError::new("expected a key inside `[]`", at))?;
                self.expect("]")?;
                e = Expr::Index(Box::new(e), Box::new(key));
            } else {
                return Ok(e);
            }
        }
    }

    fn call(&mut self, name: &str, at: usize) -> Result<Expr, ParseError> {
        let f = Func::from_name(name)
            .ok_or_else(|| ParseError::new(format!("unknown function `{name}`; the functions are {}", func_list()), at))?;
        self.expect("(")?;
        let mut args = Vec::new();
        if !self.eat(")") {
            loop {
                args.push(self.ternary()?);
                if self.eat(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        let (min, max) = f.arity();
        if args.len() < min || args.len() > max {
            let takes = if min == max { min.to_string() } else { format!("{min} or {max}") };
            return Err(ParseError::new(format!("`{name}` takes {takes} argument(s)"), at));
        }
        Ok(Expr::Call(f, args))
    }

    /// A path: `a.b`, `a['b']`, `a[0]`; or, once a key is computed (`names[dim]`),
    /// lookups on its value, with what follows (`names[dim].short`) looked up on that.
    fn path(&mut self, root: String) -> Result<Expr, ParseError> {
        let index = |n: f64| (n.fract() == 0.0 && n >= 0.0).then(|| (n as u64).to_string());
        let mut segs = vec![root];
        let mut computed: Option<Expr> = None;
        // A literal segment: onto the path, or looked up on the computed value.
        let push = |segs: &mut Vec<String>, computed: &mut Option<Expr>, seg: String| match computed.take() {
            Some(e) => *computed = Some(Expr::Index(Box::new(e), Box::new(Expr::Lit(Json::String(seg))))),
            None => segs.push(seg),
        };
        loop {
            if self.eat(".") {
                let at = self.offset();
                match self.next() {
                    Tok::Ident(s) => push(&mut segs, &mut computed, s),
                    Tok::Num(n) if index(n).is_some() => push(&mut segs, &mut computed, index(n).unwrap()),
                    _ => return Err(ParseError::new("expected a property name after `.`", at)),
                }
            } else if self.eat("[") {
                let at = self.offset();
                match (self.peek(), self.peek_at(1)) {
                    (Tok::Str(s), Tok::Op("]")) => {
                        let s = s.clone();
                        self.next();
                        push(&mut segs, &mut computed, s);
                    }
                    (Tok::Num(n), Tok::Op("]")) if index(*n).is_some() => {
                        let seg = index(*n).unwrap();
                        self.next();
                        push(&mut segs, &mut computed, seg);
                    }
                    _ => {
                        let key = self.ternary().map_err(|_| ParseError::new("expected a key inside `[]`", at))?;
                        let base = computed.take().unwrap_or_else(|| Expr::Path(std::mem::take(&mut segs)));
                        computed = Some(Expr::Index(Box::new(base), Box::new(key)));
                    }
                }
                self.expect("]")?;
            } else {
                return Ok(computed.unwrap_or(Expr::Path(segs)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(src: &str, data: Json) -> Json {
        Expr::parse(src).unwrap().eval(&|p| lookup(&data, p))
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(eval("1 + 2 * 3", Json::Null), json!(7));
        assert_eq!(eval("(1 + 2) * 3", Json::Null), json!(9));
        assert_eq!(eval("7 % 4 - -1", Json::Null), json!(4));
        assert_eq!(eval("1 / 0", Json::Null), Json::Null);
        assert_eq!(eval("0.1 + 0.2", Json::Null), json!(0.30000000000000004));
    }

    #[test]
    fn paths_and_strings() {
        let data = json!({ "p": { "name": "Mug", "tags": ["a", "b"], "first-name": "X" } });
        assert_eq!(eval("p.name + '!'", data.clone()), json!("Mug!"));
        assert_eq!(eval("p.tags[1]", data.clone()), json!("b"));
        assert_eq!(eval("p.tags.0", data.clone()), json!("a"));
        assert_eq!(eval("p.tags.length", data.clone()), json!(2));
        assert_eq!(eval("p['first-name']", data.clone()), json!("X"));
        assert_eq!(eval("p.missing.deep", data), Json::Null);
    }

    #[test]
    fn computed_keys() {
        let data = json!({ "names": { "region": "Region", "a": { "short": "A" } }, "dim": "region", "list": [1, 2, 3], "i": 2 });
        assert_eq!(eval("names[dim]", data.clone()), json!("Region"));
        assert_eq!(eval("names['a'].short", data.clone()), json!("A"));
        assert_eq!(eval("names[dim == 'x' ? dim : 'a'].short", data.clone()), json!("A"));
        assert_eq!(eval("list[i]", data.clone()), json!(3));
        assert_eq!(eval("list[i - 1] + list[0]", data.clone()), json!(3));
        assert_eq!(eval("list[0.5]", data.clone()), Json::Null);
        assert_eq!(eval("names[missing]", data), Json::Null);
        // A literal key stays a plain path.
        assert_eq!(Expr::parse("a['b'][0]").unwrap(), Expr::Path(vec!["a".into(), "b".into(), "0".into()]));
        assert!(matches!(Expr::parse("a[b].c").unwrap(), Expr::Index(_, _)));
        assert!(Expr::parse("a[]").is_err());
        assert!(Expr::parse("a[b").is_err());
    }

    #[test]
    fn logic_and_ternary() {
        let data = json!({ "qty": 3 });
        assert_eq!(eval("qty > 1 && qty < 5", data.clone()), json!(true));
        assert_eq!(eval("qty == 1 ? 'one' : 'many'", data.clone()), json!("many"));
        assert_eq!(eval("missing || 'fallback'", data.clone()), json!("fallback"));
        assert_eq!(eval("!qty", data), json!(false));
    }

    #[test]
    fn templates() {
        let data = json!({ "n": 2, "ok": true });
        let t = Template::parse("₹{{ n * 10 }} total").unwrap();
        assert_eq!(t.eval(&|p| lookup(&data, p)), json!("₹20 total"));
        let raw = Template::parse("{{ ok }}").unwrap();
        assert_eq!(raw.eval(&|p| lookup(&data, p)), json!(true));
        assert!(Template::parse("{{ n ").is_err());
        assert!(Template::parse("{{ }}").is_err());
    }

    #[test]
    fn fold_keeps_only_reactive_roots() {
        let data = json!({ "price": 5, "qty": 2 });
        let e = Expr::parse("price * qty").unwrap();
        let folded = e.fold(&|r| r == "qty", &|p| lookup(&data, p));
        assert_eq!(folded.to_js(), json!({ "b": "*", "x": { "l": 5 }, "y": { "p": ["qty"] } }));
    }

    #[test]
    fn fold_works_out_what_reads_no_kept_root() {
        let data = json!({ "price": 5, "opt": { "value": "b" } });
        let fold = |src: &str| Expr::parse(src).unwrap().fold(&|r| r == "qty", &|p| lookup(&data, p)).to_js();
        assert_eq!(fold("price * 2 + qty"), json!({ "b": "+", "x": { "l": 10 }, "y": { "p": ["qty"] } }));
        assert_eq!(fold("opt.value != null ? opt.value : opt"), json!({ "l": "b" }));
        assert_eq!(fold("price > 1 ? qty : 0"), json!({ "p": ["qty"] }));
        assert_eq!(fold("price && qty"), json!({ "p": ["qty"] }));
        assert_eq!(fold("price || qty"), json!({ "l": 5 }));
        assert_eq!(fold("!price && qty"), json!({ "l": false }));
        assert_eq!(fold("qty || price"), json!({ "b": "||", "x": { "p": ["qty"] }, "y": { "l": 5 } }));
    }

    #[test]
    fn write_js_matches_fold_to_js() {
        let data = json!({ "price": 5, "name": "a\"b\\c\n\u{1}", "obj": { "k": [1, null] } });
        let keep = |r: &str| r == "qty";
        let lookup = |p: &[String]| lookup(&data, p);
        for src in [
            "{{ price * qty }}",
            "x{{ qty }}y",
            "{{ !qty ? name : obj }}",
            "{{ -qty + obj.k[1] }}",
            "\"quoted\" {{ qty['we\\ird'] }}",
            "{{ qty && 'a\\tb' || 1.5 }}",
            "{{ price > 1 ? qty : name }}",
            "{{ price + 1 == 6 && qty }}",
            "{{ !price || qty }}",
            "{{ (price * 2) + qty }}",
            "{{ qty ? price - 1 : -price }}",
            "{{ includes(obj.k, 1) ? qty : 0 }}",
        ] {
            let t = Template::parse(src).unwrap();
            let mut out = String::new();
            t.write_js(&mut out, &keep, &lookup).unwrap();
            let parsed: Json = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{src}: {e}\n{out}"));
            assert_eq!(parsed, t.fold(&keep, &lookup).to_js(), "{src}");
        }
    }

    #[test]
    fn parse_errors() {
        assert!(Expr::parse("a +").is_err());
        assert!(Expr::parse("a b").is_err());
        assert!(Expr::parse("a.").is_err());
        assert!(Expr::parse("foo(1)").is_err());
        assert!(Expr::parse("range()").is_err());
        assert!(Expr::parse("range(1, 2, 3)").is_err());
        assert!(Expr::parse("range(1,)").is_err());
        assert!(Expr::parse("a, b").is_err());
    }

    #[test]
    fn range() {
        let data = json!({ "n": 3, "s": "2", "big": 1e9 });
        assert_eq!(eval("range(n)", data.clone()), json!([0, 1, 2]));
        assert_eq!(eval("range(1, n + 1)", data.clone()), json!([1, 2, 3]));
        assert_eq!(eval("range(s)", data.clone()), json!([0, 1]));
        assert_eq!(eval("range(2.9)", data.clone()), json!([0, 1]));
        assert_eq!(eval("range(-1)", data.clone()), json!([]));
        assert_eq!(eval("range(5, 2)", data.clone()), json!([]));
        assert_eq!(eval("range(missing)", data.clone()), json!([]));
        assert_eq!(eval("range(n).length", data.clone()), json!(3), "lookups follow a call too");
        assert_eq!(eval("range(big)", data.clone()).as_array().unwrap().len(), MAX_RANGE);
        assert_eq!(eval("range(n) == range(0, 3)", data), json!(true));
        let e = Expr::parse("range(n + 1)").unwrap();
        assert_eq!(e.to_js(), json!({ "f": "range", "a": [{ "b": "+", "x": { "p": ["n"] }, "y": { "l": 1 } }] }));
    }

    #[test]
    fn includes_and_toggle() {
        let data = json!({ "tags": ["a", 2], "s": "abc", "dup": [1, 1, 2] });
        assert_eq!(eval("includes(tags, 'a')", data.clone()), json!(true));
        assert_eq!(eval("includes(tags, 2.0)", data.clone()), json!(true));
        assert_eq!(eval("includes(tags, '2')", data.clone()), json!(false));
        assert_eq!(eval("includes(s, 'a')", data.clone()), json!(false), "a string isn't a list");
        assert_eq!(eval("includes(missing, 1)", data.clone()), json!(false));
        assert_eq!(eval("toggle(tags, 'a')", data.clone()), json!([2]));
        assert_eq!(eval("toggle(tags, 'b')", data.clone()), json!(["a", 2, "b"]));
        assert_eq!(eval("toggle(missing, 'b')", data.clone()), json!(["b"]));
        assert_eq!(eval("toggle(dup, 1)", data.clone()), json!([2]), "every copy goes");
        assert_eq!(eval("round(2.5)", data.clone()), json!(3));
        assert_eq!(eval("round(-2.5)", data.clone()), json!(-3));
        assert_eq!(eval("round(1234.5678, 2)", data.clone()), json!(1234.57));
        assert_eq!(eval("round(s, 1)", data.clone()), json!(0), "not a number counts as 0");
        assert_eq!(eval("round(1.23456789012345, 20)", data.clone()), json!(1.2345678901), "at most 10 digits");
        assert!(Expr::parse("includes(tags)").is_err());
        let err = Expr::parse("contains(tags, 1)").unwrap_err().to_string();
        assert!(err.contains("`range`, `includes`, `toggle`, `round`, `pad`, "), "{err}");
        assert!(err.contains("`date`, `now`, `today`, `map`, "), "{err}");
        assert!(err.contains("`parse`, `relative` and `diff`"), "{err}");
    }

    #[test]
    fn text_functions() {
        let data = json!({ "n": 42, "s": "  Mixed Case  ", "e": "a😀b", "f": 1.5, "nil": null });
        assert_eq!(eval("pad(n, 5)", data.clone()), json!("00042"));
        assert_eq!(eval("pad(n, 1)", data.clone()), json!("42"), "longer text is kept");
        assert_eq!(eval("pad('7', 4, 'ab')", data.clone()), json!("aba7"));
        assert_eq!(eval("pad('7', 4, '')", data.clone()), json!("7"));
        assert_eq!(eval("pad(e, 4, '*')", data.clone()), json!("*a😀b"), "counts characters");
        assert_eq!(eval("pad(1, 1000)", data.clone()).as_str().unwrap().len(), MAX_PAD);
        assert_eq!(eval("pad(nil, 3)", data.clone()), json!("000"));
        assert_eq!(eval("upper(s)", data.clone()), json!("  MIXED CASE  "));
        assert_eq!(eval("lower(trim(s))", data.clone()), json!("mixed case"));
        assert_eq!(eval("upper('straße')", data.clone()), json!("STRASSE"));
        assert_eq!(eval("slice('INVOICE', 0, 3)", data.clone()), json!("INV"));
        assert_eq!(eval("slice('2026', -2)", data.clone()), json!("26"));
        assert_eq!(eval("slice(e, 1, 2)", data.clone()), json!("😀"));
        assert_eq!(eval("slice('abc', 2, 1)", data.clone()), json!(""));
        assert_eq!(eval("slice('abc', -9, 99)", data.clone()), json!("abc"));
        assert_eq!(eval("replace('a b c', ' ', '-')", data.clone()), json!("a-b-c"));
        assert_eq!(eval("replace('a.b', '.', '$&')", data.clone()), json!("a$&b"), "not a pattern");
        assert_eq!(eval("replace('ab', '', 'x')", data.clone()), json!("ab"));
        assert_eq!(eval("upper(f)", data), json!("1.5"));
    }

    #[test]
    fn dates() {
        let data = json!({ "d": "2026-03-04", "t": "2026-03-04T09:05:07.123+05:30", "ms": 1_772_615_107_000_i64, "huge": 1e20 });
        assert_eq!(eval("date(d)", data.clone()), json!("2026-03-04"));
        assert_eq!(eval("date(d, 'DD/MM/YY')", data.clone()), json!("04/03/26"));
        assert_eq!(eval("date(d, 'D.M.YYYY')", data.clone()), json!("4.3.2026"));
        assert_eq!(eval("date(t, 'YYYYMMDD-HHmmss')", data.clone()), json!("20260304-090507"), "as written");
        assert_eq!(eval("date('2026-03-04 18:30', 'H:mm')", data.clone()), json!("18:30"));
        assert_eq!(eval("date(ms, 'YYYY-MM-DD HH:mm:ss')", data.clone()), json!("2026-03-04 09:05:07"));
        assert_eq!(eval("date(0, 'YYYY')", data.clone()), json!("1970"));
        assert_eq!(eval("date(-1, 'YYYY-MM-DD HH:mm:ss')", data.clone()), json!("1969-12-31 23:59:59"));
        assert_eq!(eval("date(d, '[Day] D [of] M')", data.clone()), json!("Day 4 of 3"));
        assert_eq!(eval("'INV-' + date(d, 'YYYY') + '-' + pad(7, 4)", data.clone()), json!("INV-2026-0007"));
        for bad in ["date('2026-02-30')", "date('2025-13-01')", "date('soon')", "date(nil)", "date('2026-3-4')", "date(huge)"] {
            assert_eq!(eval(bad, data.clone()), Json::Null, "{bad}");
        }
        assert_eq!(eval("date('2024-02-29')", data), json!("2024-02-29"));
    }

    #[test]
    fn clock() {
        let (now, today) = (eval("now()", json!({})), eval("today()", json!({})));
        let (now, today) = (now.as_str().unwrap(), today.as_str().unwrap());
        assert!(now.len() == 20 && now.ends_with('Z'), "the server's is UTC, with its `Z`: {now}");
        assert!(now.starts_with(today) || now < today, "{now} {today}");
        assert_eq!(eval("date(now(), 'YYYY-MM-DD') == date(today())", json!({})), json!(true));
        assert!(Expr::parse("now(1)").is_err());
        // Never folded, even with nothing kept, and seen as reading the clock.
        let e = Expr::parse("'INV-' + date(today(), 'YYYY') + n").unwrap();
        let folded = e.fold(&|_| false, &|_| json!(7));
        assert_eq!(
            folded.to_js(),
            json!({ "b": "+", "x": { "b": "+", "x": { "l": "INV-" }, "y": { "f": "date", "a": [{ "f": "today", "a": [] }, { "l": "YYYY" }] } }, "y": { "l": 7 } })
        );
        assert!(e.reads_clock() && !Expr::parse("date(d)").unwrap().reads_clock());
        assert!(Template::parse("Due {{ today() }}").unwrap().reads_clock());
    }
}
