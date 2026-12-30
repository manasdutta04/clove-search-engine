//! Unit conversion for searches such as `10 km in miles`.

use crate::calc;

/// Name in results, other names, and the size in the base unit of its group.
type Unit = (&'static str, &'static [&'static str], f64);

const GROUPS: &[&[Unit]] = &[
    // Length, in metres
    &[
        ("mm", &["millimeter", "millimetre"], 0.001),
        ("cm", &["centimeter", "centimetre"], 0.01),
        ("m", &["meter", "metre"], 1.0),
        ("km", &["kilometer", "kilometre", "kms"], 1000.0),
        ("inches", &["in", "inch", "\""], 0.0254),
        ("feet", &["ft", "foot"], 0.3048),
        ("yards", &["yd", "yard"], 0.9144),
        ("miles", &["mi", "mile"], 1609.344),
        ("nautical miles", &["nmi", "nautical mile"], 1852.0),
        ("light years", &["ly", "light year", "lightyear"], 9.460_730_472_580_8e15),
    ],
    // Mass, in kilograms
    &[
        ("mg", &["milligram"], 1e-6),
        ("g", &["gram", "gramme"], 0.001),
        ("kg", &["kilogram", "kilo", "kgs"], 1.0),
        ("tonnes", &["t", "tonne", "metric ton"], 1000.0),
        ("ounces", &["oz", "ounce"], 0.028_349_523_125),
        ("pounds", &["lb", "lbs", "pound"], 0.453_592_37),
        ("stone", &["st"], 6.350_293_18),
        ("tola", &[], 0.011_663_803_8),
        ("quintals", &["quintal"], 100.0),
    ],
    // Volume, in litres
    &[
        ("ml", &["milliliter", "millilitre"], 0.001),
        ("cl", &["centiliter", "centilitre"], 0.01),
        ("litres", &["l", "liter", "litre"], 1.0),
        ("US cups", &["cup"], 0.236_588_236_5),
        ("US gallons", &["gal", "gallon"], 3.785_411_784),
        ("US pints", &["pint", "pt"], 0.473_176_473),
        ("US fluid ounces", &["fl oz", "fluid ounce"], 0.029_573_529_562_5),
        ("tablespoons", &["tbsp", "tablespoon"], 0.014_786_764_781_25),
        ("teaspoons", &["tsp", "teaspoon"], 0.004_928_921_593_75),
    ],
    // Speed, in metres per second
    &[
        ("km/h", &["kmh", "kph"], 1.0 / 3.6),
        ("mph", &["miles per hour"], 0.44704),
        ("m/s", &["mps"], 1.0),
        ("knots", &["kn", "kt", "knot"], 1852.0 / 3600.0),
    ],
    // Time, in seconds
    &[
        ("ms", &["millisecond"], 0.001),
        ("seconds", &["s", "sec", "second"], 1.0),
        ("minutes", &["min", "minute"], 60.0),
        ("hours", &["h", "hr", "hour"], 3600.0),
        ("days", &["day"], 86_400.0),
        ("weeks", &["week"], 604_800.0),
        ("years", &["year", "yr"], 31_557_600.0),
    ],
    // Data, in bytes
    &[
        ("bits", &["bit"], 0.125),
        ("bytes", &["byte"], 1.0),
        ("KB", &["kilobyte"], 1e3),
        ("MB", &["megabyte"], 1e6),
        ("GB", &["gigabyte"], 1e9),
        ("TB", &["terabyte"], 1e12),
        ("KiB", &["kibibyte"], 1024.0),
        ("MiB", &["mebibyte"], 1_048_576.0),
        ("GiB", &["gibibyte"], 1_073_741_824.0),
        ("TiB", &["tebibyte"], 1_099_511_627_776.0),
    ],
    // Area, in square metres
    &[
        ("m²", &["m2", "sqm", "square meter", "square metre"], 1.0),
        ("km²", &["km2", "square kilometer", "square kilometre"], 1e6),
        ("sq ft", &["ft2", "sqft", "square foot", "square feet"], 0.092_903_04),
        ("sq yards", &["gaj", "sq yd", "sqyd", "square yard"], 0.836_127_36),
        ("acres", &["acre"], 4_046.856_422_4),
        ("hectares", &["ha", "hectare"], 10_000.0),
    ],
    // Large numbers
    &[
        ("thousand", &[], 1e3),
        ("lakh", &["lac"], 1e5),
        ("million", &[], 1e6),
        ("crore", &[], 1e7),
        ("billion", &[], 1e9),
        ("trillion", &[], 1e12),
    ],
];

fn find(name: &str) -> Option<(usize, &'static str, f64)> {
    let name = name.trim().to_lowercase();
    let single = name.strip_suffix('s').filter(|n| n.len() > 2).unwrap_or(&name);
    for (group, units) in GROUPS.iter().enumerate() {
        for (label, others, size) in *units {
            let label_matches = label.to_lowercase() == name || *label == single;
            if label_matches || others.iter().any(|o| *o == name || *o == single) {
                return Some((group, label, *size));
            }
        }
    }
    None
}

fn temperature(name: &str) -> Option<char> {
    match name.trim().trim_start_matches('°').to_lowercase().as_str() {
        "c" | "celsius" | "degrees celsius" => Some('C'),
        "f" | "fahrenheit" | "degrees fahrenheit" => Some('F'),
        "k" | "kelvin" => Some('K'),
        _ => None,
    }
}

/// The question and its answer, such as `("10 km", "6.2137119224 miles")`.
pub fn convert(text: &str) -> Option<(String, String)> {
    let text = text.trim().trim_end_matches(['?', '=']);
    let lower = text.to_lowercase();
    let lower = lower.strip_prefix("convert ").unwrap_or(&lower);
    let (from, to) = [" in ", " to ", " into ", " as "].iter().find_map(|w| lower.rsplit_once(w))?;
    let end = from.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',' | '-'))?;
    let amount: f64 = from[..end].replace(',', "").parse().ok()?;
    let unit = &from[end..];
    if let (Some(a), Some(b)) = (temperature(unit), temperature(to)) {
        let celsius = match a {
            'F' => (amount - 32.0) / 1.8,
            'K' => amount - 273.15,
            _ => amount,
        };
        if celsius < -273.15 - 1e-9 {
            return None;
        }
        let value = match b {
            'F' => celsius * 1.8 + 32.0,
            'K' => celsius + 273.15,
            _ => celsius,
        };
        let sign = |c| if c == 'K' { "K".to_string() } else { format!("°{c}") };
        return Some((format!("{} {}", calc::show(amount), sign(a)), format!("{} {}", calc::show(value), sign(b))));
    }
    let (group_a, label_a, size_a) = find(unit)?;
    let (group_b, label_b, size_b) = find(to)?;
    if group_a != group_b {
        return None;
    }
    let value = amount * size_a / size_b;
    Some((format!("{} {label_a}", calc::show(amount)), format!("{} {label_b}", calc::show(value))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts() {
        for (text, want) in [
            ("10 km in miles", "6.2137119224 miles"),
            ("5'", ""),
            ("1 inch to cm", "2.54 cm"),
            ("100 f in c", "37.7777777778 °C"),
            ("0 °C to kelvin", "273.15 K"),
            ("convert 2 lbs to kg", "0.90718474 kg"),
            ("1 GiB in MB", "1,073.741824 MB"),
            ("90 minutes in hours", "1.5 hours"),
            ("-40 celsius to fahrenheit", "-40 °F"),
            ("1,500 meters to km", "1.5 km"),
            ("10 tola in grams", "116.638038 g"),
            ("200 gaj in sq ft", "1,800 sq ft"),
            ("1 million in lakhs", "10 lakh"),
            ("7.5 crore in million", "75 million"),
        ] {
            assert_eq!(convert(text).map(|c| c.1).unwrap_or_default(), want, "{text}");
        }
    }

    #[test]
    fn leaves_other_searches_alone() {
        for text in ["10 km in kg", "how to cook", "hotels in miles city", "10 in", "-500 c to f", "7 wonders in egypt"]
        {
            assert_eq!(convert(text), None, "{text}");
        }
    }

    #[test]
    fn no_name_means_two_units() {
        let mut names = std::collections::HashSet::new();
        for (label, others, _) in GROUPS.iter().flat_map(|g| g.iter()) {
            for name in std::iter::once(label).chain(others.iter()) {
                assert!(names.insert(name.to_lowercase()), "{name}");
            }
        }
    }
}
