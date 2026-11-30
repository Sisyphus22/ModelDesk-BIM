//! A project turned from feet and inches to metric, in one step: its
//! units, its number formats, its drawing standard and scales, and what
//! was typed by hand, the names of types (`Pad footing 24" × 24"`) and
//! the words of notes (`#4 AT 16" O.C.`). Nothing moves: a wall keeps its
//! size, and is written 140 instead of 5 1/2".

use crate::units::{LengthUnit, NumberKind, Units};
use crate::{Element, ElementKind, Model, Transaction};
use serde_json::Value;

/// Text that names something kept elsewhere under that name, or is no one's
/// words: left as it is.
const KEPT: &[&str] = &[
    "id",
    "pattern",
    "surface_pattern",
    "catalogue",
    "key",
    "symbol",
    "font",
    "picture",
    "data",
    "file",
    "location",
    "pixels",
    "rgba",
];

/// The step that turns `model` to metric; empty when it is so already.
pub fn to_metric(model: &Model) -> Transaction {
    let mut tx = Transaction::new("Convert to metric");
    if model.units().length.is_imperial() {
        let units = crate::units::set_units(model, Units::of(LengthUnit::Millimetres));
        tx.ops.extend(units.ops);
    }
    // the style pack: no imperial number formats, ISO scales
    let pack = crate::styles::active_pack(model).into_owned();
    let mut now = pack.clone();
    for k in NumberKind::ALL {
        if now
            .number_formats
            .get(k)
            .unit
            .is_some_and(LengthUnit::is_imperial)
        {
            *now.number_formats.get_mut(k) = Default::default();
        }
    }
    let from = crate::standards::of(model);
    let mut moved = vec![];
    if from.name == "US" {
        now.standard = None;
        moved = crate::standards::rescaled_views(model, &from, &crate::standards::iso());
    }
    if now != pack {
        let own = model
            .iter()
            .find(|e| matches!(&e.kind, ElementKind::StylePack(_)));
        match own {
            Some(before) => {
                let mut after = before.clone();
                after.kind = ElementKind::StylePack(Box::new(now));
                tx = tx.replace(before.clone(), after);
            }
            None => tx.ops.extend(crate::styles::apply_pack(model, &now).ops),
        }
    }
    for e in model.iter() {
        if matches!(e.kind, ElementKind::StylePack(_) | ElementKind::Units(_)) {
            continue;
        }
        // a view may move to a new scale and have words in it as well
        let start = moved
            .iter()
            .find(|(b, _)| b.id == e.id)
            .map_or(e, |(_, a)| a);
        let after = reworded(start);
        match after {
            Some(after) => tx = tx.replace(e.clone(), after),
            None if !std::ptr::eq(start, e) => tx = tx.replace(e.clone(), start.clone()),
            None => {}
        }
    }
    tx
}

/// `model` in metric.
pub fn converted(model: Model) -> Model {
    let tx = to_metric(&model);
    let mut doc = crate::Document::from_model(model.clone());
    match doc.commit(tx) {
        Ok(()) => doc.model().clone(),
        Err(_) => model,
    }
}

/// `e` with its words in metric, if any of them change.
fn reworded(e: &Element) -> Option<Element> {
    let mut v = serde_json::to_value(e).ok()?;
    if !walk(&mut v) {
        return None;
    }
    let after: Element = serde_json::from_value(v).ok()?;
    (after.validate().is_ok() && after != *e).then_some(after)
}

fn walk(v: &mut Value) -> bool {
    match v {
        Value::String(s) => {
            if s.len() > 8000 {
                return false;
            }
            let t = text(s);
            let changed = t != *s;
            *s = t;
            changed
        }
        Value::Array(a) => a.iter_mut().fold(false, |c, v| walk(v) | c),
        Value::Object(o) => o
            .iter_mut()
            .filter(|(k, _)| !KEPT.contains(&k.as_str()))
            .fold(false, |c, (_, v)| walk(v) | c),
        _ => false,
    }
}

/// A sawn size's name and what it measures, mm.
const SAWN: &[(&str, &str)] = &[
    ("1×4", "19×89"),
    ("1×6", "19×140"),
    ("1×8", "19×184"),
    ("2×4", "38×89"),
    ("2×6", "38×140"),
    ("2×8", "38×184"),
    ("2×10", "38×235"),
    ("2×12", "38×286"),
    ("4×4", "89×89"),
    ("4×6", "89×140"),
    ("4×8", "89×184"),
    ("4×10", "89×235"),
    ("4×12", "89×286"),
    ("6×6", "140×140"),
    ("6×8", "140×184"),
    ("8×8", "184×184"),
];

/// `s` with its feet, inches, pounds and degrees of insulation in metric.
pub fn text(s: &str) -> String {
    if !s.bytes().any(|b| b.is_ascii_digit()) {
        return s.to_string();
    }
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 16);
    let mut i = 0;
    while i < c.len() {
        let before = i.checked_sub(1).map(|k| c[k]);
        let fresh =
            before.is_none_or(|b| !(b.is_alphanumeric() || b == '.' || b == '/' || b == ','));
        if fresh && c[i].is_ascii_digit() {
            if let Some((t, n)) = sawn(&c[i..]).or_else(|| quantity(&c[i..])) {
                out.push_str(&t);
                i += n;
                continue;
            }
            // a number that stays: whole, so its tail isn't read as one
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == ',') {
                out.push(c[i]);
                i += 1;
            }
            continue;
        }
        if fresh && (c[i] == 'R' || c[i] == 'U') {
            if let Some((t, n)) = insulation(&c[i..]) {
                out.push_str(&t);
                i += n;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    sizes(out)
}

/// The unit of a length written here, until it is known whether the
/// length is one of a size's: no text has this character in it.
const UNIT: char = '\u{e0ff}';

/// In a size of several lengths the unit goes without saying, as drawings
/// write them: 610 × 610 × 254.
fn sizes(s: String) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, k) in c.iter().enumerate() {
        if *k != UNIT {
            out.push(*k);
            continue;
        }
        let next = c[i + 1..].iter().find(|k| **k != ' ');
        let before = c[..i]
            .iter()
            .rev()
            .skip_while(|k| k.is_ascii_digit())
            .find(|k| **k != ' ');
        let times = |k: Option<&char>| matches!(k, Some('×'));
        if !times(next) && !times(before) {
            out.push_str(" mm");
        }
    }
    out
}

fn sawn(c: &[char]) -> Option<(String, usize)> {
    let mut best: Option<(&str, usize)> = None;
    for (name, size) in SAWN {
        let n: Vec<char> = name.chars().collect();
        if c.starts_with(&n) && best.is_none_or(|b| n.len() > b.1) {
            best = Some((size, n.len()));
        }
    }
    let (size, n) = best?;
    // not the start of a longer number, nor a size in inches or mm
    match c.get(n) {
        Some(k) if k.is_ascii_digit() || matches!(k, '.' | '"' | '\'' | '″' | '′' | '×' | '/') => {
            return None
        }
        _ => {}
    }
    let tail: String = c[n..].iter().take(4).collect();
    if tail.trim_start().starts_with("mm") || tail.trim_start().starts_with('×') {
        return None;
    }
    Some((size.to_string(), n))
}

/// A number, whole, decimal or with thousands (`9,400`), and its length.
fn number(c: &[char]) -> Option<(f64, usize)> {
    let mut n = 0;
    while n < c.len()
        && (c[n].is_ascii_digit()
            || ((c[n] == '.' || c[n] == ',') && c.get(n + 1).is_some_and(|d| d.is_ascii_digit())))
    {
        n += 1;
    }
    let t: String = c[..n].iter().filter(|k| **k != ',').collect();
    Some((t.parse().ok()?, n))
}

/// A number that may have a fraction (`1 1/2`, `3/4`, `16`).
fn mixed(c: &[char]) -> Option<(f64, usize)> {
    let (a, n) = number(c)?;
    let over = |c: &[char]| -> Option<(f64, usize)> {
        let (top, k) = number(c)?;
        if c.get(k) != Some(&'/') {
            return None;
        }
        let (under, m) = number(&c[k + 1..])?;
        (under > 0.0).then_some((top / under, k + 1 + m))
    };
    if let Some(f) = over(c) {
        return Some(f);
    }
    if matches!(c.get(n), Some(' ' | '-')) {
        if let Some((f, k)) = over(&c[n + 1..]) {
            return Some((a + f, n + 1 + k));
        }
    }
    Some((a, n))
}

fn is_foot(c: Option<&char>) -> bool {
    matches!(c, Some('\'' | '′'))
}
fn is_inch(c: Option<&char>) -> bool {
    matches!(c, Some('"' | '″'))
}

/// Does the word `w` come here, whole?
fn word(c: &[char], w: &str) -> bool {
    let w: Vec<char> = w.chars().collect();
    c.len() >= w.len()
        && c.iter().zip(&w).all(|(a, b)| a.eq_ignore_ascii_case(b))
        && !c.get(w.len()).is_some_and(|k| k.is_alphanumeric())
}

fn mm(m: f64) -> String {
    format!("{:.0}{UNIT}", m * 1000.0)
}

/// A number with as few decimals as say it.
fn short(v: f64, places: usize) -> String {
    let t = format!("{v:.places$}");
    if t.contains('.') {
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        t
    }
}

fn quantity(c: &[char]) -> Option<(String, usize)> {
    const INCH: f64 = 0.0254;
    const FOOT: f64 = 0.3048;
    let (v, n) = mixed(c)?;
    // 10', 3'-6 1/2"
    if is_foot(c.get(n)) {
        let mut end = n + 1;
        let mut inches = 0.0;
        let mut k = end;
        while matches!(c.get(k), Some('-' | ' ')) {
            k += 1;
        }
        if let Some((i, m)) = c.get(k..).and_then(mixed) {
            if is_inch(c.get(k + m)) {
                inches = i;
                end = k + m + 1;
            }
        }
        return Some((mm(v * FOOT + inches * INCH), end));
    }
    let gap = c.get(n) == Some(&' ');
    let after = n + gap as usize;
    let rest = c.get(after..).unwrap_or(&[]);
    let inches = if is_inch(c.get(n)) {
        Some(n + 1)
    } else if word(rest, "inches") {
        Some(after + 6)
    } else if word(rest, "inch") {
        Some(after + 4)
    } else if gap && word(rest, "in") && measures(&rest[2..]) {
        Some(after + 2)
    } else {
        None
    };
    if let Some(end) = inches {
        for per in [" per foot", " per ft"] {
            if word(&c[end..], per) {
                let fall = v * INCH / FOOT * 1000.0;
                return Some((format!("{fall:.0} mm per m"), end + per.len()));
            }
        }
        return Some((mm(v * INCH), end));
    }
    for (w, k, unit, places) in [
        ("sq ft", 0.092_903_04, "m²", 1),
        ("ft²", 0.092_903_04, "m²", 1),
        ("ft³", 0.028_316_846_6, "m³", 2),
        ("cu ft", 0.028_316_846_6, "m³", 2),
        ("ft", FOOT, "m", 2),
        ("feet", FOOT, "m", 2),
        ("foot", FOOT, "m", 2),
        ("psf", 0.047_880_26, "kPa", 1),
        ("psi", 0.006_894_757, "MPa", 1),
        ("mph", 1.609_344, "km/h", 0),
        ("mil", 0.0254, "mm", 2),
    ] {
        if word(rest, w) {
            let t = v * k;
            let places = if t >= 100.0 { 0 } else { places };
            return Some((
                format!("{} {unit}", short(t, places)),
                after + w.chars().count(),
            ));
        }
    }
    None
}

/// After a number and "in": is it inches, rather than the word?
fn measures(c: &[char]) -> bool {
    let t: String = c.iter().take(9).collect::<String>().to_lowercase();
    ![
        "the ", "a ", "an ", "each ", "every ", "this ", "its ", "all ",
    ]
    .iter()
    .any(|w| t.trim_start().starts_with(w))
}

/// R-23 and U-0.17. R-3 and below are building codes' occupancies.
fn insulation(c: &[char]) -> Option<(String, usize)> {
    if c.get(1) != Some(&'-') {
        return None;
    }
    let (v, n) = number(&c[2..])?;
    let end = 2 + n;
    if c.get(end).is_some_and(|k| k.is_alphanumeric()) {
        return None;
    }
    match c[0] {
        'R' if v >= 5.0 => {
            let per = " per inch";
            if word(&c[end..], per) {
                return Some((
                    format!("R{} per 25 mm", short(v * 0.176_110, 2)),
                    end + per.len(),
                ));
            }
            Some((format!("R{}", short(v * 0.176_110, 1)), end))
        }
        'U' if v < 1.5 => Some((format!("U {} W/m²K", short(v * 5.678_263, 2)), end)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_in_feet_and_inches_are_written_in_metric() {
        for (from, to) in [
            (
                "Pad footing 24\" × 24\" × 10\"",
                "Pad footing 610 × 610 × 254",
            ),
            ("Entry door 3'-6\" × 8'-0\"", "Entry door 1067 × 2438"),
            (
                "Window 8'-0\" × 5'-0\", three lights",
                "Window 2438 × 1524, three lights",
            ),
            ("Glulam beam 5 1/2\" × 15\"", "Glulam beam 140 × 381"),
            ("Concrete pier 12\" dia.", "Concrete pier 305 mm dia."),
            ("Timber post 6×6", "Timber post 140×140"),
            ("Partition 2×6, plumbing", "Partition 38×140, plumbing"),
            ("Partition 2×10", "Partition 38×235"),
            (
                "2×6 AT 16\" O.C., R-23 BATTS",
                "38×140 AT 406 mm O.C., R4.1 BATTS",
            ),
            (
                "3/4\" OAK ON 4\" SLAB\n15 MIL VAPOUR BARRIER",
                "19 mm OAK ON 102 mm SLAB\n0.38 mm VAPOUR BARRIER",
            ),
            ("T.O. footing -4'-0\"", "T.O. footing -1219 mm"),
            ("1/4\" per foot to scuppers", "21 mm per m to scuppers"),
            ("Wing roof, 1/4 in per foot", "Wing roof, 21 mm per m"),
            ("slope 5% away for 10 ft", "slope 5% away for 3.05 m"),
            ("40 psf roof snow load", "1.9 kPa roof snow load"),
            ("4000 psi concrete", "27.6 MPa concrete"),
            ("Wind 115 mph, exposure B", "Wind 185 km/h, exposure B"),
            ("2,016 sq ft (1,152 ground)", "187 m² (1,152 ground)"),
            (
                "Extruded polystyrene, R-5 per inch",
                "Extruded polystyrene, R0.88 per 25 mm",
            ),
            (
                "triple glazed, U-0.17, frames",
                "triple glazed, U 0.97 W/m²K, frames",
            ),
            ("Frost depth 48 in. Ground", "Frost depth 1219 mm. Ground"),
            (
                "2 in continuous mineral wool",
                "51 mm continuous mineral wool",
            ),
        ] {
            assert_eq!(text(from), to);
            // and metric words stay as they are
            assert_eq!(text(to), to);
        }
    }

    #[test]
    fn what_is_no_measure_is_left_alone() {
        for s in [
            "IRC R-3",
            "#4 each way",
            "Door 'A'",
            "2 in the hall",
            "600×600 tiles",
            "2×6 mm cable",
            "8 : 12",
            "Revision 1.2.1",
            "GI-2026-118",
            "Climate zone 6A",
            "90 × 45 × 2400",
            "Level 2",
            "FT-1",
        ] {
            assert_eq!(text(s), s);
        }
    }

    #[test]
    fn the_american_starter_house_becomes_metric_and_keeps_its_shape() {
        let m = crate::ridgeline::ridgeline_house();
        let c = converted(m.clone());
        assert_eq!(c.units().length, LengthUnit::Millimetres);
        assert_eq!(crate::standards::of(&c).name, "ISO");
        assert_eq!(m.iter().count(), c.iter().count());
        for e in m.iter() {
            let a = c.get(e.id).expect("every element is still there");
            assert!(
                !a.name.contains('"') && !a.name.contains("'-"),
                "{}",
                a.name
            );
            match (&e.kind, &a.kind) {
                (ElementKind::Wall(x), ElementKind::Wall(y)) => assert_eq!(x, y),
                (ElementKind::Slab(x), ElementKind::Slab(y)) => assert_eq!(x, y),
                (ElementKind::Note(_), ElementKind::Note(n)) => {
                    assert!(
                        !n.text.contains('"') && !n.text.contains("psf"),
                        "{}",
                        n.text
                    )
                }
                _ => {}
            }
        }
        // a second time there is nothing to do
        assert!(to_metric(&c).ops.is_empty());
        // and it is one step to undo
        let mut doc = crate::Document::from_model(m.clone());
        doc.commit(to_metric(&m)).unwrap();
        assert!(doc.undo());
        assert_eq!(doc.model().units().length, LengthUnit::FeetInches);
    }
}
