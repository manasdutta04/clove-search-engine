//! A calculator for searches such as `(2 + 3) * 4^2` or `15% of 80`.

struct Parser<'a> {
    rest: &'a str,
    depth: u32,
    /// How many operators and functions we saw. A lone number is not a sum.
    operations: u32,
}

/// The value, if the whole text is a sum.
pub fn calculate(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches(['=', '?']).to_lowercase();
    if text.len() > 200 || !text.contains(|c: char| c.is_ascii_digit() || c == 'π' || c == '(') {
        return None;
    }
    // Dates and phone numbers are not subtractions.
    if text.matches('-').count() >= 2 && text.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return None;
    }
    let text =
        text.replace("% of ", "% * ").replace(['×', '·'], "*").replace('÷', "/").replace('−', "-").replace("**", "^");
    let mut p = Parser { rest: &text, depth: 0, operations: 0 };
    let value = p.sum()?;
    p.space();
    (p.rest.is_empty() && p.operations > 0 && value.is_finite()).then_some(value)
}

impl Parser<'_> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn eat(&mut self, token: &str) -> bool {
        self.space();
        match self.rest.strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn sum(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 40 {
            return None;
        }
        let mut value = self.product()?;
        loop {
            if self.eat("+") {
                value += self.product()?;
            } else if self.eat("-") {
                value -= self.product()?;
            } else {
                self.depth -= 1;
                return Some(value);
            }
            self.operations += 1;
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.signed()?;
        loop {
            if self.eat("*") {
                value *= self.signed()?;
            } else if self.eat("/") {
                value /= self.signed()?;
            } else if self.eat("mod ") {
                value = value.rem_euclid(self.signed()?);
            } else {
                return Some(value);
            }
            self.operations += 1;
        }
    }

    fn signed(&mut self) -> Option<f64> {
        let mut negative = false;
        loop {
            if self.eat("-") {
                negative = !negative;
            } else if !self.eat("+") {
                break;
            }
        }
        let value = self.power()?;
        Some(if negative { -value } else { value })
    }

    fn power(&mut self) -> Option<f64> {
        let mut base = self.atom()?;
        loop {
            if self.eat("!") {
                if base < 0.0 || base.fract() != 0.0 || base > 170.0 {
                    return None;
                }
                base = (1..=base as u32).map(f64::from).product();
            } else if self.eat("%") {
                base /= 100.0;
            } else {
                break;
            }
            self.operations += 1;
        }
        if self.eat("^") {
            self.operations += 1;
            self.depth += 1;
            if self.depth > 40 {
                return None;
            }
            let exponent = self.signed()?;
            self.depth -= 1;
            return Some(base.powf(exponent));
        }
        Some(base)
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat("(") {
            let value = self.sum()?;
            return self.eat(")").then_some(value);
        }
        for (name, value) in [("pi", std::f64::consts::PI), ("π", std::f64::consts::PI), ("tau", std::f64::consts::TAU)]
        {
            if self.eat(name) {
                return Some(value);
            }
        }
        type Function = fn(f64) -> f64;
        let functions: [(&str, Function); 10] = [
            ("sqrt", f64::sqrt),
            ("cbrt", f64::cbrt),
            ("sin", f64::sin),
            ("cos", f64::cos),
            ("tan", f64::tan),
            ("ln", f64::ln),
            ("log", f64::log10),
            ("abs", f64::abs),
            ("round", f64::round),
            ("exp", f64::exp),
        ];
        for (name, function) in functions {
            if self.eat(name) {
                self.operations += 1;
                self.space();
                return self.rest.starts_with('(').then(|| self.atom())?.map(function);
            }
        }
        self.number()
    }

    fn number(&mut self) -> Option<f64> {
        self.space();
        let end = self.rest.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(self.rest.len());
        let (text, rest) = self.rest.split_at(end);
        // A comma only separates thousands, as in 1,000,000 or 10,00,000, but not 1,5.
        let groups: Vec<usize> = text.split('.').next()?.split(',').map(str::len).collect();
        if let [first, middle @ .., last] = groups.as_slice() {
            let usual = (1..=3).contains(first) && middle.iter().all(|g| *g == 3);
            let indian = (1..=2).contains(first) && middle.iter().all(|g| *g == 2);
            if *last != 3 || !(usual || indian) {
                return None;
            }
        }
        if text.split_once('.').is_some_and(|(_, d)| d.contains(',')) {
            return None;
        }
        self.rest = rest;
        let value: f64 = text.replace(',', "").parse().ok()?;
        // `5 lakh`, but not `5 millionaires`.
        self.space();
        let end = self.rest.find(|c: char| !c.is_alphabetic()).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        let Some((_, size)) = NUMBERS.iter().find(|(n, _)| word == *n || word.strip_suffix('s') == Some(n)) else {
            return Some(value);
        };
        self.rest = rest;
        self.operations += 1;
        Some(value * size)
    }
}

const NUMBERS: &[(&str, f64)] = &[
    ("thousand", 1e3),
    ("lakh", 1e5),
    ("lac", 1e5),
    ("million", 1e6),
    ("crore", 1e7),
    ("billion", 1e9),
    ("trillion", 1e12),
];

/// Whether the text has Indian numbers, such as `2 crore`.
pub fn is_indian(text: &str) -> bool {
    text.to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|w| matches!(w, "lakh" | "lakhs" | "lac" | "lacs" | "crore" | "crores"))
}

/// Like [`show`], with the digits in the Indian groups: `2,03,00,000`.
pub fn show_indian(value: f64) -> String {
    let text = show(value);
    if text.contains('e') {
        return text;
    }
    let (whole, decimals) = text.split_once('.').map_or((text.as_str(), None), |(w, d)| (w, Some(d)));
    let (sign, whole) = whole.strip_prefix('-').map_or(("", whole), |w| ("-", w));
    let digits = whole.replace(',', "");
    let mut out = String::from(sign);
    for (i, c) in digits.chars().enumerate() {
        let left = digits.len() - i;
        if i > 0 && left >= 3 && (left - 3) % 2 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    decimals.map_or(out.clone(), |d| format!("{out}.{d}"))
}

/// A number as people write it: `1,234.5`, without rounding noise.
pub fn show(value: f64) -> String {
    if value != 0.0 && (value.abs() >= 1e15 || value.abs() < 1e-6) {
        return format!("{value:.6e}");
    }
    let digits = (11 - value.abs().max(1.0).log10() as i32).clamp(0, 10) as usize;
    let text = format!("{value:.digits$}");
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let (sign, whole) = whole.strip_prefix('-').map_or(("", whole), |w| ("-", w));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    let decimals = decimals.trim_end_matches('0');
    let sign = if out == "0" && decimals.is_empty() { "" } else { sign };
    if decimals.is_empty() { format!("{sign}{out}") } else { format!("{sign}{out}.{decimals}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str) -> Option<String> {
        calculate(text).map(show)
    }

    #[test]
    fn sums() {
        for (sum, want) in [
            ("2+2", "4"),
            ("2 + 3 * 4", "14"),
            ("(2+3)*4^2", "80"),
            ("0.1+0.2", "0.3"),
            ("-3^2", "-9"),
            ("2^3^2", "512"),
            ("15% of 80", "12"),
            ("sqrt(16) + 1 =", "5"),
            ("1,000 * 3", "3,000"),
            ("5!", "120"),
            ("10 / 4", "2.5"),
            ("7 mod 4", "3"),
            ("2 × 3 ÷ 4", "1.5"),
            ("2*pi", "6.2831853072"),
            ("3-5", "-2"),
            ("1 lakh", "100,000"),
            ("2 crores + 3 lakh", "20,300,000"),
            ("15% of 2 million", "300,000"),
            ("10,00,000 / 2", "500,000"),
            ("1.5 crore / 12", "1,250,000"),
        ] {
            assert_eq!(s(sum).as_deref(), Some(want), "{sum}");
        }
    }

    #[test]
    fn indian_groups() {
        for (value, want) in [
            (100.0, "100"),
            (1000.0, "1,000"),
            (-100_000.0, "-1,00,000"),
            (12_345_678.5, "1,23,45,678.5"),
            (1e9, "1,00,00,00,000"),
        ] {
            assert_eq!(show_indian(value), want);
        }
        assert!(is_indian("2 Crore + 1") && !is_indian("place 2") && !is_indian("2 million"));
    }

    #[test]
    fn what_is_not_a_sum() {
        for text in [
            "",
            "42",
            "rust",
            "2024-05-17",
            "c++",
            "1/0",
            "2+",
            "(2",
            "1,5+1",
            "iphone 15",
            "9/11 attacks",
            "()",
            "sin 3",
            "5 millionaires",
            "1 crore club",
            "10,00 + 1",
            "100,00,000 + 1",
        ] {
            assert_eq!(s(text), None, "{text}");
        }
        assert_eq!(s(&format!("{}1+1{}", "(".repeat(90), ")".repeat(90))), None);
    }
}
